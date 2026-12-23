use super::*;
use line6_devices::{
    family::variax::{self, IDENTITY_CANCELLED, IdentityExchangeError},
    gate::{GatePolicy, Operation},
    session::{Link, Quiet, Session},
};
#[cfg(test)]
use std::time::Duration;
use variax_workbench::identity_stage::{BRIDGE_VERSION, GUITAR_VERSION};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Interface {
    Podxt,
    Variax,
}

struct GuitarIdentityOnly;
impl GatePolicy for GuitarIdentityOnly {
    fn allows(&self, operation: Operation) -> bool {
        operation == Operation::VariaxIdentity
    }
}

#[cfg(all(target_os = "macos", not(test)))]
pub(super) fn identify(
    job: &Job,
    cancel: &AtomicBool,
    guitar: Option<&super::TraceOperation>,
    _trace: &TraceOperation,
    publish: &mpsc::Sender<StartupReport>,
) -> Outcome {
    use line6_devices::{
        device_lock::{DeviceLock, LockError},
        transport::usb::{UsbInterfaceLink, VARIAX_VIA_PODXT_LIVE, macos},
    };
    use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

    let Some((path, address)) = job.attachment.usb_location() else {
        return Outcome::Deferred;
    };
    let Some(registry_id) = job.attachment.registry_id else {
        return Outcome::Deferred;
    };
    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                let rig = match DeviceLock::acquire() {
                    Ok(rig) => rig,
                    Err(LockError::Busy) => return Ok(Outcome::OtherProcessBusy),
                    Err(LockError::BusyHere) => return Ok(Outcome::Deferred),
                    Err(error) => return Err(error.to_string()),
                };
                let attachment = macos::Attachment {
                    path: path.into(),
                    address,
                };
                if job.kind == JobKind::Initial {
                    let activation =
                        macos::activate_for_identity(&rig, registry_id, &attachment, || {
                            if cancel.load(Ordering::Relaxed) {
                                return Err(IDENTITY_CANCELLED.into());
                            }
                            Ok(())
                        });
                    if let Err(error) = activation {
                        let error = if cancel.load(Ordering::Relaxed) {
                            IDENTITY_CANCELLED.into()
                        } else {
                            error
                        };
                        return Ok(failed(None, error));
                    }
                }
                Ok(identify_on(
                    job.kind,
                    cancel,
                    guitar,
                    |firmware| {
                        let _ = publish.send(StartupReport::MacPodReady(firmware));
                    },
                    |side| {
                        let spec = match side {
                            Interface::Podxt => macos::PODXT_MIDI,
                            Interface::Variax => VARIAX_VIA_PODXT_LIVE,
                        };
                        macos::open_ready_attachment(&rig, spec, registry_id, &attachment, || {
                            if cancel.load(Ordering::Relaxed) {
                                return Err(IDENTITY_CANCELLED.into());
                            }
                            Ok(())
                        })
                    },
                    UsbInterfaceLink::finish,
                ))
            })
        })
    });
    result.unwrap_or_else(|error| finished(None, Guitar::Unavailable(error)))
}

#[cfg(test)]
pub(in crate::editor) fn simulate_podxt_startup<L: Link>(cancel: &AtomicBool, link: L) -> Outcome {
    let mut pod = Some(link);
    identify_on(
        JobKind::Initial,
        cancel,
        None,
        |_| {},
        |side| {
            assert_eq!(side, Interface::Podxt);
            Ok(pod.take().expect("one PODxt open"))
        },
        |_| Ok(()),
    )
}

pub(super) fn identify_on<L: Link>(
    kind: JobKind,
    cancel: &AtomicBool,
    guitar: Option<&super::TraceOperation>,
    publish_pod: impl FnOnce(&'static str),
    mut open: impl FnMut(Interface) -> Result<L, String>,
    finish: impl Fn(&mut L) -> Result<(), String>,
) -> Outcome {
    let stopping = || cancel.load(Ordering::Relaxed);
    if stopping() {
        return Outcome::MacCancelled { pod_firmware: None };
    }
    let pod_firmware = match kind {
        JobKind::Initial => {
            let mut link = match open(Interface::Podxt) {
                Ok(link) => link,
                Err(error) => {
                    return failed(
                        None,
                        at_stage("PODxt Live interface 0 preparation failed", error),
                    );
                }
            };
            let pod = super::pod::identify_startup(&mut link, cancel);
            if let Err(error) = finish(&mut link) {
                eprintln!("PODxt Live interface 0 cleanup: {error}");
                return Outcome::PodIdentityReleaseFailed;
            }
            drop(link);
            match pod {
                Ok(Some(identity)) => {
                    if let Some(notice) = FirmwareNotice::podxt(&identity) {
                        return Outcome::UnverifiedPod(notice);
                    }
                    if stopping() {
                        return Outcome::MacCancelled { pod_firmware: None };
                    }
                    publish_pod(BRIDGE_VERSION);
                    Some(BRIDGE_VERSION)
                }
                Ok(None) => return Outcome::MacPodSilent,
                Err(error) => return failed(None, error),
            }
        }
        JobKind::DiscoverGuitar
        | JobKind::RefreshGuitar
        | JobKind::VerifyGuitarOnReturn
        | JobKind::PollLinuxGuitar => None,
        JobKind::ReattachGuitarDriver | JobKind::Listen | JobKind::PollLinuxBinding => {
            return finished(
                None,
                Guitar::Unavailable("Unsupported macOS identity action.".into()),
            );
        }
    };

    let verify = || {
        identify_guitar(
            kind,
            pod_firmware,
            &stopping,
            || open(Interface::Variax),
            finish,
        )
    };
    match guitar {
        Some(trace) => trace.observe_device(verify),
        None => verify(),
    }
}

pub(super) fn identify_guitar<L: Link>(
    kind: JobKind,
    pod_firmware: Option<&'static str>,
    stopping: &dyn Fn() -> bool,
    open: impl FnOnce() -> Result<L, String>,
    finish: impl FnOnce(&mut L) -> Result<(), String>,
) -> Outcome {
    if stopping() {
        return Outcome::MacCancelled { pod_firmware };
    }
    let guitar = (|| {
        let mut link = open().map_err(|error| {
            at_stage(
                "Variax via PODxt Live interface 1 preparation failed",
                error,
            )
        })?;
        let mut quiet = Quiet;
        let mut session = Session::new(&mut link, &GuitarIdentityOnly, &mut quiet);
        let silence_delay = match kind {
            JobKind::Initial | JobKind::DiscoverGuitar => {
                session.link.route_caps().variax_identity_silence
            }
            JobKind::PollLinuxGuitar => Some(std::time::Duration::ZERO),
            _ => None,
        };
        let reply = variax::identify_if_present_cancellable_classified(
            &mut session,
            silence_delay,
            stopping,
        );
        if let Err(error) = finish(&mut link) {
            eprintln!("PODxt Live interface 1 cleanup: {error}");
            return Ok(Guitar::CleanupFailed);
        }
        match reply {
            Ok(Some(reply)) if variax::procedures::check_identity(&reply.identity).is_ok() => {
                Ok(Guitar::Verified(GUITAR_VERSION))
            }
            Ok(Some(reply)) => UnverifiedGuitarReply::from_identity(&reply.identity)
                .map(Guitar::Unverified)
                .ok_or_else(|| "Could not classify the guitar identity reply.".into()),
            Ok(None) => Ok(Guitar::Silent),
            Err(
                IdentityExchangeError::IncompleteReply
                | IdentityExchangeError::IncompleteSecondReply
                | IdentityExchangeError::UnexpectedReply(_),
            ) => Ok(Guitar::Incomplete),
            Err(IdentityExchangeError::Other(error)) => Err(at_stage(
                "Variax identity exchange on PODxt Live interface 1 failed after checked USB release",
                error,
            )),
        }
    })();
    match guitar {
        Ok(guitar) => finished(pod_firmware, guitar),
        Err(error) => failed(pod_firmware, error),
    }
}

#[cfg(all(target_os = "macos", not(test)))]
pub(in crate::editor::detection) fn identify_borrowed(
    rig: &line6_devices::device_lock::DeviceLock,
    job: &Job,
    cancelled: &dyn Fn() -> bool,
) -> Outcome {
    use line6_devices::transport::usb::{UsbInterfaceLink, macos};
    use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

    let (Some((path, address)), Some(registry_id)) = (
        job.attachment.usb_location(),
        job.attachment.usb_registry_id(),
    ) else {
        return Outcome::Deferred;
    };
    let attachment = macos::Attachment {
        path: path.into(),
        address,
    };
    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                Ok(identify_guitar(
                    job.kind,
                    None,
                    cancelled,
                    || {
                        macos::open_ready_variax_before_claim(rig, registry_id, &attachment, || {
                            if cancelled() {
                                return Err(IDENTITY_CANCELLED.into());
                            }
                            Ok(())
                        })
                    },
                    UsbInterfaceLink::finish,
                ))
            })
        })
    });
    result.unwrap_or_else(|error| finished(None, Guitar::Unavailable(error)))
}

fn at_stage(stage: &str, error: String) -> String {
    if error == IDENTITY_CANCELLED {
        error
    } else {
        format!("{stage}: {error}")
    }
}

fn failed(pod_firmware: Option<&'static str>, error: String) -> Outcome {
    if error == IDENTITY_CANCELLED {
        Outcome::MacCancelled { pod_firmware }
    } else {
        finished(pod_firmware, Guitar::Unavailable(error))
    }
}

fn finished(pod_firmware: Option<&'static str>, guitar: Guitar) -> Outcome {
    Outcome::Finished {
        pod_firmware,
        guitar,
    }
}

#[cfg(test)]
mod tests;
