use super::super::TraceOperation;
use super::{Link, RunOnLink};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub(in super::super) fn run_owned_link<L: Link, T, E>(
    mut link: L,
    reply_pending: &AtomicBool,
    run: RunOnLink<'_, T>,
    finish: impl FnOnce(L) -> Result<(), E>,
) -> (Result<T, String>, Result<(), E>) {
    let result = run(&mut link);
    let release = finish(link);
    if release.is_err() {
        reply_pending.store(true, Ordering::Release);
    }
    (result, release)
}

pub(in super::super) fn checked_release<T>(
    log: Option<&TraceOperation>,
    finish: impl FnOnce() -> Result<(), T>,
) -> Result<(), T> {
    let started = Instant::now();
    let result = finish();
    if let Some(log) = log {
        log.checked_release(result.is_ok(), started.elapsed());
    }
    result
}
