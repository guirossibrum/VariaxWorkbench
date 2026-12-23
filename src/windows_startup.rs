//! Native diagnostics for desktop launches without a Windows console.

use std::path::Path;

fn failure_message(title: &str, reason: &str, folder: Option<&Path>) -> String {
    let log = folder.map_or_else(
        || "Session log folder is unavailable.".into(),
        |folder| format!("Session log folder: {}", folder.display()),
    );
    format!("{title} could not start.\r\n\r\n{reason}\r\n\r\n{log}")
}

#[cfg(windows)]
pub fn show_failure(title: &str, reason: &str, folder: Option<&Path>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    let wide = |text: &str| {
        text.replace('\0', "\u{fffd}")
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let message = wide(&failure_message(title, reason, folder));
    let caption = wide(title);
    // SAFETY: Both strings are terminated and live throughout the call. No window owns the box.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(windows)]
pub fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

    // SAFETY: This operation has no pointer arguments. Failure leaves the process
    // without an attached console, as when the caller has only redirected pipes.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_failure_names_the_app_reason_and_log_folder() {
        let path = Path::new(r"C:\Users\A B\Documents\Variax Workbench\log");
        assert_eq!(
            failure_message(
                "Variax Workbench",
                "No Direct3D 12 adapter found.",
                Some(path)
            ),
            "Variax Workbench could not start.\r\n\r\nNo Direct3D 12 adapter found.\r\n\r\nSession log folder: C:\\Users\\A B\\Documents\\Variax Workbench\\log"
        );
    }

    #[test]
    fn startup_failure_reports_when_the_log_folder_is_unavailable() {
        assert_eq!(
            failure_message("Variax Workbench", "Could not create window.", None),
            "Variax Workbench could not start.\r\n\r\nCould not create window.\r\n\r\nSession log folder is unavailable."
        );
    }
}
