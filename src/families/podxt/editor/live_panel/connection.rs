//! PODxt editor sessions and their native link boundaries.

#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
use super::requires_library;
use super::{PENDING_REPLY, podxt};
#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
use super::{ReadCommand, ReadUpdate};
#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
use line6_devices::session::RouteCaps;
pub(super) use line6_devices::{
    gate::{GatePolicy, Operation},
    session::{Link, Quiet, Session as MidiSession},
};
use std::sync::atomic::{AtomicBool, Ordering};
use variax_workbench::hardware_gates::{self, Gate};

#[cfg(any(test, target_os = "linux"))]
mod linux;
#[cfg(any(test, target_os = "linux", all(windows, feature = "usb")))]
mod release;
#[cfg(any(test, target_os = "linux"))]
pub(super) use linux::with_owned_linux_link;
#[cfg(all(not(test), target_os = "linux"))]
pub(super) use linux::{
    SCOPED_ROUTE, open_platform, with_platform_link, with_verified_platform_link,
    with_verified_platform_link_for_download,
};
#[cfg(any(test, target_os = "linux", all(windows, feature = "usb")))]
pub(super) use release::{checked_release, run_owned_link};

#[cfg(all(not(test), target_os = "macos"))]
mod macos;
#[cfg(all(not(test), target_os = "macos"))]
pub(super) use macos::{
    SCOPED_ROUTE, with_verified_platform_link, with_verified_platform_link as with_platform_link,
    with_verified_platform_link_for_download,
};

#[cfg(all(not(test), windows, feature = "usb"))]
mod windows;
#[cfg(all(not(test), windows, feature = "usb"))]
pub(super) use windows::{
    SCOPED_ROUTE, open_platform, platform_read, with_platform_link,
    with_platform_link as with_verified_platform_link,
};

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
mod native;
#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
pub(super) use native::platform_read;

impl super::LivePanel {
    #[cfg(not(test))]
    pub(super) fn direct_transaction(
        &self,
        transaction: super::Transaction,
        amp_defaults: bool,
        log: &super::CommandLog,
    ) -> Result<podxt::EditorBuffer, String> {
        let device = self.device.as_ref().expect("direct edit has an attachment");
        self.editor
            .send_direct_edit(device, transaction, amp_defaults, &log.operation)
    }

    #[cfg(test)]
    pub(super) fn direct_transaction(
        &self,
        _transaction: super::Transaction,
        _amp_defaults: bool,
        _: &super::CommandLog,
    ) -> Result<podxt::EditorBuffer, String> {
        #[cfg(test)]
        if let Some(transport) = &self.test_direct_transport {
            return transport(_transaction, _amp_defaults);
        }
        Err("Direct editing is unavailable on this route.".to_owned())
    }
}

#[cfg(not(test))]
fn verified_usb_location(
    device: &crate::editor::detection::DeviceKey,
) -> Result<(&str, u8), &'static str> {
    device
        .attachment
        .usb_location()
        .ok_or("The verified PODxt Live USB attachment is no longer available.")
}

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

#[cfg(test)]
pub(super) fn transaction<'a, G>(
    command: ReadCommand,
    stop: &'a AtomicBool,
    reply_pending: &'a AtomicBool,
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'a, ()>) -> Result<(), String>,
    mut publish: impl FnMut(ReadUpdate) + 'a,
    log: Option<variax_workbench::session_log::Operation>,
) -> Result<(), String> {
    transaction_on_route(
        command,
        stop,
        reply_pending,
        lock,
        with_link,
        move |update, _| publish(update),
        log,
    )
}

#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
fn transaction_on_route<'a, G>(
    command: ReadCommand,
    stop: &'a AtomicBool,
    reply_pending: &'a AtomicBool,
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'a, ()>) -> Result<(), String>,
    mut publish: impl FnMut(ReadUpdate, RouteCaps) + 'a,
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
                let caps = session.link.route_caps();
                track_reply(reply_pending, |outstanding| {
                    podxt::read_live_tracking_reply(
                        session,
                        command,
                        cancelled,
                        outstanding,
                        |update| publish(update, caps),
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

#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
pub(super) fn read_with_publication<G>(
    command: ReadCommand,
    (stop, reply_pending): (&AtomicBool, &AtomicBool),
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'_, ()>) -> Result<(), String>,
    operation: &super::TraceOperation,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    // Sweeps already commit atomically, while Follow and the tuner stream.
    let single_diagnostic = matches!(
        command,
        ReadCommand::Current | ReadCommand::Packs | ReadCommand::Globals
    );
    let mut captured = Vec::new();
    operation.observe_device(|| {
        transaction_on_route(
            command,
            stop,
            reply_pending,
            lock,
            with_link,
            |update, caps| {
                if single_diagnostic && caps.podxt_read_visible_after_close {
                    captured.push(update);
                } else {
                    publish(update);
                }
            },
            Some(operation.clone()),
        )
    })?;
    captured.into_iter().for_each(publish);
    Ok(())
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
