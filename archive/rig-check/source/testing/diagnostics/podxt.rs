use super::{
    Faults, PracticePort, Script, Severity, StepId, Value, compare_logged, compare_prepared, event,
};
use crate::rig_check::{
    practice::{TestPodxtDump, TestStoredEnd},
    runner::Decision,
    testing::direct_usb,
};
use line6_devices::{family::podxt::PodxtRequest, session::Request};
use std::time::Duration;

const IDENTITY: StepId = StepId(2, 1);
const CURRENT: StepId = StepId(2, 2);
const CHANNEL: StepId = StepId(2, 3);
const LIBRARY: StepId = StepId(2, 5);
const SAVE: StepId = StepId(5, 2);

fn child(records: &[Value], step: StepId) -> &Value {
    let stage = event(records, "admitted", step)
        .next()
        .unwrap_or_else(|| panic!("missing admission for {step}"));
    let child = event(records, "boundary", step)
        .find(|row| row["procedure"] == "podxt")
        .unwrap();
    assert_eq!(child["endpoint"], "podxt");
    assert_eq!(child["parent_operation"], stage["operation"]);
    &child["operation"]
}

fn observations<'a>(records: &'a [Value], operation: &'a Value) -> impl Iterator<Item = &'a Value> {
    records
        .iter()
        .filter(move |row| row["category"] == "transport" && row["operation"] == *operation)
        .map(|row| &row["observation"])
}

#[test]
fn read_retry_and_both_marker_packet_shapes_keep_the_traffic_clock_and_report() {
    for split in [false, true] {
        let (records, report) = compare_prepared(Faults::default(), |rig| {
            let mut person = Script::run_all();
            person.overrides.push((LIBRARY, Decision::Stop));
            let setup = rig.clone();
            person.on_card = Some(Box::new(move |step| {
                let mut rig = setup.borrow_mut();
                if step == CURRENT {
                    rig.next_podxt_dump = Some(TestPodxtDump::DropThenDelay {
                        drops: 1,
                        delay: Duration::from_millis(10),
                    });
                }
                if step == CHANNEL {
                    rig.next_stored_end = Some(if split {
                        TestStoredEnd::Split
                    } else {
                        TestStoredEnd::Coalesced
                    });
                }
            }));
            (Box::new(PracticePort::new(rig)), person)
        });
        assert!(report.contains("Practice 1A"));
        let identity = child(&records, IDENTITY);
        assert!(
            observations(&records, identity)
                .any(|obs| { obs["stage"] == "WaitForReply" && obs["reply_kind"] == "Identity" })
        );

        let current = child(&records, CURRENT);
        let current_observations: Vec<_> = observations(&records, current).collect();
        let first_timeout = current_observations
            .iter()
            .find(|obs| {
                obs["stage"] == "WaitForReply"
                    && obs["request_kind"] == "PodxtTone"
                    && obs["outcome"] == "Timeout"
            })
            .unwrap();
        let retry = current_observations
            .iter()
            .find(|obs| obs["podxt"]["event"] == "retry")
            .unwrap();
        assert_eq!(
            retry["podxt"],
            serde_json::json!({
                "event": "retry", "read": "current_tone", "reason": "timeout", "next_attempt": 2,
            })
        );
        assert_eq!(retry["sequence"], first_timeout["sequence"]);
        let attempts: Vec<_> = current_observations
            .iter()
            .filter(|obs| {
                obs["podxt"]["event"] == "attempt" && obs["podxt"]["read"] == "current_tone"
            })
            .map(|obs| {
                (
                    obs["podxt"]["number"].as_u64(),
                    obs["podxt"]["limit"].as_u64(),
                )
            })
            .collect();
        assert_eq!(attempts, [(Some(1), Some(3)), (Some(2), Some(3))]);
        assert!(observations(&records, current).any(|obs| {
            obs["stage"] == "WaitForReply"
                && obs["outcome"] == "Reply"
                && obs["reply_kind"] == "PodxtGlobal"
        }));

        let channel = child(&records, CHANNEL);
        let marker = observations(&records, channel)
            .find(|obs| obs["stage"] == "Reply" && obs["reply_kind"] == "PodxtStoredReadEnd")
            .unwrap();
        let tone = observations(&records, channel)
            .find(|obs| obs["stage"] == "WaitForReply" && obs["reply_kind"] == "PodxtTone")
            .unwrap();
        assert_eq!(marker["sequence"], tone["sequence"]);
        assert_eq!(marker["outcome"], "Packet");
        assert!(
            !serde_json::to_string(&records)
                .unwrap()
                .contains("Practice 1A")
        );
    }
}

#[test]
fn rejected_reply_and_stop_stay_correlated_without_new_reads() {
    for stop in [false, true] {
        let (records, _) = compare_prepared(Faults::default(), |rig| {
            let mut person = Script::run_all();
            person.overrides.push((CHANNEL, Decision::Stop));
            let setup = rig.clone();
            person.on_card = Some(Box::new(move |step| {
                if step == CURRENT {
                    setup.borrow_mut().next_podxt_dump = Some(TestPodxtDump::Interrupted {
                        channel: 0,
                        delay: Duration::from_millis(8),
                    });
                }
            }));
            if stop {
                let watched = rig.clone();
                let request = PodxtRequest::EditBuffer.bytes();
                person.stop_when = Some(Box::new(move || {
                    watched
                        .borrow()
                        .written
                        .iter()
                        .any(|(_, bytes)| *bytes == request)
                }));
            }
            (Box::new(PracticePort::new(rig)), person)
        });
        let current = child(&records, CURRENT);
        assert_eq!(
            observations(&records, current)
                .filter(|obs| obs["stage"] == "Send"
                    && obs["request_kind"] == "PodxtTone"
                    && obs["outcome"] == "Sent")
                .count(),
            1
        );
        if stop {
            let cancelled = event(&records, "cancelled", CURRENT).next().unwrap();
            assert_eq!(
                cancelled["operation"],
                event(&records, "completed", CURRENT).next().unwrap()["operation"]
            );
            assert_eq!(
                cancelled["operation"],
                event(&records, "boundary", CURRENT)
                    .find(|row| row["operation"] == *current)
                    .unwrap()["parent_operation"]
            );
        } else {
            assert!(observations(&records, current).any(|obs| {
                obs["stage"] == "WaitForReply"
                    && obs["outcome"] == "Rejected"
                    && obs["reply_kind"] == "ProgramChange"
            }));
        }
    }
}

#[test]
fn library_banks_and_store_verification_or_silence_survive_the_full_run() {
    for silent in [false, true] {
        let (records, report) = compare_logged(
            Severity::Info,
            Faults {
                silent_podxt_store: silent,
                ..Faults::default()
            },
            |rig| (Box::new(PracticePort::new(rig)), Script::run_all()),
        );
        let library = child(&records, LIBRARY);
        let banks: Vec<_> = observations(&records, library)
            .filter(|obs| obs["podxt"]["event"] == "bank")
            .map(|obs| obs["podxt"]["kind"].as_str().unwrap())
            .collect();
        assert_eq!(banks, ["tones", "amp_setups", "fx_setups"]);
        assert!(report.contains("Read 299 of 299 entries."));
        assert!(
            event(&records, "podxt_verification", LIBRARY)
                .any(|row| { row["check"] == "library_playing_tone" && row["status"] == "passed" })
        );

        let save = child(&records, SAVE);
        let verification = |check| {
            observations(&records, save)
                .any(|obs| obs["podxt"]["check"] == check && obs["outcome"] == "Succeeded")
        };
        assert!(verification("store_preflight"));
        let sends: Vec<_> = observations(&records, save)
            .filter(|obs| {
                obs["stage"] == "Send"
                    && obs["request"] == "PodxtStoreRestore"
                    && obs["outcome"] == "Sent"
            })
            .map(|obs| obs["request_kind"].as_str().unwrap())
            .collect();
        assert_eq!(sends, ["PodxtStoreTone", "PodxtStoreCommit"]);
        if silent {
            assert!(observations(&records, save).any(|obs| {
                obs["stage"] == "WaitForReply"
                    && obs["request_kind"] == "PodxtStoreCommit"
                    && obs["outcome"] == "Timeout"
            }));
            assert!(!verification("store_readback"));
            assert!(
                event(&records, "podxt_verification", SAVE).any(|row| {
                    row["check"] == "store" && row["status"] == "slot_state_unknown"
                })
            );
            assert!(report.contains("The save was not repeated"));
        } else {
            assert!(observations(&records, save).any(|obs| {
                obs["stage"] == "WaitForReply"
                    && obs["reply_kind"] == "PodxtStoreAck"
                    && obs["outcome"] == "Reply"
            }));
            assert!(verification("store_readback"));
            assert!(report.contains("The read-back matches the backup."));
        }
        let json = serde_json::to_string(&records).unwrap();
        for private in [
            "Practice 1A",
            "STORE PODXT",
            "f0 00 01 0c",
            "MANIFEST.sha256",
        ] {
            assert!(!json.contains(private), "private content {private}");
        }
    }
}

#[test]
fn direct_usb_checked_podxt_release_records_success_and_failure_under_the_calling_stage() {
    for fail in [false, true] {
        let (records, _) = compare_prepared(Faults::default(), |rig| {
            let mut port = direct_usb::Port::with_rig(rig);
            if fail {
                port.fail_podxt_release();
            }
            let mut person = Script::run_all();
            person.overrides.push((StepId(3, 2), Decision::Stop));
            (Box::new(port), person)
        });
        let releases: Vec<_> = records
            .iter()
            .filter(|row| {
                row["category"] == "rig_check"
                    && row["event"] == "boundary"
                    && row["endpoint"] == "podxt"
                    && row["procedure"] == "release"
            })
            .collect();
        assert!(!releases.is_empty());
        for release in releases {
            assert_eq!(release["route"], "direct_usb");
            assert!(records.iter().any(|stage| {
                stage["operation"] == release["parent_operation"]
                    && stage["step"] == release["step"]
            }));
            assert!(observations(&records, &release["operation"]).any(|obs| {
                obs["stage"] == "Release"
                    && obs["outcome"] == if fail { "Failed" } else { "Succeeded" }
                    && obs["route"] == "unspecified"
            }));
        }
    }
}
