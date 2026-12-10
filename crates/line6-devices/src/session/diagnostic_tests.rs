use super::testing::{AllowAll, Fake};
use super::*;
use crate::family::variax::VariaxRequest;
use std::cell::RefCell;
use std::rc::Rc;

struct Replay {
    wire: Fake,
    reads: Vec<Duration>,
    pauses: Vec<Duration>,
}

impl Link for Replay {
    fn path(&self) -> Path {
        self.wire.path()
    }

    fn route_class(&self) -> RouteClass {
        RouteClass::LinuxVariaxViaPodxtUsb
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.wire.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.reads.push(wait);
        self.wire.read(wait)
    }

    fn elapsed(&self) -> Duration {
        self.wire.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        self.pauses.push(duration);
        self.wire.pause(duration);
    }
}

fn replay(log: &mut dyn Log) -> Replay {
    let first = [0xf0, 0x7e, 0x7f, 6];
    let reply = [0xf0, 0x7e, 0x7f, 6, 2, 0xf7];
    let mut link = Replay {
        wire: Fake::new(
            Path::VariaxViaPodxt,
            vec![
                (VariaxRequest::Identity, vec![first.to_vec()]),
                (VariaxRequest::Identity, vec![reply.to_vec()]),
            ],
        ),
        reads: Vec::new(),
        pauses: Vec::new(),
    };
    observe_boundary(RouteClass::LinuxVariaxViaPodxtUsb, Stage::Open, || {
        Ok::<_, ()>(())
    })
    .unwrap();
    let mut conversation = Session::new(&mut link, &AllowAll, log);
    conversation.send(VariaxRequest::Identity).unwrap();
    assert!(matches!(
        conversation.wait_for(Duration::from_millis(200), |_| true, true),
        Ok(Wait::Timeout)
    ));
    conversation.observe_stage(Stage::Retry, Outcome::Incomplete);
    conversation.link.pause(Duration::from_millis(30));
    conversation.send(VariaxRequest::Identity).unwrap();
    assert!(matches!(
        conversation.wait_for(Duration::from_millis(200), |bytes| bytes == reply, false),
        Ok(Wait::Found(_))
    ));
    let release = observe_boundary(conversation.link.route_class(), Stage::Release, || {
        Err::<(), _>("private endpoint and cleanup details")
    });
    assert!(release.is_err());
    link.wire.assert_finished();
    link
}

#[test]
fn scoped_observer_leaves_scripted_identity_and_release_traffic_unchanged() {
    let baseline = replay(&mut Quiet);
    let records = Rc::new(RefCell::new(Vec::new()));
    let recorded = with_observer(
        Rc::new({
            let records = Rc::clone(&records);
            move |event| records.borrow_mut().push(event)
        }),
        || replay(&mut Quiet),
    );
    assert_eq!(baseline.wire.writes, recorded.wire.writes);
    assert_eq!(baseline.reads, recorded.reads);
    assert_eq!(baseline.pauses, recorded.pauses);
    assert_eq!(baseline.elapsed(), recorded.elapsed());

    let records = records.borrow();
    assert!(
        records
            .iter()
            .all(|record| record.route == RouteClass::LinuxVariaxViaPodxtUsb)
    );
    let outcome = |stage, outcome| {
        records
            .iter()
            .find(|record| record.stage == stage && record.outcome == outcome)
            .expect("expected structured outcome")
    };
    let first = outcome(Stage::WaitForReply, Outcome::Incomplete);
    let second = outcome(Stage::WaitForReply, Outcome::Reply);
    assert_eq!(first.request_kind, Some(RequestKind::Identity));
    assert_ne!(first.sequence, second.sequence);
    assert!(first.sequence.is_some());
    assert_eq!(second.reply_kind, Some(ReplyKind::Identity));
    assert_eq!(
        records
            .iter()
            .filter(|record| record.outcome == Outcome::Packet)
            .count(),
        2
    );
    assert_eq!(outcome(Stage::Poll, Outcome::Packet).reply_kind, None);
    assert_eq!(
        records
            .iter()
            .filter(|record| record.stage == Stage::Poll && record.outcome == Outcome::Packet)
            .map(|record| record.received_bytes)
            .collect::<Vec<_>>(),
        [Some(4), Some(6)]
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| record.stage == Stage::Poll
                && record.reply_kind == Some(ReplyKind::Identity))
            .count(),
        1
    );
    assert_eq!(
        outcome(Stage::Retry, Outcome::Incomplete).sequence,
        first.sequence
    );
    assert!(outcome(Stage::Release, Outcome::Failed).duration.is_some());
}

#[test]
fn explicit_log_precedes_scoped_observer_and_nested_scopes_restore() {
    #[derive(Default)]
    struct Direct(Vec<Observation>);
    impl Log for Direct {
        fn line(&mut self, _: String) {}
        fn observing(&self) -> bool {
            true
        }
        fn observe(&mut self, observation: Observation) {
            self.0.push(observation);
        }
    }
    let outer = Rc::new(RefCell::new(Vec::new()));
    let inner = Rc::new(RefCell::new(Vec::new()));
    let mut direct = Direct::default();
    with_observer(
        Rc::new({
            let outer = Rc::clone(&outer);
            move |event| outer.borrow_mut().push(event)
        }),
        || {
            with_observer(
                Rc::new({
                    let inner = Rc::clone(&inner);
                    move |event| inner.borrow_mut().push(event)
                }),
                || {
                    replay(&mut direct);
                },
            );
            observe_boundary(RouteClass::Unspecified, Stage::Open, || Ok::<_, ()>(())).unwrap();
        },
    );
    assert!(direct.0.iter().any(|record| record.stage == Stage::Send));
    assert_eq!(
        direct
            .0
            .iter()
            .filter(|record| record.stage == Stage::Poll && record.outcome == Outcome::Packet)
            .map(|record| record.received_bytes)
            .collect::<Vec<_>>(),
        [Some(4), Some(6)]
    );
    assert_eq!(outer.borrow().len(), 2);
    assert!(
        inner
            .borrow()
            .iter()
            .all(|record| matches!(record.stage, Stage::Open | Stage::Release))
    );
}

#[test]
fn checked_cancellation_and_io_failure_have_distinct_wait_and_send_outcomes() {
    let records = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&records);
    with_observer(Rc::new(move |event| sink.borrow_mut().push(event)), || {
        struct Broken;

        impl Link for Broken {
            fn path(&self) -> Path {
                Path::VariaxViaPodxt
            }

            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                Err("private error".into())
            }

            fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                Err("private error".into())
            }

            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }

            fn pause(&mut self, _: Duration) {}
        }

        let mut quiet = Quiet;
        let mut session = Session::new(Broken, &AllowAll, &mut quiet);
        for cancelled in [true, false] {
            let stop = || {
                if cancelled {
                    Err("private error")
                } else {
                    Ok(())
                }
            };
            assert_eq!(
                session
                    .wait_for_checked(
                        Duration::from_millis(20),
                        |_| true,
                        false,
                        || { stop().map_err(str::to_owned) }
                    )
                    .err()
                    .as_deref(),
                Some("private error"),
            );
            assert!(
                session
                    .send_chunked_sysex(VariaxRequest::Identity, 32, None, stop)
                    .is_err()
            );
        }
    });
    let records = records.borrow();
    for stage in [Stage::Send, Stage::WaitForReply] {
        assert_eq!(
            records
                .iter()
                .filter(|record| record.stage == stage && record.outcome != Outcome::Started)
                .map(|record| record.outcome)
                .collect::<Vec<_>>(),
            [Outcome::Cancelled, Outcome::Failed],
        );
    }
}
