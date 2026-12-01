use super::*;
use crate::identity_stage::{bridge_reply, guitar_reply};
use line6_devices::{
    family::podxt::{Global, Location as Slot, PodxtRequest},
    session::{Path, Request as _},
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, time::Duration};

type Step = (Vec<u8>, Vec<Vec<u8>>);

#[derive(Default)]
struct Fake {
    steps: Vec<Step>,
    opened: RefCell<Vec<(String, ProductProfile)>>,
    released: Cell<bool>,
    stop: Cell<bool>,
    disconnect_after: Option<usize>,
    release_failure: bool,
    tuner_off_failure: bool,
}

struct Script<'a> {
    fake: &'a Fake,
    path: Path,
    steps: VecDeque<Step>,
    packets: VecDeque<Vec<u8>>,
    writes: usize,
    now: Duration,
}

impl Link for Script<'_> {
    fn path(&self) -> Path {
        self.path
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (expected, packets) = self.steps.pop_front().expect("unexpected device request");
        assert_eq!(bytes, expected);
        self.packets.extend(packets);
        self.writes += 1;
        if self.fake.tuner_off_failure && bytes == PodxtRequest::TunerMode(false).bytes() {
            return Err("Fake tuner off send failed.".into());
        }
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.now += wait;
        assert!(self.now < Duration::from_secs(20), "fixture failed to stop");
        if self.fake.disconnect_after == Some(self.writes) && self.packets.is_empty() {
            return Err("Fake transport disconnected.".into());
        }
        Ok(self.packets.pop_front())
    }

    fn elapsed(&self) -> Duration {
        self.now
    }

    fn pause(&mut self, duration: Duration) {
        self.now += duration;
    }
}

impl Backend for Fake {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        self.stop.get()
    }

    fn with_link<T>(
        &self,
        _: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.opened
            .borrow_mut()
            .push((location.path.clone(), profile));
        checked_link(
            Script {
                fake: self,
                path: if profile == ProductProfile::PodxtLive {
                    Path::PodxtMidi
                } else {
                    Path::VariaxViaPodxt
                },
                steps: self.steps.clone().into(),
                packets: VecDeque::new(),
                writes: 0,
                now: Duration::ZERO,
            },
            trace,
            read,
            |script| {
                assert!(
                    script.steps.is_empty(),
                    "missing requests: {:?}",
                    script.steps
                );
                assert!(!self.released.replace(true), "released twice");
                if self.release_failure {
                    Err("Fake checked release failed.".into())
                } else {
                    Ok(())
                }
            },
        )
    }
}

fn inventory() -> Vec<Bridge> {
    ["8-2.1", "8-3"]
        .into_iter()
        .enumerate()
        .map(|(index, path)| Bridge {
            standalone_variax: false,
            id: path.into(),
            location: Some(Location {
                standalone_variax: false,
                path: path.into(),
                address: 7 + index as u8,
            }),
            detail: None,
        })
        .collect()
}

fn call(
    command: WorkbenchCommand,
    args: &[&str],
    fake: &Fake,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    emit: impl FnMut(&str, Event) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    let request = request(command, args)?;
    run(
        &request,
        &Trace::begin(Endpoint::Workbench),
        inventory,
        fake,
        emit,
    )
}

fn request(command: WorkbenchCommand, args: &[&str]) -> Result<Request, String> {
    parse(
        command,
        &args.iter().map(OsString::from).collect::<Vec<_>>(),
    )
}

fn wire(request: impl line6_devices::session::Request, packets: Vec<Vec<u8>>) -> Step {
    (request.bytes(), packets)
}

fn record(unit: &str, event: &Event) -> Value {
    serde_json::from_str(&event.render(unit, true, false).unwrap()).unwrap()
}

fn tone(name: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; 168];
    frame[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    frame[7..7 + name.len()].copy_from_slice(name);
    frame[167] = 0xf7;
    frame
}

fn variax_steps(notices: Vec<Vec<u8>>) -> Vec<Step> {
    use variax::VariaxRequest::*;
    vec![
        wire(Identity, vec![guitar_reply()]),
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], vec![]),
        wire(SessionOn, notices),
        wire(SessionOff, vec![]),
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7], vec![]),
    ]
}

#[test]
fn variax_follow_streams_notices_and_releases_after_disconnect() {
    let connected = vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0, 0, 0, 1, 0xf7];
    let mut disconnected = connected.clone();
    disconnected[9] = 0;
    let fake = Fake {
        steps: variax_steps(vec![
            connected.clone(),
            connected,
            vec![0xb0, 7, 91, 79, 43, 84, 127],
            vec![0xc0, 105, 0xb0, 79, 30], // Tone transient after selector change.
            vec![0xf0, 0, 1, 0x0c, 7, 0, 0x28, 0xf7],
            vec![0xf0, 0, 1, 0x0c, 7, 4, 0x4d, 0xf7],
            vec![0xf0, 0, 1, 0x0c, 7, 4, 0x74, 0xf7],
            disconnected,
            vec![0xb0, 7, 5],
        ]),
        ..Fake::default()
    };
    let mut events = Vec::new();
    call(
        WorkbenchCommand::DeviceFollow,
        &["variax", "--yes", "--unit", "variax:8-3", "--json"],
        &fake,
        || Ok(inventory()),
        |unit, event| {
            assert_eq!(unit, "variax:8-3");
            assert_eq!(fake.released.get(), matches!(event, Event::Ended { .. }));
            events.push(record(unit, &event));
            Ok(())
        },
    )
    .unwrap();
    let kinds: Vec<_> = events
        .iter()
        .map(|event| event["event"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "connected",
            "volume",
            "tone",
            "tuning_override",
            "preset",
            "clip",
            "dsp_overload",
            "midi_queue_overflow",
            "disconnected",
            "ended"
        ]
    );
    assert_eq!(events[1]["value"], 91);
    assert_eq!(
        events[4],
        json!({"schema":1,"status":"ok","error":null,"unit":"variax:8-3","event":"preset","bank":"Reso","slot":5})
    );
    assert_eq!(events[9]["outcome"], "disconnected");
    assert_eq!(
        *fake.opened.borrow(),
        [("8-3".into(), ProductProfile::Variax600)]
    );
}

#[test]
fn podxt_follow_publishes_notifications_through_the_checked_refresh_sequence() {
    let slot = Slot::tone_from_label("5B").unwrap();
    let fake = Fake {
        steps: vec![
            wire(PodxtRequest::Identity, vec![bridge_reply()]),
            wire(
                PodxtRequest::EditBuffer,
                vec![
                    tone(b"Private current"),
                    vec![0xc0, 17, 0xb0, 13, 35, 69, 127, 64, 127],
                    vec![0xf0, 0, 1, 0x0c, 3, 0x0f, 0xf7],
                    vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 17, 0xf7],
                    vec![0xf0, 0, 1, 0x0c, 3, 0x24, 2, 17, 0xf7],
                ],
            ),
            wire(PodxtRequest::EditBuffer, vec![tone(b"Private changed")]),
            wire(PodxtRequest::Stored(slot), vec![tone(b"Private saved")]),
        ],
        ..Fake::default()
    };
    let temp = tempfile::tempdir().unwrap();
    let (log, guard) = crate::session_log::SessionLog::open_lossless_for_test(
        Some(temp.path().to_path_buf()),
        crate::session_log::Severity::Trace,
    );
    let mut events = Vec::new();
    run(
        &request(
            WorkbenchCommand::DeviceFollow,
            &["podxt", "--yes", "--unit", "podxt:8-3"],
        )
        .unwrap(),
        &Trace::with_log(&log, Endpoint::Workbench),
        || Ok(inventory()),
        &fake,
        |unit, event| {
            if matches!(
                event,
                Event::Save {
                    bank: "amp-setups",
                    ..
                }
            ) {
                fake.stop.set(true);
            }
            assert_eq!(fake.released.get(), matches!(event, Event::Ended { .. }));
            events.push(record(unit, &event));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        events
            .iter()
            .map(|event| event["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "current_tone",
            "channel",
            "controller",
            "tuner_mode",
            "tap",
            "current_tone",
            "clip",
            "save",
            "saved_tone",
            "save",
            "ended"
        ]
    );
    assert_eq!(events[1]["label"], "5B");
    assert_eq!(events[2]["value"], 35);
    assert_eq!(events[3]["active"], true);
    assert_eq!(events[7]["slot"], "5B");
    assert_eq!(events[9]["bank"], "amp-setups");
    assert_eq!(events[10]["outcome"], "stopped");
    drop(guard);
    let logged = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!logged.contains("Private"));
    assert!(!logged.contains("8-3"));
    let rows: Vec<Value> = logged
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let release = rows
        .iter()
        .find(|row| row["category"] == "checked_release")
        .unwrap();
    assert_eq!(release["success"], true);
    assert!(
        rows.iter()
            .any(|row| row["operation"] == release["operation"]
                && row["observation"]["request_kind"] == "PodxtStoredTone")
    );
}

fn global(field: Global, raw: u16) -> Vec<u8> {
    let [hi, lo] = raw.to_be_bytes();
    vec![
        0xf0,
        0,
        1,
        0x0c,
        3,
        0x57,
        field.id(),
        hi >> 4,
        hi & 15,
        lo >> 4,
        lo & 15,
        0xf7,
    ]
}

fn tuner_steps(sample: bool) -> Vec<Step> {
    use PodxtRequest::*;
    let mut steps = vec![
        wire(Identity, vec![bridge_reply()]),
        wire(TunerMode(true), vec![]),
        wire(
            QueryGlobal(Global::TunerNote),
            if sample {
                vec![global(Global::TunerNote, 5)]
            } else {
                vec![]
            },
        ),
    ];
    if sample {
        steps.push(wire(
            QueryGlobal(Global::TunerDeviation),
            vec![global(Global::TunerDeviation, 0xffec)],
        ));
    }
    steps.push(wire(TunerMode(false), vec![]));
    steps
}

#[test]
fn tuner_stop_sends_mode_off_before_releasing() {
    let fake = Fake {
        steps: tuner_steps(true),
        ..Fake::default()
    };
    let mut events = Vec::new();
    call(
        WorkbenchCommand::DeviceTuner,
        &["podxt", "--yes", "--unit", "podxt:8-2.1"],
        &fake,
        || Ok(inventory()),
        |unit, event| {
            if matches!(event, Event::Tuner { .. }) {
                fake.stop.set(true);
                assert!(event.render(unit, false, true)?.contains('▲'));
                assert!(event.render(unit, false, false)?.contains("-20 cents"));
            }
            assert_eq!(fake.released.get(), matches!(event, Event::Ended { .. }));
            events.push(record(unit, &event));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        events,
        [
            json!({"schema":1,"status":"ok","error":null,"unit":"podxt:8-2.1","event":"tuner","note":"E","cents":-20,"pitch_status":"Flat"}),
            json!({"schema":1,"status":"cancelled","error":"Device stream stopped.","unit":"podxt:8-2.1","event":"ended","outcome":"stopped"}),
        ]
    );
}

#[test]
fn physical_tuner_exit_reports_off_and_ends_after_checked_release() {
    use PodxtRequest::*;
    let fake = Fake {
        steps: vec![
            wire(Identity, vec![bridge_reply()]),
            wire(TunerMode(true), vec![]),
            wire(QueryGlobal(Global::TunerNote), vec![vec![0xb0, 69, 0]]),
        ],
        ..Fake::default()
    };
    let mut events = Vec::new();
    call(
        WorkbenchCommand::DeviceTuner,
        &["podxt", "--yes", "--unit", "podxt:8-2.1"],
        &fake,
        || Ok(inventory()),
        |_, event| {
            assert_eq!(fake.released.get(), matches!(event, Event::Ended { .. }));
            events.push(event);
            Ok(())
        },
    )
    .unwrap();
    assert!(matches!(
        events.as_slice(),
        [
            Event::TunerMode { active: false },
            Event::Ended {
                outcome: "completed"
            }
        ]
    ));
}

#[test]
fn tuner_disconnect_attempts_mode_off_and_preserves_release_failure() {
    let fake = Fake {
        steps: tuner_steps(false),
        disconnect_after: Some(3),
        release_failure: true,
        ..Fake::default()
    };
    let error = call(
        WorkbenchCommand::DeviceTuner,
        &["podxt", "--yes", "--unit", "podxt:8-2.1"],
        &fake,
        || Ok(inventory()),
        |unit, event| {
            assert!(fake.released.get());
            assert_eq!(record(unit, &event)["state"], "cleanup_failed");
            Ok(())
        },
    )
    .unwrap_err();
    assert!(error.contains("disconnected") && error.contains("Fake checked release failed"));
}

#[test]
fn follow_aborts_on_an_unsolicited_duplicate_instead_of_refreshing() {
    let fake = Fake {
        steps: vec![
            wire(PodxtRequest::Identity, vec![bridge_reply()]),
            wire(
                PodxtRequest::EditBuffer,
                vec![tone(b"Playing"), vec![0xc0, 17], tone(b"Late duplicate")],
            ),
        ],
        ..Fake::default()
    };
    let error = call(
        WorkbenchCommand::DeviceFollow,
        &["podxt", "--yes", "--unit", "podxt:8-2.1"],
        &fake,
        || Ok(inventory()),
        |_, _| Ok(()),
    )
    .unwrap_err();
    assert!(
        error.contains("unsolicited") || error.contains("duplicate"),
        "{error}"
    );
    assert!(error.contains("Reconnect the PODxt Live"));
    assert!(fake.released.get());
}

#[test]
fn consent_and_unique_unit_are_required_before_opening() {
    for (command, family) in [
        (WorkbenchCommand::DeviceFollow, "variax"),
        (WorkbenchCommand::DeviceFollow, "podxt"),
        (WorkbenchCommand::DeviceTuner, "podxt"),
    ] {
        let fake = Fake::default();
        let error = call(
            command,
            &[family],
            &fake,
            || panic!("no discovery without consent"),
            |_, _| panic!("no stream without consent"),
        )
        .unwrap_err();
        assert!(error.contains("--yes"));
        let error = call(
            command,
            &[family, "--yes"],
            &fake,
            || Ok(inventory()),
            |_, _| panic!("no stream without a selected unit"),
        )
        .unwrap_err();
        assert!(error.contains("--unit ID"));
        assert!(fake.opened.borrow().is_empty());
    }
    assert!(request(WorkbenchCommand::DeviceTuner, &["variax", "--yes"]).is_err());
    assert!(
        request(
            WorkbenchCommand::DeviceFollow,
            &["podxt", "--yes", "--confirm"]
        )
        .is_err()
    );
}

#[test]
fn closed_stdout_stops_follow_and_releases_the_link() {
    let fake = Fake {
        steps: variax_steps(vec![vec![0xb0, 7, 91]]),
        ..Fake::default()
    };
    let error = call(
        WorkbenchCommand::DeviceFollow,
        &["variax", "--yes", "--unit", "variax:8-3", "--json"],
        &fake,
        || Ok(inventory()),
        |unit, event| {
            assert!(matches!(event, Event::Volume { .. }));
            assert!(!fake.released.get());
            event.write(unit, true, false, &mut crate::cli_output::ClosedPipe)
        },
    )
    .unwrap_err();
    assert!(fake.released.get());
    assert!(error.is_broken_pipe(), "{error}");
}

#[test]
fn closed_stdout_switches_the_tuner_off_and_checks_release() {
    for (release_failure, tuner_off_failure) in [(false, false), (true, false), (false, true)] {
        let fake = Fake {
            steps: tuner_steps(true),
            release_failure,
            tuner_off_failure,
            ..Fake::default()
        };
        let error = call(
            WorkbenchCommand::DeviceTuner,
            &["podxt", "--yes", "--unit", "podxt:8-2.1", "--json"],
            &fake,
            || Ok(inventory()),
            |unit, event| {
                assert!(matches!(event, Event::Tuner { .. }));
                assert!(!fake.released.get());
                event.write(unit, true, false, &mut crate::cli_output::ClosedPipe)
            },
        )
        .unwrap_err();
        // The checked release callback also verifies the mode-off request was sent.
        assert!(fake.released.get());
        assert_eq!(
            error.is_broken_pipe(),
            !release_failure && !tuner_off_failure,
            "{error}"
        );
        if release_failure {
            assert!(error.contains("Fake checked release failed"), "{error}");
        }
        if tuner_off_failure {
            assert!(error.contains("Fake tuner off send failed"), "{error}");
        }
    }
}

#[test]
fn every_stream_event_matches_schema_one() {
    let events = [
        Event::Preset {
            bank: "Spank",
            slot: 1,
        },
        Event::Volume { value: 127 },
        Event::Tone { value: 32 },
        Event::TuningOverride { enabled: true },
        Event::Connected,
        Event::Disconnected,
        Event::DspOverload,
        Event::MidiQueueOverflow,
        Event::Clip,
        Event::Tap,
        Event::Channel { label: "1B".into() },
        Event::Controller {
            number: 12,
            value: 31,
        },
        Event::TunerMode { active: true },
        Event::Save {
            bank: "tones",
            slot: "1B".into(),
        },
        Event::SavedTone {
            bank: "tones",
            slot: "1B".into(),
            name: "Test tone".into(),
        },
        Event::CurrentTone {
            name: "Test tone".into(),
        },
        Event::Tuner {
            note: Some("E"),
            cents: Some(-3),
            status: "In tune",
        },
        Event::Tuner {
            note: None,
            cents: None,
            status: "No signal",
        },
        Event::Warning {
            detail: "Test warning".into(),
        },
        Event::Ended {
            outcome: "completed",
        },
        Event::Ended { outcome: "stopped" },
        Event::Ended {
            outcome: "disconnected",
        },
        Event::Error {
            state: State::CleanupFailed,
            detail: "Test failure".into(),
        },
    ];
    let actual = events
        .iter()
        .map(|event| {
            let line = event.render("fixture:8-2", true, false).unwrap();
            assert_eq!(line.lines().count(), 1);
            serde_json::from_str::<Value>(&line).unwrap()
        })
        .collect::<Vec<_>>();
    let expected = include_str!("../../../../tests/fixtures/cli-json/stream-v1.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn variax_follow_replays_only_the_settled_draft_before_publishing_the_slot() {
    use crate::{preset::PresetFile, variax_live_buffer::prepare_send};

    let folder = tempfile::tempdir().unwrap();
    let preferences = folder.path().join("editor-preferences.txt");
    let mut model = PresetFile::default_legacy_model().unwrap();
    model.rename("Wire draft").unwrap();
    let draft = prepare_send(Some(&preferences), &model, None).unwrap();
    let abandoned = variax::Preset::new(0, 2).unwrap();
    let settled = variax::Preset::new(0, 4).unwrap();
    let clean = variax::Preset::new(0, 3).unwrap();

    // Workbench encodes the full program as a count and reversed nibbles
    // per 24-bit word. No Program Change, readback or ACK is expected.
    let program = draft.program().unwrap();
    let mut expected = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x43, 4, 4, 4, 0, 0, 0];
    for word in program.bytes().as_chunks::<3>().0 {
        for byte in word.iter().rev() {
            expected.extend([byte & 0xf, byte >> 4]);
        }
    }
    expected.push(0xf7);
    assert_eq!(program.bytes().len() / 3, 0x444);

    let mut steps = variax_steps(
        [abandoned, clean, settled]
            .into_iter()
            .map(|preset| vec![0xc0, preset.program_number()])
            .collect(),
    );
    steps.splice(
        3..3,
        expected.chunks(256).map(|chunk| (chunk.to_vec(), vec![])),
    );
    let fake = Fake {
        steps,
        ..Fake::default()
    };
    let drafts = replay::Drafts::from([
        (
            replay::position(abandoned),
            prepare_send(Some(&preferences), &model, None).unwrap(),
        ),
        (replay::position(settled), draft),
    ]);
    let trace = Trace::begin(Endpoint::Variax);
    let mut selections = Vec::new();
    let result = fake
        .with_link(
            &(),
            inventory()[0].location.as_ref().unwrap(),
            ProductProfile::Variax600,
            &trace,
            |link| {
                Stream::Variax.on_link(
                    link,
                    &trace,
                    &drafts,
                    || fake.stopping(),
                    |event| {
                        if let Event::Preset { slot, .. } = event {
                            selections.push(slot);
                            if slot == settled.slot() + 1 {
                                fake.stop.set(true);
                            }
                        }
                    },
                )
            },
        )
        .unwrap();
    assert_eq!(result, "stopped");
    assert_eq!(selections, [clean.slot() + 1, settled.slot() + 1]);
    assert!(fake.released.get());
}

#[test]
fn variax_follow_requires_explicit_draft_consent_before_discovery() {
    let fake = Fake::default();
    let result = call(
        WorkbenchCommand::DeviceFollow,
        &[
            "variax",
            "--yes",
            "--draft",
            "draft.vwb",
            "--backup",
            "backup",
        ],
        &fake,
        || panic!("discovery before consent"),
        |_, _| panic!("device output before consent"),
    );
    assert!(result.unwrap_err().detail.contains("--confirm"));
    assert!(fake.opened.borrow().is_empty());
}
