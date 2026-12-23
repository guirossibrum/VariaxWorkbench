use super::*;
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

fn export(log: &SessionLog, destination: &Path) -> std::io::Result<()> {
    log.export_current(destination.into())?
        .recv_timeout(Duration::from_secs(5))
        .expect("log worker responds")
}

#[test]
fn profiles_include_named_owner_on_optimized_builds() {
    use profile::default_level;
    assert_eq!(default_level(Some("owner"), true), Severity::Trace);
    assert_eq!(default_level(Some("development"), false), Severity::Trace);
    assert_eq!(default_level(None, false), Severity::Trace);
    assert_eq!(default_level(None, true), Severity::Error);
    assert_eq!(default_level(Some("v1"), false), Severity::Error);
    assert_eq!(default_level(Some("unrecognized"), false), Severity::Error);
    assert_eq!(Severity::Trace.label(), "TRACE",);
}

#[test]
fn presence_logging_summarizes_idle_checks_and_keeps_retry_details() {
    use line6_devices::{
        family::variax,
        gate::{GatePolicy, Operation as GateOperation},
        session::{Boundary, Link, Path, Quiet, RouteClass, Session, Stage, observe_boundary},
    };
    struct Policy;
    impl GatePolicy for Policy {
        fn allows(&self, operation: GateOperation) -> bool {
            operation == GateOperation::VariaxIdentity
        }
    }
    struct RetryWire {
        now: Duration,
        requests: usize,
        reply: Option<Vec<u8>>,
        reply_on: Option<usize>,
    }
    impl Link for RetryWire {
        fn path(&self) -> Path {
            Path::VariaxViaPodxt
        }
        fn route_class(&self) -> RouteClass {
            RouteClass::MacVariaxViaPodxtUsb
        }
        fn elapsed(&self) -> Duration {
            self.now
        }
        fn pause(&mut self, duration: Duration) {
            self.now += duration;
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            assert_eq!(bytes, line6_devices::identity::REQUEST);
            self.requests += 1;
            if self.reply_on == Some(self.requests) {
                self.reply = Some(crate::identity_stage::guitar_reply());
            }
            Ok(())
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            self.now += wait;
            Ok(self.reply.take())
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
    let trace = Operation::with_log(&log, Endpoint::Variax);
    let route = ConnectionRoute::MacVariaxViaPodxtUsb;
    let mut presence = PresenceLogger::default();
    for n in 0..=120 {
        assert!(
            presence
                .check(
                    &trace,
                    route,
                    Duration::from_millis(n * 500),
                    || false,
                    || {
                        observe_boundary(
                            RouteClass::MacVariaxViaPodxtUsb,
                            Stage::Boundary(Boundary::UsbClaim),
                            || Ok::<_, String>(()),
                        )?;
                        Ok(true)
                    }
                )
                .unwrap()
        );
    }
    let mut wire = RetryWire {
        now: Duration::ZERO,
        requests: 0,
        reply: None,
        reply_on: Some(2),
    };
    let mut quiet = Quiet;
    let mut session = Session::new(&mut wire, &Policy, &mut quiet);
    let mut connected = false;
    assert!(
        presence
            .check(
                &trace,
                route,
                Duration::from_millis(60_500),
                || false,
                || {
                    variax::check_follow_presence(&mut session, || false, |_| {}, &mut connected)
                }
            )
            .unwrap()
    );
    assert_eq!(wire.requests, 2);
    let mut wire = RetryWire {
        now: Duration::ZERO,
        requests: 0,
        reply: None,
        reply_on: None,
    };
    let mut session = Session::new(&mut wire, &Policy, &mut quiet);
    let mut disconnected = false;
    assert!(
        !presence
            .check(
                &trace,
                route,
                Duration::from_millis(61_000),
                || false,
                || {
                    variax::check_follow_presence(
                        &mut session,
                        || false,
                        |update| disconnected |= update == variax::FollowUpdate::Disconnected,
                        &mut connected,
                    )
                }
            )
            .unwrap()
    );
    assert!(disconnected);
    assert_eq!(wire.requests, 2);
    drop(guard);
    let rows: Vec<Value> = fs::read_to_string(log.status().path.unwrap())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let summaries: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "presence_summary")
        .collect();
    assert_eq!(summaries.len(), 1, "{rows:?}");
    assert_eq!(summaries[0]["checks"], 121);
    assert_eq!(summaries[0]["elapsed_ms"], 60_000);
    let timed: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "timed_check")
        .collect();
    assert_eq!(
        timed.len(),
        5,
        "one state change plus the retry and failure start/result"
    );
    assert!(
        rows.iter()
            .any(|row| row["category"] == "transport"
                && row["observation"]["variax"]["retry"] == true),
        "retry details must remain visible: {rows:?}"
    );
    assert!(
        timed.iter().any(|row| row["outcome"] == "unverified"),
        "disconnect must remain visible"
    );
    assert!(
        !rows
            .iter()
            .any(|row| row["observation"]["boundary"] == "UsbClaim"),
        "successful idle detail must be suppressed"
    );
}

#[test]
fn filtering_and_atomic_export_keep_structured_failure_and_preserve_existing_file() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("logs");
    let (log, guard) = SessionLog::open(Some(folder.clone()), Severity::Error);
    let op = Operation::with_log(&log, Endpoint::Hd500x);
    op.ui(Control::HdOpenFile, UiAction::Button, Disposition::Applied);
    op.finished(true);
    log.record(
        Severity::Warn,
        Endpoint::Hd500x,
        None,
        None,
        Event::SessionStarted,
    );
    op.finished(false);
    log.gui_startup_failed();
    let copy = temp.path().join("export.jsonl");
    export(&log, &copy).unwrap();
    let status = log.status();
    assert_eq!(status.level, Severity::Error);
    assert_eq!(status.folder.as_deref(), Some(folder.as_path()));
    assert_eq!(status.state, SinkState::Recording);
    let current = status.path.unwrap();
    assert!(current.starts_with(&folder));
    let contents = fs::read_to_string(&copy).unwrap();
    assert_eq!(contents, fs::read_to_string(&current).unwrap());
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["severity"], "ERROR");
    assert_eq!(rows[0]["operation"], json!(op.id()));
    assert_eq!(rows[1]["severity"], "CRITICAL");
    assert_eq!(rows[1]["category"], "gui_startup_failed");
    for row in rows {
        assert!(row["unix_ms"].as_u64().unwrap() > 0);
        assert!(!row["build"].as_str().unwrap().is_empty());
        assert!(!row["revision"].as_str().unwrap().is_empty());
    }
    assert_eq!(
        export(&log, &copy).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(contents, fs::read_to_string(copy).unwrap());
    drop(guard);
    assert_eq!(log.status().state, SinkState::Closed);
}

#[test]
fn unavailable_log_folder_does_not_prevent_operation_events_from_returning() {
    let temp = tempfile::tempdir().unwrap();
    let obstacle = temp.path().join("regular-file");
    fs::write(&obstacle, "untouched").unwrap();
    let (log, guard) = SessionLog::open(Some(obstacle.join("logs")), Severity::Trace);
    let op = Operation::with_log(&log, Endpoint::Variax);
    op.finished(false);
    drop(guard);
    let status = log.status();
    assert_eq!(status.state, SinkState::Unavailable);
    assert!(status.path.is_none());
    assert!(log.export_current(temp.path().join("copy")).is_err());
    assert_eq!(fs::read_to_string(obstacle).unwrap(), "untouched");
}

#[test]
fn recall_facts_accept_only_bounded_control_differences() {
    let temp = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
    let op = Operation::with_log(&log, Endpoint::Podxt);
    let source = PodxtChannel::new(4);
    let target = PodxtChannel::new(7).unwrap();
    let cc = ControlDifference::cc(13, 50, 51, CcClass::Named).unwrap();
    let opaque = ControlDifference::opaque_bits(23, 4).unwrap();
    assert!(PodxtChannel::new(128).is_none());
    assert!(ControlDifference::cc(128, 0, 1, CcClass::Unknown).is_none());
    assert!(ControlDifference::cc(10, 0, 128, CcClass::Unknown).is_none());
    assert!(ControlDifference::cc(10, 10, 10, CcClass::Volatile).is_none());
    assert!(ControlDifference::opaque_bits(39, 1).is_none());
    assert!(ControlDifference::opaque_bits(23, 0).is_none());
    op.podxt_sync(
        source,
        target,
        PodxtSyncReason::Requested,
        PodxtSyncEvidence::None,
        None,
    );
    op.podxt_sync(
        source,
        target,
        PodxtSyncReason::ControlDifference,
        PodxtSyncEvidence::AddressedSlot,
        Some(cc),
    );
    op.podxt_sync(
        source,
        target,
        PodxtSyncReason::OpaqueDifference,
        PodxtSyncEvidence::AddressedSlot,
        Some(opaque),
    );
    op.podxt_retained_draft(source.unwrap(), target, PodxtDraftOrigin::DeviceBuffer);
    op.podxt_retained_draft(source.unwrap(), target, PodxtDraftOrigin::EditorEdit);
    drop(guard);
    let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &Value| row["category"] == "podxt_sync")
        .collect();
    assert_eq!(rows.len(), 5);
    assert!(
        rows.iter().all(|row| row["operation"] == json!(op.id())
            && row["source"] == 4
            && row["target"] == 7)
    );
    assert_eq!(
        rows[1]["difference"],
        serde_json::json!({"kind":"cc","number":13,"playing":50,"saved":51,"class":"named"})
    );
    assert_eq!(
        rows[2]["difference"],
        serde_json::json!({"kind":"opaque_bits","offset":23,"changed_bits":4})
    );
    assert!(rows[2].get("draft_origin").is_none());
    assert_eq!(rows[3]["reason"], "retained_draft");
    assert_eq!(rows[3]["evidence"], "checked_release");
    assert_eq!(rows[3]["draft_origin"], "device_buffer");
    assert_eq!(rows[4]["draft_origin"], "editor_edit");
}

use line6_devices::session::{Link, Path as LinkPath, Request};

pub(crate) struct ScriptedLink {
    pub(crate) route: line6_devices::session::RouteClass,
    path: LinkPath,
    script: std::collections::VecDeque<(Vec<u8>, Option<Vec<u8>>)>,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
}

impl ScriptedLink {
    pub(crate) fn new<R: Request>(
        path: LinkPath,
        script: impl IntoIterator<Item = (R, Option<Vec<u8>>)>,
    ) -> Self {
        Self {
            route: line6_devices::session::RouteClass::Unspecified,
            path,
            script: script
                .into_iter()
                .map(|(request, reply)| (request.bytes(), reply))
                .collect(),
            reply: None,
            elapsed: Duration::ZERO,
        }
    }

    pub(crate) fn assert_finished(&self) {
        assert!(self.script.is_empty());
        assert!(self.reply.is_none());
    }
}

impl Link for ScriptedLink {
    fn route_class(&self) -> line6_devices::session::RouteClass {
        self.route
    }

    fn path(&self) -> LinkPath {
        self.path
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert!(self.reply.is_none(), "previous reply must be consumed");
        let (expected, reply) = self.script.pop_front().expect("unscripted device call");
        assert_eq!(bytes, expected);
        self.reply = reply;
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.elapsed += wait;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}

#[test]
fn dial_queue_fixture_coalesces_then_sends_and_verifies_under_one_operation() {
    use line6_devices::{
        family::podxt::{Control as PodxtControl, PodxtRequest, Value},
        gate::{GatePolicy, Operation as GateOperation},
        session::{Session, Wait},
    };

    struct FakePolicy;
    impl GatePolicy for FakePolicy {
        fn allows(&self, operation: GateOperation) -> bool {
            matches!(
                operation,
                GateOperation::PodxtEditBufferWrite | GateOperation::PodxtRead
            )
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Podxt);

    // The future editor adapter reports the incoming values, the one replaced
    // before dispatch, and the result of the send/read using this same handle.
    let mut pending = None;
    for (old, new) in [(10, 20), (20, 30)] {
        let action = UiAction::Dial { old, new };
        operation.ui(Control::PodxtControl, action, Disposition::Queued);
        if let Some(previous) = pending.replace(action) {
            operation.ui(Control::PodxtControl, previous, Disposition::Coalesced);
        }
    }
    let action = pending.take().unwrap();
    let UiAction::Dial { new, .. } = action else {
        unreachable!()
    };
    let setting = PodxtRequest::Set(PodxtControl::Drive, Value::new(new as u8).unwrap());
    let expected_reply = vec![0xf0, 0x01, 30, 0xf7];
    let mut link = ScriptedLink::new(
        setting.path(),
        [
            (setting, None),
            (PodxtRequest::EditBuffer, Some(expected_reply.clone())),
        ],
    );
    let mut observer = operation.clone();
    let mut session = Session::new(&mut link, &FakePolicy, &mut observer);
    session.send(setting).unwrap();
    session.send(PodxtRequest::EditBuffer).unwrap();
    let reply = session
        .wait_for(
            Duration::from_millis(200),
            |data| data.starts_with(&[0xf0, 0x01]),
            false,
        )
        .unwrap();
    assert!(matches!(reply, Wait::Found(data) if data == expected_reply));
    link.assert_finished();
    operation.ui(Control::PodxtControl, action, Disposition::Applied);
    operation.checked_release(true, Duration::ZERO);
    drop(guard);
    let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &serde_json::Value| row["operation"] == json!(operation.id()))
        .collect();
    assert_eq!(rows[2]["disposition"], "coalesced");
    assert_eq!(rows[2]["action"]["new"], 20);
    assert_eq!(rows[4]["observation"]["request"], "PodxtEditBufferWrite");
    assert_eq!(rows[4]["observation"]["outcome"], "Sent");
    let outcome = |index: usize| &rows[index]["observation"]["outcome"];
    assert_eq!(outcome(9), "Packet");
    assert_eq!(outcome(10), "Reply");
    assert_eq!(rows[11]["disposition"], "applied");
    assert_eq!(rows[11]["action"]["new"], 30);
    assert_eq!(rows[12]["category"], "checked_release");
}

#[test]
fn podxt_control_identifiers_are_unique_and_include_split_value_metadata() {
    use line6_devices::family::podxt::{Control as Basic, Setting};

    let controls = Basic::ALL
        .into_iter()
        .map(LiveControl::Basic)
        .chain(Setting::ALL.into_iter().map(LiveControl::Additional));
    let mut ids = std::collections::HashSet::new();
    for control in controls {
        assert!(
            ids.insert(control.name()),
            "duplicate identifier for {control:?}"
        );
    }

    let temp = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
    let op = Operation::with_log(&log, Endpoint::Podxt);
    op.podxt_control(
        LiveControl::Additional(Setting::Tempo),
        UiAction::Dial {
            old: 1200,
            new: 1234,
        },
        Disposition::Queued,
    );
    drop(guard);
    let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows = contents
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    let tempo = rows
        .into_iter()
        .find(|row| row["control"] == "podxt_control")
        .unwrap();
    assert_eq!(
        tempo["podxt_control"],
        serde_json::json!({"id": "tempo", "cc": 89, "low_cc": 90})
    );
    assert_eq!(
        tempo["action"],
        serde_json::json!({"kind": "dial", "old": 1200, "new": 1234})
    );
}

#[test]
fn connection_events_link_retry_cause_and_complete_fetch_within_one_session() {
    use std::num::NonZeroU32;

    let folder = tempfile::tempdir().unwrap();
    let private_dir = folder.path().join("PRIVATE-DATA-LOCATION");
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(private_dir.clone()), Severity::Trace);
    let (other_log, other_guard) =
        SessionLog::open_lossless_for_test(Some(private_dir), Severity::Trace);
    let root = Operation::with_log(&log, Endpoint::Workbench);
    let route = ConnectionRoute::LinuxVariaxViaPodxtUsb;
    root.connection(route, ConnectionStage::Startup, ConnectionOutcome::Started);
    let preflight = root.child(Endpoint::Variax);
    let preflight_cause = ConnectionReason::IdentityIncompleteSecondReply;
    preflight.connection_reason(
        route,
        ConnectionStage::Preflight,
        ConnectionOutcome::Incomplete,
        preflight_cause,
    );
    let retry = root.child(Endpoint::Variax);
    retry.connection_retry(
        route,
        ConnectionStage::Preflight,
        preflight_cause,
        NonZeroU32::new(2).unwrap(),
        Duration::from_millis(750),
    );
    let failure = retry.child(Endpoint::Variax);
    failure.connection_caused_by(
        route,
        ConnectionStage::Preflight,
        ConnectionOutcome::Failed,
        preflight_cause,
        &preflight,
    );
    let fetch = root.child(Endpoint::Variax);
    let source = fetch.complete_variax_fetch(route);
    let reconnect = root.child(Endpoint::Variax);
    reconnect.variax_library_reused(route, &source);
    fetch.variax_library_reused(route, &source);
    let follow = reconnect.child(Endpoint::Variax);
    follow.connection_reason(
        route,
        ConnectionStage::Follow,
        ConnectionOutcome::WaitingForVerification,
        ConnectionReason::IdentitySilent,
    );
    let follow_retry = follow.child(Endpoint::Variax);
    follow_retry.connection(route, ConnectionStage::Follow, ConnectionOutcome::Resumed);
    follow_retry.connection(route, ConnectionStage::Follow, ConnectionOutcome::Yielded);
    follow_retry.connection(
        route,
        ConnectionStage::Publication,
        ConnectionOutcome::Verified,
    );
    let new_session = Operation::with_log(&other_log, Endpoint::Variax);
    new_session.connection(route, ConnectionStage::Startup, ConnectionOutcome::Started);
    new_session.variax_library_reused(route, &source);

    drop(guard);
    drop(other_guard);
    let read = |sink: &SessionLog| {
        let text = fs::read_to_string(sink.status().path.unwrap()).unwrap();
        assert!(!text.contains("PRIVATE-DATA-LOCATION"));
        text.lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    let records = read(&log);
    let other_records = read(&other_log);
    let session_id = records[0]["session_id"].as_str().unwrap();
    assert_eq!(session_id.len(), 24);
    assert!(
        session_id
            .bytes()
            .all(|value| value.is_ascii_alphanumeric())
    );
    assert_ne!(other_records[0]["session_id"], session_id);
    for record in &records {
        assert_eq!(record["session_id"], session_id);
        assert_eq!(record["platform"], std::env::consts::OS);
    }
    let connections: Vec<_> = records
        .iter()
        .filter(|row| row["category"] == "connection")
        .collect();
    assert_eq!(connections.len(), 10);
    assert_eq!(
        other_records
            .iter()
            .filter(|row| row["category"] == "connection")
            .count(),
        1,
    );
    assert_eq!(connections[0]["operation"], json!(root.id()));
    assert!(connections[0].get("parent_operation").is_none());
    assert_eq!(connections[1]["operation"], json!(preflight.id()));
    assert_eq!(connections[1]["parent_operation"], json!(root.id()));
    assert_eq!(connections[1]["severity"], "WARN");
    assert_eq!(connections[1]["route"], "linux_variax_via_podxt_usb");
    assert_eq!(connections[1]["reason"], "identity_incomplete_second_reply");
    assert_eq!(
        connections[2]["retry"],
        json!({"attempt": 2, "delay_ms": 750})
    );
    assert_eq!(connections[3]["parent_operation"], json!(retry.id()));
    assert_eq!(connections[3]["caused_by"], json!(preflight.id()));
    assert_eq!(connections[3]["severity"], "ERROR");
    assert_eq!(connections[4]["outcome"], "fresh_library");
    assert_eq!(connections[5]["outcome"], "session_library_reused");
    assert_eq!(connections[5]["caused_by"], json!(fetch.id()));
    assert_eq!(connections[6]["outcome"], "waiting_for_verification");
    assert_eq!(connections[6]["reason"], "identity_silent");
    assert_eq!(connections[7]["outcome"], "resumed");
    assert_eq!(connections[7]["parent_operation"], json!(follow.id()));
    assert_eq!(connections[8]["outcome"], "yielded");
    assert_eq!(connections[9]["stage"], "publication");
}

#[test]
fn distinct_processes_get_distinct_session_ids_in_the_same_folder() {
    use std::process::Command;

    const CHILD_DIR: &str = "VWB_SESSION_LOG_TEST_CHILD_DIRECTORY";
    if let Some(directory) = std::env::var_os(CHILD_DIR) {
        let (log, guard) = SessionLog::open(Some(directory.into()), Severity::Trace);
        Operation::with_log(&log, Endpoint::Workbench).finished(true);
        drop(guard);
        assert_eq!(log.status().state, SinkState::Closed);
        return;
    }

    let folder = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "session_log::tests::distinct_processes_get_distinct_session_ids_in_the_same_folder",
            ])
            .env(CHILD_DIR, folder.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{:?}", child);
    }

    let sessions: Vec<_> = session_files(folder.path())
        .unwrap()
        .into_iter()
        .map(|path| {
            let log = fs::read_to_string(path).unwrap();
            let first: Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
            first["session_id"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(sessions.len(), 2);
    assert_ne!(sessions[0], sessions[1]);
}

#[test]
fn scoped_observer_keeps_requested_packets_and_release_without_idle_poll_noise() {
    use line6_devices::{
        family::podxt::PodxtRequest,
        gate::{GatePolicy, Operation as GateOperation},
        session::{Quiet, RouteClass, Session, Stage, observe_boundary},
    };

    struct ReadOnly;
    impl GatePolicy for ReadOnly {
        fn allows(&self, operation: GateOperation) -> bool {
            operation == GateOperation::PodxtRead
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let root = Operation::with_log(&log, Endpoint::Workbench);
    let operation = root.child(Endpoint::Podxt);
    operation.observe_device(|| {
        let request = PodxtRequest::EditBuffer;
        let mut quiet = Quiet;
        let mut idle = Session::new(
            ScriptedLink::new(request.path(), [] as [(PodxtRequest, _); 0]),
            &ReadOnly,
            &mut quiet,
        );
        for _ in 0..2_000 {
            assert!(idle.poll(Duration::from_millis(100)).unwrap().is_none());
        }
        idle.link.assert_finished();

        let mut quiet = Quiet;
        let mut active = Session::new(
            ScriptedLink::new(
                request.path(),
                [(request, Some(vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0xf7]))],
            ),
            &ReadOnly,
            &mut quiet,
        );
        active.send(request).unwrap();
        assert_eq!(
            active
                .poll(Duration::from_millis(100))
                .unwrap()
                .unwrap()
                .len(),
            1
        );
        assert!(active.poll(Duration::from_millis(100)).unwrap().is_none());
        active.link.assert_finished();

        observe_boundary(RouteClass::LinuxPodxtRawMidi, Stage::Release, || {
            Ok::<_, ()>(())
        })
        .unwrap();
    });
    drop(guard);
    let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["category"] == "transport")
        .collect();
    assert_eq!(rows.len(), 8, "{rows:?}");
    assert!(!contents.contains("queue_overflow"));
    for row in &rows {
        assert_eq!(row["operation"], json!(operation.id()));
        assert_eq!(row["parent_operation"], json!(root.id()));
    }
    let packet = &rows[3]["observation"];
    assert_eq!(packet["stage"], "Poll");
    assert_eq!(packet["outcome"], "Packet");
    assert_eq!(packet["request_kind"], "PodxtTone");
    assert_eq!(packet["reply_kind"], "PodxtTone");
    assert_eq!(packet["sequence"], rows[1]["observation"]["sequence"]);
    assert_eq!(rows[5]["observation"]["outcome"], "NoPacket");
    assert_eq!(rows[7]["observation"]["stage"], "Release");
    assert_eq!(rows[7]["observation"]["outcome"], "Succeeded");
    assert_eq!(rows[7]["observation"]["route"], "linux_podxt_raw_midi");
}

#[test]
fn one_hour_fake_poll_loop_is_summarized_without_losing_its_send() {
    use line6_devices::{
        family::podxt::PodxtRequest,
        gate::{GatePolicy, Operation as GateOperation},
        session::{Quiet, Session},
    };

    struct ReadOnly;
    impl GatePolicy for ReadOnly {
        fn allows(&self, operation: GateOperation) -> bool {
            operation == GateOperation::PodxtRead
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Podxt);
    operation.observe_device(|| {
        let request = PodxtRequest::EditBuffer;
        let mut quiet = Quiet;
        let mut session = Session::new(
            ScriptedLink::new(request.path(), [(request, None)]),
            &ReadOnly,
            &mut quiet,
        );
        session.send(request).unwrap();
        for _ in 0..36_000 {
            assert!(session.poll(Duration::from_millis(100)).unwrap().is_none());
        }
    });
    drop(guard);
    let path = log.status().path.unwrap();
    let contents = fs::read_to_string(path).unwrap();
    assert!(!contents.contains("size_limit"));
    assert!(contents.len() < 4 * 1024 * 1024, "{} bytes", contents.len());
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &Value| row["category"] == "transport")
        .collect();
    assert!(rows.iter().any(|row| {
        row["observation"]["stage"] == "Send" && row["observation"]["outcome"] == "Sent"
    }));
    assert!(
        rows.iter()
            .any(|row| row["repeated"].as_u64().unwrap_or(0) > 10_000)
    );
}

#[test]
fn variax_editor_records_typed_input_and_disposition_without_text() {
    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Variax);
    operation.variax_editor(
        EditorAction::TextEdited {
            field: TextField::Notes,
            input: WidgetInput::Keyboard,
        },
        Disposition::Applied,
    );
    operation.variax_editor(
        EditorAction::Command {
            command: Command::Undo,
            input: WidgetInput::Keyboard,
        },
        Disposition::NoOp,
    );
    drop(guard);
    let rows: Vec<Value> = fs::read_to_string(log.status().path.unwrap())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["control"] == "variax_editor")
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0]["action"],
        json!({"kind":"variax_editor", "id":"text_edited", "field":"notes", "input":"keyboard"}),
    );
    assert_eq!(rows[1]["operation"], json!(operation.id()));
    assert_eq!(rows[1]["disposition"], "no_op");
}

#[test]
fn variax_transport_serializes_bounded_family_facts_and_keeps_checked_route() {
    use line6_devices::{
        family::variax::diagnostic::{
            LibraryCounts, Observation as Facts, Operation as Kind, Reason, Reply,
        },
        session::{Observation, Outcome, RouteClass, Stage},
    };

    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Variax);
    let transport = |facts, outcome| Observation {
        stage: Stage::Variax(facts),
        request: None,
        outcome,
        duration: None,
        route: RouteClass::LinuxVariaxViaPodxtUsb,
        request_kind: None,
        send_size: None,
        received_bytes: None,
        reply_kind: None,
        sequence: None,
    };
    operation.transport(transport(
        Facts {
            retry: true,
            operation: Kind::MetadataSecond,
            reply: Some(Reply::Span),
            reason: Some(Reason::MalformedReply),
            ordinal: Some(3),
            preset: Some(59),
            counts: None,
        },
        Outcome::Started,
    ));
    operation.transport(transport(
        Facts {
            retry: false,
            operation: Kind::LibrarySweep,
            reply: None,
            reason: Some(Reason::ReadFailed),
            ordinal: None,
            preset: None,
            counts: Some(LibraryCounts {
                presets: 7,
                bank_names: 2,
            }),
        },
        Outcome::Failed,
    ));
    drop(guard);
    let rows: Vec<Value> = fs::read_to_string(log.status().path.unwrap())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["category"] == "transport")
        .collect();
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(row["operation"], json!(operation.id()));
        assert_eq!(row["observation"]["stage"], "Variax");
        assert_eq!(row["observation"]["route"], "linux_variax_via_podxt_usb");
        assert_eq!(row["observation"]["sequence"], Value::Null);
    }
    assert_eq!(
        rows[0]["observation"]["variax"],
        json!({
            "operation":"MetadataSecond", "retry":true, "reply":"Span",
            "reason":"MalformedReply", "ordinal":3, "preset":59, "counts":null
        }),
    );
    assert_eq!(
        rows[1]["observation"]["variax"]["counts"],
        json!({"presets":7, "bank_names":2}),
    );
    assert_eq!(rows[1]["severity"], "WARN");
}

#[test]
fn podxt_command_schema_keeps_selection_and_redacted_outcomes_under_one_operation() {
    use line6_devices::family::podxt::{BankKind, Location};

    let temp = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
    let parent = Operation::with_log(&log, Endpoint::Podxt);
    let operation = parent.child(Endpoint::Podxt);
    let keyboard = PodxtCommandInput::from(WidgetInput::Keyboard);
    let pointer = PodxtCommandInput::from(PodxtInput::Pointer);
    let slot = Location::new(BankKind::FxSetups, 63).unwrap();
    assert!(Location::new(BankKind::FxSetups, 64).is_none());

    operation.podxt_action(PodxtAction::CloseToneLocker, Disposition::Accepted);
    operation.podxt_command(
        PodxtAction::CloseToneLocker,
        PodxtCommandInput::Native,
        Disposition::Applied,
    );
    operation.podxt_selection(
        PodxtSelection::StageBlock {
            old: Some(PodxtStageBlock::Amp),
            new: Some(PodxtStageBlock::Delay),
        },
        keyboard,
        Disposition::Applied,
    );
    operation.podxt_selection(
        PodxtSelection::StoreBank {
            old: Some(BankKind::Tones),
            new: Some(BankKind::FxSetups),
        },
        keyboard,
        Disposition::Applied,
    );
    operation.podxt_selection(
        PodxtSelection::BackupSlot {
            old: None,
            new: Some(slot),
        },
        pointer,
        Disposition::Applied,
    );
    operation.podxt_selection(
        PodxtSelection::LockerFile {
            old: Some(2),
            new: None,
        },
        keyboard,
        Disposition::Applied,
    );
    operation.podxt_drop(
        PodxtDropDirection::FileToDevice,
        pointer,
        Disposition::Blocked,
    );
    operation.podxt_drop(
        PodxtDropDirection::DeviceToFiles,
        pointer,
        Disposition::Cancelled,
    );
    for (direction, disposition) in [
        (PodxtDropDirection::DeviceToDevice, Disposition::Applied),
        (PodxtDropDirection::FileToFiles, Disposition::Blocked),
        (PodxtDropDirection::FileOutside, Disposition::Cancelled),
        (PodxtDropDirection::DeviceOutside, Disposition::Cancelled),
    ] {
        operation.podxt_drop(direction, pointer, disposition);
    }
    operation.podxt_command(
        PodxtAction::DiscardTextDraft,
        keyboard,
        Disposition::Applied,
    );

    drop(guard);
    let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["category"] == "ui")
        .collect();
    let expected = [
        ("close_tone_locker", "accepted", json!({"kind": "button"})),
        (
            "close_tone_locker",
            "applied",
            json!({"kind": "podxt_command", "input": "native"}),
        ),
        (
            "select_stage_block",
            "applied",
            json!({"kind": "podxt_selection", "id": "stage_block",
                "input": "keyboard", "old": "amp", "new": "delay"}),
        ),
        (
            "select_store_bank",
            "applied",
            json!({"kind": "podxt_selection", "id": "store_bank",
                "input": "keyboard", "old": "tones", "new": "fx_setups"}),
        ),
        (
            "select_backup_slot",
            "applied",
            json!({"kind": "podxt_selection", "id": "backup_slot",
                "input": "pointer", "old": null, "new": {"bank": "fx_setups", "index": 63}}),
        ),
        (
            "select_locker_file",
            "applied",
            json!({"kind": "podxt_selection", "id": "locker_file",
                "input": "keyboard", "old": 2, "new": null}),
        ),
        (
            "stage_dropped_locker_tone",
            "blocked",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "file_to_device"}),
        ),
        (
            "save_dropped_device_copy",
            "cancelled",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "device_to_files"}),
        ),
        (
            "stage_dropped_locker_tone",
            "applied",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "device_to_device"}),
        ),
        (
            "drop_locker_tone",
            "blocked",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "file_to_files"}),
        ),
        (
            "drop_locker_tone",
            "cancelled",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "file_outside"}),
        ),
        (
            "drop_locker_tone",
            "cancelled",
            json!({"kind": "podxt_drop", "input": "pointer", "direction": "device_outside"}),
        ),
        (
            "discard_text_draft",
            "applied",
            json!({"kind": "podxt_command", "input": "keyboard"}),
        ),
    ];
    assert_eq!(rows.len(), expected.len());
    for (row, (action_id, disposition, detail)) in rows.iter().zip(expected) {
        assert_eq!(row["endpoint"], "podxt");
        assert_eq!(row["operation"], json!(operation.id()));
        assert_eq!(row["parent_operation"], json!(parent.id()));
        assert_eq!(row["severity"], "TRACE");
        assert_eq!(row["control"], "podxt_command");
        assert_eq!(row["podxt_action"], action_id);
        assert_eq!(row["disposition"], disposition);
        assert_eq!(row["action"], detail);
    }
}

#[test]
fn paired_startup_distinguishes_interrupt_wait_recovery_and_terminal_failure() {
    use line6_devices::{
        gate,
        session::{Observation, Outcome, RequestKind, RouteClass, Stage},
    };
    use serde_json::json;

    let dir = tempfile::tempdir().unwrap();
    let (foreign_log, foreign_guard) =
        SessionLog::open_lossless_for_test(Some(dir.path().join("other")), Severity::Trace);
    let foreign = Operation::with_log(&foreign_log, Endpoint::Variax);
    for minimum in [Severity::Trace, Severity::Error] {
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(dir.path().join(minimum.label())), minimum);
        let startup = Operation::with_log(&log, Endpoint::Workbench);
        let download = startup.child(Endpoint::Podxt);
        let check = startup.child(Endpoint::Variax);
        let resumed = startup.child(Endpoint::Variax);
        let terminal = startup.child(Endpoint::Variax);
        let route = ConnectionRoute::LinuxVariaxViaPodxtUsb;
        download.route_use(
            route,
            RouteResource::RigLease,
            RouteUse::acquired(Duration::ZERO),
            None,
        );
        check.route_use(
            route,
            RouteResource::RigLease,
            RouteUse::Waiting {
                reason: ConnectionReason::RouteBusy,
            },
            Some(&download),
        );
        check.timed_check(
            route,
            TimedCheckPurpose::VariaxIdentity,
            TimedCheckOutcome::Skipped {
                reason: ConnectionReason::RouteBusy,
            },
            None,
        );
        check.connection_caused_by(
            route,
            ConnectionStage::Verification,
            ConnectionOutcome::Interrupted,
            ConnectionReason::SupersededByDownload,
            &download,
        );
        download.route_use(route, RouteResource::RigLease, RouteUse::Released, None);
        resumed.route_use(
            route,
            RouteResource::RigLease,
            RouteUse::acquired(Duration::from_millis(4800)),
            Some(&foreign),
        );
        resumed.timed_check(
            route,
            TimedCheckPurpose::VariaxIdentity,
            TimedCheckOutcome::Started,
            None,
        );
        resumed.transport(Observation {
            stage: Stage::WaitForReply,
            request: Some(gate::Operation::VariaxIdentity),
            outcome: Outcome::OrphanQuiet,
            duration: Some(Duration::from_millis(30)),
            route: RouteClass::LinuxVariaxViaPodxtUsb,
            request_kind: Some(RequestKind::Identity),
            send_size: None,
            received_bytes: None,
            reply_kind: None,
            sequence: Some(1),
        });
        resumed.timed_check(
            route,
            TimedCheckPurpose::VariaxIdentity,
            TimedCheckOutcome::Verified,
            Some(Duration::from_millis(68)),
        );
        resumed.connection_recovered(route, ConnectionStage::Verification, &check);
        resumed.connection_recovered(route, ConnectionStage::Verification, &foreign);
        terminal.connection_reason(
            route,
            ConnectionStage::Sweep,
            ConnectionOutcome::Failed,
            ConnectionReason::TransferFailed,
        );

        drop(guard);
        let rows: Vec<Value> = fs::read_to_string(log.status().path.unwrap())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|row| row["operation"].is_number())
            .collect();
        let terminal_failures: Vec<_> = rows
            .iter()
            .filter(|row| row["severity"] == "ERROR")
            .collect();
        assert_eq!(terminal_failures.len(), 1);
        assert_eq!(terminal_failures[0]["operation"], json!(terminal.id()));
        assert_eq!(terminal_failures[0]["stage"], "sweep");
        assert_eq!(terminal_failures[0]["reason"], "transfer_failed");
        if minimum == Severity::Error {
            assert_eq!(rows.len(), 1);
            continue;
        }
        assert_eq!(rows.len(), 11);
        assert_eq!(rows[1]["holder_operation"], json!(download.id()));
        assert_eq!(rows[1]["operation"], json!(check.id()));
        assert_eq!(rows[2]["purpose"], "variax_identity");
        assert_eq!(rows[2]["outcome"], "skipped");
        assert_eq!(rows[2]["reason"], "route_busy");
        assert_eq!(rows[3]["severity"], "WARN");
        assert_eq!(rows[3]["reason"], "superseded_by_download");
        assert_eq!(rows[3]["caused_by"], json!(download.id()));
        assert_eq!(rows[4]["state"], "released");
        assert_eq!(rows[5]["state"], "acquired");
        assert_eq!(rows[5]["wait_ms"], 4800);
        assert!(rows[5].get("holder_operation").is_none());
        assert_eq!(
            rows[7]["observation"]["orphan_origin"],
            "unattributed_fragment"
        );
        assert_eq!(rows[7]["observation"]["request_kind"], "Identity");
        assert_eq!(rows[7]["observation"]["reply_kind"], Value::Null);
        assert_eq!(rows[8]["outcome"], "verified");
        assert_eq!(rows[8]["duration_ms"], 68);
        assert_eq!(rows[9]["outcome"], "recovered");
        assert_eq!(rows[9]["operation"], json!(resumed.id()));
        assert_eq!(rows[9]["caused_by"], json!(check.id()));
    }
    drop(foreign_guard);
}

#[test]
fn session_send_records_report_redacted_sizes_for_variax_and_podxt() {
    use line6_devices::{
        family::{
            podxt::{Location, PodxtRequest},
            variax::{
                procedures::{Image, METADATA, set_firmware_checksum},
                write::{Edit, Program, edit_editor_connected},
            },
        },
        gate::{GatePolicy, Operation as GateOperation},
        session::{Link, Path, Quiet, Session},
    };

    struct Wire {
        path: Path,
        packet: Option<usize>,
        writes: Vec<Vec<u8>>,
    }

    impl Link for Wire {
        fn path(&self) -> Path {
            self.path
        }

        fn usb_packet_size(&self) -> Option<usize> {
            self.packet
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.writes.push(bytes.to_vec());
            Ok(())
        }

        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            panic!("test sends require no replies")
        }

        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn pause(&mut self, _: Duration) {}
    }

    struct Allow;
    impl GatePolicy for Allow {
        fn allows(&self, _: GateOperation) -> bool {
            true
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(dir.path().to_owned()), Severity::Trace);
    let variax = Operation::with_log(&log, Endpoint::Variax);
    let podxt = Operation::with_log(&log, Endpoint::Podxt);
    let mut initial: Image = [0; line6_devices::family::variax::procedures::PROGRAM_BYTES];
    initial[METADATA.start..][..18].fill(b' ');
    let mut target = initial;
    // A two-word run and a separate one-word run. The patch body never reaches JSON.
    for word in [0, 1, 3] {
        target[word * 3..][..3].copy_from_slice(&[0x12, 0x34, 0x56]);
    }
    set_firmware_checksum(&mut initial);
    set_firmware_checksum(&mut target);
    let initial = Program::new("", &initial).unwrap();
    let target = Program::new("", &target).unwrap();
    let mut quiet = Quiet;
    let wire = Wire {
        path: Path::VariaxViaPodxt,
        packet: Some(16),
        writes: Vec::new(),
    };
    let mut session = Session::new(wire, &Allow, &mut quiet);
    variax.observe_device(|| {
        edit_editor_connected(
            &mut session,
            Edit::Difference {
                previous: &initial,
                next: &target,
            },
            || false,
        )
        .unwrap();
        edit_editor_connected(&mut session, Edit::Full(&target), || false).unwrap();
    });
    let (difference, full) = session.link.writes.split_at(3);
    let packets = |writes: &[Vec<u8>]| {
        writes
            .iter()
            .map(|bytes| bytes.len().div_ceil(16))
            .sum::<usize>()
    };
    assert_eq!((packets(difference), packets(full)), (5, 411));

    for packet in [Some(16), None] {
        let request = PodxtRequest::TunerMode(true);
        let wire = Wire {
            path: line6_devices::session::Request::path(request),
            packet,
            writes: Vec::new(),
        };
        let mut session = Session::new(wire, &Allow, &mut quiet);
        podxt.observe_device(|| {
            session.send(request).unwrap();
            session
                .send(PodxtRequest::Program(
                    Location::tone_from_label("1B").unwrap(),
                ))
                .unwrap();
            session.send(PodxtRequest::EditBuffer).unwrap();
        });
    }
    drop(guard);
    let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut sent = rows
        .iter()
        .map(|row| &row["observation"])
        .filter(|obs| obs["stage"] == "Send" && obs["outcome"] == "Sent");
    for (kind, payload, packets, words) in [
        ("VariaxDifference", 45, Some(5), Some(3)),
        ("VariaxFullProgram", 6561, Some(411), None),
        ("Controller", 3, Some(1), None),
        ("ProgramChange", 2, Some(1), None),
        ("PodxtTone", 2, Some(1), None),
        ("Controller", 3, None, None),
        ("ProgramChange", 2, None, None),
        ("PodxtTone", 2, None, None),
    ] {
        let row = sent.next().unwrap();
        assert_eq!(row.as_object().unwrap().len(), 11);
        assert_eq!(row["request_kind"], kind);
        assert_eq!(row["payload_bytes"], payload);
        assert_eq!(row["usb_packets"], json!(packets));
        assert_eq!(row["changed_words"], json!(words));
    }
    assert!(sent.next().is_none());
}

#[test]
fn bulk_read_is_bounded_for_direct_and_observed_sessions() {
    use line6_devices::{
        family::podxt::{BankKind, Location, PodxtRequest},
        gate::{GatePolicy, Operation as GateOperation},
        session::{Log, Outcome, Quiet, Session, Stage, Wait},
    };
    struct ReadOnly;
    impl GatePolicy for ReadOnly {
        fn allows(&self, operation: GateOperation) -> bool {
            operation == GateOperation::PodxtLibraryRead
        }
    }
    fn run(log: &mut dyn Log) {
        let request = PodxtRequest::Stored(Location::new(BankKind::Tones, 0).unwrap());
        let script = (0..299).map(|_| (request, Some(vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0xf7])));
        let mut session = Session::new(ScriptedLink::new(request.path(), script), &ReadOnly, log);
        session.observe_stage(Stage::BulkRead, Outcome::Started);
        for _ in 0..299 {
            session.send(request).unwrap();
            assert!(matches!(
                session.wait_for(Duration::from_millis(100), |_| true, false),
                Ok(Wait::Found(_))
            ));
        }
        session.observe_stage(Stage::BulkRead, Outcome::Succeeded);
        session.link.assert_finished();
    }
    for direct in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
        let operation = Operation::with_log(&log, Endpoint::Podxt);
        if direct {
            run(&mut operation.clone());
        } else {
            operation.observe_device(|| run(&mut Quiet));
        }
        drop(guard);
        let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<Value> = contents
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(rows.len() < 20, "{} lines", rows.len());
        let summary = rows
            .iter()
            .find(|row| row["category"] == "bulk_read_finished")
            .unwrap();
        assert_eq!(summary["requests"]["PodxtStoredTone"], 299);
        assert_eq!(summary["replies"]["PodxtTone"], 299);
        assert_eq!(summary["received_bytes"], 299 * 7);
        assert_eq!(summary["slowest_request"], "PodxtStoredTone");
        assert!(summary["slowest_sequence"].as_u64().is_some());
    }
}

#[test]
fn bulk_timeout_flushes_recent_observations_and_keeps_user_sends() {
    use line6_devices::session::{Observation, Outcome, RequestKind, RouteClass, Stage};
    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Podxt);
    let event = |stage, outcome, kind, sequence| Observation {
        stage,
        request: Some(line6_devices::gate::Operation::PodxtLibraryRead),
        outcome,
        duration: Some(Duration::from_millis(1)),
        route: RouteClass::Unspecified,
        request_kind: kind,
        send_size: None,
        received_bytes: None,
        reply_kind: None,
        sequence,
    };
    operation.transport(event(Stage::BulkRead, Outcome::Started, None, None));
    for sequence in 0..60 {
        operation.transport(event(
            Stage::Send,
            Outcome::Sent,
            Some(RequestKind::PodxtStoredTone),
            Some(sequence),
        ));
    }
    operation.transport(event(
        Stage::Send,
        Outcome::Sent,
        Some(RequestKind::PodxtStoreCommit),
        Some(99),
    ));
    operation.transport(event(
        Stage::WaitForReply,
        Outcome::Timeout,
        Some(RequestKind::PodxtStoredTone),
        Some(60),
    ));
    operation.transport(event(Stage::BulkRead, Outcome::Failed, None, None));
    drop(guard);
    let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let transports: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "transport")
        .collect();
    assert_eq!(transports.len(), 52);
    assert!(
        transports
            .iter()
            .any(|row| row["observation"]["request_kind"] == "PodxtStoreCommit")
    );
    assert!(
        !transports
            .iter()
            .any(|row| row["observation"]["sequence"] == 9)
    );
    assert!(
        transports
            .iter()
            .any(|row| row["observation"]["sequence"] == 10)
    );
    assert!(
        transports
            .iter()
            .any(|row| row["observation"]["outcome"] == "Timeout")
    );
}

#[test]
fn variax_sweep_uses_the_same_bulk_collector() {
    use line6_devices::{
        family::variax::diagnostic::{Observation as Fact, Operation as Kind},
        session::{Observation, Outcome, RequestKind, RouteClass, Stage},
    };
    let directory = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
    let operation = Operation::with_log(&log, Endpoint::Variax);
    let fact = Fact {
        operation: Kind::LibrarySweep,
        retry: false,
        reply: None,
        reason: None,
        ordinal: None,
        preset: None,
        counts: None,
    };
    let event = |stage, outcome, kind| Observation {
        stage,
        request: None,
        outcome,
        duration: Some(Duration::from_millis(3)),
        route: RouteClass::Unspecified,
        request_kind: kind,
        send_size: None,
        received_bytes: None,
        reply_kind: None,
        sequence: None,
    };
    operation.transport(event(Stage::Variax(fact), Outcome::Started, None));
    for _ in 0..60 {
        operation.transport(event(
            Stage::Send,
            Outcome::Sent,
            Some(RequestKind::VariaxSlotRead),
        ));
    }
    operation.transport(event(Stage::Variax(fact), Outcome::Succeeded, None));
    drop(guard);
    let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<Value> = contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let summary = rows
        .iter()
        .find(|row| row["category"] == "bulk_read_finished")
        .unwrap();
    assert_eq!(summary["requests"]["VariaxSlotRead"], 60);
    assert_eq!(
        rows.iter()
            .filter(|row| row["category"] == "transport")
            .count(),
        2
    );
}
