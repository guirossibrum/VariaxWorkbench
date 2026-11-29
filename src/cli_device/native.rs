use super::{
    Location, State,
    workflow::{Backend, Failure, checked_link},
};
use crate::{rig::ProductProfile, session_log::Operation as Trace};
use line6_devices::{device_lock::DeviceLock, session::Link, transport::usb::UsbInterfaceLink};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Native;
static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn request_stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn install_cancellation() -> Result<(), Failure> {
    // Only set a flag in the handler. The thread using the link does cleanup.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = request_stop as *const () as libc::sighandler_t;
        libc::sigemptyset(&mut action.sa_mask);
        for signal in [libc::SIGINT, libc::SIGTERM] {
            if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                return Err(Failure::refused(format!(
                    "Cannot install cancellation handler: {}",
                    std::io::Error::last_os_error()
                )));
            }
        }
    }
    Ok(())
}

impl Backend for Native {
    type Lease = DeviceLock;

    fn begin(&self) -> Result<DeviceLock, Failure> {
        install_cancellation()?;
        DeviceLock::acquire().map_err(|error| Failure::refused(error.to_string()))
    }

    fn stopping(&self) -> bool {
        STOP.load(Ordering::Relaxed)
    }

    fn before_variax_reopen(&self) {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    #[cfg(target_os = "linux")]
    fn verify_guitar(
        &self,
        rig: &DeviceLock,
        location: &Location,
        trace: &Trace,
    ) -> Result<super::workflow::Evidence, Failure> {
        use super::workflow::Evidence;
        use crate::identity_stage::{
            DiscoveryIdentity, GUITAR_VERSION, IdentifyError, IdentityFailure,
        };
        use line6_devices::transport::usb::{VariaxDriverBinding, variax_driver_binding};

        let (path, address) = (location.path.as_str(), location.address);
        if self.stopping() {
            return Err(Failure::cancelled());
        }
        if !matches!(
            variax_driver_binding(path, address).map_err(Failure::refused)?,
            VariaxDriverBinding::Expected
        ) {
            return Err(Failure::refused(
                "The expected Linux guitar interface driver is unavailable.",
            ));
        }
        match trace.observe_device_check_stage(|| {
            crate::usb::read_discovery_identity(rig, (path, address), &STOP)
        }) {
            Ok(DiscoveryIdentity::Verified) => Ok(Evidence {
                model: "Variax 300/600",
                firmware: Some(GUITAR_VERSION.into()),
                notice: None,
            }),
            Ok(DiscoveryIdentity::Unverified(reply)) => Ok(Evidence {
                model: if reply.is_variax {
                    "Variax"
                } else {
                    "Unknown model"
                },
                firmware: reply.notice.reported_version(),
                notice: Some(reply.notice),
            }),
            Err(IdentifyError::Locked) => {
                Err(Failure::refused("The guitar identity gate is locked."))
            }
            Err(IdentifyError::Failed(stop)) => {
                let detail = stop.failure.sentence();
                if stop.cleanup.is_some() {
                    Err(Failure {
                        state: State::CleanupFailed,
                        detail: format!("{detail} {}", IdentityFailure::CleanupFailed.sentence()),
                    })
                } else if self.stopping() || stop.failure == IdentityFailure::Cancelled {
                    Err(Failure::cancelled())
                } else if matches!(
                    stop.failure,
                    IdentityFailure::AccessDenied
                        | IdentityFailure::OpenFailed
                        | IdentityFailure::DetachFailed
                        | IdentityFailure::ClaimFailed
                        | IdentityFailure::AlternateFailed
                ) {
                    Err(Failure::refused(detail))
                } else {
                    Err(Failure {
                        state: State::Incomplete,
                        detail: detail.into(),
                    })
                }
            }
        }
    }

    fn with_link<T>(
        &self,
        rig: &DeviceLock,
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let check_stop = || -> Result<(), String> {
            if self.stopping() {
                Err("Device command cancelled.".into())
            } else {
                Ok(())
            }
        };
        if self.stopping() {
            return Err(Failure::cancelled());
        }

        #[cfg(target_os = "linux")]
        {
            use line6_devices::transport::{
                rawmidi::{RawMidiAttachment, ScopedRawMidiLink},
                usb::{VariaxDriverBinding, variax_driver_binding},
            };
            let path = &location.path;
            let address = location.address;
            if profile == ProductProfile::PodxtLive {
                let attachment = RawMidiAttachment::select_podxt_live(rig, path, address)
                    .map_err(Failure::refused)?;
                let link = ScopedRawMidiLink::open_attachment_borrowed(&attachment, rig, || {
                    self.stopping()
                })
                .map_err(|error| {
                    if error.cleanup.is_some() {
                        Failure {
                            state: State::CleanupFailed,
                            detail: error.to_string(),
                        }
                    } else if self.stopping() {
                        Failure::cancelled()
                    } else {
                        Failure::refused(error.to_string())
                    }
                })?;
                return checked_link(link, trace, read, |link| {
                    link.finish().map_err(|error| error.to_string())
                });
            }

            let preflight = || {
                check_stop()?;
                match variax_driver_binding(path, address)? {
                    VariaxDriverBinding::Expected => Ok(()),
                    _ => Err("The expected Linux guitar interface driver is unavailable.".into()),
                }
            };
            preflight().map_err(|error| open_failure(error, self.stopping()))?;
            let link = UsbInterfaceLink::open_variax_attachment_borrowed_checked(
                path, address, rig, preflight,
            )
            .map_err(|error| open_failure(error, self.stopping()))?;
            checked_link(link, trace, read, |mut link| link.finish())
        }
        #[cfg(target_os = "macos")]
        {
            use line6_devices::transport::usb::{VARIAX_VIA_PODXT_LIVE, macos};
            let spec = if profile == ProductProfile::PodxtLive {
                macos::PODXT_MIDI
            } else {
                VARIAX_VIA_PODXT_LIVE
            };
            let attachment = macos::Attachment {
                path: location.path.clone(),
                address: location.address,
            };
            let link = macos::open_ready_attachment(
                rig,
                spec,
                location.registry_id,
                &attachment,
                check_stop,
            )
            .map_err(|error| open_failure(error, self.stopping()))?;
            checked_link(link, trace, read, |mut link| link.finish())
        }
    }
}

fn open_failure(error: String, cancelled: bool) -> Failure {
    // The shared exact USB opener appends checked cleanup errors to a
    // preparation failure. Keep that evidence even when cancellation raced it.
    if error.contains(" Cleanup: ") {
        Failure {
            state: State::CleanupFailed,
            detail: error,
        }
    } else if cancelled {
        Failure::cancelled()
    } else {
        Failure::refused(error)
    }
}

#[cfg(target_os = "macos")]
pub(super) fn mac_inventory() -> Result<Vec<super::Bridge>, String> {
    use line6_devices::transport::usb::{
        macos::passive_readiness_message,
        macos_inventory::{assess_candidate, inventory},
    };
    let records = inventory()?;
    Ok(records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let (location, detail) = match assess_candidate(&records, index) {
                Ok(attachment) => (
                    Some(Location {
                        path: attachment.path,
                        address: attachment.address,
                        registry_id: record.registry_id,
                    }),
                    None,
                ),
                Err(reason) => (None, Some(passive_readiness_message(Some(reason)).into())),
            };
            super::Bridge {
                id: record
                    .route()
                    .map_or_else(|| format!("registry-{}", record.registry_id), str::to_owned),
                location,
                detail,
            }
        })
        .collect())
}
