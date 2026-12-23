#[cfg(all(target_os = "macos", feature = "usb", not(test)))]
mod macos;
#[cfg(all(target_os = "macos", feature = "usb", not(test)))]
pub(super) use macos::Connection;
#[cfg(not(all(target_os = "macos", feature = "usb", not(test))))]
mod metadata;
#[cfg(not(all(target_os = "macos", feature = "usb", not(test))))]
pub(super) use metadata::Connection;

#[cfg(all(windows, feature = "usb", not(test)))]
mod windows;
