//! One identity-only operation at a time. Results belong to the USB
//! attachment generation that started the operation.
use super::{AttachmentKey, diagnostics, notice::Notice};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use variax_workbench::session_log::Operation as TraceOperation;
use variax_workbench::{firmware_notice::FirmwareNotice, identity_stage::UnverifiedGuitarReply};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::editor) enum JobKind {
    Initial,
    DiscoverGuitar,
    PollLinuxGuitar,
    PollLinuxBinding,
    RefreshGuitar,
    VerifyGuitarOnReturn,
    ReattachGuitarDriver,
    Listen,
}

impl JobKind {
    pub(super) fn is_linux_poll(self) -> bool {
        matches!(self, Self::PollLinuxGuitar | Self::PollLinuxBinding)
    }

    pub(super) fn is_manual_guitar_check(self) -> bool {
        matches!(self, Self::RefreshGuitar | Self::ReattachGuitarDriver)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::editor) struct Job {
    pub attachment: AttachmentKey,
    pub kind: JobKind,
}

#[derive(Debug)]
pub(in crate::editor) enum Guitar {
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    Verified(&'static str),
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    Silent,
    #[cfg_attr(
        not(all(feature = "usb", any(test, target_os = "macos"))),
        allow(dead_code)
    )]
    Incomplete,
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    Unverified(UnverifiedGuitarReply),
    #[cfg_attr(
        not(any(test, all(feature = "usb", target_os = "linux"))),
        allow(dead_code)
    )]
    DriverUnbound(String),
    Unavailable(String),
    CleanupFailed,
}

#[derive(Debug)]
pub(in crate::editor) enum Outcome {
    #[cfg_attr(
        not(all(feature = "usb", target_os = "linux", not(test))),
        allow(dead_code)
    )]
    BindingObserved,
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    Deferred,
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    OtherProcessBusy,
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    Notices(Vec<Notice>),
    ListenerCleanupFailed,
    #[cfg_attr(
        not(all(feature = "usb", any(test, target_os = "linux", target_os = "macos"))),
        allow(dead_code)
    )]
    PodIdentityReleaseFailed,
    #[cfg_attr(
        not(all(feature = "usb", any(test, target_os = "linux"))),
        allow(dead_code)
    )]
    PodIdentityReleaseHung(PendingPodxtRelease),
    #[cfg(all(feature = "usb", any(test, target_os = "macos")))]
    MacListenerUnavailable(String),
    #[cfg_attr(
        not(any(
            test,
            all(feature = "usb", any(target_os = "linux", target_os = "macos"))
        )),
        allow(dead_code)
    )]
    UnverifiedPod(FirmwareNotice),
    #[cfg_attr(
        not(any(test, all(feature = "usb", target_os = "macos"))),
        allow(dead_code)
    )]
    MacPodSilent,
    #[cfg_attr(
        not(any(test, all(feature = "usb", target_os = "macos"))),
        allow(dead_code)
    )]
    MacCancelled {
        pod_firmware: Option<&'static str>,
    },
    Finished {
        pod_firmware: Option<&'static str>,
        guitar: Guitar,
    },
}

// The close thread owns only the MIDI descriptor. The detector can drop the
// lease at Quit even if a blocked system call keeps that thread in the kernel.
pub(in crate::editor) struct PendingPodxtRelease {
    result: mpsc::Receiver<Result<(), String>>,
    _lease: Box<dyn Send>,
}

impl std::fmt::Debug for PendingPodxtRelease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingPodxtRelease")
            .finish_non_exhaustive()
    }
}

impl PendingPodxtRelease {
    pub(super) fn still_releasing(&self) -> bool {
        matches!(self.result.try_recv(), Err(mpsc::TryRecvError::Empty))
    }
}

#[cfg(not(test))]
pub(super) type Identify = fn(
    &Job,
    &AtomicBool,
    Option<&TraceOperation>,
    &TraceOperation,
    &mpsc::Sender<Outcome>,
) -> Outcome;

#[cfg(test)]
pub(super) type Identify = Arc<
    dyn Fn(&Job, &AtomicBool, &TraceOperation, &mpsc::Sender<Outcome>) -> Outcome + Send + Sync,
>;

#[derive(PartialEq, Eq)]
enum Cancellation {
    ObservationRevoked,
    Quit,
}

pub(super) struct Worker {
    pub job: Job,
    pub trace: TraceOperation,
    pub guitar_trace: Option<TraceOperation>,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Outcome>,
    cancellation: Option<Cancellation>,
    early: mpsc::Receiver<Outcome>,
    pub early_published: bool,
}

impl Worker {
    #[cfg(test)]
    pub fn start(
        job: Job,
        identify: impl FnOnce(&Job, &AtomicBool) -> Outcome + Send + 'static,
    ) -> std::io::Result<Self> {
        let trace = TraceOperation::begin(diagnostics::endpoint(&job));
        Self::start_traced(job, trace, |job, cancel, _, _, _| identify(job, cancel))
    }

    pub fn start_traced(
        job: Job,
        trace: TraceOperation,
        identify: impl FnOnce(
            &Job,
            &AtomicBool,
            &TraceOperation,
            Option<&TraceOperation>,
            &mpsc::Sender<Outcome>,
        ) -> Outcome
        + Send
        + 'static,
    ) -> std::io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_job = job.clone();
        let worker_trace = trace.clone();
        let guitar_trace = (job.kind == JobKind::Initial && !job.attachment.standalone_variax)
            .then(|| trace.child(variax_workbench::session_log::Endpoint::Variax));
        let worker_guitar = guitar_trace.clone();
        let (publish, early) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("rig-identity".into())
            .spawn(move || {
                diagnostics::started(&worker_trace, &worker_job);
                diagnostics::timed_check(
                    &worker_trace,
                    &worker_job,
                    || worker_cancel.load(Ordering::Acquire),
                    || {
                        worker_trace.observe_device(|| {
                            identify(
                                &worker_job,
                                &worker_cancel,
                                &worker_trace,
                                worker_guitar.as_ref(),
                                &publish,
                            )
                        })
                    },
                )
            })
            .inspect_err(|_| {
                use variax_workbench::session_log::{ConnectionOutcome, ConnectionReason};
                diagnostics::reason(
                    &trace,
                    &job,
                    ConnectionOutcome::Failed,
                    ConnectionReason::SpawnRefused,
                );
            })?;
        Ok(Self {
            job,
            trace,
            guitar_trace,
            cancel,
            handle,
            cancellation: None,
            early,
            early_published: false,
        })
    }

    pub fn early_outcome(&self) -> Option<Outcome> {
        self.early.try_recv().ok()
    }

    pub fn finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn revoke_observation(&mut self) {
        self.cancellation
            .get_or_insert(Cancellation::ObservationRevoked);
        self.cancel();
    }

    pub fn cancel_for_quit(&mut self) {
        self.cancellation = Some(Cancellation::Quit);
        self.cancel();
    }

    pub fn observation_revoked(&self) -> bool {
        self.cancellation == Some(Cancellation::ObservationRevoked)
    }

    pub fn quitting(&self) -> bool {
        self.cancellation == Some(Cancellation::Quit)
    }

    pub fn finish(self) -> (Job, Outcome) {
        let outcome = self.handle.join().unwrap_or_else(|_| {
            if self.job.kind == JobKind::Listen {
                eprintln!("PODxt Variax presence: listener stopped unexpectedly");
                Outcome::ListenerCleanupFailed
            } else {
                Outcome::Finished {
                    pod_firmware: None,
                    guitar: Guitar::CleanupFailed,
                }
            }
        });
        (self.job, outcome)
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn platform() -> Option<Identify> {
    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    {
        Some(live::identify)
    }
    #[cfg(any(not(feature = "usb"), not(target_os = "linux"), test))]
    {
        None
    }
}

#[cfg(all(feature = "usb", target_os = "macos", not(test)))]
pub(super) fn platform() -> Option<Identify> {
    variax_workbench::macos_usb_available().then_some(macos::identify)
}

#[cfg(all(feature = "usb", any(test, target_os = "macos")))]
mod macos;

#[cfg(all(feature = "usb", target_os = "macos", not(test)))]
pub(super) use macos::identify_borrowed;

#[cfg(all(feature = "usb", test))]
pub(in crate::editor) use macos::simulate_podxt_startup;

#[cfg(all(feature = "usb", target_os = "linux", not(test)))]
pub(super) use live::{identify_borrowed, listen};

#[cfg(all(feature = "usb", target_os = "linux", not(test)))]
mod live {
    use super::super::{
        linux_guitar_watch::{LinuxGuitarWatch, needs_cleanup},
        notice::{PodxtSaveIngress, read_notices},
        ordered::Receiver,
        ordered_native,
        variax_companion::Dispatch,
    };
    use super::*;
    use super::{TraceOperation, diagnostics};
    use line6_devices::device_lock::{DeviceLock, FollowDeviceLock, LockError};
    use line6_devices::transport::rawmidi::{
        RawMidiAttachment, ScopedRawMidiInput, ScopedRawMidiLink,
    };
    use line6_devices::transport::usb::{reattach_variax_driver, variax_driver_binding};
    use line6_devices::{
        family::podxt::transport::PODXT_LIVE_MIDI, transport::rawmidi::RawMidiLink,
    };
    use std::time::Instant;
    use variax_workbench::device_probe::{
        LinuxSysfs, Recognition, expected_driver_binding, recognise,
    };
    use variax_workbench::hardware_gates::{Gate, is_locked, run_if_unlocked};
    use variax_workbench::identity_stage::{
        BRIDGE_VERSION, DiscoveryIdentity, GUITAR_VERSION, IdentifyError, IdentityFailure,
    };
    use variax_workbench::session_log::{ConnectionOutcome, ConnectionReason};
    use variax_workbench::usb;

    pub(super) fn identify(
        job: &Job,
        cancel: &AtomicBool,
        guitar: Option<&TraceOperation>,
        trace: &TraceOperation,
        publish: &mpsc::Sender<Outcome>,
    ) -> Outcome {
        if is_locked(Gate::OsDiscovery) {
            return unavailable("USB discovery is closed.");
        }
        if job.kind.is_linux_poll() {
            // A periodic identity check never asks another passive session
            // or an active editor operation to give up the rig.
            return match FollowDeviceLock::acquire_passive() {
                Ok(lease) => {
                    if lease.yield_requested() {
                        return Outcome::Deferred;
                    }
                    let outcome = run_if_unlocked(Gate::OsDiscovery, || {
                        Ok(identify_guitar_on(lease.rig(), job, cancel, None))
                    })
                    .unwrap_or_else(unavailable);
                    if job.kind != JobKind::PollLinuxBinding
                        && matches!(
                            &outcome,
                            Outcome::Finished {
                                guitar: Guitar::CleanupFailed | Guitar::DriverUnbound(_),
                                ..
                            }
                        )
                    {
                        lease.cleanup_failed();
                    }
                    outcome
                }
                Err(LockError::Busy | LockError::BusyHere) => Outcome::Deferred,
                Err(error) => unavailable(error.to_string()),
            };
        }
        let rig = match DeviceLock::acquire() {
            Ok(rig) => rig,
            Err(LockError::Busy) => return Outcome::OtherProcessBusy,
            Err(LockError::BusyHere) => return Outcome::Deferred,
            Err(error) => return unavailable(error.to_string()),
        };
        run_if_unlocked(Gate::OsDiscovery, || {
            if job.kind == JobKind::Initial {
                Ok(identify_startup(
                    Arc::new(rig),
                    job,
                    cancel,
                    guitar,
                    trace,
                    publish,
                ))
            } else {
                Ok(identify_guitar_on(&rig, job, cancel, guitar))
            }
        })
        .unwrap_or_else(unavailable)
    }

    pub(in crate::editor::detection) fn listen(
        job: &Job,
        cancel: &AtomicBool,
        verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>, Arc<Dispatch>)>,
        watch: Option<&LinuxGuitarWatch>,
        trace: &TraceOperation,
    ) -> Outcome {
        let mut cleanup_failed = false;
        let notices = run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                    Ok(listen_on(
                        job,
                        cancel,
                        verified,
                        watch,
                        &mut cleanup_failed,
                        trace,
                    ))
                })
            })
        })
        .ok()
        .flatten()
        .unwrap_or_default();
        if cleanup_failed {
            Outcome::ListenerCleanupFailed
        } else {
            Outcome::Notices(notices)
        }
    }

    fn listen_on(
        job: &Job,
        cancel: &AtomicBool,
        verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>, Arc<Dispatch>)>,
        watch: Option<&LinuxGuitarWatch>,
        cleanup_failed: &mut bool,
        trace: &TraceOperation,
    ) -> Option<Vec<Notice>> {
        let rig = FollowDeviceLock::acquire_passive().ok()?;
        let (path, address) = job.attachment.usb_location()?;
        let cancelled = || cancel.load(Ordering::Relaxed);
        let yielding = diagnostics::listener_yield(trace, job, || rig.yield_requested());
        let stopping = || cancelled() || yielding();
        if stopping() {
            return None;
        }
        let selected = match RawMidiAttachment::select_podxt_live(rig.rig(), path, address) {
            Ok(selected) => selected,
            Err(error) => {
                eprintln!("PODxt Variax presence: {error}");
                return None;
            }
        };
        if let Some((ingress, pending_reply, companion)) = verified
            && !pending_reply.load(Ordering::Acquire)
        {
            let saves = ingress.begin();
            match ScopedRawMidiLink::open_attachment_borrowed(&selected, rig.rig(), stopping) {
                Ok(mut link) => {
                    if let Err(error) = super::super::ordered::verify_receiver(&mut link, stopping)
                    {
                        if let Err(release) = link.finish() {
                            pending_reply.store(true, Ordering::Release);
                            *cleanup_failed = true;
                            rig.cleanup_failed();
                            eprintln!("PODxt receiver: {error} {release}");
                        } else if !stopping() {
                            eprintln!("PODxt receiver: {error}");
                        }
                        return Some(Vec::new());
                    }
                    let receiver = Receiver {
                        attachment: &job.attachment,
                        dispatch: &ingress.ordered,
                        saves: &saves,
                        pending_reply,
                    };
                    if let Err(error) = ordered_native::run(
                        receiver,
                        &rig,
                        link,
                        cancel,
                        || {
                            selected.revalidate(rig.rig()).inspect_err(|_| {
                                diagnostics::reason(
                                    trace,
                                    job,
                                    ConnectionOutcome::Stale,
                                    ConnectionReason::LeaseLost,
                                );
                            })
                        },
                        companion,
                        &yielding,
                    ) {
                        *cleanup_failed = true;
                        eprintln!("Paired PODxt and Variax receiver: {error}");
                    }
                    return Some(Vec::new());
                }
                Err(error) if error.cleanup.is_some() => {
                    pending_reply.store(true, Ordering::Release);
                    *cleanup_failed = true;
                    rig.cleanup_failed();
                    eprintln!("PODxt Variax presence: {error}");
                    return None;
                }
                Err(_) if stopping() => return None,
                // Preserve passive presence even where only input can open.
                Err(_) => {}
            }
        }
        diagnostics::reason(
            trace,
            job,
            ConnectionOutcome::Observed,
            ConnectionReason::RawInputFallback,
        );
        let mut input =
            match ScopedRawMidiInput::open_attachment_borrowed(&selected, rig.rig(), stopping) {
                Ok(input) => input,
                Err(error) => {
                    if error.cleanup.is_some() {
                        *cleanup_failed = true;
                        rig.cleanup_failed();
                    }
                    if error.cleanup.is_some() || !stopping() {
                        eprintln!("PODxt Variax presence: {error}");
                    }
                    return None;
                }
            };
        let saves = verified.map(|(ingress, _, _)| ingress.begin());
        let notices = read_notices(
            |wait| input.read(wait),
            || {
                if stopping() {
                    return true;
                }
                let due = watch
                    .and_then(LinuxGuitarWatch::deadline)
                    .is_some_and(|deadline| Instant::now() >= deadline);
                if due {
                    diagnostics::reason(
                        trace,
                        job,
                        ConnectionOutcome::Observed,
                        ConnectionReason::TimedCheck,
                    );
                }
                due
            },
            |message| eprintln!("PODxt Variax presence: {message}"),
            saves
                .as_ref()
                .map(|listener| listener as &dyn line6_devices::midi::ReceiveObserver),
        );
        if let Some(saves) = saves {
            saves.gap();
        }
        if let Err(error) = input.finish() {
            *cleanup_failed = true;
            rig.cleanup_failed();
            eprintln!("PODxt Variax presence: {error}");
            return None;
        }
        Some(notices)
    }

    pub(in crate::editor::detection) fn identify_borrowed(
        rig: &DeviceLock,
        job: &Job,
        stop: &AtomicBool,
        cancelled: &dyn Fn() -> bool,
    ) -> Outcome {
        if cancelled() {
            return Outcome::Deferred;
        }
        let outcome = run_if_unlocked(Gate::OsDiscovery, || {
            Ok(identify_guitar_on(rig, job, stop, None))
        })
        .unwrap_or_else(unavailable);
        if cancelled() && (job.kind == JobKind::PollLinuxBinding || !needs_cleanup(&outcome)) {
            Outcome::Deferred
        } else {
            outcome
        }
    }

    fn identify_startup(
        rig: Arc<DeviceLock>,
        job: &Job,
        cancel: &AtomicBool,
        guitar: Option<&TraceOperation>,
        trace: &TraceOperation,
        publish: &mpsc::Sender<Outcome>,
    ) -> Outcome {
        if cancel.load(Ordering::Relaxed) {
            return unavailable("Identification cancelled.");
        }
        let Some((path, address)) = job.attachment.usb_location() else {
            return Outcome::Deferred;
        };
        let metadata = LinuxSysfs::new();
        let Recognition::Recognised {
            device,
            sound_cards,
        } = recognise(&metadata)
        else {
            return Outcome::Deferred;
        };
        if device.sysfs_name != path || metadata.usb_device_address(path) != Some(address) {
            return Outcome::Deferred;
        }
        let mut cards = sound_cards
            .iter()
            .filter(|card| card.id == PODXT_LIVE_MIDI.card_id);
        let (Some(card), None) = (cards.next(), cards.next()) else {
            // Cached USB presence can arrive before ALSA publishes the card.
            return Outcome::Deferred;
        };
        let result = run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
            Ok(super::pod::identify_and_release(
                cancel,
                trace,
                publish,
                Arc::clone(&rig),
                || {
                    RawMidiLink::open_device(
                        PODXT_LIVE_MIDI.device_node(card.index),
                        PODXT_LIVE_MIDI.path,
                    )
                },
                RawMidiLink::finish,
                std::time::Duration::from_secs(2),
            ))
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(terminal)) => return terminal,
            Err(error) => return unavailable(format!("PODxt Live identity: {error}")),
        }

        if metadata.usb_device_address(path) != Some(address) {
            return Outcome::Deferred;
        }
        guitar_outcome(Some(BRIDGE_VERSION), guitar, || {
            identify_guitar(&rig, job.kind, (path, address), cancel, guitar)
        })
    }

    fn identify_guitar_on(
        rig: &DeviceLock,
        job: &Job,
        cancel: &AtomicBool,
        guitar: Option<&TraceOperation>,
    ) -> Outcome {
        if cancel.load(Ordering::Relaxed) {
            return unavailable("Identification cancelled.");
        }
        let Some((path, address)) = job.attachment.usb_location() else {
            return Outcome::Deferred;
        };
        if job.kind == JobKind::PollLinuxBinding {
            return check_guitar_binding(|| variax_driver_binding(path, address));
        }
        let metadata = LinuxSysfs::new();
        let Recognition::Recognised { device, .. } = recognise(&metadata) else {
            return Outcome::Deferred;
        };
        if device.sysfs_name != path || metadata.usb_device_address(path) != Some(address) {
            return Outcome::Deferred;
        }
        guitar_outcome(None, guitar, || {
            identify_guitar(rig, job.kind, (path, address), cancel, guitar)
        })
    }

    fn guitar_outcome(
        pod_firmware: Option<&'static str>,
        trace: Option<&TraceOperation>,
        verify: impl FnOnce() -> Guitar,
    ) -> Outcome {
        let guitar = match trace {
            Some(trace) => trace.observe_device(verify),
            None => verify(),
        };
        Outcome::Finished {
            pod_firmware,
            guitar,
        }
    }

    fn identify_guitar(
        rig: &DeviceLock,
        kind: JobKind,
        (path, address): (&str, u8),
        cancel: &AtomicBool,
        trace: Option<&TraceOperation>,
    ) -> Guitar {
        if is_locked(Gate::IdentityRequest) {
            return Guitar::Unavailable("The guitar identity gate is closed.".into());
        }
        if cancel.load(Ordering::Relaxed) {
            return Guitar::Unavailable("Identification cancelled.".into());
        }
        let binding = || variax_driver_binding(path, address);
        with_guitar_driver(
            kind,
            trace,
            binding,
            || {
                run_if_unlocked(Gate::IdentityRequest, || {
                    reattach_variax_driver(rig, path, address, cancel)
                })
            },
            || verify_guitar(rig, (path, address), cancel),
        )
    }

    fn verify_guitar(rig: &DeviceLock, (path, address): (&str, u8), cancel: &AtomicBool) -> Guitar {
        use line6_devices::transport::usb::VariaxDriverBinding;

        let metadata = LinuxSysfs::new();
        let guitar_ready = matches!(recognise(&metadata), Recognition::Recognised { device, .. }
            if device.sysfs_name == path && expected_driver_binding(&device)
                && metadata.usb_device_address(path) == Some(address));
        if !guitar_ready {
            return Guitar::Unavailable(
                "The expected guitar interface driver is unavailable.".into(),
            );
        }
        match usb::read_discovery_identity(rig, (path, address), cancel) {
            Ok(DiscoveryIdentity::Verified) => Guitar::Verified(GUITAR_VERSION),
            Ok(DiscoveryIdentity::Unverified(reply)) => Guitar::Unverified(reply),
            Err(IdentifyError::Locked) => {
                Guitar::Unavailable("The guitar identity gate is closed.".into())
            }
            Err(IdentifyError::Failed(stop)) if stop.cleanup.is_some() => {
                if matches!(
                    variax_driver_binding(path, address),
                    Ok(VariaxDriverBinding::Unbound)
                ) {
                    Guitar::DriverUnbound("USB cleanup left the guitar interface driver unbound. Use Retry guitar connection to reattach it, or replug PODxt Live USB as a last resort.".into())
                } else {
                    Guitar::CleanupFailed
                }
            }
            Err(IdentifyError::Failed(stop)) if stop.failure == IdentityFailure::TimedOut => {
                Guitar::Silent
            }
            Err(IdentifyError::Failed(stop)) => Guitar::Unavailable(stop.failure.sentence().into()),
        }
    }

    fn unavailable(reason: impl Into<String>) -> Outcome {
        Outcome::Finished {
            pod_firmware: None,
            guitar: Guitar::Unavailable(reason.into()),
        }
    }
}

#[cfg(all(feature = "usb", any(test, target_os = "linux", target_os = "macos")))]
pub(in crate::editor) mod pod {
    use super::*;
    use line6_devices::gate::{GatePolicy, Operation};
    use line6_devices::session::{Link, Quiet, Session};
    use variax_workbench::hardware_gates::{Gate, is_locked};

    struct IdentityOnly;
    impl GatePolicy for IdentityOnly {
        fn allows(&self, operation: Operation) -> bool {
            operation == Operation::PodxtIdentity
                && !is_locked(Gate::DeviceCheckCurrentSettingsRead)
        }
    }

    fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
        if cancel.load(Ordering::Relaxed) {
            Err(line6_devices::family::variax::IDENTITY_CANCELLED.into())
        } else {
            Ok(())
        }
    }

    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn identify_macos_startup(
        link: impl Link,
        cancel: &AtomicBool,
    ) -> Result<Option<line6_devices::identity::Identity>, String> {
        let mut quiet = Quiet;
        let mut session = Session::new(link, &IdentityOnly, &mut quiet);
        line6_devices::family::podxt::discover_unique_identity(&mut session, || {
            check_cancel(cancel)
        })
    }

    #[cfg(any(test, target_os = "linux"))]
    pub(in crate::editor) fn identify_and_release<L, E, Lease>(
        cancel: &AtomicBool,
        trace: &TraceOperation,
        publish: &mpsc::Sender<Outcome>,
        lease: Lease,
        open: impl FnOnce() -> Result<L, String>,
        finish: impl FnOnce(L) -> Result<(), E> + Send + 'static,
        release_limit: std::time::Duration,
    ) -> Result<(), Outcome>
    where
        L: Link + Send + 'static,
        E: std::fmt::Display,
        Lease: Send + 'static,
    {
        let unavailable = |error| Outcome::Finished {
            pod_firmware: None,
            guitar: Guitar::Unavailable(format!("PODxt Live identity: {error}")),
        };
        let (release, input) = mpsc::channel();
        let (released, result) = mpsc::channel();
        let release_trace = trace.clone();
        // Reserve the close thread before opening the descriptor. The
        // supervisor keeps the rig lease while the detached thread closes it.
        let _release_worker = std::thread::Builder::new()
            .name("podxt-identity-release".into())
            .spawn(move || {
                if let Ok(link) = input.recv() {
                    let result = release_trace.observe_device(|| finish(link));
                    let _ = released.send(result.map_err(|error| error.to_string()));
                }
            })
            .map_err(|error| {
                unavailable(format!("could not start port release worker: {error}"))
            })?;

        let mut link = open().map_err(unavailable)?;
        let exchange = identify(&mut link, cancel);
        let terminal = |exchange: Result<Option<FirmwareNotice>, String>| match exchange {
            Ok(None) => Ok(()),
            Ok(Some(notice)) => Err(Outcome::UnverifiedPod(notice)),
            Err(error) => Err(unavailable(error)),
        };
        if let Err(outcome) = terminal(exchange.clone()) {
            let _ = publish.send(outcome);
        }
        release
            .send(link)
            .unwrap_or_else(|_| unreachable!("release worker awaits link"));
        match result.recv_timeout(release_limit) {
            Ok(Ok(())) => terminal(exchange),
            Ok(Err(error)) => {
                eprintln!("PODxt Live identity release: {error}");
                Err(Outcome::PodIdentityReleaseFailed)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Outcome::PodIdentityReleaseFailed),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                use variax_workbench::session_log::{
                    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage,
                };
                trace.connection_reason(
                    ConnectionRoute::LinuxPodxtRawMidi,
                    ConnectionStage::Release,
                    ConnectionOutcome::Unverified,
                    ConnectionReason::ReleaseHung,
                );
                Err(Outcome::PodIdentityReleaseHung(PendingPodxtRelease {
                    result,
                    _lease: Box::new(lease),
                }))
            }
        }
    }

    #[cfg(any(test, target_os = "linux"))]
    fn identify(link: impl Link, cancel: &AtomicBool) -> Result<Option<FirmwareNotice>, String> {
        identify_with_policy(link, cancel, &IdentityOnly)
    }

    #[cfg(any(test, target_os = "linux"))]
    fn identify_with_policy(
        link: impl Link,
        cancel: &AtomicBool,
        policy: &dyn GatePolicy,
    ) -> Result<Option<FirmwareNotice>, String> {
        let mut log = Quiet;
        let mut session = Session::new(link, policy, &mut log);
        variax_workbench::identity_stage::podxt::identify_linux_startup(&mut session, || {
            check_cancel(cancel)
        })
        .map(|reply| FirmwareNotice::podxt(&reply))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use line6_devices::identity::REQUEST;
        use line6_devices::session::{Outcome as TransportOutcome, Path, ReplyKind};
        use std::time::Duration;
        use variax_workbench::identity_stage::{bridge_reply, guitar_reply};

        #[derive(Default)]
        struct FakeMidi {
            now: Duration,
            writes: Vec<Vec<u8>>,
            replies: Vec<Vec<u8>>,
            queued: Vec<Vec<u8>>,
        }

        impl Link for FakeMidi {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
                self.writes.push(bytes.to_vec());
                Ok(())
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                self.now += wait;
                Ok(if self.writes.is_empty() {
                    self.queued.pop()
                } else {
                    self.replies.pop()
                })
            }
            fn elapsed(&self) -> Duration {
                self.now
            }
            fn pause(&mut self, time: Duration) {
                self.now += time;
            }
        }

        #[test]
        fn only_sends_identity_and_validates_the_unique_supported_reply() {
            for (replies, verified) in [
                (vec![bridge_reply()], true),
                (vec![guitar_reply()], false),
                (
                    {
                        let mut wrong_firmware = bridge_reply();
                        wrong_firmware[15] = 2;
                        vec![wrong_firmware]
                    },
                    false,
                ),
                (vec![[bridge_reply(), bridge_reply()].concat()], true),
                (vec![[bridge_reply(), guitar_reply()].concat()], false),
                (vec![], false),
            ] {
                let mut link = FakeMidi {
                    replies,
                    ..Default::default()
                };
                assert_eq!(
                    matches!(identify(&mut link, &AtomicBool::new(false)), Ok(None)),
                    verified
                );
                assert_eq!(link.writes, [REQUEST]);
            }
        }

        #[test]
        fn checked_identity_finishes_once_after_success_timeout_or_cancellation() {
            for (replies, cancelled, release_fails) in [
                (vec![bridge_reply()], false, false),
                (vec![bridge_reply()], false, true),
                (vec![], false, false),
                (vec![], true, false),
            ] {
                let (publish, early) = mpsc::channel();
                let result = identify_and_release(
                    &AtomicBool::new(cancelled),
                    &TraceOperation::begin(variax_workbench::session_log::Endpoint::Podxt),
                    &publish,
                    (),
                    || {
                        Ok(FakeMidi {
                            replies,
                            ..Default::default()
                        })
                    },
                    move |link| {
                        if cancelled {
                            assert!(link.writes.is_empty());
                        } else {
                            assert_eq!(link.writes, [REQUEST]);
                        }
                        if release_fails {
                            Err("scripted close failure")
                        } else {
                            Ok(())
                        }
                    },
                    Duration::from_secs(2),
                );
                match result {
                    Ok(()) => assert!(!cancelled && !release_fails),
                    Err(Outcome::PodIdentityReleaseFailed) => assert!(release_fails),
                    Err(Outcome::Finished {
                        guitar: Guitar::Unavailable(error),
                        ..
                    }) => {
                        assert!(!release_fails);
                        assert_eq!(error.contains("No PODxt identity answered."), !cancelled);
                        assert!(matches!(early.try_recv(), Ok(Outcome::Finished { .. })));
                    }
                    other => panic!("unexpected identity: {other:?}"),
                }
            }
        }

        #[test]
        fn identity_reply_window_reports_a_terminal_fact_for_the_only_request() {
            use line6_devices::session::{Stage, with_observer};
            use std::{cell::RefCell, rc::Rc};
            for (replies, expected, reply) in [
                (vec![], TransportOutcome::Timeout, None),
                (vec![vec![0xf0, 0x7e]], TransportOutcome::Incomplete, None),
                (
                    vec![bridge_reply()],
                    TransportOutcome::Reply,
                    Some(ReplyKind::Identity),
                ),
                (
                    vec![[bridge_reply(), guitar_reply()].concat()],
                    TransportOutcome::Rejected,
                    Some(ReplyKind::Identity),
                ),
            ] {
                let exchange = Rc::new(RefCell::new(Vec::new()));
                let observed = exchange.clone();
                let mut link = FakeMidi {
                    replies,
                    ..Default::default()
                };
                let _ = with_observer(
                    Rc::new(move |event| {
                        if event.stage == Stage::WaitForReply
                            || (event.stage == Stage::Send
                                && event.outcome == TransportOutcome::Sent)
                        {
                            observed.borrow_mut().push(event);
                        }
                    }),
                    || identify(&mut link, &AtomicBool::new(false)),
                );
                let facts = exchange.borrow();
                let [send, terminal] = facts.as_slice() else {
                    panic!("expected one send and one reply outcome, got {facts:?}");
                };
                assert_eq!(send.stage, Stage::Send);
                assert_eq!(terminal.stage, Stage::WaitForReply);
                assert_eq!(terminal.request, Some(Operation::PodxtIdentity));
                assert!(send.sequence.is_some());
                assert_eq!(terminal.sequence, send.sequence);
                assert_eq!(terminal.outcome, expected);
                assert_eq!(terminal.reply_kind, reply);
                assert!(
                    terminal
                        .duration
                        .is_some_and(|elapsed| elapsed <= Duration::from_secs(3))
                );
                assert_eq!(link.writes, [REQUEST]);
            }
        }

        #[test]
        fn startup_ignores_queued_identity_and_partial_input_and_finishes_on_the_pod_reply() {
            let pod = bridge_reply();
            let mut link = FakeMidi {
                queued: vec![pod[..16].to_vec(), guitar_reply()],
                // The queued partial's tail arrives before two identical complete replies.
                replies: vec![[pod[16..].to_vec(), pod.clone(), pod].concat()],
                ..Default::default()
            };
            assert!(matches!(
                identify(&mut link, &AtomicBool::new(false)),
                Ok(None)
            ));
            assert_eq!(link.writes, [REQUEST]);
            assert_eq!(link.elapsed(), Duration::from_millis(300));

            let mut stale_and_tail_only = FakeMidi {
                queued: vec![bridge_reply()[..16].to_vec(), bridge_reply()],
                replies: vec![vec![0xf7]],
                ..Default::default()
            };
            assert!(identify(&mut stale_and_tail_only, &AtomicBool::new(false)).is_err());
            assert_eq!(stale_and_tail_only.elapsed(), Duration::from_millis(3200));
        }

        #[test]
        fn a_denied_identity_operation_sends_nothing() {
            struct Denied;
            impl GatePolicy for Denied {
                fn allows(&self, _operation: Operation) -> bool {
                    false
                }
            }
            let mut link = FakeMidi::default();
            assert!(identify_with_policy(&mut link, &AtomicBool::new(false), &Denied).is_err());
            assert!(link.writes.is_empty());
        }

        #[test]
        fn cancellation_before_the_request_sends_nothing() {
            let mut link = FakeMidi::default();
            assert!(identify(&mut link, &AtomicBool::new(true)).is_err());
            assert!(link.writes.is_empty());
        }
    }
}

/// Initial jobs reach this point only after the PODxt identity and release pass.
#[cfg(all(feature = "usb", target_os = "linux"))]
fn with_guitar_driver(
    kind: JobKind,
    trace: Option<&TraceOperation>,
    mut binding: impl FnMut() -> Result<line6_devices::transport::usb::VariaxDriverBinding, String>,
    recover: impl FnOnce() -> Result<(), String>,
    verify: impl FnOnce() -> Guitar,
) -> Guitar {
    use line6_devices::transport::usb::VariaxDriverBinding::{Expected, Other, Unbound};
    use variax_workbench::session_log::{
        ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage,
    };

    match binding() {
        Ok(Expected) => return verify(),
        Ok(Other(driver)) => {
            return Guitar::Unavailable(format!("Unexpected guitar interface driver {driver}."));
        }
        Err(error) => return Guitar::Unavailable(error),
        Ok(Unbound) => {}
    }
    let (stage, reason) = match kind {
        JobKind::Initial => (ConnectionStage::Startup, ConnectionReason::GuitarDriverUnbound),
        JobKind::ReattachGuitarDriver => (ConnectionStage::Verification, ConnectionReason::GuitarDriverRetry),
        _ => return Guitar::DriverUnbound(
            "The expected guitar interface driver is unavailable. Use Retry guitar connection to reattach it.".into(),
        ),
    };
    let record = |outcome| {
        if let Some(trace) = trace {
            trace.connection_reason(
                ConnectionRoute::LinuxVariaxViaPodxtUsb,
                stage,
                outcome,
                reason,
            );
        }
    };
    record(ConnectionOutcome::Started);
    let recovery = recover();
    match binding() {
        Ok(Expected) if recovery.is_ok() => {
            record(ConnectionOutcome::Recovered);
            verify()
        }
        binding => {
            record(ConnectionOutcome::CleanupFailed);
            let error = recovery.err().unwrap_or_else(|| match &binding {
                Ok(Other(driver)) => format!("Unexpected guitar interface driver {driver}."),
                Err(error) => error.clone(),
                _ => "The expected guitar interface binding could not be verified.".into(),
            });
            let error = format!("Could not restore the guitar interface driver: {error}");
            if matches!(binding, Ok(Unbound)) {
                Guitar::DriverUnbound(error)
            } else {
                Guitar::Unavailable(error)
            }
        }
    }
}

/// The periodic check of a known guitar confirms the existing kernel
/// binding. Only a checked identity exchange can establish guitar proof.
#[cfg(all(feature = "usb", target_os = "linux"))]
fn check_guitar_binding(
    check: impl FnOnce() -> Result<line6_devices::transport::usb::VariaxDriverBinding, String>,
) -> Outcome {
    use line6_devices::transport::usb::VariaxDriverBinding;
    let guitar = match check() {
        Ok(VariaxDriverBinding::Expected) => return Outcome::BindingObserved,
        Ok(VariaxDriverBinding::Unbound) => Guitar::DriverUnbound(
            "The expected guitar interface driver is unavailable. Use Retry guitar connection to reattach it.".into(),
        ),
        Ok(VariaxDriverBinding::Other(driver)) => {
            Guitar::Unavailable(format!("Unexpected guitar interface driver {driver}."))
        }
        Err(error) => Guitar::Unavailable(error),
    };
    Outcome::Finished {
        pod_firmware: None,
        guitar,
    }
}

#[cfg(all(test, feature = "usb", target_os = "linux"))]
#[test]
fn a_binding_observation_only_checks_the_expected_driver() {
    use line6_devices::transport::usb::VariaxDriverBinding;
    assert!(matches!(
        check_guitar_binding(|| Ok(VariaxDriverBinding::Expected)),
        Outcome::BindingObserved
    ));
    assert!(matches!(
        check_guitar_binding(|| Ok(VariaxDriverBinding::Unbound)),
        Outcome::Finished {
            guitar: Guitar::DriverUnbound(_),
            ..
        }
    ));
    assert!(matches!(
        check_guitar_binding(|| Ok(VariaxDriverBinding::Other("unexpected".into()))),
        Outcome::Finished {
            guitar: Guitar::Unavailable(_),
            ..
        }
    ));
}

#[cfg(all(test, feature = "usb", target_os = "linux"))]
#[test]
fn startup_recovers_an_unbound_driver_once_before_guitar_identity() {
    use line6_devices::transport::usb::VariaxDriverBinding::{Expected, Other, Unbound};
    use std::cell::{Cell, RefCell};
    use variax_workbench::session_log::{Endpoint, SessionLog, Severity};

    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().to_owned()), Severity::Trace);
    let trace = TraceOperation::with_log(&log, Endpoint::Variax);
    let bound = Cell::new(false);
    let calls = RefCell::new(Vec::new());
    let binding = || {
        calls.borrow_mut().push("binding");
        Ok(if bound.get() { Expected } else { Unbound })
    };
    let verify = || {
        calls.borrow_mut().push("identity");
        Guitar::Verified("3.10")
    };

    let recovered = with_guitar_driver(
        JobKind::Initial,
        Some(&trace),
        binding,
        || {
            calls.borrow_mut().push("reattach");
            bound.set(true);
            Ok(())
        },
        verify,
    );
    assert!(matches!(recovered, Guitar::Verified("3.10")));
    assert_eq!(calls.take(), ["binding", "reattach", "binding", "identity"]);

    bound.set(false);
    let still_unbound = with_guitar_driver(
        JobKind::Initial,
        Some(&trace),
        binding,
        || {
            calls.borrow_mut().push("reattach");
            Ok(())
        },
        verify,
    );
    assert!(matches!(still_unbound, Guitar::DriverUnbound(_)));
    assert_eq!(calls.take(), ["binding", "reattach", "binding"]);

    for binding in [Expected, Other("another driver".into()), Unbound] {
        let expected = binding == Expected;
        let binding = Cell::new(Some(binding));
        let result = with_guitar_driver(
            JobKind::PollLinuxGuitar,
            Some(&trace),
            || Ok(binding.take().expect("one binding check")),
            || panic!("Only initial and explicit recovery jobs can attach a driver"),
            verify,
        );
        assert_eq!(matches!(result, Guitar::Verified(_)), expected);
    }
    assert_eq!(calls.take(), ["identity"]);

    drop(guard);
    let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    let records: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &serde_json::Value| row["reason"] == "guitar_driver_unbound")
        .collect();
    assert_eq!(records.len(), 4);
    for (row, outcome) in records
        .iter()
        .zip(["started", "recovered", "started", "cleanup_failed"])
    {
        assert_eq!(row["stage"], "startup");
        assert_eq!(row["outcome"], outcome);
        assert_eq!(row["endpoint"], "variax");
    }
}

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
pub(super) fn identify_standalone(job: &Job, cancel: &AtomicBool) -> Outcome {
    use line6_devices::device_lock::{FollowDeviceLock, LockError};
    use variax_workbench::{identity_stage::GUITAR_VERSION, usb};

    let finished = |guitar| Outcome::Finished {
        pod_firmware: None,
        guitar,
    };
    let Some(location) = job.attachment.usb_location() else {
        return finished(Guitar::Unavailable(
            "Variax USB attachment unavailable.".into(),
        ));
    };

    let lease = match FollowDeviceLock::acquire_passive() {
        Ok(rig) => rig,
        Err(LockError::Busy | LockError::BusyHere) => return Outcome::Deferred,
        Err(error) => return finished(Guitar::Unavailable(error.to_string())),
    };
    let stopping = || cancel.load(Ordering::Acquire) || lease.yield_requested();
    if stopping() {
        return Outcome::Deferred;
    }
    let mut link = match usb::open_variax_interface(
        lease.rig(),
        location,
        job.attachment.usb_registry_id(),
        stopping,
    ) {
        Ok(link) => link,
        Err(error) if error.contains(" Cleanup: ") => {
            lease.cleanup_failed();
            return finished(Guitar::CleanupFailed);
        }
        Err(_) if stopping() => return Outcome::Deferred,
        Err(error) => return finished(Guitar::Unavailable(error)),
    };
    let outcome = match link.variax_interface_guitar_present() {
        Ok(false) => finished(Guitar::Silent),
        Ok(true) if job.kind == JobKind::PollLinuxBinding => Outcome::BindingObserved,
        Ok(true) => match usb::identify_variax_interface_on(&mut link, &stopping) {
            Ok(Some(reply)) => finished(
                UnverifiedGuitarReply::from_identity(&reply.identity)
                    .map_or(Guitar::Verified(GUITAR_VERSION), Guitar::Unverified),
            ),
            Ok(None) => finished(Guitar::Silent),
            Err(error) => finished(Guitar::Unavailable(error)),
        },
        Err(error) => finished(Guitar::Unavailable(error)),
    };
    match link.finish() {
        Ok(()) if stopping() => Outcome::Deferred,
        Ok(()) => outcome,
        Err(_) => {
            lease.cleanup_failed();
            finished(Guitar::CleanupFailed)
        }
    }
}
