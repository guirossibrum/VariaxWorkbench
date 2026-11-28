//! Run the real Follow exchange and decoder against a queued interface-1 input.
use super::*;
use crate::editor::detection::variax_companion::{Completed, Dispatch};
use line6_devices::{
    device_lock::DeviceLock,
    family::variax::follow_reporting_cleanup,
    gate::{GatePolicy, Operation},
    session::{Link, Path, Session},
};

pub(super) fn unavailable(
    _: &Attachment,
    _: &AtomicBool,
    _: &AtomicBool,
    _: &mut dyn FnMut(),
    _: &mut dyn FnMut(FollowUpdate, Instant),
) -> Result<ListenEnd, String> {
    Ok(ListenEnd::Busy)
}

struct Input<'a> {
    dispatch: &'a Dispatch,
    identity: bool,
    elapsed: Duration,
}

impl Link for Input<'_> {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.dispatch.fixture_write(bytes);
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.elapsed += wait;
        if self.identity {
            self.identity = false;
            return Ok(Some(variax_workbench::identity_stage::guitar_reply()));
        }
        if let Some(packet) = self.dispatch.fixture_read() {
            return Ok(Some(packet));
        }
        std::thread::sleep(wait.min(Duration::from_millis(5)));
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
    ready: &mut dyn FnMut(),
    publish: &mut dyn FnMut(FollowUpdate, Instant),
) -> Completed<Result<ListenEnd, String>> {
    let mut log = ListenerLog {
        ready,
        listening: false,
    };
    let mut session = Session::new(
        Input {
            dispatch,
            identity: true,
            elapsed: Duration::ZERO,
        },
        &ReadOnly,
        &mut log,
    );
    session.log_packets = false;
    let cleanup_failed = std::cell::Cell::new(false);
    let result = follow_reporting_cleanup(
        rig,
        &mut session,
        cancelled,
        |update| publish(update, Instant::now()),
        || cleanup_failed.set(true),
    );
    continuous.store(false, Ordering::Release);
    Completed {
        result: result.map(|()| {
            if cancelled() {
                ListenEnd::Yielded
            } else {
                ListenEnd::Stopped
            }
        }),
        cleanup_failed: cleanup_failed.get(),
        retired_diagnostic: false,
    }
}
