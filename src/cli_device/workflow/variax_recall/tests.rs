use super::*;
use line6_devices::{
    family::podxt::{Global, Location as Channel, PodxtRequest},
    session::{Path, Request as _},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};

type Step = (Vec<u8>, Option<Vec<u8>>);

struct Exchange {
    profile: ProductProfile,
    steps: Vec<Step>,
    release_fails: bool,
}

#[derive(Default)]
struct Fake {
    script: RefCell<VecDeque<Exchange>>,
    opened: RefCell<Vec<(String, ProductProfile, bool)>>,
    cancelled: Cell<bool>,
    cancel_on: Option<Vec<u8>>,
    cancel_on_settle: bool,
    closed: Cell<usize>,
    proof: Option<(Image, Image)>,
    lose_proof: bool,
}

struct LinkScript<'a> {
    fake: &'a Fake,
    profile: ProductProfile,
    steps: VecDeque<Step>,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
}

impl Link for LinkScript<'_> {
    fn path(&self) -> Path {
        match self.profile {
            ProductProfile::PodxtLive => Path::PodxtMidi,
            _ => Path::VariaxViaPodxt,
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (expected, reply) = self.steps.pop_front().expect("unexpected device write");
        assert_eq!(bytes, expected);
        self.reply = reply;
        if self.fake.cancel_on.as_deref() == Some(bytes) {
            self.fake.cancelled.set(true);
        }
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

fn continuous() -> Result<(), RecallFallback> {
    Ok(())
}

fn lost() -> Result<(), RecallFallback> {
    Err(RecallFallback::ListenerGap)
}

impl Backend for Fake {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        self.cancelled.get()
    }

    fn with_link<T>(
        &self,
        _: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        if self.stopping() {
            return Err(Failure::cancelled());
        }
        self.open(location, profile, trace, false, run)
    }

    fn with_return_link<T>(
        &self,
        _: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.open(location, profile, trace, true, run)
    }

    fn stored_recall_evidence(
        &self,
        _: &(),
        _: &Location,
        _: variax::Preset,
    ) -> Result<StoredEvidence<'_>, Failure> {
        let (starting, target) = self
            .proof
            .as_ref()
            .ok_or_else(|| Failure::refused("No slot proof."))?;
        Ok(StoredEvidence {
            starting,
            target,
            validate: if self.lose_proof { &lost } else { &continuous },
        })
    }

    fn settle_linked_recall(&self, stopping: &dyn Fn() -> bool) {
        assert_eq!(self.closed.get(), self.opened.borrow().len());
        if self.cancel_on_settle && !stopping() {
            self.cancelled.set(true);
        }
    }
}

impl Fake {
    fn open<T>(
        &self,
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        returning: bool,
        run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let exchange = self
            .script
            .borrow_mut()
            .pop_front()
            .expect("unexpected route open");
        assert_eq!(profile, exchange.profile);
        self.opened
            .borrow_mut()
            .push((location.path.clone(), profile, returning));
        checked_link(
            LinkScript {
                fake: self,
                profile,
                steps: exchange.steps.into(),
                reply: None,
                elapsed: Duration::ZERO,
            },
            trace,
            run,
            |link| {
                assert!(link.steps.is_empty(), "missing requests: {:?}", link.steps);
                self.closed.set(self.closed.get() + 1);
                if exchange.release_fails {
                    return Err("Fake release failed.".into());
                }
                Ok(())
            },
        )
    }

    fn scripted(exchanges: Vec<Exchange>) -> Self {
        Self {
            script: RefCell::new(exchanges.into()),
            ..Self::default()
        }
    }
}

fn pod(steps: Vec<Step>) -> Exchange {
    Exchange {
        profile: ProductProfile::PodxtLive,
        steps,
        release_fails: false,
    }
}

fn guitar(steps: Vec<Step>) -> Exchange {
    Exchange {
        profile: ProductProfile::Variax600,
        steps,
        release_fails: false,
    }
}

fn step(request: impl line6_devices::session::Request, reply: impl Into<Option<Vec<u8>>>) -> Step {
    (request.bytes(), reply.into())
}

fn bridge_identity() -> Step {
    step(
        PodxtRequest::Identity,
        crate::identity_stage::bridge_reply(),
    )
}

fn guitar_identity() -> Step {
    step(
        variax::VariaxRequest::Identity,
        crate::identity_stage::guitar_reply(),
    )
}

fn channel(label: &str) -> Channel {
    Channel::tone_from_label(label).unwrap()
}

fn target_slot() -> variax::Preset {
    variax::Preset::new(1, 0).unwrap()
}

fn stored_steps(image: &Image, selecting: bool) -> Vec<Step> {
    use variax::VariaxRequest::{Program, SessionOff, SessionOn};
    let mode = |enabled| {
        (
            vec![0xf0, 0, 1, 0x0c, 3, 0x23, u8::from(enabled), 0xf7],
            None,
        )
    };
    let mut steps = vec![mode(true), step(SessionOn, None)];
    if selecting {
        steps.push(step(Program(target_slot()), None));
    }
    steps.extend(procedures::chunks().into_iter().map(|span| {
        let start = usize::from(span.start()) * 3;
        let end = start + usize::from(span.count()) * 3;
        (span.bytes(), Some(variax_reply(0, &image[start..end])))
    }));
    steps.extend([step(SessionOff, None), mode(false)]);
    steps
}

fn variax_reply(member: u8, bytes: &[u8]) -> Vec<u8> {
    let mut reply = vec![0xf0, 0, 1, 0x0c, 7, member, 0x3c];
    reply.extend(bytes.as_chunks::<3>().0.iter().flat_map(|word| {
        crate::encode_word(u32::from_be_bytes([0, word[0], word[1], word[2]])).unwrap()
    }));
    reply.push(0xf7);
    reply
}

fn metadata(name: &[u8], body: i32, change: Option<usize>) -> Exchange {
    use variax::VariaxRequest::{Metadata1, Metadata2, SessionOff, SessionOn};
    let mut bytes = [0; 192];
    bytes[..name.len()].copy_from_slice(name);
    bytes[18..22].copy_from_slice(&body.to_be_bytes());
    if let Some(offset) = change {
        bytes[offset] ^= 1;
    }
    guitar(vec![
        guitar_identity(),
        step(SessionOn, None),
        step(Metadata1, variax_reply(4, &bytes[..96])),
        step(Metadata2, variax_reply(4, &bytes[96..])),
        step(SessionOff, None),
    ])
}

fn playing(channel: Channel) -> Step {
    let index = channel.index() as u8;
    step(
        PodxtRequest::QueryGlobal(Global::CurrentChannel),
        vec![
            0xf0,
            0,
            1,
            0x0c,
            3,
            0x56,
            17,
            0,
            0,
            index >> 4,
            index & 15,
            0xf7,
        ],
    )
}

fn tone(name: &[u8], model: u8) -> Vec<u8> {
    let mut bytes = vec![0; podxt::EDIT_BUFFER_LEN];
    bytes[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    bytes[7..7 + name.len()].copy_from_slice(name);
    bytes[39 + 120] = model;
    bytes[167] = 0xf7;
    bytes
}

fn pod_select(returning: bool, dirty: bool, send: bool) -> Exchange {
    use PodxtRequest::{EditBuffer, InstalledPacks, Program, Stored};
    let (original, target) = (channel("5B"), channel("1B"));
    let original_tone = tone(b"Private source", 10);
    let target_tone = tone(b"Private target", 35);
    let (from, to, source, goal) = if returning {
        (target, original, target_tone, original_tone)
    } else {
        (original, target, original_tone, target_tone)
    };
    let mut actual = source.clone();
    if dirty {
        actual[39 + 13] = 5;
    }
    let packs = || {
        step(
            InstalledPacks,
            vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7],
        )
    };
    let mut steps = vec![
        bridge_identity(),
        playing(from),
        step(EditBuffer, actual),
        step(Stored(from), source.clone()),
    ];
    if dirty {
        steps.extend([packs(), playing(from)]);
    } else {
        steps.extend([
            step(Stored(to), goal.clone()),
            packs(),
            step(EditBuffer, source),
            playing(from),
        ]);
        if send {
            steps.extend([step(Program(to), None), step(EditBuffer, goal), playing(to)]);
        }
    }
    pod(steps)
}

fn fixture() -> Vec<Bridge> {
    vec![bridge("fixture-a", 7)]
}

fn bridge(id: &str, address: u8) -> Bridge {
    Bridge {
        standalone_variax: false,
        id: id.into(),
        location: Some(Location {
            standalone_variax: false,
            path: id.into(),
            address,
            #[cfg(all(not(test), target_os = "macos"))]
            registry_id: 1,
        }),
        detail: None,
    }
}

fn request(command: WorkbenchCommand, args: &[&str]) -> Request {
    parse(
        command,
        &args.iter().map(OsString::from).collect::<Vec<_>>(),
    )
    .unwrap()
}

fn selected(fake: &Fake, request: Request, inventory: impl FnOnce() -> Vec<Bridge>) -> Report {
    let result = run_selected(
        &request,
        &Trace::begin(Endpoint::Variax),
        || Ok(inventory()),
        fake,
    )
    .unwrap_or_else(Report::failed);
    assert!(fake.script.borrow().is_empty());
    assert_eq!(fake.closed.get(), fake.opened.borrow().len());
    result
}

fn stored_request() -> Request {
    request(
        WorkbenchCommand::DeviceRecallVariax,
        &["T-Model", "1", "--yes", "--confirm"],
    )
}

fn linked_request() -> Request {
    request(
        WorkbenchCommand::DeviceRecallLinked,
        &["1B", "--yes", "--confirm"],
    )
}

#[test]
fn real_dispatch_requires_both_flags_and_keeps_compile_time_switches_closed() {
    for (mut request, flags) in [
        (stored_request(), "diagnostic sequence"),
        (linked_request(), "diagnostic sequence"),
    ] {
        let fake = Fake::default();
        for (yes, confirm) in [(false, false), (true, false), (false, true), (true, true)] {
            request.yes = yes;
            request.confirm = confirm;
            let report = run(
                &request,
                &Trace::begin(Endpoint::Workbench),
                || panic!("inventory must stay closed"),
                &fake,
            );
            assert!(
                report
                    .error
                    .unwrap()
                    .contains(if yes && confirm { flags } else { "--yes" })
            );
        }
        assert!(fake.opened.borrow().is_empty());
    }
}

#[test]
fn stored_recall_checks_full_images_and_selects_the_explicit_guitar_unit() {
    let start = [0; procedures::PROGRAM_BYTES];
    let mut goal = start;
    goal[procedures::PROGRAM_BYTES - 1] = 0x23;
    let mut steps = vec![guitar_identity()];
    steps.extend(stored_steps(&start, false));
    steps.extend(stored_steps(&goal, true));
    let mut fake = Fake::scripted(vec![pod(vec![bridge_identity()]), guitar(steps)]);
    fake.proof = Some((start, goal));
    let mut request = stored_request();
    request.unit = Some("variax:fixture-b".into());
    let report = selected(&fake, request, || {
        vec![bridge("fixture-a", 7), bridge("fixture-b", 8)]
    });
    assert!(report.error.is_none(), "{report:?}");
    assert!(
        fake.opened
            .borrow()
            .iter()
            .all(|(path, _, _)| path == "fixture-b")
    );
    assert_eq!(report.units[0].id, "variax:fixture-b");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["units"][0]["variax_recall"]["slot"], 1);
}

#[test]
fn ambiguous_guitars_require_a_logical_unit_before_open() {
    let fake = Fake::default();
    let report = selected(&fake, linked_request(), || {
        vec![bridge("fixture-a", 7), bridge("fixture-b", 8)]
    });
    assert!(report.error.unwrap().contains("--unit"));
    assert!(fake.opened.borrow().is_empty());
}

#[test]
fn stored_recall_blocks_dirty_buffer_and_lost_continuity_without_selecting() {
    for lose_proof in [false, true] {
        let start = [0; procedures::PROGRAM_BYTES];
        let mut actual = start;
        actual[procedures::PROGRAM_BYTES - 1] = 0x23;
        let mut steps = vec![guitar_identity()];
        if !lose_proof {
            steps.extend(stored_steps(&actual, false));
        }
        let mut fake = Fake::scripted(vec![pod(vec![bridge_identity()]), guitar(steps)]);
        fake.proof = Some((start, start));
        fake.lose_proof = lose_proof;
        let report = selected(&fake, stored_request(), fixture);
        assert_eq!(report.units[0].state, State::Refused);
        assert!(
            report.units[0]
                .detail
                .as_ref()
                .unwrap()
                .contains(if lose_proof {
                    "continuous"
                } else {
                    "unsaved edits"
                })
        );
    }
}

#[test]
fn unsupported_identities_stop_before_recall() {
    let (mut bad_pod, mut bad_guitar) = (bridge_identity(), guitar_identity());
    bad_pod.1.as_mut().unwrap()[15] = 2;
    bad_guitar.1.as_mut().unwrap()[15] = b'1';
    for exchanges in [
        vec![pod(vec![bad_pod])],
        vec![pod(vec![bridge_identity()]), guitar(vec![bad_guitar])],
    ] {
        let fake = Fake::scripted(exchanges);
        let report = selected(&fake, linked_request(), fixture);
        assert_eq!(report.units[0].state, State::Unverified, "{report:?}");
        assert!(report.units[0].variax_recall.is_none());
    }
}

#[test]
fn linked_recall_verifies_both_devices_with_no_direct_guitar_selection() {
    let fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(false, false, true),
        metadata(b"Chime-1", 0x0310000c, None),
    ]);
    let mut request = linked_request();
    request.unit = Some("variax:fixture-b".into());
    let report = selected(&fake, request, || {
        vec![bridge("fixture-a", 7), bridge("fixture-b", 8)]
    });
    assert!(
        fake.opened
            .borrow()
            .iter()
            .all(|(path, _, _)| path == "fixture-b")
    );
    assert!(report.error.is_none(), "{report:?}");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["units"][0]["variax_recall"]["channel"], "1B");
    assert_eq!(json["units"][0]["variax_recall"]["model"], "Chime-1");
}

#[test]
fn linked_recall_refuses_unsaved_podxt_edits_and_mismatched_starting_guitar() {
    for dirty in [true, false] {
        let fake = Fake::scripted(vec![
            pod(vec![bridge_identity()]),
            metadata(
                if dirty { b"T-Model-1" } else { b"Other" },
                0x03100000,
                None,
            ),
            pod_select(false, dirty, false),
        ]);
        let report = selected(&fake, linked_request(), fixture);
        assert_eq!(report.units[0].state, State::Refused, "{report:?}");
        assert!(report.units[0].detail.as_ref().unwrap().contains(if dirty {
            "unsaved edits"
        } else {
            "active PODxt"
        }));
    }
}

#[test]
fn linked_cancel_before_selection_closes_without_a_return() {
    let mut steps = pod_select(false, false, false);
    steps.steps.truncate(4);
    let mut fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        steps,
    ]);
    fake.cancel_on = Some(PodxtRequest::Stored(channel("5B")).bytes());
    let report = selected(&fake, linked_request(), fixture);
    assert_eq!(report.units[0].state, State::Cancelled, "{report:?}");
    assert!(
        fake.opened
            .borrow()
            .iter()
            .all(|(_, _, returning)| !returning)
    );
}

#[test]
fn cancellation_after_selection_checks_the_return_despite_the_stop_flag() {
    let mut fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(false, false, true),
        pod_select(true, false, true),
        metadata(b"T-Model-1", 0x03100000, Some(61)),
    ]);
    fake.cancel_on_settle = true;
    let report = selected(&fake, linked_request(), fixture);
    assert_eq!(report.units[0].state, State::Cancelled, "{report:?}");
    assert!(
        report.units[0]
            .detail
            .as_ref()
            .unwrap()
            .contains("verified after return")
    );
    assert_eq!(
        fake.opened
            .borrow()
            .iter()
            .filter(|(_, _, returning)| *returning)
            .count(),
        2
    );
}

#[test]
fn failed_guitar_readback_and_failed_return_are_reported_with_no_success() {
    let fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(false, false, true),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(true, false, true),
        metadata(b"T-Model-1", 0x03100000, Some(99)),
    ]);
    let report = selected(&fake, linked_request(), fixture);
    assert_eq!(report.units[0].state, State::Incomplete, "{report:?}");
    let detail = report.units[0].detail.as_ref().unwrap();
    assert!(detail.contains("did not verify the requested linked model"));
    assert!(detail.contains("Return could not be verified"));
    assert!(report.units[0].variax_recall.is_none());
}

#[test]
fn failed_checked_release_stops_further_device_activity() {
    let mut select = pod_select(false, false, true);
    select.release_fails = true;
    let fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        select,
    ]);
    let report = selected(&fake, linked_request(), fixture);
    assert_eq!(report.units[0].state, State::CleanupFailed);
    assert!(
        report.units[0]
            .detail
            .as_ref()
            .unwrap()
            .contains("Return unavailable")
    );
}

#[test]
fn linked_trace_correlates_podxt_switch_and_release_without_names_or_unit_ids() {
    use crate::session_log::{SessionLog, Severity};
    let temp = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().into()), Severity::Trace);
    let operation = Trace::with_log(&log, Endpoint::Variax);
    let fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(false, false, true),
        metadata(b"Chime-1", 0x0310000c, None),
    ]);
    let report = run_selected(&linked_request(), &operation, || Ok(fixture()), &fake).unwrap();
    assert!(report.error.is_none(), "{report:?}");
    drop(guard);
    let logged = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    for private in ["Private source", "Private target", "Chime-1", "fixture-a"] {
        assert!(!logged.contains(private));
    }
    let events: Vec<serde_json::Value> = logged
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let program = events
        .iter()
        .find(|event| event["observation"]["request"] == "PodxtChannelSwitch")
        .unwrap();
    for (category, evidence) in [
        ("podxt_sync", Some("verified_playing")),
        ("checked_release", None),
        ("podxt_sync", Some("checked_release")),
    ] {
        assert!(events.iter().any(|event| {
            event["category"] == category
                && event["operation"] == program["operation"]
                && evidence.is_none_or(|label| event["evidence"] == label)
        }));
    }
}

#[test]
fn linked_return_refuses_a_tone_edited_after_selection() {
    let fake = Fake::scripted(vec![
        pod(vec![bridge_identity()]),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(false, false, true),
        metadata(b"T-Model-1", 0x03100000, None),
        pod_select(true, true, false),
    ]);
    let report = selected(&fake, linked_request(), fixture);
    assert_eq!(report.units[0].state, State::Incomplete, "{report:?}");
    let detail = report.units[0].detail.as_ref().unwrap();
    assert!(detail.contains("Return could not be verified"));
    assert!(detail.contains("unsaved edits"));
}
