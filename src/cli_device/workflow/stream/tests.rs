use super::*;
use crate::identity_stage::{bridge_reply, guitar_reply};
use line6_devices::{
    family::podxt::{Global, Location as Slot, PodxtRequest},
    session::{Path, Request as _, RouteClass},
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, time::Duration};

type Step = (Vec<u8>, Vec<Vec<u8>>);

#[derive(Default)]
struct Fake {
    steps: Vec<Step>,
    pod_route: Option<RouteClass>,
    opened: RefCell<Vec<(String, ProductProfile)>>,
    released: Cell<bool>,
    stop: Cell<bool>,
    disconnect_after: Option<usize>,
    release_failure: bool,
    tuner_off_failure: bool,
    library_follow_preset: Option<variax::Preset>,
    library_follow_program_changes: Vec<u8>,
    library_follow_tone_position: bool,
    stop_after_replay: bool,
    observed_program_changes: RefCell<Vec<u8>>,
    observed_program_change_elapsed: RefCell<Vec<Duration>>,
    writes_log: RefCell<Vec<Vec<u8>>>,
}

struct Script<'a> {
    fake: &'a Fake,
    path: Path,
    steps: VecDeque<Step>,
    packets: VecDeque<Vec<u8>>,
    writes: usize,
    now: Duration,
    session_ons: usize,
    replay_started: bool,
}

impl Link for Script<'_> {
    fn path(&self) -> Path {
        self.path
    }

    fn route_class(&self) -> RouteClass {
        if self.path == Path::PodxtMidi {
            self.fake.pod_route.unwrap_or(RouteClass::WindowsPodxtUsb)
        } else {
            RouteClass::Unspecified
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if let Some(preset) = self.fake.library_follow_preset {
            self.fake.writes_log.borrow_mut().push(bytes.to_vec());
            if self.fake.stop_after_replay {
                self.replay_started |= bytes.get(6) == Some(&0x43);
                if self.replay_started && bytes.last() == Some(&0xf7) {
                    self.fake.stop.set(true);
                }
            }
            let packets = if bytes == variax::VariaxRequest::Identity.bytes() {
                vec![guitar_reply()]
            } else if bytes == variax::VariaxRequest::Metadata1.bytes() {
                vec![metadata_reply(0)]
            } else if bytes == variax::VariaxRequest::Metadata2.bytes() {
                vec![metadata_reply(1)]
            } else if bytes == [0x6d] {
                vec![bank_name_reply()]
            } else if bytes == variax::VariaxRequest::SessionOn.bytes() {
                self.session_ons += 1;
                if self.session_ons == 1 {
                    let mut updates = Vec::new();
                    if self.fake.library_follow_tone_position {
                        updates.push(vec![0xb0, 79, 30]);
                    }
                    if self.fake.library_follow_program_changes.is_empty() {
                        updates.push(vec![0xc0, preset.program_number()]);
                    } else {
                        updates.extend(
                            self.fake
                                .library_follow_program_changes
                                .iter()
                                .map(|program| vec![0xc0, *program]),
                        );
                    }
                    updates
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            self.packets.extend(packets);
            self.writes += 1;
            return Ok(());
        }
        if bytes == variax::VariaxRequest::Identity.bytes()
            && self
                .steps
                .front()
                .is_some_and(|(expected, _)| expected != bytes)
        {
            self.packets.push_back(guitar_reply());
            return Ok(());
        }
        let (expected, packets) = self.steps.pop_front().expect("unexpected device request");
        assert_eq!(bytes, expected);
        self.fake.writes_log.borrow_mut().push(bytes.to_vec());
        self.packets.extend(packets);
        self.writes += 1;
        if self.fake.tuner_off_failure && bytes == PodxtRequest::TunerMode(false).bytes() {
            return Err("Fake tuner off send failed.".into());
        }
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.fake.library_follow_preset.is_some() {
            if let Some(packet) = self.packets.pop_front() {
                if packet.first().is_some_and(|status| status & 0xf0 == 0xc0)
                    && let Some(program) = packet.get(1)
                {
                    self.fake
                        .observed_program_changes
                        .borrow_mut()
                        .push(*program);
                    self.fake
                        .observed_program_change_elapsed
                        .borrow_mut()
                        .push(self.now);
                }
                return Ok(Some(packet));
            }
            self.now += wait;
            assert!(
                self.now < Duration::from_secs(120),
                "fixture failed to stop"
            );
            return Ok(None);
        }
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

fn metadata_reply(block: usize) -> Vec<u8> {
    let mut raw = [0u8; 96];
    if block == 0 {
        raw[..13].copy_from_slice(b"Factory model");
    }
    let mut reply = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x3c];
    for word in raw.as_chunks::<3>().0 {
        let value = u32::from_be_bytes([0, word[0], word[1], word[2]]);
        reply.extend((0..6).map(|index| ((value >> (index * 4)) & 15) as u8));
    }
    reply.push(0xf7);
    reply
}

fn bank_name_reply() -> Vec<u8> {
    let mut reply = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x6d];
    reply.extend_from_slice(b"Factory bank      ");
    reply.push(0xf7);
    reply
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
                session_ons: 0,
                replay_started: false,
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
        Event::BaselineProgress {
            read: 12,
            total: 60,
        },
        Event::StartupSelection {
            bank_match: "unique",
            matches: Some(1),
            bank: Some(2),
            slot: Some(3),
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
#[cfg_attr(
    all(feature = "portable-math", not(feature = "pinned-math")),
    ignore = "Rendered Variax replay requires pinned-glibc-corpus-v1 or host-std-v1"
)]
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
    let mut drafts = replay::Drafts::from_sends(
        [
            (
                replay::position(abandoned),
                prepare_send(Some(&preferences), &model, None).unwrap(),
            ),
            (replay::position(settled), draft),
        ]
        .into(),
    );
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
                    &mut drafts,
                    || fake.stopping(),
                    |event| {
                        if let Event::Preset { slot, .. } = event {
                            selections.push(slot);
                            if slot == settled.slot() + 1 {
                                fake.stop.set(true);
                            }
                        }
                    },
                    FollowDecisions {
                        podxt_drafts: &podxt_draft::Drafts::new(),
                        proceed: || true,
                        choose_unsaved: || Err("unexpected unsaved prompt".into()),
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
#[cfg_attr(
    all(feature = "portable-math", not(feature = "pinned-math")),
    ignore = "Rendered Variax replay requires pinned-glibc-corpus-v1 or host-std-v1"
)]
fn variax_follow_without_backup_downloads_library_before_draft_replay() {
    use crate::{bundle::BundleFile, document::EditorDocument, variax_live_buffer::prepare_send};
    use line6_devices::family::variax::{BankName, PresetMetadata, backup::LoadedVariax};

    let folder = tempfile::tempdir().unwrap();
    let preferences = folder.path().join("editor-preferences.txt");
    let draft_path = folder.path().join("draft.vwb");
    let mut raw = [0u8; 192];
    raw[..13].copy_from_slice(b"Factory model");
    let metadata = PresetMetadata::from_bytes(raw).unwrap();
    let baseline = BundleFile::from_editor_variax(
        &LoadedVariax {
            original: None,
            presets: variax::Preset::all()
                .map(|preset| (preset, metadata.clone()))
                .collect(),
            bank_names: (0..12)
                .map(|bank| {
                    (
                        bank,
                        BankName {
                            name: format!("Factory {bank}"),
                            reply: bank_name_reply(),
                        },
                    )
                })
                .collect(),
        },
        "",
    )
    .unwrap();
    let target = variax::Preset::new(0, 4).unwrap();
    let mut document = EditorDocument::from_bundle(baseline, draft_path.clone()).unwrap();
    document.select(0, 4).unwrap();
    document
        .apply(|model| model.rename("Edited draft slot"))
        .unwrap();
    std::fs::write(&draft_path, document.as_bytes()).unwrap();
    let expected_draft = prepare_send(Some(&preferences), document.preset(), None).unwrap();
    document.select(0, 3).unwrap();
    let request = request(
        WorkbenchCommand::DeviceFollow,
        &[
            "variax",
            "--yes",
            "--draft",
            draft_path.to_str().unwrap(),
            "--confirm",
            "--skip-startup-backup",
        ],
    )
    .unwrap();
    let mut drafts = replay::prepare(&request, Some(&preferences)).unwrap();
    assert!(drafts.needs_baseline_download());

    let fake = Fake {
        library_follow_preset: Some(target),
        ..Fake::default()
    };
    let log_folder = folder.path().join("logs");
    let (session_log, session_guard) = crate::session_log::SessionLog::open_lossless_for_test(
        Some(log_folder),
        crate::session_log::Severity::Trace,
    );
    let trace = Trace::with_log(&session_log, Endpoint::Workbench);
    let baseline_progress = Cell::new(0);
    let startup_reported = Cell::new(false);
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
                    &mut drafts,
                    || fake.stopping(),
                    |event| {
                        if let Event::BaselineProgress { read, total: 60 } = event {
                            baseline_progress.set(read);
                        }
                        if matches!(event, Event::StartupSelection { .. }) {
                            startup_reported.set(true);
                        }
                        if matches!(event, Event::Preset { slot, .. } if slot == target.slot() + 1)
                        {
                            fake.stop.set(true);
                        }
                    },
                    FollowDecisions {
                        podxt_drafts: &podxt_draft::Drafts::new(),
                        proceed: || {
                            let writes = fake.writes_log.borrow();
                            assert_eq!(
                                writes.as_slice(),
                                [variax::VariaxRequest::Identity.bytes()]
                            );
                            assert!(!fake.released.get());
                            true
                        },
                        choose_unsaved: || Err("unexpected unsaved prompt".into()),
                    },
                )
            },
        )
        .unwrap();
    assert_eq!(result, "stopped");
    assert!(fake.released.get());
    assert!(!drafts.needs_baseline_download());
    assert_eq!(baseline_progress.get(), 60);
    assert!(startup_reported.get());
    drop(session_guard);

    let log_text = std::fs::read_to_string(session_log.status().path.unwrap()).unwrap();
    assert!(log_text.contains("variax_startup_selection"));
    let log_rows: Vec<Value> = log_text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &Value| row["category"] == "ui")
        .collect();
    assert!(
        log_rows.iter().any(|row| {
            row["action"]["id"] == "selection"
                && row["action"]["old"] == json!({"bank": 0, "slot": 0})
                && row["action"]["new"] == json!({"bank": 0, "slot": 4})
        }),
        "{log_rows:?}"
    );

    let writes = fake.writes_log.borrow();
    assert_eq!(
        writes
            .iter()
            .filter(|bytes| **bytes == variax::VariaxRequest::Metadata1.bytes())
            .count(),
        61
    );
    assert_eq!(
        writes
            .iter()
            .filter(|bytes| bytes.as_slice() == [0x6d])
            .count(),
        13
    );
    let program = expected_draft.program().unwrap();
    let mut replay = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x43, 4, 4, 4, 0, 0, 0];
    for word in program.bytes().as_chunks::<3>().0 {
        for byte in word.iter().rev() {
            replay.extend([byte & 0xf, byte >> 4]);
        }
    }
    replay.push(0xf7);
    let first_replay_chunk = replay.chunks(256).next().unwrap();
    let replay_at = writes
        .iter()
        .position(|bytes| bytes.as_slice() == first_replay_chunk)
        .expect("the edited draft replay follows the library download");
    let final_library_slot = writes
        .iter()
        .rposition(|bytes| bytes.len() == 2 && bytes[0] == 0xc0)
        .unwrap();
    assert!(replay_at > final_library_slot);
}

#[test]
#[cfg_attr(
    all(feature = "portable-math", not(feature = "pinned-math")),
    ignore = "Rendered Variax replay requires pinned-glibc-corpus-v1 or host-std-v1"
)]
fn variax_standalone_follow_prompts_for_both_destination_sync_states() {
    use crate::{document::EditorDocument, preset::PresetFile, variax_live_buffer::prepare_send};

    // #469: AskSave depends on the standalone file, not the target's sync state.
    let folder = tempfile::tempdir().unwrap();
    let preferences = folder.path().join("editor-preferences.txt");
    let target = variax::Preset::new(4, 2).unwrap();
    let previous = Some((0, 0));
    let mut destination = PresetFile::default_legacy_model().unwrap();
    destination.rename("Destination draft").unwrap();

    for unsent in [false, true] {
        for choice in [FollowUnsavedChoice::Discard, FollowUnsavedChoice::Cancel] {
            let mut document = EditorDocument::from_preset(
                PresetFile::default_legacy_model().unwrap(),
                folder.path().join("retained.vwm"),
            );
            document
                .apply(|preset| preset.rename("Retained model"))
                .unwrap();
            let cancelled = choice == FollowUnsavedChoice::Cancel;
            let expected = if cancelled {
                Some(document.preset())
            } else {
                unsent.then_some(&destination)
            };
            let mut steps = variax_steps(vec![vec![0xc0, target.program_number()]]);
            if let Some(expected) = expected {
                let send = prepare_send(Some(&preferences), expected, None).unwrap();
                let program = send.program().unwrap();
                let mut frame = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x43, 4, 4, 4, 0, 0, 0];
                for word in program.bytes().as_chunks::<3>().0 {
                    for byte in word.iter().rev() {
                        frame.extend([byte & 0xf, byte >> 4]);
                    }
                }
                frame.push(0xf7);
                steps.splice(
                    3..3,
                    frame.chunks(256).map(|chunk| (chunk.to_vec(), vec![])),
                );
            }
            let fake = Fake {
                steps,
                ..Fake::default()
            };
            let mut drafts = replay::Drafts::from_standalone(document, Some(preferences.clone()));
            drafts.set_selected_position(previous);
            if unsent {
                drafts.use_prepared_slot(
                    replay::position(target),
                    prepare_send(Some(&preferences), &destination, None).unwrap(),
                );
            }
            let trace = Trace::begin(Endpoint::Workbench);
            let mut presets = Vec::new();
            let prompts = Cell::new(0);
            let cancelled_buffer_has_sent = || {
                cancelled
                    && prompts.get() > 0
                    && fake.writes_log.borrow().len() == fake.steps.len() - 2
            };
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
                            &mut drafts,
                            || fake.stopping() || cancelled_buffer_has_sent(),
                            |event| {
                                if let Event::Preset { bank, slot } = event {
                                    presets.push((bank, slot));
                                    fake.stop.set(true);
                                }
                            },
                            FollowDecisions {
                                podxt_drafts: &podxt_draft::Drafts::new(),
                                proceed: || true,
                                choose_unsaved: || {
                                    prompts.set(prompts.get() + 1);
                                    Ok(choice)
                                },
                            },
                        )
                    },
                )
                .unwrap();
            assert_eq!(result, "stopped");
            assert_eq!(prompts.get(), 1);
            assert_eq!(drafts.is_standalone(), cancelled);
            assert_eq!(drafts.needs_save(), cancelled);
            assert_eq!(
                drafts.selected_position(),
                if cancelled {
                    previous
                } else {
                    Some(replay::position(target))
                }
            );
            if cancelled {
                assert!(presets.is_empty());
            } else {
                assert_eq!(presets, [(target.bank_name(), target.slot() + 1)]);
            }
            assert!(fake.released.get());
        }
    }
}

#[test]
#[cfg_attr(
    all(feature = "portable-math", not(feature = "pinned-math")),
    ignore = "Rendered Variax replay requires pinned-glibc-corpus-v1 or host-std-v1"
)]
fn dirty_standalone_cancel_keeps_selection_replays_buffer_and_logs_cancelled() {
    use crate::{document::EditorDocument, preset::PresetFile, variax_live_buffer::prepare_send};

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("standalone.vwm");
    let preferences = folder.path().join("editor-preferences.txt");
    let mut document = EditorDocument::from_preset(
        PresetFile::parse(
            include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm").to_vec(),
        )
        .unwrap(),
        path,
    );
    document
        .apply(|model| model.rename("Unsaved model"))
        .unwrap();
    let previous = Some((0, 0));
    let expected = prepare_send(Some(&preferences), document.preset(), None).unwrap();
    let mut drafts = replay::Drafts::from_standalone(document, Some(preferences));
    drafts.set_selected_position(previous);
    let target = variax::Preset::new(0, 4).unwrap();
    let intermediate = variax::Preset::new(0, 3).unwrap();
    let fake = Fake {
        library_follow_preset: Some(target),
        library_follow_program_changes: vec![
            intermediate.program_number(),
            target.program_number(),
        ],
        stop_after_replay: true,
        ..Fake::default()
    };
    let (session_log, guard) = crate::session_log::SessionLog::open_lossless_for_test(
        Some(folder.path().join("logs")),
        crate::session_log::Severity::Trace,
    );
    let trace = Trace::with_log(&session_log, Endpoint::Workbench);
    let mut presets = Vec::new();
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
                    &mut drafts,
                    || fake.stopping(),
                    |event| {
                        if let Event::Preset { bank, slot } = event {
                            presets.push((bank, slot));
                        }
                    },
                    FollowDecisions {
                        podxt_drafts: &podxt_draft::Drafts::new(),
                        proceed: || true,
                        choose_unsaved: || Ok(FollowUnsavedChoice::Cancel),
                    },
                )
            },
        )
        .unwrap();
    assert_eq!(result, "stopped");
    assert!(fake.released.get());
    assert_eq!(
        fake.observed_program_changes.borrow().as_slice(),
        [intermediate.program_number(), target.program_number()]
    );
    let selection_times = fake.observed_program_change_elapsed.borrow();
    assert_eq!(selection_times.len(), 2);
    assert!(
        selection_times
            .iter()
            .all(|elapsed| *elapsed < crate::variax_live_buffer::FOLLOW_DRAFT_SETTLE),
        "B and C arrive before the settle interval advances: {selection_times:?}"
    );
    assert!(drafts.is_standalone());
    assert!(drafts.needs_save());
    assert_eq!(drafts.selected_position(), previous);
    assert!(
        presets
            .iter()
            .all(|selection| *selection != (target.bank_name(), target.slot() + 1))
    );

    let writes = fake.writes_log.borrow();
    let program = expected.program().unwrap();
    let mut replay_frame = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x43, 4, 4, 4, 0, 0, 0];
    for word in program.bytes().as_chunks::<3>().0 {
        for byte in word.iter().rev() {
            replay_frame.extend([byte & 0xf, byte >> 4]);
        }
    }
    replay_frame.push(0xf7);
    let replay_chunks: Vec<_> = replay_frame.chunks(256).collect();
    assert!(
        replay_chunks
            .iter()
            .all(|chunk| writes.iter().any(|write| write.as_slice() == *chunk))
    );
    drop(guard);

    let log_text = std::fs::read_to_string(session_log.status().path.unwrap()).unwrap();
    let log_rows: Vec<Value> = log_text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &Value| row["category"] == "ui")
        .collect();
    let selection_rows: Vec<_> = log_rows
        .iter()
        .filter(|row| row["action"]["id"] == "selection")
        .collect();
    assert_eq!(selection_rows.len(), 1, "{selection_rows:?}");
    assert_eq!(selection_rows[0]["disposition"], "cancelled");
    let expected_old = json!({"bank": 0, "slot": 0});
    assert_eq!(selection_rows[0]["action"]["old"], expected_old);
    assert_eq!(
        selection_rows[0]["action"]["new"],
        json!({"bank": 0, "slot": 4})
    );
    assert!(
        selection_rows
            .iter()
            .all(|row| row["disposition"] != "accepted" && row["disposition"] != "applied")
    );
}

#[test]
fn ctrl_c_during_unsaved_prompt_cancels_stream_and_checks_release() {
    use crate::{document::EditorDocument, preset::PresetFile};

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("standalone.vwm");
    let mut document = EditorDocument::from_preset(
        PresetFile::parse(
            include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm").to_vec(),
        )
        .unwrap(),
        path,
    );
    document
        .apply(|model| model.rename("Unsaved model"))
        .unwrap();
    let target = variax::Preset::new(0, 4).unwrap();
    let mut drafts = replay::Drafts::from_standalone(
        document,
        Some(folder.path().join("editor-preferences.txt")),
    );
    let fake = Fake {
        library_follow_preset: Some(target),
        ..Fake::default()
    };
    let trace = Trace::begin(Endpoint::Workbench);
    let mut presets = Vec::new();
    let supplied_partial = Cell::new(false);
    let result = fake.with_link(
        &(),
        inventory()[0].location.as_ref().unwrap(),
        ProductProfile::Variax600,
        &trace,
        |link| {
            Stream::Variax.on_link(
                link,
                &trace,
                &mut drafts,
                || fake.stopping(),
                |event| {
                    if let Event::Preset { bank, slot } = event {
                        presets.push((bank, slot));
                    }
                },
                FollowDecisions {
                    podxt_drafts: &podxt_draft::Drafts::new(),
                    proceed: || true,
                    choose_unsaved: || {
                        let line = read_cancellable_prompt_line(
                            || fake.stopping(),
                            || {
                                if supplied_partial.get() {
                                    // The next timed poll observes SIGINT after a partial line.
                                    fake.stop.set(true);
                                    Ok(false)
                                } else {
                                    Ok(true)
                                }
                            },
                            || {
                                assert!(!supplied_partial.replace(true));
                                Ok(Some(b"dis".to_vec()))
                            },
                        )?;
                        Ok(if line == "save" {
                            FollowUnsavedChoice::Save
                        } else {
                            FollowUnsavedChoice::Cancel
                        })
                    },
                },
            )
        },
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.state, State::Cancelled);
    assert!(fake.released.get());
    assert!(
        presets.is_empty(),
        "stopped Follow must not publish the slot"
    );
    assert!(
        fake.writes_log
            .borrow()
            .iter()
            .all(|bytes| bytes.get(6) != Some(&0x43))
    );
}

#[test]
#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
fn follow_startup_skip_and_unsaved_choice_run_together() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("standalone.vwm");
    std::fs::write(
        &path,
        include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm"),
    )
    .unwrap();
    let target = variax::Preset::new(0, 4).unwrap();
    let fake = Fake {
        library_follow_preset: Some(target),
        library_follow_tone_position: true,
        stop_after_replay: true,
        ..Fake::default()
    };
    let request = request(
        WorkbenchCommand::DeviceFollow,
        &[
            "variax",
            "--yes",
            "--unit",
            "variax:8-2.1",
            "--draft",
            path.to_str().unwrap(),
            "--confirm",
            "--if-unsaved",
            "cancel",
            "--skip-startup-backup",
        ],
    )
    .unwrap();
    assert_eq!(request.unit.as_deref(), Some("variax:8-2.1"));
    assert_eq!(request.family, Some(DeviceFamily::VariaxWorkbench));
    let trace = Trace::begin(Endpoint::Workbench);
    let mut selected = Vec::new();
    crate::cli_device::startup_backup::run_stream(
        &request,
        &trace,
        || Ok(inventory()),
        &fake,
        Some(folder.path()),
        |_| panic!("the explicit startup-backup skip must not ask again"),
        |_, event| {
            if let Event::Preset { bank, slot } = event {
                selected.push((bank, slot));
            }
            Ok(())
        },
    )
    .unwrap();

    assert!(crate::startup_backup_decided(folder.path(), "variax"));
    assert!(fake.released.get(), "the checked link must be released");
    assert!(
        selected
            .iter()
            .all(|selection| *selection != (target.bank_name(), target.slot() + 1)),
        "Cancel retains the standalone selection while Follow continues"
    );
    assert!(fake.writes_log.borrow().iter().any(|bytes| {
        bytes
            .windows(7)
            .any(|window| window == [0xf0, 0, 1, 0x0c, 7, 0, 0x43])
    }));
}

#[test]
fn clean_standalone_follow_restores_library_without_prompt() {
    use crate::{document::EditorDocument, preset::PresetFile};

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("clean.vwm");
    let document = EditorDocument::from_preset(
        PresetFile::parse(
            include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm").to_vec(),
        )
        .unwrap(),
        path,
    );
    let target = variax::Preset::new(0, 4).unwrap();
    let mut drafts = replay::Drafts::from_standalone(document, None);
    let fake = Fake {
        library_follow_preset: Some(target),
        ..Fake::default()
    };
    let trace = Trace::begin(Endpoint::Workbench);
    let mut presets = Vec::new();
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
                    &mut drafts,
                    || fake.stopping(),
                    |event| {
                        if let Event::Preset { bank, slot } = event {
                            presets.push((bank, slot));
                            fake.stop.set(true);
                        }
                    },
                    FollowDecisions {
                        podxt_drafts: &podxt_draft::Drafts::new(),
                        proceed: || true,
                        choose_unsaved: || panic!("clean standalone model must not prompt"),
                    },
                )
            },
        )
        .unwrap();
    assert_eq!(result, "stopped");
    assert!(fake.released.get());
    assert!(!drafts.is_standalone());
    assert!(presets.contains(&(target.bank_name(), target.slot() + 1)));
}

#[test]
fn variax_follow_requires_explicit_draft_consent_before_discovery() {
    let fake = Fake::default();
    let result = call(
        WorkbenchCommand::DeviceFollow,
        &["variax", "--yes", "--draft", "draft.vwb"],
        &fake,
        || panic!("discovery before consent"),
        |_, _| panic!("device output before consent"),
    );
    assert!(result.unwrap_err().detail.contains("--confirm"));
    assert!(fake.opened.borrow().is_empty());
}

#[test]
fn podxt_follow_replays_the_addressed_draft_without_echoing_a_clean_channel() {
    for route in [
        RouteClass::LinuxPodxtRawMidi,
        RouteClass::MacPodxtInterrupt,
        RouteClass::WindowsPodxtUsb,
    ] {
        check_podxt_draft_follow(route, false);
    }
}

#[test]
fn podxt_draft_follow_reports_checked_release_failure() {
    check_podxt_draft_follow(RouteClass::LinuxPodxtRawMidi, true);
}

fn check_podxt_draft_follow(route: RouteClass, release_failure: bool) {
    // #517: a supplied draft changes only its addressed physical selection.
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("private-draft.l6t");
    let dump = podxt::EditBuffer::parse(tone(b"Private draft")).unwrap();
    let draft = crate::pod_preset::podxt_tone_from_dump(&dump, podxt::BankKind::Tones).unwrap();
    draft.save_copy(&path).unwrap();
    let payload = podxt::TonePayload::from_bytes(draft.to_podxt_payload().unwrap()).unwrap();
    let request = request(
        WorkbenchCommand::DeviceFollow,
        &[
            "podxt",
            "--yes",
            "--unit",
            "podxt:8-3",
            "--draft",
            path.to_str().unwrap(),
            "--draft-channel",
            "5B",
            "--confirm",
        ],
    )
    .unwrap();
    let frame = payload.edit_dump().raw;
    let fake = Fake {
        pod_route: Some(route),
        release_failure,
        steps: vec![
            wire(PodxtRequest::Identity, vec![bridge_reply()]),
            wire(
                PodxtRequest::EditBuffer,
                vec![tone(b"Private current"), vec![0xc0, 18, 0xc0, 17]],
            ),
            (frame.clone(), vec![]),
        ],
        ..Fake::default()
    };
    let (log, guard) = crate::session_log::SessionLog::open_lossless_for_test(
        Some(folder.path().into()),
        crate::session_log::Severity::Trace,
    );
    let mut labels = Vec::new();
    let result = run(
        &request,
        &Trace::with_log(&log, Endpoint::Podxt),
        || Ok(inventory()),
        &fake,
        |_, event| {
            match event {
                Event::Channel { label } => {
                    let writes = fake.writes_log.borrow();
                    if label == "5B" {
                        assert_eq!(writes.last(), Some(&frame));
                    } else {
                        assert_eq!(writes.len(), 2);
                    }
                    labels.push(label);
                }
                Event::CurrentTone { name } if name == "Private draft" => fake.stop.set(true),
                _ => {}
            }
            Ok(())
        },
    );
    if release_failure {
        assert!(
            result
                .unwrap_err()
                .detail
                .contains("Fake checked release failed")
        );
    } else {
        result.unwrap();
    }
    assert_eq!(labels, ["5C", "5B"]);
    assert!(fake.released.get());
    drop(guard);
    let contents = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!contents.contains("Private"));
    assert!(!contents.contains("private-draft.l6t"));
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let release = rows
        .iter()
        .find(|row| row["category"] == "checked_release")
        .unwrap();
    assert_eq!(release["success"], !release_failure);
    for disposition in ["accepted", "applied"] {
        assert!(
            rows.iter()
                .any(|row| row["operation"] == release["operation"]
                    && row["podxt_action"] == "replay_session_draft"
                    && row["disposition"] == disposition
                    && row["action"]["input"] == "cli")
        );
    }
}

#[test]
fn podxt_draft_follow_needs_confirmation_and_honors_stop_before_replay() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("draft.l6t");
    let args = [
        "podxt",
        "--yes",
        "--draft",
        path.to_str().unwrap(),
        "--draft-channel",
        "5B",
        "--unit",
        "podxt:8-3",
    ];
    let unconfirmed = request(WorkbenchCommand::DeviceFollow, &args).unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let error = run(
        &unconfirmed,
        &trace,
        || panic!("draft Follow entered discovery without --confirm"),
        &Fake::default(),
        |_, _| Ok(()),
    )
    .unwrap_err();
    assert!(error.detail.contains("--confirm"));

    let dump = podxt::EditBuffer::parse(tone(b"Private draft")).unwrap();
    crate::pod_preset::podxt_tone_from_dump(&dump, podxt::BankKind::Tones)
        .unwrap()
        .save_copy(&path)
        .unwrap();
    let request = request(
        WorkbenchCommand::DeviceFollow,
        &[args.as_slice(), &["--confirm"]].concat(),
    )
    .unwrap();
    let fake = Fake {
        steps: vec![
            wire(PodxtRequest::Identity, vec![bridge_reply()]),
            wire(
                PodxtRequest::EditBuffer,
                vec![tone(b"Private current"), vec![0xc0, 17]],
            ),
        ],
        ..Fake::default()
    };
    run(
        &request,
        &trace,
        || Ok(inventory()),
        &fake,
        |_, event| {
            match event {
                Event::CurrentTone { .. } => fake.stop.set(true),
                Event::Channel { .. } => panic!("cancelled selection was published"),
                _ => {}
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(fake.released.get());
}
