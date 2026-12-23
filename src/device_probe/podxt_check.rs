//! The PODxt-only procedures used by the guided Device Check.

use super::{
    CanonicalIdentity, Gate, IdentifyError, IdentifyStop, IdentityFailure, hardware_gates,
};
use crate::{
    identity_stage::{
        BRIDGE_PRODUCT, BRIDGE_VERSION, IdentityRole,
        podxt::{IdentityRead, identify_on_route},
    },
    session_log::{Endpoint, Operation as Trace},
};
use line6_devices::{
    family::podxt,
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};

struct IdentityOnly;

impl GatePolicy for IdentityOnly {
    fn allows(&self, operation: Operation) -> bool {
        operation == Operation::PodxtIdentity && !hardware_gates::is_locked(Gate::IdentityRequest)
    }
}

pub(super) fn trace() -> Trace {
    Trace::device_check_child(Endpoint::Podxt).unwrap_or_else(|| Trace::begin(Endpoint::Podxt))
}

pub(super) fn identify<L: Link>(
    link: &mut L,
    finish: impl FnOnce(&mut L) -> Result<(), String>,
    stopping: impl Fn() -> bool,
    operation: &Trace,
) -> Result<CanonicalIdentity, IdentifyError> {
    let check = || {
        if stopping() {
            Err("Device Check cancelled.".into())
        } else {
            Ok(())
        }
    };
    let mut log = operation.clone();
    let mut session = Session::new(&mut *link, &IdentityOnly, &mut log);
    session.log_packets = false;
    let identity = identify_on_route(&mut session, IdentityRead::Survey, check);
    let (bridge, failure, firmware_notice) = match identity {
        Ok(Some(identity)) if podxt::check_live_identity(&identity).is_ok() => (
            Some(CanonicalIdentity {
                role: IdentityRole::Bridge,
                product_id: BRIDGE_PRODUCT,
                version: BRIDGE_VERSION,
            }),
            None,
            None,
        ),
        Ok(Some(identity)) => (
            None,
            Some(IdentityFailure::Inconsistent),
            crate::device_probe::FirmwareNotice::podxt(&identity),
        ),
        Ok(None) => (None, Some(IdentityFailure::TimedOut), None),
        Err(error) => (
            None,
            Some(if stopping() {
                IdentityFailure::Cancelled
            } else if error == "No PODxt identity answered." {
                IdentityFailure::TimedOut
            } else if error == "More than one PODxt identity answered." {
                IdentityFailure::Ambiguous
            } else {
                IdentityFailure::ReadFailed
            }),
            None,
        ),
    };
    let started = std::time::Instant::now();
    let cleanup = finish(link).err().map(|_| IdentityFailure::CleanupFailed);
    operation.checked_release(cleanup.is_none(), started.elapsed());
    if let Some(failure) = failure.or(cleanup) {
        return Err(IdentifyError::Failed(IdentifyStop {
            failure,
            cleanup,
            cleanup_ran: true,
            release_failed: cleanup.is_some(),
            reattach_failed: false,
            bridge,
            guitar: None,
            firmware_notice,
        }));
    }
    Ok(bridge.expect("successful identity decoded the PODxt"))
}

pub(super) fn current<L: Link>(
    link: &mut L,
    finish: impl FnOnce(&mut L) -> Result<(), String>,
    stopping: impl Fn() -> bool,
    operation: &Trace,
) -> Result<String, String> {
    let result = crate::live_families::read_podxt_current(
        link,
        || {
            if stopping() {
                Err("Device Check cancelled.".into())
            } else {
                Ok(())
            }
        },
        podxt::check_live_identity,
    );
    let started = std::time::Instant::now();
    let release = finish(link);
    operation.checked_release(release.is_ok(), started.elapsed());
    let tone = crate::live_families::after_release(result, release)?;
    Ok(format!(
        "PODxt Live firmware {}. {} Nothing was written.",
        tone.identity.version_text(),
        tone.tone.describe().join(" ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device_probe::{
            Consent, IdentityPair, OsMetadataSource, ProbeBackend, ProbeMode, ProbeSession,
            ReadPass, Recognition, Scenario, SimulatedRig, Stage, StageStatus, UsbCollector,
            UsbDevice,
        },
        session_log::{DeviceCheckIntent, Disposition, SessionLog, Severity},
    };
    use line6_devices::session::{Path, Request, RouteClass};
    use std::{collections::VecDeque, time::Duration};

    struct FakeLink {
        scripted: VecDeque<(Vec<u8>, Vec<u8>)>,
        reply: Option<Vec<u8>>,
        time: Duration,
    }

    impl Link for FakeLink {
        fn path(&self) -> Path {
            Path::PodxtMidi
        }
        fn route_class(&self) -> RouteClass {
            RouteClass::WindowsPodxtUsb
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            let (expected, reply) = self
                .scripted
                .pop_front()
                .expect("unexpected Device Check request");
            assert_eq!(bytes, expected);
            self.reply = Some(reply);
            Ok(())
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            self.time += wait;
            Ok(self.reply.take())
        }
        fn elapsed(&self) -> Duration {
            self.time
        }
        fn pause(&mut self, time: Duration) {
            self.time += time;
        }
    }

    struct WindowsFixture {
        rig: SimulatedRig,
        release_fails: bool,
        releases: usize,
    }

    impl WindowsFixture {
        fn with_exchange<T>(
            &mut self,
            with_current: bool,
            run: impl FnOnce(&mut FakeLink, &mut Self, &Trace) -> T,
        ) -> T {
            let mut scripted = VecDeque::from([(
                podxt::PodxtRequest::Identity.bytes(),
                crate::identity_stage::bridge_reply(),
            )]);
            if with_current {
                let mut bytes = vec![0; podxt::EDIT_BUFFER_LEN];
                bytes[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
                bytes[7..18].copy_from_slice(b"SECRET TONE");
                bytes[167] = 0xf7;
                scripted.push_back((podxt::PodxtRequest::EditBuffer.bytes(), bytes));
            }
            let mut link = FakeLink {
                scripted,
                reply: None,
                time: Duration::ZERO,
            };
            let trace = trace();
            trace.observe_device(|| run(&mut link, self, &trace))
        }

        fn release(&mut self, link: &mut FakeLink) -> Result<(), String> {
            assert!(link.scripted.is_empty());
            self.releases += 1;
            if self.release_fails {
                Err("simulated release failure".into())
            } else {
                Ok(())
            }
        }
    }

    impl ProbeBackend for WindowsFixture {
        fn mode(&self) -> ProbeMode {
            ProbeMode::ThisComputer
        }
        fn can_run(&self, stage: Stage) -> bool {
            stage != Stage::ChangeCheck
        }
        fn os_metadata(&mut self) -> &dyn OsMetadataSource {
            self.rig.os_metadata()
        }
        fn recognise_usb(&mut self) -> Result<(Recognition, UsbCollector), String> {
            let (recognition, _) = self.rig.recognise_usb()?;
            Ok((recognition, UsbCollector::Windows))
        }
        fn identification_ready(&self, _: &UsbDevice) -> bool {
            true
        }
        fn podxt_only(&self) -> bool {
            true
        }
        fn identify(&mut self) -> Result<IdentityPair, IdentifyError> {
            panic!("Variax identity")
        }
        fn read_settings(&mut self, _: ReadPass) -> Result<crate::PresetMetadata, String> {
            panic!("Variax settings")
        }
        fn identify_podxt(&mut self) -> Result<CanonicalIdentity, IdentifyError> {
            self.with_exchange(false, |link, fixture, trace| {
                identify(link, |link| fixture.release(link), || false, trace)
            })
        }
        fn read_podxt_settings(&mut self) -> Result<String, String> {
            self.with_exchange(true, |link, fixture, trace| {
                current(link, |link| fixture.release(link), || false, trace)
            })
        }
    }

    #[test]
    fn guided_windows_podxt_records_consent_transfers_and_checked_release() {
        for release_fails in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            let (sink, guard) =
                SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
            let operation = Trace::with_log(&sink, Endpoint::Workbench);
            let mut run = ProbeSession::new(WindowsFixture {
                rig: SimulatedRig::new(Scenario::Connected),
                release_fails,
                releases: 0,
            });
            for stage in [
                Stage::UsbRecognition,
                Stage::Identification,
                Stage::SettingsRead,
            ] {
                if release_fails && stage == Stage::SettingsRead {
                    assert_eq!(run.awaiting(), None);
                    break;
                }
                assert_eq!(run.awaiting(), Some(stage));
                operation.device_check(
                    DeviceCheckIntent::Consent {
                        stage,
                        choice: Consent::Yes,
                    },
                    Disposition::Queued,
                );
                operation.device_check_stage_started(stage);
                operation.observe_device_check_stage(|| run.run_consented_stage());
                operation.device_check_stage_completed(stage, run.status(stage));
            }
            assert_eq!(run.awaiting(), None);
            assert_eq!(run.backend().releases, if release_fails { 1 } else { 2 });
            assert_eq!(
                run.status(Stage::Identification),
                if release_fails {
                    StageStatus::Stopped
                } else {
                    StageStatus::Passed
                }
            );
            let report_path = folder.path().join("report.txt");
            run.save_sanitized_report(&report_path).unwrap();
            let report = std::fs::read_to_string(report_path).unwrap();
            assert!(report.contains("bridge=podxt-live-3.01"));
            assert!(report.contains("guitar=none"));
            assert!(!report.contains("SECRET TONE"));
            drop(guard);
            let log = std::fs::read_to_string(sink.status().path.unwrap()).unwrap();
            let rows: Vec<serde_json::Value> = log
                .lines()
                .map(|row| serde_json::from_str(row).unwrap())
                .collect();
            assert!(
                rows.iter()
                    .any(|row| row["category"] == "device_check_stage"
                        && row["phase"] == "completed")
            );
            assert!(
                rows.iter()
                    .any(|row| row["observation"]["route"] == "windows_podxt_usb"),
                "{log}"
            );
            assert_eq!(
                rows.iter()
                    .filter(|row| row["category"] == "checked_release")
                    .count(),
                if release_fails { 1 } else { 2 }
            );
            assert!(!log.contains("SECRET TONE"));
        }
    }
}
