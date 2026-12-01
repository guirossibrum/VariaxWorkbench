use super::{
    Location, State,
    workflow::{Backend, Failure, checked_link},
};
use crate::{rig::ProductProfile, session_log::Operation as Trace};
use line6_devices::{device_lock::DeviceLock, session::Link};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Native;
pub(super) static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn request_stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

pub(super) struct Cancellation(Vec<(libc::c_int, libc::sigaction)>);

impl Cancellation {
    pub(super) fn install() -> Result<Self, Failure> {
        STOP.store(false, Ordering::Relaxed);
        let mut handlers = Self(Vec::with_capacity(2));
        // Only set a flag in the handler. The thread using the link does cleanup.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = request_stop as *const () as libc::sighandler_t;
            libc::sigemptyset(&mut action.sa_mask);
            for signal in [libc::SIGINT, libc::SIGTERM] {
                let mut previous = std::mem::MaybeUninit::uninit();
                if libc::sigaction(signal, &action, previous.as_mut_ptr()) != 0 {
                    return Err(Failure::refused(format!(
                        "Cannot install cancellation handler: {}",
                        std::io::Error::last_os_error()
                    )));
                }
                handlers.0.push((signal, previous.assume_init()));
            }
        }
        Ok(handlers)
    }
}

impl Drop for Cancellation {
    fn drop(&mut self) {
        for (signal, previous) in self.0.drain(..).rev() {
            // Restore the process's handler before an editor session reads
            // further commands or starts another device operation.
            unsafe { libc::sigaction(signal, &previous, std::ptr::null_mut()) };
        }
    }
}

pub(super) struct NativeLease {
    rig: DeviceLock,
    _cancellation: Option<Cancellation>,
}

impl Backend for Native {
    type Lease = NativeLease;

    fn begin(&self) -> Result<NativeLease, Failure> {
        let cancellation = Cancellation::install()?;
        let rig = DeviceLock::acquire().map_err(|error| Failure::refused(error.to_string()))?;
        Ok(NativeLease {
            rig,
            _cancellation: Some(cancellation),
        })
    }

    fn begin_download(
        &self,
        kind: super::download::Kind,
        trace: &Trace,
    ) -> Result<Self::Lease, Failure> {
        use super::download::Kind;
        let stopped = || self.stopping();
        let acquire = || match kind {
            Kind::StartupTone => line6_devices::device_lock::wait_for_edit_lock(
                stopped,
                DeviceLock::acquire,
                |delay| {
                    trace.podxt_action(
                        crate::session_log::PodxtAction::RetryEditorLock,
                        crate::session_log::Disposition::Queued,
                    );
                    std::thread::sleep(delay);
                },
            ),
            Kind::VariaxLibrary
            | Kind::VariaxRefresh
            | Kind::VariaxBackupBundle
            | Kind::ToneBank
            | Kind::PodxtLibrary
            | Kind::PodxtRefresh { .. } => {
                DeviceLock::acquire_for_download(stopped, &AtomicBool::new(false))
            }
            _ => DeviceLock::acquire().map_err(|error| error.to_string()),
        };
        let rig = trace.observe_device(acquire).map_err(|error| {
            if stopped() {
                Failure::cancelled()
            } else {
                Failure::refused(error)
            }
        })?;
        Ok(NativeLease {
            rig,
            _cancellation: None,
        })
    }

    fn attachment_present(&self, location: &Location) -> Result<bool, String> {
        if location.standalone_variax {
            let candidates = line6_devices::transport::usb::variax_interface::attachments()?;
            return Ok(candidates.iter().any(|found| {
                found.path == location.path
                    && found.address == location.address
                    && found.registry_id == location.registry_id()
            }));
        }

        #[cfg(target_os = "linux")]
        {
            crate::device_probe::LinuxSysfs::new()
                .checked_usb_device_address(&location.path)
                .map(|address| address == Some(location.address))
        }
        #[cfg(target_os = "macos")]
        {
            use line6_devices::transport::usb::macos_inventory::{connection_candidate, inventory};
            let records = inventory()?;
            let Some(index) = records
                .iter()
                .position(|record| record.registry_id == location.registry_id)
            else {
                return Ok(false);
            };
            let attachment = connection_candidate(&records, index)
                .map_err(|_| "The selected macOS route is temporarily unverified.")?;
            Ok(attachment.path == location.path && attachment.address == location.address)
        }
    }

    #[cfg(target_os = "linux")]
    fn recover_guitar(&self, lease: &Self::Lease, location: &Location) -> Result<(), Failure> {
        line6_devices::transport::usb::reattach_variax_driver(
            &lease.rig,
            &location.path,
            location.address,
            &STOP,
        )
        .map_err(|error| open_failure(error, self.stopping()))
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
        lease: &NativeLease,
        location: &Location,
        trace: &Trace,
    ) -> Result<super::workflow::Evidence, Failure> {
        use super::workflow::Evidence;
        use crate::identity_stage::{
            DiscoveryIdentity, GUITAR_VERSION, IdentifyError, IdentityFailure,
        };
        use line6_devices::transport::usb::{VariaxDriverBinding, variax_driver_binding};

        if location.standalone_variax {
            return self.with_link(lease, location, ProductProfile::Variax600, trace, |link| {
                super::workflow::verify_on(link, ProductProfile::Variax600, &|| self.stopping())
                    .map(|identity| {
                        Evidence::from_identity(&identity, line6_devices::family::Family::Variax)
                    })
            });
        }
        let rig = &lease.rig;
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
        lease: &NativeLease,
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.open_link(
            &lease.rig,
            location,
            profile,
            trace,
            || self.stopping(),
            read,
        )
    }

    fn with_return_link<T>(
        &self,
        lease: &NativeLease,
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        verify_and_return: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        // Complete the single verified return on the original attachment
        // even if a stop requested it. All route checks and cleanup still run.
        self.open_link(
            &lease.rig,
            location,
            profile,
            trace,
            || false,
            verify_and_return,
        )
    }
}

impl Native {
    fn open_link<T>(
        &self,
        rig: &DeviceLock,
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        stopping: impl Fn() -> bool,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let check_stop = || -> Result<(), String> {
            if stopping() {
                Err("Device command cancelled.".into())
            } else {
                Ok(())
            }
        };
        if stopping() {
            return Err(Failure::cancelled());
        }

        if location.standalone_variax {
            if profile != ProductProfile::Variax600 {
                return Err(Failure::refused("This action requires a PODxt Live."));
            }
            let link = crate::usb::check_variax_interface(
                rig,
                (&location.path, location.address),
                location.registry_id(),
                &stopping,
            )
            .map_err(|error| open_failure(error, stopping()))?;
            return checked_link(link, trace, read, |mut link| link.finish());
        }

        #[cfg(target_os = "linux")]
        {
            use line6_devices::transport::{
                rawmidi::{RawMidiAttachment, ScopedRawMidiLink},
                usb::{UsbInterfaceLink, VariaxDriverBinding, variax_driver_binding},
            };
            let path = &location.path;
            let address = location.address;
            if profile == ProductProfile::PodxtLive {
                let attachment = RawMidiAttachment::select_podxt_live(rig, path, address)
                    .map_err(Failure::refused)?;
                let link = ScopedRawMidiLink::open_attachment_borrowed(&attachment, rig, &stopping)
                    .map_err(|error| {
                        if error.cleanup.is_some() {
                            Failure {
                                state: State::CleanupFailed,
                                detail: error.to_string(),
                            }
                        } else if stopping() {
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
            preflight().map_err(|error| open_failure(error, stopping()))?;
            let link = UsbInterfaceLink::open_variax_attachment_borrowed_checked(
                path, address, rig, preflight,
            )
            .map_err(|error| open_failure(error, stopping()))?;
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
            crate::hardware_gates::run_if_unlocked(
                crate::hardware_gates::Gate::OsDiscovery,
                || {
                    crate::hardware_gates::run_if_unlocked(
                        crate::hardware_gates::Gate::IdentityRequest,
                        || {
                            macos::activate_for_identity(
                                rig,
                                location.registry_id,
                                &attachment,
                                check_stop,
                            )
                        },
                    )
                },
            )
            .map_err(|error| open_failure(error, stopping()))?;
            let link = macos::open_ready_attachment(
                rig,
                spec,
                location.registry_id,
                &attachment,
                check_stop,
            )
            .map_err(|error| open_failure(error, stopping()))?;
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

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub(super) fn mac_inventory() -> Result<Vec<super::Bridge>, String> {
    use line6_devices::transport::usb::{
        macos::passive_readiness_message,
        macos_inventory::{assess_candidate, connection_candidate, inventory},
    };
    let records = inventory()?;
    let mut bridges: Vec<_> = records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let readiness = assess_candidate(&records, index);
            let detail = readiness
                .as_ref()
                .err()
                .map(|&reason| passive_readiness_message(Some(reason)).into());
            let location = connection_candidate(&records, index)
                .ok()
                .map(|attachment| Location {
                    standalone_variax: false,
                    path: attachment.path,
                    address: attachment.address,
                    registry_id: record.registry_id,
                });
            super::Bridge {
                standalone_variax: false,
                id: record
                    .route()
                    .map_or_else(|| format!("registry-{}", record.registry_id), str::to_owned),
                passive_usb_details: crate::shell_inspection::podxt_usb_details(
                    record.route(),
                    record.address,
                    readiness.is_ok(),
                    detail.as_deref(),
                    None,
                ),
                location,
                detail,
            }
        })
        .collect();
    for attachment in line6_devices::transport::usb::variax_interface::attachments()? {
        let Some(registry_id) = attachment.registry_id else {
            continue;
        };
        bridges.push(super::Bridge {
            standalone_variax: true,
            id: attachment.path.clone(),
            location: Some(Location {
                standalone_variax: true,
                path: attachment.path,
                address: attachment.address,
                registry_id,
            }),
            passive_usb_details: String::new(),
            detail: None,
        });
    }
    Ok(bridges)
}
