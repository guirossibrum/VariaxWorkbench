use super::*;
use line6_devices::family::podxt::{Global, Location as Channel, PodxtRequest};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scenario {
    Clean,
    AlreadyPlaying,
    Dirty,
    EditedDuringCheck,
    DuplicateIdentity,
    CancelBeforeSwitch,
    CancelAfterSwitch,
    WrongChannel,
    WrongTone,
}

type Step = (Vec<u8>, Option<Vec<u8>>);

pub(super) fn step(request: PodxtRequest, bytes: impl Into<Option<Vec<u8>>>) -> Step {
    (request.bytes(), bytes.into())
}

pub(super) fn channel(label: &str) -> Channel {
    crate::families::podxt::parse_channel(label).unwrap()
}

pub(super) fn playing(slot: Channel) -> Step {
    let index = slot.index() as u8;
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

pub(super) fn tone(name: &[u8], treble: u8) -> Vec<u8> {
    let mut raw = vec![0; podxt::EDIT_BUFFER_LEN];
    raw[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    raw[7..7 + name.len()].copy_from_slice(name);
    raw[39 + 13] = treble;
    raw[39 + 120] = 10;
    raw[167] = 0xf7;
    raw
}

impl Scenario {
    pub(super) fn steps(self, identity: Vec<u8>) -> Vec<Step> {
        if self == Self::DuplicateIdentity {
            return vec![step(PodxtRequest::Identity, identity.repeat(2))];
        }
        let mut steps = vec![step(PodxtRequest::Identity, identity.clone())];
        if identity != crate::identity_stage::bridge_reply() {
            return steps;
        }
        let source = channel("1A");
        let target = channel("1B");
        let saved_source = tone(b"Private source", 21);
        let saved_target = tone(b"Private target", 77);
        let original = if self == Self::Dirty {
            tone(b"Private source", 22)
        } else {
            saved_source.clone()
        };
        steps.extend([
            step(PodxtRequest::Identity, identity),
            playing(source),
            step(PodxtRequest::EditBuffer, original),
        ]);
        let packs = || {
            step(
                PodxtRequest::InstalledPacks,
                vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7],
            )
        };
        if self == Self::AlreadyPlaying {
            steps.extend([packs(), playing(source)]);
            return steps;
        }
        steps.push(step(PodxtRequest::Stored(source), saved_source.clone()));
        if self == Self::CancelBeforeSwitch {
            return steps;
        }
        if self == Self::Dirty {
            steps.extend([packs(), playing(source)]);
            return steps;
        }
        let final_source = if self == Self::EditedDuringCheck {
            tone(b"Private source", 22)
        } else {
            saved_source
        };
        steps.extend([
            step(PodxtRequest::Stored(target), saved_target.clone()),
            packs(),
            step(PodxtRequest::EditBuffer, final_source),
            playing(source),
        ]);
        if self == Self::EditedDuringCheck {
            return steps;
        }
        steps.extend([
            step(PodxtRequest::Program(target), None),
            step(
                PodxtRequest::EditBuffer,
                if self == Self::WrongTone {
                    tone(b"Private target", 78)
                } else {
                    saved_target
                },
            ),
            playing(if self == Self::WrongChannel {
                source
            } else {
                target
            }),
        ]);
        steps
    }

    pub(super) fn cancel_on(self, bytes: &[u8]) -> bool {
        match self {
            Self::CancelBeforeSwitch => bytes == PodxtRequest::Stored(channel("1A")).bytes(),
            Self::CancelAfterSwitch => bytes == PodxtRequest::Program(channel("1B")).bytes(),
            _ => false,
        }
    }
}

#[test]
fn podxt_select_requires_consent_before_discovery() {
    for flags in [&[][..], &["--yes"][..], &["--confirm"][..]] {
        let args: Vec<_> = ["1B"].into_iter().chain(flags.iter().copied()).collect();
        let fake = Fake::default();
        let report = invoke(W::DeviceSelectPodxt, &args, &fake, || {
            panic!("selection must get consent before discovery")
        });
        assert_eq!(report.error.unwrap().to_string(), PODXT_SELECT_CONSENT);
        assert!(fake.opened.borrow().is_empty());
    }
}

#[test]
fn podxt_select_sends_one_program_on_the_identified_link() {
    let target = channel("1B");
    for release_failed in [false, true] {
        let fake = Fake {
            podxt_select: Some(target.index() as u8),
            pod_script: RefCell::new(Some(vec![
                step(
                    PodxtRequest::Identity,
                    crate::identity_stage::bridge_reply(),
                ),
                step(PodxtRequest::Program(target), None),
            ])),
            release_fails: release_failed.then_some(ProductProfile::PodxtLive),
            ..Fake::default()
        };
        let report = invoke(
            W::DeviceSelectPodxt,
            &["1B", "--yes", "--confirm", "--json"],
            &fake,
            fixture,
        );
        assert!(fake.preset_sent.get());
        assert_eq!(fake.closed.get(), 1);
        assert_eq!(report.error.is_some(), release_failed);
        if !release_failed {
            assert_eq!(report.units[0].state, State::Sent);
            assert_eq!(report.units[0].operations, ["device select podxt"]);
        }
    }
}

const ARGS: &[&str] = &["podxt", "1B", "--yes", "--confirm", "--json"];

fn fake(scenario: Scenario) -> Fake {
    Fake {
        recall: Some(scenario),
        ..Fake::default()
    }
}

#[test]
fn verifies_the_channel_tone_link_setting_and_release() {
    let fake = fake(Scenario::Clean);
    let result = invoke(W::DeviceRecall, ARGS, &fake, fixture);
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(
        *fake.opened.borrow(),
        [("8-2.1".into(), ProductProfile::PodxtLive)]
    );
    assert_eq!(fake.closed.get(), 1);
    let json: serde_json::Value = serde_json::from_str(&result.render(true).unwrap()).unwrap();
    assert_eq!(json["units"][0]["state"], "verified");
    assert_eq!(json["units"][0]["recall"]["channel"], "1B");
    assert_eq!(json["units"][0]["recall"]["tone"], "Private target");
    let label = "F-T-Model - 1";
    assert_eq!(json["units"][0]["recall"]["linked_variax"], label);
    assert!(
        result
            .render(false)
            .unwrap()
            .contains(&format!("Linked Variax setting in tone: {label}"))
    );
}

#[test]
fn already_playing_target_verifies_without_program_change() {
    let fake = fake(Scenario::AlreadyPlaying);
    let result = invoke(
        W::DeviceRecall,
        &["podxt", "1A", "--yes", "--confirm"],
        &fake,
        fixture,
    );
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(result.units[0].recall.as_ref().unwrap().channel, "1A");
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn consent_and_confirmation_are_required_before_inventory() {
    for args in [
        &["podxt", "1B"][..],
        &["podxt", "1B", "--yes"],
        &["podxt", "1B", "--confirm"],
    ] {
        let fake = fake(Scenario::Clean);
        let result = invoke(W::DeviceRecall, args, &fake, || {
            panic!("inventory before consent")
        });
        assert_eq!(result.error.as_deref(), Some(RECALL_CONSENT));
        assert!(fake.opened.borrow().is_empty());
    }
}

#[test]
fn unverified_or_duplicate_identity_refuses_all_further_requests() {
    for (unverified_pod, scenario, expected) in [
        (true, Scenario::Clean, State::Unverified),
        (false, Scenario::DuplicateIdentity, State::Incomplete),
    ] {
        let fake = Fake {
            unverified_pod,
            ..fake(scenario)
        };
        let result = invoke(W::DeviceRecall, ARGS, &fake, fixture);
        assert!(result.error.is_some(), "{result:?}");
        assert_eq!(result.units[0].state, expected, "{result:?}");
        assert!(result.units[0].recall.is_none());
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn edits_refuse_before_program_change_even_if_they_arrive_during_checks() {
    for scenario in [Scenario::Dirty, Scenario::EditedDuringCheck] {
        let fake = fake(scenario);
        let result = invoke(W::DeviceRecall, ARGS, &fake, fixture);
        assert_eq!(result.units[0].state, State::Refused, "{result:?}");
        assert!(
            result.units[0]
                .detail
                .as_ref()
                .unwrap()
                .contains("unsaved edits")
        );
        assert!(result.units[0].recall.is_none());
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn cancellation_checks_release_before_reporting_stop() {
    for scenario in [Scenario::CancelBeforeSwitch, Scenario::CancelAfterSwitch] {
        let fake = fake(scenario);
        let result = invoke(W::DeviceRecall, ARGS, &fake, fixture);
        assert_eq!(result.units[0].state, State::Cancelled, "{result:?}");
        assert!(result.units[0].recall.is_none());
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn failed_readback_or_release_never_publishes_recall() {
    for (scenario, release_fails, expected) in [
        (Scenario::WrongChannel, None, State::Incomplete),
        (Scenario::WrongTone, None, State::Incomplete),
        (
            Scenario::Clean,
            Some(ProductProfile::PodxtLive),
            State::CleanupFailed,
        ),
    ] {
        let fake = Fake {
            release_fails,
            ..fake(scenario)
        };
        let result = invoke(W::DeviceRecall, ARGS, &fake, fixture);
        assert!(result.error.is_some(), "{result:?}");
        assert_eq!(result.units[0].state, expected, "{result:?}");
        assert!(result.units[0].recall.is_none());
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn multi_unit_recall_requires_and_uses_the_exact_podxt_id() {
    let inventory = || {
        let mut bridges = fixture();
        bridges.push(Bridge {
            standalone_variax: false,
            id: "8-3".into(),
            location: Some(Location {
                standalone_variax: false,
                path: "8-3".into(),
                address: 8,
            }),
            detail: None,
        });
        bridges
    };
    let fake = fake(Scenario::Clean);
    let ambiguous = invoke(W::DeviceRecall, ARGS, &fake, inventory);
    assert!(ambiguous.error.unwrap().contains("--unit ID"));
    let wrong_family = invoke(
        W::DeviceRecall,
        &["podxt", "1B", "--yes", "--confirm", "--unit", "variax:8-3"],
        &fake,
        inventory,
    );
    assert!(wrong_family.error.is_some());
    assert!(fake.opened.borrow().is_empty());
    let result = invoke(
        W::DeviceRecall,
        &["podxt", "1B", "--yes", "--confirm", "--unit", "podxt:8-3"],
        &fake,
        inventory,
    );
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(result.units[0].id, "podxt:8-3");
    assert_eq!(
        *fake.opened.borrow(),
        [("8-3".into(), ProductProfile::PodxtLive)]
    );
}

#[test]
fn typed_recall_trace_correlates_program_readback_and_release_without_tone_or_unit() {
    use crate::session_log::{SessionLog, Severity};
    let temp = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().into()), Severity::Trace);
    let operation = Trace::with_log(&log, Endpoint::Workbench);
    let request = parse(
        W::DeviceRecall,
        &ARGS.iter().map(OsString::from).collect::<Vec<_>>(),
    )
    .unwrap();
    let result = run(
        &request,
        &operation,
        || Ok(fixture()),
        &fake(Scenario::Clean),
    );
    assert!(result.error.is_none(), "{result:?}");
    drop(guard);
    let logged = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!logged.contains("Private"));
    assert!(!logged.contains("8-2.1"));
    let rows: Vec<serde_json::Value> = logged
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let program = rows
        .iter()
        .find(|row| row["observation"]["request"] == "PodxtChannelSwitch")
        .unwrap();
    assert!(!program["operation"].is_null());
    for (category, evidence) in [
        ("podxt_sync", Some("verified_playing")),
        ("checked_release", None),
        ("podxt_sync", Some("checked_release")),
    ] {
        let row = rows
            .iter()
            .find(|row| {
                row["category"] == category && evidence.is_none_or(|label| row["evidence"] == label)
            })
            .unwrap();
        assert_eq!(row["operation"], program["operation"]);
    }
}

#[test]
fn closed_channel_policy_sends_no_identity_or_program_requests() {
    let fake = Fake::default();
    let mut link = Script {
        fake: &fake,
        path: Path::PodxtMidi,
        route: RouteClass::Unspecified,
        steps: VecDeque::new(),
        queued: None,
        elapsed: Duration::ZERO,
    };
    let mut row = fixture()[0].report(ProductProfile::PodxtLive);
    let trace = Trace::begin(Endpoint::Podxt);
    let result = super::super::recall::recall_on(
        &mut link,
        channel("1B"),
        false,
        &|| false,
        &mut row,
        &trace,
        &line6_devices::gate::AllClosed,
    );
    assert_eq!(result.unwrap_err().state, State::Refused);
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
#[test]
fn selection_keeps_sent_state_and_uses_no_extra_link_for_skip_or_a_decided_family() {
    use crate::cli_device::startup_backup;
    let root = tempfile::tempdir().unwrap();
    let target = channel("1B");
    for (flag, release_failed) in [
        (Some("--skip-startup-backup"), true),
        (Some("--skip-startup-backup"), false),
        (None, false),
    ] {
        let backend = Fake {
            podxt_select: Some(target.index() as u8),
            pod_script: RefCell::new(Some(vec![
                step(
                    PodxtRequest::Identity,
                    crate::identity_stage::bridge_reply(),
                ),
                step(PodxtRequest::Program(target), None),
            ])),
            release_fails: release_failed.then_some(ProductProfile::PodxtLive),
            ..Fake::default()
        };
        let args: Vec<_> = ["1B", "--yes", "--confirm", "--json"]
            .into_iter()
            .chain(flag)
            .map(OsString::from)
            .collect();
        let report = startup_backup::run(
            &parse(W::DeviceSelectPodxt, &args).unwrap(),
            &Trace::begin(Endpoint::Workbench),
            || Ok(fixture()),
            &backend,
            Some(root.path()),
            |_| panic!("explicit or remembered Skip cannot prompt"),
        )
        .unwrap();
        assert_eq!(backend.closed.get(), 1);
        assert_eq!(backend.opened.borrow().len(), 1);
        assert!(backend.preset_sent.get());
        assert_eq!(report.error.is_some(), release_failed);
        assert_eq!(
            report.units[0].state,
            if release_failed {
                State::CleanupFailed
            } else {
                State::Sent
            }
        );
        assert_eq!(
            crate::startup_backup_decided(root.path(), "podxt"),
            !release_failed
        );
    }
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
#[test]
fn cancelled_recall_does_not_remember_an_explicit_startup_choice() {
    use crate::cli_device::startup_backup;
    let root = tempfile::tempdir().unwrap();
    let backend = fake(Scenario::CancelBeforeSwitch);
    let args: Vec<_> = ARGS
        .iter()
        .copied()
        .chain(["--skip-startup-backup"])
        .map(OsString::from)
        .collect();
    let report = startup_backup::run(
        &parse(W::DeviceRecall, &args).unwrap(),
        &Trace::begin(Endpoint::Workbench),
        || Ok(fixture()),
        &backend,
        Some(root.path()),
        |_| panic!("cancelled recall cannot prompt"),
    )
    .unwrap();
    assert_eq!(report.units[0].state, State::Cancelled);
    assert_eq!(backend.closed.get(), 1);
    assert_eq!(backend.opened.borrow().len(), 1);
    assert!(!crate::startup_backup_decided(root.path(), "podxt"));
}
