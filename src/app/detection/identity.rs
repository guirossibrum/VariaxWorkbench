//! One identity-only operation at a time. Results belong to the USB
//! attachment generation that started the operation.
use super::{AttachmentKey, notice::Notice};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use variax_workbench::{firmware_notice::FirmwareNotice, identity_stage::UnverifiedGuitarReply};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::editor) enum JobKind {
    Initial,
    DiscoverGuitar,
    PollLinuxGuitar,
    RefreshGuitar,
    VerifyGuitarOnReturn,
    ReattachGuitarDriver,
    Listen,
}

impl JobKind {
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
        not(any(test, all(feature = "usb", target_os = "linux"))),
        allow(dead_code)
    )]
    Notices(Vec<Notice>),
    ListenerCleanupFailed,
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

pub(super) type Identify = fn(&Job, &AtomicBool) -> Outcome;

#[derive(PartialEq, Eq)]
enum Cancellation {
    ObservationRevoked,
    Quit,
}

pub(super) struct Worker {
    pub job: Job,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Outcome>,
    cancellation: Option<Cancellation>,
}

impl Worker {
    pub fn start(
        job: Job,
        identify: impl FnOnce(&Job, &AtomicBool) -> Outcome + Send + 'static,
    ) -> std::io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_job = job.clone();
        let handle = std::thread::Builder::new()
            .name("rig-identity".into())
            .spawn(move || identify(&worker_job, &worker_cancel))?;
        Ok(Self {
            job,
            cancel,
            handle,
            cancellation: None,
        })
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

#[cfg(all(feature = "usb", target_os = "linux", not(test)))]
pub(super) use live::listen;

#[cfg(all(feature = "usb", target_os = "linux", not(test)))]
mod live {
    use super::super::{
        linux_guitar_watch::{LinuxGuitarWatch, needs_cleanup},
        notice::{PodxtSaveIngress, read_notices},
        ordered::Receiver,
    };
    use super::*;
    use line6_devices::device_lock::{DeviceLock, FollowDeviceLock, LockError};
    use line6_devices::transport::rawmidi::{
        RawMidiAttachment, ScopedRawMidiInput, ScopedRawMidiLink,
    };
    use line6_devices::transport::usb::{
        VariaxDriverBinding, reattach_variax_driver, variax_driver_binding,
    };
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
    use variax_workbench::usb;

    pub(super) fn identify(job: &Job, cancel: &AtomicBool) -> Outcome {
        if is_locked(Gate::OsDiscovery) {
            return unavailable("USB discovery is closed.");
        }
        if job.kind == JobKind::PollLinuxGuitar {
            // A periodic identity check never asks another passive session
            // or an active editor operation to give up the rig.
            return match FollowDeviceLock::acquire_passive() {
                Ok(lease) => {
                    if lease.yield_requested() {
                        return Outcome::Deferred;
                    }
                    let outcome = run_if_unlocked(Gate::OsDiscovery, || {
                        Ok(identify_on(lease.rig(), job, cancel))
                    })
                    .unwrap_or_else(unavailable);
                    if matches!(
                        &outcome,
                        Outcome::Finished {
                            guitar: Guitar::CleanupFailed | Guitar::DriverUnbound(_),
                            ..
                        }
                    ) {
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
        run_if_unlocked(Gate::OsDiscovery, || Ok(identify_on(&rig, job, cancel)))
            .unwrap_or_else(unavailable)
    }

    pub(in crate::editor::detection) fn listen(
        job: &Job,
        cancel: &AtomicBool,
        verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>)>,
        watch: Option<&LinuxGuitarWatch>,
    ) -> Outcome {
        let mut cleanup_failed = false;
        let notices = run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                    Ok(listen_on(job, cancel, verified, watch, &mut cleanup_failed))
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
        verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>)>,
        watch: Option<&LinuxGuitarWatch>,
        cleanup_failed: &mut bool,
    ) -> Option<Vec<Notice>> {
        let rig = FollowDeviceLock::acquire_passive().ok()?;
        let (path, address) = job.attachment.usb_location()?;
        let stopping = || cancel.load(Ordering::Relaxed) || rig.yield_requested();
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
        if let Some((ingress, pending_reply)) = verified
            && !pending_reply.load(Ordering::Acquire)
        {
            let saves = ingress.begin();
            match ScopedRawMidiLink::open_attachment_borrowed(&selected, rig.rig(), stopping) {
                Ok(link) => {
                    let receiver = Receiver {
                        attachment: &job.attachment,
                        dispatch: &ingress.ordered,
                        saves: &saves,
                        pending_reply,
                    };
                    let cancelled = || cancel.load(Ordering::Acquire);
                    let revalidate = || selected.revalidate(rig.rig());
                    let finish = |link: ScopedRawMidiLink<'_>| {
                        link.finish().map_err(|error| {
                            *cleanup_failed = true;
                            rig.cleanup_failed();
                            eprintln!("PODxt Variax presence: {error}");
                            error.to_string()
                        })
                    };
                    let notices =
                        if let Some(watch) = watch.filter(|watch| watch.deadline().is_some()) {
                            let probe = Job {
                                attachment: job.attachment.clone(),
                                kind: JobKind::PollLinuxGuitar,
                            };
                            receiver.run_with_idle(
                                link,
                                cancelled,
                                || rig.yield_requested(),
                                revalidate,
                                finish,
                                || {
                                    watch.poll(Instant::now(), || {
                                        if let Err(error) = revalidate() {
                                            return unavailable(error);
                                        }
                                        let outcome = identify_on(rig.rig(), &probe, cancel);
                                        if needs_cleanup(&outcome) {
                                            rig.cleanup_failed();
                                            return outcome;
                                        }
                                        match revalidate() {
                                            Ok(()) => outcome,
                                            Err(error) => unavailable(error),
                                        }
                                    })
                                },
                            )
                        } else {
                            receiver.run(
                                link,
                                cancelled,
                                || rig.yield_requested(),
                                revalidate,
                                finish,
                            )
                        };
                    return Some(notices);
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
        let saves = verified.map(|(ingress, _)| ingress.begin());
        let notices = read_notices(
            |wait| input.read(wait),
            || {
                stopping()
                    || watch
                        .and_then(LinuxGuitarWatch::deadline)
                        .is_some_and(|deadline| Instant::now() >= deadline)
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

    fn identify_on(rig: &DeviceLock, job: &Job, cancel: &AtomicBool) -> Outcome {
        if cancel.load(Ordering::Relaxed) {
            return unavailable("Identification cancelled.");
        }
        let metadata = LinuxSysfs::new();
        let Recognition::Recognised {
            device,
            sound_cards,
        } = recognise(&metadata)
        else {
            return Outcome::Deferred;
        };
        let Some((path, address)) = job.attachment.usb_location() else {
            return Outcome::Deferred;
        };
        if device.sysfs_name != path || metadata.usb_device_address(path) != Some(address) {
            return Outcome::Deferred;
        }
        let pod_firmware = if job.kind == JobKind::Initial {
            let mut cards = sound_cards
                .iter()
                .filter(|card| card.id == PODXT_LIVE_MIDI.card_id);
            let (Some(card), None) = (cards.next(), cards.next()) else {
                // Cached USB presence can arrive before ALSA publishes the card.
                return Outcome::Deferred;
            };
            let result = run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                let mut link = RawMidiLink::open_device(
                    PODXT_LIVE_MIDI.device_node(card.index),
                    PODXT_LIVE_MIDI.path,
                )?;
                super::pod::identify(&mut link, cancel)
            });
            match result {
                Ok(None) => Some(BRIDGE_VERSION),
                Ok(Some(notice)) => return Outcome::UnverifiedPod(notice),
                Err(error) => return unavailable(format!("PODxt Live identity: {error}")),
            }
        } else {
            None
        };
        if metadata.usb_device_address(path) != Some(address) {
            return Outcome::Deferred;
        }
        Outcome::Finished {
            pod_firmware,
            guitar: identify_guitar(rig, job.kind, (path, address), cancel),
        }
    }

    fn identify_guitar(
        rig: &DeviceLock,
        kind: JobKind,
        (path, address): (&str, u8),
        cancel: &AtomicBool,
    ) -> Guitar {
        if is_locked(Gate::IdentityRequest) {
            return Guitar::Unavailable("The guitar identity gate is closed.".into());
        }
        if cancel.load(Ordering::Relaxed) {
            return Guitar::Unavailable("Identification cancelled.".into());
        }
        let binding = || variax_driver_binding(path, address);
        match binding() {
            Ok(VariaxDriverBinding::Expected) => {}
            Ok(VariaxDriverBinding::Unbound) if kind != JobKind::ReattachGuitarDriver => {
                return Guitar::DriverUnbound(
                    "The expected guitar interface driver is unavailable. Use Retry guitar connection to reattach it.".into(),
                );
            }
            Ok(VariaxDriverBinding::Unbound) => {
                if let Err(error) = run_if_unlocked(Gate::IdentityRequest, || {
                    reattach_variax_driver(rig, path, address, cancel)
                }) {
                    let error = format!("Could not restore the guitar interface driver: {error}");
                    return if matches!(binding(), Ok(VariaxDriverBinding::Unbound)) {
                        Guitar::DriverUnbound(error)
                    } else {
                        Guitar::Unavailable(error)
                    };
                }
            }
            Ok(VariaxDriverBinding::Other(driver)) => {
                return Guitar::Unavailable(format!(
                    "Unexpected guitar interface driver {driver}."
                ));
            }
            Err(error) => return Guitar::Unavailable(error),
        }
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
                if matches!(binding(), Ok(VariaxDriverBinding::Unbound)) {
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
mod pod {
    use super::*;
    #[cfg(any(test, target_os = "linux"))]
    use line6_devices::family::podxt::PodxtRequest;
    use line6_devices::gate::{GatePolicy, Operation};
    #[cfg(any(test, target_os = "linux"))]
    use line6_devices::identity::Identity;
    #[cfg(any(test, target_os = "linux"))]
    use line6_devices::midi::Event;
    #[cfg(any(test, target_os = "linux"))]
    use line6_devices::session::POLL;
    use line6_devices::session::{Link, Quiet, Session};
    #[cfg(any(test, target_os = "linux"))]
    use std::time::Duration;
    use variax_workbench::hardware_gates::{Gate, is_locked};

    #[cfg(any(test, target_os = "linux"))]
    const IDENTITY_WINDOW: Duration = Duration::from_secs(3);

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
    pub(super) fn identify(
        link: impl Link,
        cancel: &AtomicBool,
    ) -> Result<Option<FirmwareNotice>, String> {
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
        session.listen(Duration::from_millis(200))?;
        check_cancel(cancel)?;
        session.send(PodxtRequest::Identity)?;
        let until = session.link.elapsed() + IDENTITY_WINDOW;
        let mut identity = None;
        while let Some(remaining) = until
            .checked_sub(session.link.elapsed())
            .filter(|time| !time.is_zero())
        {
            check_cancel(cancel)?;
            if let Some(events) = session.poll(remaining.min(POLL))? {
                for event in events {
                    if let Event::Sysex(frame) = event
                        && let Some(reply) = Identity::parse(&frame)
                        && identity.replace(reply).is_some()
                    {
                        return Err("More than one PODxt identity answered.".into());
                    }
                }
            }
        }
        check_cancel(cancel)?;
        let reply = identity.ok_or("No PODxt identity answered.")?;
        Ok(FirmwareNotice::podxt(&reply))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use line6_devices::identity::REQUEST;
        use line6_devices::session::Path;
        use variax_workbench::identity_stage::{bridge_reply, guitar_reply};

        #[derive(Default)]
        struct FakeMidi {
            now: Duration,
            writes: Vec<Vec<u8>>,
            replies: Vec<Vec<u8>>,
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
                    None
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
                (vec![bridge_reply(), bridge_reply()], false),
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
