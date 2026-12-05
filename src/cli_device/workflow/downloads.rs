//! Reuse the connected editors' bounded readers on one checked attachment.
use super::*;
use crate::{
    cli_device::download::{Download, Downloads, Kind, Progress, Request, shell},
    editor_download::VARIAX_RETRY_DELAY,
    hardware_gates::PodxtEditorRead,
    pod_preset::{PodTone, pod_bundle_from_tones, podxt_tone_from_dump},
    session_log::{
        Command, ConnectionReason, EditorAction, PodxtAction, PodxtCommandInput, ShellAction,
        WidgetInput,
    },
    variax_editor_library::{Action as TransferAction, Transfer},
};
use line6_devices::{
    family::{
        podxt::{BankKind, ReadCommand, ReadUpdate},
        variax::{
            FollowUpdate,
            backup::{self, PreflightMiss, RefreshError},
        },
    },
    midi::{Assembler, Event},
    session::{Path, Receive, RouteClass},
};
use std::{
    cell::{Cell, RefCell},
    num::NonZeroU32,
    time::{Duration, Instant},
};

pub(in crate::cli_device) struct Completed {
    pub(in crate::cli_device) download: Option<Download>,
    pub(in crate::cli_device) count: usize,
    pub(in crate::cli_device) bridge: Bridge,
}

impl Kind {
    fn profile(self) -> ProductProfile {
        match self {
            Self::ToneBank | Self::PodxtLibrary | Self::PodxtRefresh { .. } | Self::StartupTone => {
                ProductProfile::PodxtLive
            }
            _ => ProductProfile::Variax600,
        }
    }

    fn variax_transfer(self) -> Option<TransferAction> {
        match self {
            Self::VariaxRefresh => Some(TransferAction::Refresh),
            Self::VariaxBackupBundle => Some(TransferAction::SaveBackupBundle),
            _ => None,
        }
    }

    fn gates(self) -> Result<(), Failure> {
        if let Some(action) = self.variax_transfer() {
            action.check_gates().map_err(Failure::refused)?;
        }
        if self == Self::AdoptEditBuffer {
            use crate::variax_live_buffer::{
                GET_EDIT_BUFFER_PLAYBACK_LOCKED, GET_PLAYBACK_LOCK_REASON,
            };
            if GET_EDIT_BUFFER_PLAYBACK_LOCKED {
                return Err(Failure::refused(GET_PLAYBACK_LOCK_REASON));
            }
            run_if_unlocked(Gate::EditBufferWrite, || Ok(())).map_err(Failure::refused)?;
        }
        let mut gates = vec![Gate::OsDiscovery, Gate::CurrentSettingsRead];
        if self.profile() == ProductProfile::Variax600 {
            gates.extend([Gate::IdentityRequest, Gate::DeviceCheckCurrentSettingsRead]);
        }
        match self {
            Self::VariaxLibrary => gates.extend([Gate::FullBackupRead, Gate::StoreRestore]),
            Self::ToneBank | Self::PodxtLibrary | Self::PodxtRefresh { .. } => {
                gates.push(Gate::FullBackupRead)
            }
            Self::AdoptEditBuffer | Self::RecoverDriver if !cfg!(target_os = "linux") => {
                return Err(Failure::refused(VARIAX_EDITOR_REQUIRES_LINUX));
            }
            _ => {}
        }
        for gate in gates {
            run_if_unlocked(gate, || Ok(())).map_err(Failure::refused)?;
        }
        Ok(())
    }

    fn total(self) -> usize {
        match self {
            Self::VariaxLibrary | Self::VariaxRefresh | Self::VariaxBackupBundle => {
                variax::Preset::all().count()
            }
            Self::PodxtLibrary | Self::PodxtRefresh { .. } => {
                podxt::Location::all(&BankKind::ALL).count()
            }
            Self::ToneBank => usize::from(BankKind::Tones.size()),
            _ => 1,
        }
    }

    fn record(self, trace: &Trace, disposition: Disposition) {
        match self {
            Self::RetryGuitar => shell(trace, ShellAction::RetryGuitar, disposition),
            Self::RecoverDriver => shell(trace, ShellAction::ConfirmGuitarRecovery, disposition),
            Self::EditBuffer
            | Self::AdoptEditBuffer
            | Self::VariaxLibrary
            | Self::VariaxRefresh
            | Self::VariaxBackupBundle => trace.variax_editor(
                EditorAction::Command {
                    command: match self {
                        Self::EditBuffer | Self::AdoptEditBuffer => Command::GetEditBuffer,
                        Self::VariaxBackupBundle => Command::SaveBackupBundle,
                        _ => Command::Download,
                    },
                    input: WidgetInput::Other,
                },
                disposition,
            ),
            _ => trace.podxt_command(
                match self {
                    Self::ToneBank => PodxtAction::RefreshToneBank,
                    Self::PodxtRefresh { .. } => PodxtAction::RefreshLibrary,
                    Self::PodxtLibrary => PodxtAction::ReadLibrary,
                    _ => PodxtAction::ReadStartupTone,
                },
                PodxtCommandInput::Cli,
                disposition,
            ),
        }
    }
}

impl GatePolicy for Kind {
    fn allows(&self, operation: Operation) -> bool {
        let gate = match (*self, operation) {
            (Self::PodxtRefresh { initial }, _) => {
                return crate::device_stream::PodxtEditorReadPolicy(ReadCommand::Refresh {
                    initial,
                })
                .allows(operation);
            }
            (Self::StartupTone, _) => return PodxtEditorRead.allows(operation),
            (Self::ToneBank | Self::PodxtLibrary, Operation::PodxtIdentity) => {
                Gate::CurrentSettingsRead
            }
            (Self::ToneBank | Self::PodxtLibrary, Operation::PodxtLibraryRead)
            | (
                Self::VariaxLibrary,
                Operation::VariaxLibraryBridge | Operation::VariaxPresetSwitch,
            ) => Gate::FullBackupRead,
            (
                Self::VariaxLibrary | Self::EditBuffer | Self::AdoptEditBuffer,
                Operation::VariaxIdentity,
            ) => Gate::IdentityRequest,
            (
                Self::VariaxLibrary | Self::EditBuffer | Self::AdoptEditBuffer,
                Operation::VariaxRead,
            ) => Gate::CurrentSettingsRead,
            (Self::VariaxLibrary, Operation::VariaxBankNameRead) => Gate::StoreRestore,
            (Self::AdoptEditBuffer, Operation::VariaxEditBufferWrite)
                if !crate::variax_live_buffer::GET_EDIT_BUFFER_PLAYBACK_LOCKED =>
            {
                Gate::EditBufferWrite
            }
            _ => return false,
        };
        !is_locked(gate)
    }
}

struct ReadProgress<F> {
    emit: RefCell<F>,
    count: Cell<usize>,
    output_error: RefCell<Option<CommandError>>,
    total: usize,
}

impl<F: FnMut(Progress<'_>) -> Result<(), CommandError>> ReadProgress<F> {
    fn show(&self, state: &'static str, detail: Option<&str>) {
        self.show_outcome(state, detail, Status::Ok);
    }

    fn show_outcome(&self, state: &'static str, detail: Option<&str>, status: Status) {
        if !self.output_failed()
            && let Err(error) = (self.emit.borrow_mut())(
                Progress::new(state, self.count.get(), self.total, detail).with_outcome(status),
            )
        {
            self.output_error.replace(Some(error));
        }
    }

    fn entry(&self) {
        self.count.set(self.count.get() + 1);
        self.show("reading", None);
    }

    fn output_failed(&self) -> bool {
        self.output_error.borrow().is_some()
    }
}

pub(in crate::cli_device) fn run<B: Backend>(
    downloads: &mut Downloads,
    request: &Request,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    emit: impl FnMut(Progress<'_>) -> Result<(), CommandError>,
) -> Result<Completed, CommandError> {
    let kind = request.kind;
    let progress = ReadProgress {
        emit: RefCell::new(emit),
        count: Cell::new(0),
        output_error: RefCell::new(None),
        total: kind.total(),
    };
    let mut route = route_for(kind.profile(), false);
    let mut selected_resource = None;
    kind.record(trace, Disposition::Accepted);
    shell(trace, ShellAction::ShowSyncProgress, Disposition::Applied);
    progress.show("discovering", None);
    let capture = (|| {
        if progress.output_failed() {
            return Err(Failure::cancelled());
        }
        kind.gates()?;
        let transfer = kind
            .variax_transfer()
            .map(|action| {
                let path = request
                    .playing_model
                    .as_deref()
                    .ok_or("Provide --playing-model FILE.")?;
                let document = crate::document::EditorDocument::open(path)?;
                let model = document
                    .selected_preset()
                    .ok_or("Open a Variax playing model.")?;
                let preferences = crate::session_log::default_data_root()
                    .map(|root| root.join("editor-preferences.txt"));
                Transfer::prepare(
                    preferences.as_deref(),
                    model,
                    request.playing_slot,
                    match action {
                        TransferAction::Refresh => None,
                        TransferAction::SaveBackupBundle => {
                            Some(request.output.clone().ok_or("Provide --output FILE.")?)
                        }
                    },
                )
            })
            .transpose()
            .map_err(Failure::refused)?;
        let bridges = discover(trace, inventory).map_err(Failure::refused)?;
        let candidates = list(&bridges).units;
        let [index] = select_units(Some(request.family), request.unit.as_deref(), &candidates)
            .map_err(Failure::refused)?[..]
        else {
            return Err(Failure::refused("Select one device unit."));
        };
        let bridge = crate::cli_device::bridge_for(&bridges, index);
        let location = bridge.location.as_ref().ok_or_else(|| {
            Failure::refused(
                bridge
                    .detail
                    .as_deref()
                    .unwrap_or("The device route is unavailable."),
            )
        })?;
        selected_resource = Some((location.clone(), request.family));
        route = route_for(kind.profile(), location.standalone_variax);
        Selected {
            backend,
            location,
            request,
            trace,
            progress: &progress,
            transfer,
        }
        .read(downloads)
        .map(|download| (download, bridge.clone()))
    })();

    let count = progress.count.get();
    match capture {
        Ok((download, bridge)) => {
            let outcome = match kind {
                Kind::VariaxLibrary
                | Kind::PodxtLibrary
                | Kind::ToneBank
                | Kind::PodxtRefresh { .. } => Outcome::FreshLibrary,
                _ => Outcome::Verified,
            };
            trace.connection(route, ConnectionStage::Publication, outcome);
            kind.record(trace, Disposition::Applied);
            Ok(Completed {
                download,
                count,
                bridge,
            })
        }
        Err(failure) => {
            let was_detached = failure.detail.starts_with(DETACHED);
            let (outcome, disposition, state) = if was_detached {
                (Outcome::Detached, Disposition::Failed, "disconnected")
            } else {
                match failure.state {
                    State::CleanupFailed => (
                        Outcome::CleanupFailed,
                        Disposition::Failed,
                        "cleanup_failed",
                    ),
                    State::Cancelled => (Outcome::Cancelled, Disposition::Cancelled, "cancelled"),
                    State::Unverified => (Outcome::Unverified, Disposition::Failed, "unverified"),
                    State::Refused => (Outcome::Unavailable, Disposition::Blocked, "refused"),
                    _ => (Outcome::Incomplete, Disposition::Failed, "incomplete"),
                }
            };
            if was_detached {
                trace.connection_reason(
                    route,
                    ConnectionStage::Publication,
                    outcome,
                    ConnectionReason::ObservedDetach,
                );
            } else {
                trace.connection(route, ConnectionStage::Publication, outcome);
            }
            kind.record(trace, disposition);
            if failure.state == State::Cancelled {
                shell(trace, ShellAction::CancelDownload, disposition);
                if kind == Kind::EditBuffer {
                    shell(trace, ShellAction::CancelEditorRead, disposition);
                }
                if matches!(
                    kind,
                    Kind::ToneBank | Kind::PodxtLibrary | Kind::PodxtRefresh { .. }
                ) {
                    trace.podxt_command(
                        PodxtAction::CancelLibraryRead,
                        PodxtCommandInput::Cli,
                        disposition,
                    );
                }
            }
            if count > 0 {
                progress.show("partial", Some("No document was published."));
            }
            let status = if was_detached {
                Status::Incomplete
            } else {
                failure.state.status()
            };
            progress.show_outcome(state, Some(&failure.detail), status);
            let error = progress.output_error.into_inner().map_or_else(
                || CommandError::new(status, &failure.detail).reported(),
                |output_error| {
                    if failure.state == State::CleanupFailed {
                        output_error.with_failed_cleanup(&failure.detail)
                    } else {
                        output_error
                    }
                },
            );
            let execution = match failure.state {
                State::CleanupFailed => crate::cli_output::ExecutionFailure::CleanupFailed,
                State::Cancelled => crate::cli_output::ExecutionFailure::Cancelled,
                _ => crate::cli_output::ExecutionFailure::Failed,
            };
            let error = error.with_execution_failure(execution);
            Err(
                if selected_resource
                    .as_ref()
                    .is_some_and(|key| downloads.rearm.contains(key))
                {
                    error.with_uncertain_resource()
                } else {
                    error
                },
            )
        }
    }
}

struct Selected<'a, B, F> {
    backend: &'a B,
    location: &'a Location,
    request: &'a Request,
    trace: &'a Trace,
    progress: &'a ReadProgress<F>,
    transfer: Option<Transfer>,
}

impl<B: Backend, F: FnMut(Progress<'_>) -> Result<(), CommandError>> Selected<'_, B, F> {
    fn read(&self, downloads: &mut Downloads) -> Result<Option<Download>, Failure> {
        let kind = self.request.kind;
        let key = (self.location.clone(), self.request.family);
        let verification = matches!(kind, Kind::RetryGuitar | Kind::RecoverDriver);
        if downloads.rearm.contains(&key) && !verification {
            return Err(Failure::refused(
                "The last read left this route uncertain. Reconnect the device, or verify the guitar connection again, before reading.",
            ));
        }
        let mut attempt = 0u32;
        let mut outstanding = false;
        let result = loop {
            self.check_route()?;
            attempt = attempt.saturating_add(1);
            let mut retry = None;
            let result = self.attempt(&mut retry, &mut outstanding);
            if !self.request.retry
                || !matches!(&result, Err(error) if error.state == State::Incomplete)
                || retry.is_none()
            {
                break result;
            }
            self.check_route()?;
            shell(self.trace, ShellAction::RetryDownload, Disposition::Queued);
            self.trace.connection_retry(
                route_for(kind.profile(), self.location.standalone_variax),
                ConnectionStage::Preflight,
                retry.expect("checked retry reason"),
                NonZeroU32::new(attempt).expect("positive attempt"),
                VARIAX_RETRY_DELAY,
            );
            self.progress.show(
                "retry_wait",
                result.as_ref().err().map(|error| error.detail.as_str()),
            );
            let deadline = Instant::now() + VARIAX_RETRY_DELAY;
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                self.check_route()?;
                std::thread::sleep(left.min(Duration::from_millis(50)));
            }
        };

        if (outstanding || matches!(&result, Err(failure) if failure.state == State::CleanupFailed))
            && !downloads.rearm.contains(&key)
        {
            downloads.rearm.push(key.clone());
        }
        if matches!(&result, Err(failure) if failure.state == State::CleanupFailed) {
            return result;
        }
        self.check_attachment()?;
        if outstanding && self.stopping() {
            return Err(Failure {
                state: State::Cancelled,
                detail: "Read cancelled. A reply may still be pending. Reconnect PODxt Live before retrying.".into(),
            });
        }
        if self.stopping() {
            return Err(Failure::cancelled());
        }
        if verification && result.is_ok() {
            downloads.rearm.retain(|entry| entry != &key);
        }
        result.map_err(|mut failure| {
            if outstanding {
                failure.detail.push_str(
                    " A reply may still be pending. Reconnect PODxt Live before retrying.",
                );
            }
            failure
        })
    }

    fn stopping(&self) -> bool {
        self.backend.stopping() || self.progress.output_failed()
    }

    fn check_route(&self) -> Result<(), Failure> {
        self.check_attachment()?;
        if self.stopping() {
            Err(Failure::cancelled())
        } else {
            Ok(())
        }
    }

    fn check_attachment(&self) -> Result<(), Failure> {
        match self.backend.attachment_present(self.location) {
            Ok(true) => Ok(()),
            Ok(false) => Err(detached()),
            Err(error) => Err(Failure {
                state: State::Unverified,
                detail: error,
            }),
        }
    }

    fn attempt(
        &self,
        retry: &mut Option<ConnectionReason>,
        outstanding: &mut bool,
    ) -> Result<Option<Download>, Failure> {
        let kind = self.request.kind;
        let profile = kind.profile();
        self.progress.show("waiting_for_rig", None);
        self.check_route()?;
        let lease = self.backend.begin_download(kind, self.trace)?;
        self.check_route()?;
        if profile == ProductProfile::Variax600 && !self.location.standalone_variax {
            self.verify_bridge(&lease)?;
            self.check_route()?;
        }
        if matches!(kind, Kind::RetryGuitar | Kind::RecoverDriver) {
            self.verify_guitar(kind, &lease)?;
            self.progress.entry();
            return Ok(None);
        }
        let child = self.trace.child(if profile == ProductProfile::PodxtLive {
            Endpoint::Podxt
        } else {
            Endpoint::Variax
        });
        child.connection(
            route_for(profile, self.location.standalone_variax),
            ConnectionStage::Sweep,
            Outcome::Started,
        );
        self.progress.show("reading", None);
        self.check_route()?;
        let result = child.observe_device(|| {
            self.backend
                .with_link(&lease, self.location, profile, &child, |link| {
                    self.exchange(kind, &child, link, retry, outstanding)
                })
        });
        child.finished(result.is_ok());
        result.map(Some)
    }

    fn verify_bridge(&self, lease: &B::Lease) -> Result<(), Failure> {
        let parent = self.trace.child(Endpoint::Podxt);
        let identity = parent.observe_device(|| {
            self.backend.with_link(
                lease,
                self.location,
                ProductProfile::PodxtLive,
                &parent,
                |link| verify_on(link, ProductProfile::PodxtLive, &|| self.stopping()),
            )
        })?;
        if let Some(notice) = FirmwareNotice::podxt(&identity) {
            return Err(Failure {
                state: State::Unverified,
                detail: notice.message(),
            });
        }
        Ok(())
    }

    fn verify_guitar(&self, kind: Kind, lease: &B::Lease) -> Result<(), Failure> {
        if kind == Kind::RecoverDriver && !self.location.standalone_variax {
            self.trace
                .observe_device(|| self.backend.recover_guitar(lease, self.location))?;
            self.check_route()?;
        }
        let evidence = self
            .trace
            .observe_device(|| self.backend.verify_guitar(lease, self.location, self.trace))?;
        if let Some(notice) = evidence.notice {
            return Err(Failure {
                state: State::Unverified,
                detail: notice.message(),
            });
        }
        Ok(())
    }

    fn exchange(
        &self,
        kind: Kind,
        trace: &Trace,
        link: &mut dyn Link,
        retry: &mut Option<ConnectionReason>,
        outstanding: &mut bool,
    ) -> Result<Download, Failure> {
        let mut guarded = ObserveLink {
            link,
            kind,
            midi: Assembler::default(),
            stale: false,
        };
        let mut log = trace.clone();
        let transfer_policy = kind.variax_transfer();
        let policy: &dyn GatePolicy = if let Some(policy) = transfer_policy.as_ref() {
            policy
        } else {
            &kind
        };
        let mut session = Session::new(&mut guarded, policy, &mut log);
        session.log_packets = false;
        let stopped = || self.stopping();
        let entry = || self.progress.entry();
        let captured = match kind {
            Kind::VariaxLibrary => read_variax(&mut session, &stopped, entry, retry),
            Kind::VariaxRefresh | Kind::VariaxBackupBundle => {
                let transfer = self.transfer.as_ref().expect("prepared Variax transfer");
                let (bundle, cleanup) = transfer.run(&mut session, stopped, |_| entry());
                bundle
                    .and_then(|bundle| bundle.ok_or_else(|| "Variax transfer cancelled.".into()))
                    .map(|bundle| Download {
                        family: DeviceFamily::VariaxWorkbench,
                        bytes: bundle.as_bytes().to_vec(),
                        selection: transfer
                            .position()
                            .map(|to| (usize::from(to.bank()), usize::from(to.slot()))),
                        edited_tone: None,
                    })
                    .map_err(|detail| Failure {
                        state: if cleanup {
                            State::CleanupFailed
                        } else if self.stopping() {
                            State::Cancelled
                        } else {
                            State::Incomplete
                        },
                        detail,
                    })
            }
            Kind::EditBuffer | Kind::AdoptEditBuffer => {
                read_edit_buffer(&mut session, kind == Kind::AdoptEditBuffer, &stopped, entry)
            }
            _ => read_podxt(&mut session, kind, &stopped, outstanding, entry),
        };
        if guarded.stale {
            *retry = None;
            let stale = if kind.profile() == ProductProfile::Variax600 {
                detached()
            } else {
                incomplete("A PODxt save superseded the bank read.")
            };
            if let Err(failure) = &captured
                && failure.state == State::CleanupFailed
            {
                return Err(Failure {
                    state: failure.state,
                    detail: format!("{} {}", stale.detail, failure.detail),
                });
            }
            return Err(stale);
        }
        captured
    }
}

const DETACHED: &str = "The selected attachment disconnected or changed during the read.";
const VARIAX_EDITOR_REQUIRES_LINUX: &str = "That Variax editor operation requires Linux.";

fn detached() -> Failure {
    incomplete(DETACHED)
}

fn route_for(profile: ProductProfile, standalone: bool) -> ConnectionRoute {
    super::super::declared_route(profile, standalone).into()
}

struct ObserveLink<'a> {
    link: &'a mut dyn Link,
    kind: Kind,
    midi: Assembler,
    stale: bool,
}

impl Link for ObserveLink<'_> {
    fn path(&self) -> Path {
        self.link.path()
    }
    fn route_class(&self) -> RouteClass {
        self.link.route_class()
    }
    fn usb_packet_size(&self) -> Option<usize> {
        self.link.usb_packet_size()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.stale
            && !(self.kind.profile() == ProductProfile::Variax600
                && bytes == variax::RELEASE_LIBRARY_BRIDGE)
        {
            return Err("The capture was invalidated by a device notice.".into());
        }
        self.link.write(bytes)
    }
    fn elapsed(&self) -> Duration {
        self.link.elapsed()
    }
    fn pause(&mut self, duration: Duration) {
        self.link.pause(duration);
    }
    fn check_receive_continuity(&mut self) -> Result<(), String> {
        self.link.check_receive_continuity()
    }
    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        match self.receive(wait)? {
            Receive::Packet(bytes) => Ok(Some(bytes)),
            Receive::Deadline => Ok(None),
            Receive::Gap { reason, .. } => Err(reason),
        }
    }
    fn receive(&mut self, wait: Duration) -> Result<Receive, String> {
        if self.stale {
            return Err("The capture was invalidated by a device notice.".into());
        }
        let received = self.link.receive(wait)?;
        let bytes = match &received {
            Receive::Packet(bytes) | Receive::Gap { prefix: bytes, .. } => bytes,
            Receive::Deadline => return Ok(received),
        };
        for event in self.midi.feed(bytes)? {
            self.stale |= match self.kind {
                Kind::VariaxLibrary
                | Kind::VariaxRefresh
                | Kind::VariaxBackupBundle
                | Kind::EditBuffer
                | Kind::AdoptEditBuffer => matches!(
                    variax::decode_follow_event(&event),
                    Some(FollowUpdate::Disconnected)
                ),
                Kind::ToneBank | Kind::PodxtLibrary | Kind::PodxtRefresh { .. } => matches!(&event,
                    Event::Sysex(bytes) if podxt::save_notification(bytes).is_some_and(|slot|
                        self.kind != Kind::ToneBank || slot.kind() == BankKind::Tones)),
                _ => false,
            };
        }
        if self.stale {
            Err("The capture was invalidated by a device notice.".into())
        } else {
            Ok(received)
        }
    }
}

fn read_variax<L: Link>(
    session: &mut Session<'_, L>,
    stopping: &dyn Fn() -> bool,
    mut entry: impl FnMut(),
    retry: &mut Option<ConnectionReason>,
) -> Result<Download, Failure> {
    use crate::{bundle::BundleFile, editor_download::variax_restore_notice};
    use variax::Restore;
    let captured = backup::refresh_on(session, stopping, |_| entry()).map_err(|error| {
        let state = match &error {
            RefreshError::PreflightMiss(miss) => {
                *retry = Some(match miss {
                    PreflightMiss::Silent => ConnectionReason::IdentitySilent,
                    PreflightMiss::IncompleteReply => ConnectionReason::IdentityIncomplete,
                    PreflightMiss::IncompleteSecondReply => {
                        ConnectionReason::IdentityIncompleteSecondReply
                    }
                });
                State::Incomplete
            }
            RefreshError::Preparation {
                cleanup_failed: true,
                ..
            }
            | RefreshError::Incomplete {
                release_error: Some(_),
                ..
            } => State::CleanupFailed,
            RefreshError::Incomplete { restore, .. }
                if !matches!(restore, Restore::Switched { verified: true, .. }) =>
            {
                State::CleanupFailed
            }
            _ if stopping() => State::Cancelled,
            _ => State::Incomplete,
        };
        Failure {
            state,
            detail: error.to_string(),
        }
    })?;
    let Restore::Switched { to, verified: true } = captured.restore else {
        return Err(Failure {
            state: State::CleanupFailed,
            detail: format!(
                "{} {}",
                variax_restore_notice(&captured.restore),
                captured.release_error.as_deref().unwrap_or("")
            ),
        });
    };
    if let Some(detail) = captured.release_error {
        return Err(Failure {
            state: State::CleanupFailed,
            detail,
        });
    }
    let bundle = BundleFile::from_refreshed_variax(captured.library, &captured.identified.reply)
        .map_err(incomplete)?;
    Ok(Download {
        family: DeviceFamily::VariaxWorkbench,
        bytes: bundle.as_bytes().to_vec(),
        edited_tone: None,
        selection: Some((usize::from(to.bank()), usize::from(to.slot()))),
    })
}

fn read_edit_buffer<L: Link>(
    session: &mut Session<'_, L>,
    adopt: bool,
    stopping: &dyn Fn() -> bool,
    entry: impl FnOnce(),
) -> Result<Download, Failure> {
    use variax::procedures;
    if !session.link.route_class().working_buffer_read() {
        return Err(Failure::refused(
            procedures::WORKING_BUFFER_READ_UNAVAILABLE,
        ));
    }
    procedures::identify(session).map_err(incomplete)?;
    let model = procedures::with_editor_buffer(session, stopping, |session, metadata| {
        let model = crate::variax_device_sync::model_from_metadata(metadata)?;
        if adopt && !stopping() {
            use crate::variax_live_buffer::prepare_send;
            use variax::editor_library::Playback;
            let preferences = crate::session_log::default_data_root()
                .map(|root| root.join("editor-preferences.txt"));
            let prepared = prepare_send(preferences.as_deref(), &model, None)?;
            Playback::Working(&prepared.program()?).send(session)?;
        }
        Ok(model)
    })
    .map_err(incomplete)?;
    entry();
    Ok(Download {
        family: DeviceFamily::VariaxWorkbench,
        bytes: model.as_bytes().to_vec(),
        selection: None,
        edited_tone: None,
    })
}

fn read_podxt<L: Link>(
    session: &mut Session<'_, L>,
    kind: Kind,
    stopping: &dyn Fn() -> bool,
    outstanding: &mut bool,
    mut entry: impl FnMut(),
) -> Result<Download, Failure> {
    let tone = |dump: &podxt::EditBuffer, bank| {
        podxt_tone_from_dump(dump, bank).map_err(|error| incomplete(error.detail()))
    };
    let mut selection = None;
    let mut edited_tone = None;
    let bytes = if kind == Kind::StartupTone {
        let current = podxt::get_editor_buffer_tracking_reply(session, stopping, outstanding)
            .map_err(incomplete)?;
        entry();
        tone(&current.tone, BankKind::Tones)?.as_bytes().to_vec()
    } else {
        let banks = if kind == Kind::ToneBank {
            &BankKind::ALL[..1]
        } else {
            &BankKind::ALL[..]
        };
        let mut stored = Vec::new();
        let command = match kind {
            Kind::ToneBank => ReadCommand::ToneBank,
            Kind::PodxtRefresh { initial } => ReadCommand::Refresh { initial },
            _ => ReadCommand::Library,
        };
        let mut playing = None;
        podxt::read_live_tracking_reply(session, command, stopping, outstanding, |update| {
            match update {
                ReadUpdate::Stored(tone) => {
                    stored.push(tone);
                    entry();
                }
                ReadUpdate::RefreshSelection { channel, edited } => {
                    playing = Some((channel, edited));
                }
                _ => {}
            }
        })
        .map_err(incomplete)?;
        if !stored
            .iter()
            .map(|item| item.location)
            .eq(podxt::Location::all(banks))
        {
            return Err(incomplete(
                "The PODxt library did not contain every expected slot in order.",
            ));
        }
        if let Some((channel, edited)) = playing {
            let index = usize::from(channel.index());
            selection = Some((0, index));
            if let Some(edited) = edited {
                let merged = stored[index].tone.with_refreshed_models(&edited);
                edited_tone = Some(tone(&merged, BankKind::Tones)?.as_bytes().to_vec());
            }
        }
        let mut files: Vec<(&str, Vec<PodTone>)> = Vec::new();
        let mut stored = stored.iter();
        for bank in banks {
            let entries = stored
                .by_ref()
                .take(usize::from(bank.size()))
                .map(|item| tone(&item.tone, *bank))
                .collect::<Result<_, _>>()?;
            files.push((bank.name(), entries));
        }
        pod_bundle_from_tones(kind != Kind::ToneBank, &files)
            .map_err(|error| incomplete(error.detail()))?
            .as_bytes()
            .to_vec()
    };
    Ok(Download {
        family: DeviceFamily::PodXt,
        bytes,
        selection,
        edited_tone,
    })
}
