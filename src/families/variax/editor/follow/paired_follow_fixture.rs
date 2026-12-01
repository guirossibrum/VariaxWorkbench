//! Run the real Follow exchange and decoder against a queued interface-1 input.
use super::*;
use crate::editor::detection::variax_companion::{Completed, Dispatch};
use line6_devices::{
    device_lock::DeviceLock,
    family::variax::{follow_reporting_preflight, with_editor_connection},
    gate::{GatePolicy, Operation},
    session::{Link, Path, RouteClass, Session, Stage, observe_boundary},
};
use std::cell::Cell;

pub(super) fn unavailable(
    _: &Attachment,
    _: &AtomicBool,
    _: &AtomicBool,
    _: &WorkerConnection,
    _: &mut dyn FnMut(),
    _: &mut dyn FnMut(FollowUpdate, Instant),
) -> Result<ListenEnd, String> {
    Ok(ListenEnd::Busy)
}

struct Input<'a> {
    route: RouteClass,
    dispatch: &'a Dispatch,
    identity: Option<Vec<u8>>,
    elapsed: Duration,
    listening: &'a Cell<bool>,
    silence_started: bool,
}

impl Link for Input<'_> {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.dispatch.fixture_write(bytes);
        if bytes == line6_devices::identity::REQUEST
            && !self.dispatch.fixture_follow_silent()
            && !self.dispatch.fixture_take_dropped_follow_reply()
        {
            let mut identity = variax_workbench::identity_stage::guitar_reply();
            if self.dispatch.fixture_take_partial_follow() {
                identity.truncate(8);
            }
            self.identity = Some(identity);
        }
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        // #464: idle polling must not advance the fake presence clock while
        // the UI drives selector and recall actions. Preflight and the scripted
        // silent identity exchange still need their protocol deadlines.
        let listening = self.listening.get();
        let silent = self.dispatch.fixture_follow_silent();
        if listening && silent && !self.silence_started {
            self.elapsed += line6_devices::family::variax::FOLLOW_PRESENCE_INTERVAL;
            self.silence_started = true;
        }
        if !listening || silent {
            self.elapsed += wait;
        }
        if let Some(identity) = self.identity.take() {
            return Ok(Some(identity));
        }
        if let Some(packet) = self.dispatch.fixture_read() {
            return Ok(Some(packet));
        }
        if listening && !silent {
            std::thread::sleep(wait.min(Duration::from_millis(5)));
        }
        Ok(None)
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}

struct ReadOnly;

impl GatePolicy for ReadOnly {
    fn allows(&self, operation: Operation) -> bool {
        matches!(operation, Operation::VariaxIdentity | Operation::VariaxRead)
    }
}

pub(super) fn follow(
    rig: &DeviceLock,
    dispatch: &Dispatch,
    cancelled: &dyn Fn() -> bool,
    continuous: &AtomicBool,
    connection: &WorkerConnection,
    ready: &mut dyn FnMut(),
    publish: &mut dyn FnMut(FollowUpdate, Instant),
) -> Completed<Result<ListenEnd, String>> {
    let listening = Cell::new(false);
    let mut mark_ready = || {
        listening.set(true);
        ready();
    };
    let mut log = ListenerLog {
        ready: &mut mark_ready,
        listening: false,
    };
    let mut link = Input {
        route: connection.route,
        dispatch,
        identity: None,
        elapsed: Duration::ZERO,
        listening: &listening,
        silence_started: false,
    };
    let mut session = Session::new(&mut link as &mut dyn Link, &ReadOnly, &mut log);
    session.log_packets = false;
    let cleanup_failed = std::cell::Cell::new(false);
    let identity_miss = std::cell::Cell::new(None);
    let on_update = |update| {
        if update == FollowUpdate::Disconnected {
            connection.stopping(ConnectionReason::ObservedDetach);
        }
        publish(update, Instant::now());
    };
    let result = match connection.held_fixture.then_some(&connection.held) {
        Some(held) => with_editor_connection(
            &mut session,
            cancelled,
            || cleanup_failed.set(true),
            |miss| identity_miss.set(Some(miss)),
            |session| held.serve(session, cancelled, on_update),
        ),
        None => follow_reporting_preflight(
            rig,
            &mut session,
            cancelled,
            on_update,
            || cleanup_failed.set(true),
            |miss| identity_miss.set(Some(miss)),
        ),
    };
    connection
        .finish_interface(ConnectionReason::ForegroundYield, || {
            observe_boundary(connection.route, Stage::Release, || Ok(()))
        })
        .unwrap();
    continuous.store(false, Ordering::Release);
    Completed {
        result: if let Some(reason) = identity_miss.get()
            && !cleanup_failed.get()
            && !cancelled()
        {
            Ok(ListenEnd::IdentityMiss(reason))
        } else {
            result.map(|()| {
                if cancelled() {
                    ListenEnd::Yielded
                } else {
                    ListenEnd::Stopped
                }
            })
        },
        cleanup_failed: cleanup_failed.get(),
        retired_diagnostic: false,
    }
}
