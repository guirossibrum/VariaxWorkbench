use super::super::TraceOperation;
use super::{RunOnLink, verified_usb_location};
use crate::editor::detection;
use line6_devices::{device_lock::DeviceLock, session::RouteClass};
use std::sync::atomic::AtomicBool;

pub(in super::super) const SCOPED_ROUTE: RouteClass = RouteClass::MacUsbInterrupt;

pub(in super::super) fn with_verified_platform_link<T>(
    device: &detection::DeviceKey,
    rig: &DeviceLock,
    _reply_pending: &AtomicBool,
    release_log: Option<&TraceOperation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    let (path, address) = verified_usb_location(device)?;
    let registry_id = device
        .attachment
        .usb_registry_id()
        .ok_or("The verified PODxt Live registry generation is unavailable.")?;
    variax_workbench::podxt_live::with_verified_workbench_link(
        rig,
        path,
        address,
        registry_id,
        release_log,
        run,
    )
}

pub(in super::super) fn with_verified_platform_link_for_download<T>(
    device: &detection::DeviceKey,
    rig: &DeviceLock,
    _reply_pending: &AtomicBool,
    release_log: Option<&TraceOperation>,
    cleanup_failed: &mut bool,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    let (path, address) = verified_usb_location(device)?;
    let registry_id = device
        .attachment
        .usb_registry_id()
        .ok_or("The verified PODxt Live registry generation is unavailable.")?;
    variax_workbench::podxt_live::with_verified_workbench_link_for_download(
        rig,
        path,
        address,
        registry_id,
        release_log,
        cleanup_failed,
        run,
    )
}
