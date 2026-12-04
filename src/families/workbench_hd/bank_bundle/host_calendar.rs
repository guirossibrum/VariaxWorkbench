//! Host clock adapter for the original Workbench HD backup naming workflow.

use super::LocalCalendar;

#[cfg(unix)]
pub(super) fn now() -> Result<LocalCalendar, String> {
    use std::{mem::MaybeUninit, ptr};

    // SAFETY: time accepts a null output pointer and returns the sampled time.
    let instant = unsafe { libc::time(ptr::null_mut()) };
    if instant == -1 {
        return Err("Could not read the host clock for the Workbench HD backup.".into());
    }
    let mut local = MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers address objects of the required type and lifetime.
    if unsafe { libc::localtime_r(&instant, local.as_mut_ptr()) }.is_null() {
        return Err("Could not resolve host-local time for the Workbench HD backup.".into());
    }
    // SAFETY: a non-null result means localtime_r initialized the output.
    let local = unsafe { local.assume_init() };
    let year = local.tm_year.checked_add(1900).ok_or(INVALID_FIELDS)?;
    let month = local.tm_mon.checked_add(1).ok_or(INVALID_FIELDS)?;
    calendar(
        year,
        month,
        local.tm_mday,
        local.tm_hour,
        local.tm_min,
        local.tm_sec,
    )
}

#[cfg(windows)]
pub(super) fn now() -> Result<LocalCalendar, String> {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

    let mut local = SYSTEMTIME::default();
    // SAFETY: the OS writes the local calendar to a valid SYSTEMTIME.
    unsafe { GetLocalTime(&mut local) };
    calendar(
        i32::from(local.wYear),
        i32::from(local.wMonth),
        i32::from(local.wDay),
        i32::from(local.wHour),
        i32::from(local.wMinute),
        i32::from(local.wSecond),
    )
}

#[cfg(not(any(unix, windows)))]
pub(super) fn now() -> Result<LocalCalendar, String> {
    Err("Host-local time is unavailable for Workbench HD backups on this platform.".into())
}

#[cfg(any(unix, windows))]
const INVALID_FIELDS: &str = "The host clock returned invalid fields for the Workbench HD backup.";

#[cfg(any(unix, windows))]
fn calendar(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
) -> Result<LocalCalendar, String> {
    let field = |value| u8::try_from(value).map_err(|_| INVALID_FIELDS);
    Ok(LocalCalendar {
        year,
        month: field(month)?,
        day: field(day)?,
        hour: field(hour)?,
        minute: field(minute)?,
        second: field(second)?,
    })
}
