use super::*;
use crate::gate::AllClosed;
use crate::identity::tests::{PODXT_LIVE, VARIAX_600};
use std::cell::Cell;
use std::collections::VecDeque;

const A: &str = r"USB\VID_0E41&PID_4650\UNIT-A";
const B: &str = r"USB\VID_0E41&PID_4650\UNIT-B";

fn path(value: &str) -> InterfacePath {
    let units: Vec<_> = value.encode_utf16().chain([0]).collect();
    let size = (units.len() * 2) as u32;
    InterfacePath::from_query(size, size, units).unwrap()
}

fn unit(id: &str) -> Unit {
    Unit {
        instance_id: id.into(),
        started: true,
        has_problem: false,
        service: Some("L6PODLV".into()),
        driver_version: Some("4.2.7.7".into()),
    }
}

fn port(id: u32, interface: &str, ancestor: Ancestor) -> Port {
    Port {
        id,
        binding: Some(Binding {
            path: path(interface),
            ancestor,
        }),
    }
}

fn inventory() -> Inventory {
    Inventory {
        units: vec![unit(A)],
        inputs: vec![
            port(2, "input filter", Ancestor::Podxt(A.into())),
            port(3, "unrelated filter", Ancestor::Other),
        ],
        outputs: vec![port(5, "output filter", Ancestor::Podxt(A.into()))],
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Open(Direction, u32),
    Start,
    Submit([u8; 6]),
    Receive,
    Release(Direction, ReleaseStep),
}

enum FakeInput {
    LongData(Vec<u8>),
    Gap,
    Cancelled,
}

struct Fake {
    snapshots: VecDeque<Result<(u64, Inventory), String>>,
    current: (u64, Inventory),
    input: VecDeque<FakeInput>,
    receive_window: Option<ReceiveWindow>,
    stale_window: Option<ReceiveWindow>,
    calls: Vec<Call>,
    fail: Vec<Call>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            snapshots: VecDeque::new(),
            current: (1, inventory()),
            input: VecDeque::new(),
            receive_window: None,
            stale_window: None,
            calls: Vec::new(),
            fail: Vec::new(),
        }
    }
}

impl Fake {
    fn record(&mut self, call: Call) -> Result<(), String> {
        let result = if self.fail.contains(&call) {
            Err(format!("{call:?} failed"))
        } else {
            Ok(())
        };
        self.calls.push(call);
        result
    }
}

impl Backend for Fake {
    fn snapshot(&mut self) -> Result<(u64, Inventory), String> {
        self.snapshots
            .pop_front()
            .unwrap_or_else(|| Ok(self.current.clone()))
    }

    fn open(&mut self, direction: Direction, id: u32, _: Instant) -> Result<(), String> {
        self.record(Call::Open(direction, id))
    }

    fn start_input(&mut self, window: &ReceiveWindow, _: Instant) -> Result<(), String> {
        self.receive_window = Some(window.clone());
        self.record(Call::Start)
    }

    fn submit_identity(&mut self, request: &[u8; 6], _: Instant) -> Result<(), String> {
        self.record(Call::Submit(*request))
    }

    fn receive(&mut self, _: Instant, _: &dyn Fn() -> bool) -> Result<Input, String> {
        self.record(Call::Receive)?;
        Ok(match self.input.pop_front() {
            Some(FakeInput::LongData(bytes)) => {
                let source = self
                    .stale_window
                    .take()
                    .unwrap_or_else(|| self.receive_window.as_ref().unwrap().clone());
                Input::LongData(source, bytes)
            }
            Some(FakeInput::Gap) => Input::Gap,
            Some(FakeInput::Cancelled) => Input::Cancelled,
            None => Input::Deadline,
        })
    }

    fn release(
        &mut self,
        direction: Direction,
        step: ReleaseStep,
        _: Instant,
    ) -> Result<(), String> {
        self.record(Call::Release(direction, step))
    }
}

struct IdentityOnly;
impl GatePolicy for IdentityOnly {
    fn allows(&self, operation: Operation) -> bool {
        operation == Operation::PodxtIdentity
    }
}

fn probe(route: &mut Route<Fake>, selected: &Selection) -> Result<Identity, Refusal> {
    route.probe_identity(selected, &IdentityOnly, &|| false)
}

fn release_calls() -> [Call; 9] {
    use Direction::*;
    use ReleaseStep::*;
    [
        Call::Release(Input, StopInput),
        Call::Release(Input, Reset),
        Call::Release(Input, ReturnBuffers),
        Call::Release(Input, Unprepare),
        Call::Release(Input, Close),
        Call::Release(Output, Reset),
        Call::Release(Output, ReturnBuffers),
        Call::Release(Output, Unprepare),
        Call::Release(Output, Close),
    ]
}

#[test]
fn directional_ids_can_use_distinct_or_shared_paths() {
    let mut data = inventory();
    assert_eq!(
        data.select(),
        Ok(Pair {
            instance_id: A.into(),
            input_id: 2,
            output_id: 5
        })
    );
    data.outputs[0].binding.as_mut().unwrap().path = path("input filter");
    assert!(data.select().is_ok());
}

#[test]
fn path_query_requires_stable_bounded_terminated_utf16() {
    for (before, after, units) in [
        (0, 0, vec![]),
        (2, 2, vec![0]),
        (3, 3, vec![1, 0]),
        (4, 6, vec![1, 0]),
        (4, 4, vec![1]),
        (4, 4, vec![1, 2]),
        (6, 6, vec![1, 0, 0]),
        (4, 4, vec![0xd800, 0]),
        (4, 4, vec![u16::MAX, 0]),
        (4098, 4098, vec![0; 2049]),
    ] {
        assert!(InterfacePath::from_query(before, after, units).is_none());
    }
    assert_eq!(path("é").as_terminated_utf16(), [233, 0]);
}

#[test]
fn absent_multiple_or_split_units_refuse_before_open() {
    let mut route = Route::new(Fake::default());
    let origin = inventory();
    let data = &mut route.backend.current.1;
    data.units.clear();
    assert_eq!(data.select(), Err(Refusal::UnitCount(0)));
    *data = origin;
    data.outputs[0].binding.as_mut().unwrap().ancestor = Ancestor::Podxt(B.into());
    assert_eq!(
        data.select(),
        Err(Refusal::UnresolvedPort(Direction::Output, 5))
    );
    data.units.push(unit(B));
    assert_eq!(data.select(), Err(Refusal::UnitCount(2)));
    data.outputs[0] = inventory().outputs.remove(0);
    assert!(matches!(route.observe(), Err(Refusal::UnitCount(2))));
    assert!(route.backend.calls.is_empty());
}

#[test]
fn same_path_duplicate_ids_mapper_unresolved_and_missing_direction_refuse() {
    use Direction::*;
    let mut data = inventory();
    let mut duplicate = data.inputs[0].clone();
    duplicate.id = 8;
    data.inputs.push(duplicate);
    assert_eq!(data.select(), Err(Refusal::PortCount(Input, 2)));
    data.inputs[2].id = 2;
    assert_eq!(data.select(), Err(Refusal::InvalidPortId(Input, 2)));
    data.inputs.pop();
    data.outputs
        .push(port(6, "output filter", Ancestor::Podxt(A.into())));
    assert_eq!(data.select(), Err(Refusal::PortCount(Output, 2)));
    data.outputs[1].id = u32::MAX;
    assert_eq!(data.select(), Err(Refusal::InvalidPortId(Output, u32::MAX)));
    data.outputs[1].id = 6;
    data.outputs[1].binding = None;
    assert_eq!(data.select(), Err(Refusal::UnresolvedPort(Output, 6)));
    data.outputs = vec![port(5, "software device", Ancestor::Other)];
    assert_eq!(data.select(), Err(Refusal::PortCount(Output, 0)));
}

#[test]
fn readiness_whole_instance_and_driver_are_independent_conditions() {
    for (candidate, refusal) in [
        (
            Unit {
                started: false,
                ..unit(A)
            },
            Refusal::UnitNotReady,
        ),
        (
            Unit {
                has_problem: true,
                ..unit(A)
            },
            Refusal::UnitNotReady,
        ),
        (
            Unit {
                service: None,
                ..unit(A)
            },
            Refusal::UnsupportedDriver,
        ),
        (
            Unit {
                service: Some("WinUSB".into()),
                ..unit(A)
            },
            Refusal::UnsupportedDriver,
        ),
        (
            Unit {
                driver_version: None,
                ..unit(A)
            },
            Refusal::UnsupportedDriver,
        ),
        (
            Unit {
                driver_version: Some("4.2.7.8".into()),
                ..unit(A)
            },
            Refusal::UnsupportedDriver,
        ),
        (
            unit(r"USB\VID_0E41&PID_4650&MI_00\UNIT-A"),
            Refusal::InvalidInstanceId,
        ),
        (unit(r"USB\VID_0E41&PID_4650\"), Refusal::InvalidInstanceId),
    ] {
        let mut data = inventory();
        data.units[0] = candidate;
        assert_eq!(data.select(), Err(refusal));
    }
}

#[test]
fn generations_revoke_on_replacement_loss_or_other_backend() {
    let mut route = Route::new(Fake::default());
    let old = route.observe().unwrap();
    route.backend.current.1.inputs.reverse();
    assert!(Arc::ptr_eq(&old.0, &route.observe().unwrap().0));
    route.backend.current.0 = 2; // same IDs returned after a detach
    assert_eq!(probe(&mut route, &old), Err(Refusal::ChangedBinding));
    let fresh = route.observe().unwrap();
    route
        .backend
        .snapshots
        .push_back(Err("notification gap".into()));
    assert!(matches!(route.observe(), Err(Refusal::Backend(_))));
    assert_eq!(probe(&mut route, &fresh), Err(Refusal::ChangedBinding));
    let mut other = Route::new(Fake::default());
    assert_eq!(probe(&mut other, &old), Err(Refusal::ChangedBinding));
    assert!(route.backend.calls.is_empty() && other.backend.calls.is_empty());
}

#[test]
fn rechecks_before_each_open_and_send_reject_changed_paths_and_ids() {
    use Direction::*;
    for point in 0..3 {
        let original = (1, inventory());
        let mut changed = original.clone();
        changed.1.outputs[0].id = 7;
        changed.1.outputs[0].binding.as_mut().unwrap().path = path("replaced filter");
        let mut route = Route::new(Fake {
            snapshots: std::iter::repeat_n(Ok(original.clone()), point + 1)
                .chain([Ok(changed.clone())])
                .collect(),
            current: changed,
            ..Fake::default()
        });
        let selected = route.observe().unwrap();
        assert_eq!(probe(&mut route, &selected), Err(Refusal::ChangedBinding));
        let opens: Vec<_> = route
            .backend
            .calls
            .iter()
            .filter(|call| matches!(call, Call::Open(..)))
            .collect();
        assert_eq!(
            opens,
            [&Call::Open(Input, 2), &Call::Open(Output, 5)][..point]
        );
        assert!(
            !route
                .backend
                .calls
                .iter()
                .any(|call| matches!(call, Call::Submit(_)))
        );
    }
}

#[test]
fn split_identity_delivers_once_after_checked_release() {
    let mut route = Route::new(Fake {
        input: [
            FakeInput::LongData(PODXT_LIVE[..4].into()),
            FakeInput::LongData(PODXT_LIVE[4..].into()),
        ]
        .into(),
        ..Fake::default()
    });
    let selected = route.observe().unwrap();
    assert_eq!(
        probe(&mut route, &selected),
        Ok(Identity::parse(&PODXT_LIVE).unwrap())
    );
    assert_eq!(
        &route.backend.calls[..6],
        [
            Call::Open(Direction::Input, 2),
            Call::Open(Direction::Output, 5),
            Call::Start,
            Call::Submit(REQUEST),
            Call::Receive,
            Call::Receive,
        ]
    );
    assert_eq!(&route.backend.calls[6..], &release_calls());
}

#[test]
fn no_reply_partial_wrong_identity_or_lost_input_all_release_once() {
    for (events, expected) in [
        (vec![], Refusal::TimedOut),
        (
            vec![FakeInput::LongData(PODXT_LIVE[..16].into())],
            Refusal::PartialReply,
        ),
        (
            vec![FakeInput::LongData(PODXT_LIVE[12..].into())],
            Refusal::ReceiveGap,
        ),
        (
            vec![FakeInput::LongData(PODXT_LIVE[..8].into()), FakeInput::Gap],
            Refusal::ReceiveGap,
        ),
        (
            vec![FakeInput::LongData(VARIAX_600.into())],
            Refusal::WrongIdentity,
        ),
        (
            vec![FakeInput::LongData(PODXT_LIVE.repeat(2))],
            Refusal::WrongIdentity,
        ),
    ] {
        let mut route = Route::new(Fake {
            input: events.into(),
            ..Fake::default()
        });
        let selected = route.observe().unwrap();
        assert_eq!(probe(&mut route, &selected), Err(expected));
        assert_eq!(
            route
                .backend
                .calls
                .iter()
                .filter(|call| matches!(call, Call::Submit(_)))
                .count(),
            1
        );
        assert!(route.backend.calls.ends_with(&release_calls()));
    }
}

#[test]
fn gate_and_cancellation_before_open_or_during_reply_refuse() {
    let mut route = Route::new(Fake {
        input: [
            FakeInput::LongData(PODXT_LIVE[..4].into()),
            FakeInput::Cancelled,
        ]
        .into(),
        ..Fake::default()
    });
    let selected = route.observe().unwrap();
    assert_eq!(
        route.probe_identity(&selected, &AllClosed, &|| false),
        Err(Refusal::GateClosed)
    );
    assert_eq!(
        route.probe_identity(&selected, &IdentityOnly, &|| true),
        Err(Refusal::Cancelled)
    );
    assert!(route.backend.calls.is_empty());
    assert_eq!(probe(&mut route, &selected), Err(Refusal::Cancelled));
    assert!(route.backend.calls.ends_with(&release_calls()));
}

#[test]
fn cancellation_after_input_open_releases_only_attempted_direction() {
    let mut route = Route::new(Fake::default());
    let selected = route.observe().unwrap();
    let calls = Cell::new(0);
    let cancelled = || {
        calls.set(calls.get() + 1);
        calls.get() == 3
    };
    assert_eq!(
        route.probe_identity(&selected, &IdentityOnly, &cancelled),
        Err(Refusal::Cancelled)
    );
    assert_eq!(route.backend.calls[0], Call::Open(Direction::Input, 2));
    assert_eq!(&route.backend.calls[1..], &release_calls()[..5]);
}

#[test]
fn cancellation_at_the_final_check_never_submits() {
    let mut route = Route::new(Fake::default());
    let selected = route.observe().unwrap();
    let checks = Cell::new(0);
    let cancelled = || {
        checks.set(checks.get() + 1);
        checks.get() >= 6
    };
    assert_eq!(
        route.probe_identity(&selected, &IdentityOnly, &cancelled),
        Err(Refusal::Cancelled)
    );
    assert_eq!(
        &route.backend.calls[..3],
        [
            Call::Open(Direction::Input, 2),
            Call::Open(Direction::Output, 5),
            Call::Start
        ]
    );
    assert_eq!(&route.backend.calls[3..], &release_calls());
}

#[test]
fn partial_acquisition_input_start_and_send_failure_are_released() {
    use Direction::*;
    for (failure, release_count) in [
        (Call::Open(Input, 2), 5),
        (Call::Open(Output, 5), 9),
        (Call::Start, 9),
        (Call::Submit(REQUEST), 9),
        (Call::Receive, 9),
    ] {
        let mut route = Route::new(Fake {
            fail: vec![failure],
            ..Fake::default()
        });
        let selected = route.observe().unwrap();
        assert!(matches!(
            probe(&mut route, &selected),
            Err(Refusal::Backend(_))
        ));
        assert!(
            route
                .backend
                .calls
                .ends_with(&release_calls()[..release_count])
        );
    }
}

#[test]
fn release_error_takes_precedence_and_quarantines_both_directions() {
    use Direction::*;
    use ReleaseStep::*;
    let mut route = Route::new(Fake {
        input: [FakeInput::LongData(PODXT_LIVE.into())].into(),
        fail: vec![
            Call::Release(Input, ReturnBuffers),
            Call::Release(Output, Close),
        ],
        ..Fake::default()
    });
    let selected = route.observe().unwrap();
    let Err(Refusal::ReleaseUnverified(failures)) = probe(&mut route, &selected) else {
        panic!("identity success must require checked release");
    };
    assert_eq!(
        (failures[0].direction, failures[0].step),
        (Input, ReturnBuffers)
    );
    assert_eq!((failures[1].direction, failures[1].step), (Output, Close));
    assert!(
        !route
            .backend
            .calls
            .contains(&Call::Release(Input, Unprepare))
    );
    assert!(route.backend.calls.contains(&Call::Release(Output, Close)));
    let calls = route.backend.calls.len();
    assert_eq!(probe(&mut route, &selected), Err(Refusal::Quarantined));
    assert!(matches!(route.observe(), Err(Refusal::Quarantined)));
    assert_eq!(route.backend.calls.len(), calls);
}

#[test]
fn a_reply_before_replacement_cannot_prove_the_returned_binding() {
    let original = (1, inventory());
    let mut route = Route::new(Fake {
        snapshots: std::iter::repeat_n(Ok(original), 4).collect(),
        current: (2, inventory()),
        input: [FakeInput::LongData(PODXT_LIVE.into())].into(),
        ..Fake::default()
    });
    let selected = route.observe().unwrap();
    assert_eq!(probe(&mut route, &selected), Err(Refusal::ChangedBinding));
    assert!(route.backend.calls.ends_with(&release_calls()));
}

#[test]
fn failed_stop_still_attempts_reset_and_independent_output_release() {
    let mut route = Route::new(Fake {
        fail: vec![Call::Release(Direction::Input, ReleaseStep::StopInput)],
        ..Fake::default()
    });
    let selected = route.observe().unwrap();
    let Err(Refusal::ReleaseUnverified(failures)) = probe(&mut route, &selected) else {
        panic!("failed input stop must be reported");
    };
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].step, ReleaseStep::StopInput);
    assert!(route.backend.calls.ends_with(&release_calls()));
}

#[test]
fn a_retired_receive_window_cannot_supply_the_next_exchange() {
    let mut route = Route::new(Fake::default());
    let selected = route.observe().unwrap();
    assert_eq!(probe(&mut route, &selected), Err(Refusal::TimedOut));
    route.backend.stale_window = route.backend.receive_window.clone();
    route
        .backend
        .input
        .push_back(FakeInput::LongData(PODXT_LIVE.into()));
    assert_eq!(probe(&mut route, &selected), Err(Refusal::ReceiveGap));
    assert!(route.backend.calls.ends_with(&release_calls()));
}
