//! PODxt editor sessions and their native link boundaries.

use super::{PENDING_REPLY, ReadCommand, ReadUpdate, podxt, requires_library};
pub(super) use line6_devices::{
    gate::{GatePolicy, Operation},
    session::{Link, Quiet, Session as MidiSession},
};
use std::sync::atomic::{AtomicBool, Ordering};
use variax_workbench::hardware_gates::{self, Gate};

#[cfg(any(test, target_os = "linux"))]
mod linux;
#[cfg(all(not(test), target_os = "linux"))]
pub(super) use linux::open_platform;
#[cfg(any(test, target_os = "linux"))]
pub(super) use linux::{checked_release, run_owned_linux_link, with_owned_linux_link};

#[cfg(not(test))]
mod native;
#[cfg(not(test))]
pub(super) use native::{platform_read, with_platform_link, with_verified_platform_link};

pub(super) type RunOnLink<'a, T> = Box<dyn FnOnce(&mut dyn Link) -> Result<T, String> + 'a>;

pub(super) fn check_session_admission(
    cancelled: impl Fn() -> bool,
    reply_pending: &AtomicBool,
) -> Result<(), String> {
    if reply_pending.load(Ordering::Acquire) {
        Err(PENDING_REPLY.into())
    } else if cancelled() {
        Err("PODxt Live operation cancelled.".into())
    } else {
        Ok(())
    }
}

/// The guard outlives the scoped link, including cleanup on errors.
pub(super) fn with_session<'a, G, T, R>(
    cancelled: impl Fn() -> bool,
    reply_pending: &AtomicBool,
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'a, T>) -> Result<R, String>,
    policy: impl GatePolicy + 'a,
    log: Option<variax_workbench::session_log::Operation>,
    run: impl FnOnce(&mut MidiSession<'_, &mut dyn Link>) -> Result<T, String> + 'a,
) -> Result<R, String> {
    hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
        hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, || {
            check_session_admission(&cancelled, reply_pending)?;
            let rig = lock()?;
            check_session_admission(cancelled, reply_pending)?;
            with_link(
                &rig,
                Box::new(move |link| {
                    let mut quiet = Quiet;
                    let mut log = log;
                    let logger: &mut dyn line6_devices::session::Log = match &mut log {
                        Some(log) => log,
                        None => &mut quiet,
                    };
                    let mut session = MidiSession::new(link, &policy, logger);
                    session.log_packets = false;
                    run(&mut session)
                }),
            )
        })
    })
}

pub(super) fn transaction<'a, G>(
    command: ReadCommand,
    stop: &'a AtomicBool,
    reply_pending: &'a AtomicBool,
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'a, ()>) -> Result<(), String>,
    publish: impl FnMut(ReadUpdate) + 'a,
    log: Option<variax_workbench::session_log::Operation>,
) -> Result<(), String> {
    let operation = || {
        let cancelled = || stop.load(Ordering::Acquire);
        with_session(
            cancelled,
            reply_pending,
            lock,
            with_link,
            variax_workbench::device_stream::PodxtEditorReadPolicy(command),
            log,
            move |session| {
                track_reply(reply_pending, |outstanding| {
                    podxt::read_live_tracking_reply(
                        session,
                        command,
                        cancelled,
                        outstanding,
                        publish,
                    )
                })
            },
        )
    };
    if requires_library(command)
        || command == ReadCommand::Follow && !hardware_gates::is_locked(Gate::FullBackupRead)
    {
        hardware_gates::run_if_unlocked(Gate::FullBackupRead, operation)
    } else {
        operation()
    }
}

pub(super) fn track_reply<T>(
    reply_pending: &AtomicBool,
    run: impl FnOnce(&mut bool) -> Result<T, String>,
) -> Result<T, String> {
    let mut outstanding = false;
    let result = run(&mut outstanding);
    if outstanding {
        reply_pending.store(true, Ordering::Release);
    }
    result
}
