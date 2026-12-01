//! Owner-run #242 diagnostic. Native entry points are excluded from tests.
#![forbid(unsafe_code)]

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
use line6_devices::gate::{GatePolicy, Operation};

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
struct ReadOnly;

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl GatePolicy for ReadOnly {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::PodxtIdentity | Operation::PodxtGlobalRead
        )
    }
}

/// Always perform and retain checked cleanup after a read, even on error.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn checked_run<L, O>(
    mut link: L,
    out: &mut O,
    read: impl FnOnce(&mut L, &mut O) -> Result<(), String>,
    release: impl FnOnce(L) -> Result<(), String>,
    revalidate: impl FnOnce() -> Result<(), String>,
    report: impl FnOnce(&mut O, &Result<(), String>, &Result<(), String>) -> Result<(), String>,
) -> Result<(), String> {
    let read = read(&mut link, out);
    let release = release(link);
    let attachment = revalidate();
    let report = report(out, &release, &attachment);
    let failure = [
        ("Diagnostic", read),
        ("Checked release", release),
        ("Post-release attachment", attachment),
        ("Evidence output", report),
    ]
    .into_iter()
    .filter_map(|(stage, result)| result.err().map(|error| format!("{stage}: {error}")))
    .collect::<Vec<_>>()
    .join(". ");
    if failure.is_empty() {
        Ok(())
    } else {
        Err(failure)
    }
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
mod native {
    use super::*;
    use line6_devices::{
        device_lock::DeviceLock,
        family::podxt::recall_diagnostic::{self, Evidence, Window},
        session::{Link, Quiet, Session},
    };
    use std::io::Write;
    use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

    pub fn run(args: &[String]) -> Result<(), String> {
        run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                run_if_unlocked(Gate::CurrentSettingsRead, || platform(args))
            })
        })
    }

    fn diagnostic(link: &mut dyn Link, out: &mut impl Write) -> Result<(), String> {
        let mut quiet = Quiet;
        let mut session = Session::new(link, &ReadOnly, &mut quiet);
        let mut output_error = None;
        let result = recall_diagnostic::observe(&mut session, |evidence| {
            if output_error.is_some() {
                return;
            }
            let written = (|| -> std::io::Result<()> {
                writeln!(out, "{evidence:02x?}")?;
                if matches!(
                    evidence,
                    Evidence::Start {
                        window: Window::OwnerObservation,
                        ..
                    }
                ) {
                    writeln!(
                        out,
                        "Observation open for 8 seconds. Follow the selected owner-card step now."
                    )?;
                    out.flush()?;
                }
                Ok(())
            })();
            output_error = written.err();
        });
        match (result, output_error) {
            (Ok(()), None) => Ok(()),
            (Err(error), None) => Err(error),
            (Ok(()), Some(error)) => Err(format!("Evidence output failed: {error}")),
            (Err(read), Some(output)) => Err(format!("{read} Evidence output failed: {output}")),
        }
    }

    fn run_open_link<L: Link>(
        link: L,
        out: &mut impl Write,
        release: impl FnOnce(L) -> Result<(), String>,
        revalidate: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        checked_run(
            link,
            out,
            |link, out| diagnostic(link, out),
            release,
            revalidate,
            |out, release, attachment| {
                writeln!(
                    out,
                    "Checked release: {release:?}. Post-release attachment: {attachment:?}."
                )
                .map_err(|err| err.to_string())
            },
        )
    }

    #[cfg(target_os = "linux")]
    fn platform(args: &[String]) -> Result<(), String> {
        use line6_devices::transport::rawmidi::{RawMidiAttachment, ScopedRawMidiLink};

        let [flag, path, address] = args else {
            return Err("Usage: podxt-recall-evidence --owner-run USB_PATH USB_ADDRESS".into());
        };
        if flag != "--owner-run" || !valid_port_path(path) {
            return Err(
                "Use --owner-run and the detected Linux USB path (for example 8-2.1).".into(),
            );
        }
        let address = address
            .parse::<u8>()
            .ok()
            .filter(|value| (1..=127).contains(value))
            .ok_or("Use the current USB device address (1–127).")?;
        let mut out = std::io::stdout().lock();
        writeln!(
            out,
            "Route: Linux ALSA PODxt Live at {path}, USB address {address}."
        )
        .map_err(|error| error.to_string())?;
        let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
        let exact = RawMidiAttachment::select_podxt_live(&rig, path, address)?;
        let link = ScopedRawMidiLink::open_attachment_borrowed(&exact, &rig, || false)
            .map_err(|error| error.to_string())?;
        run_open_link(
            link,
            &mut out,
            |link| link.finish().map_err(|error| error.to_string()),
            || exact.revalidate(&rig),
        )
    }

    #[cfg(target_os = "macos")]
    fn platform(args: &[String]) -> Result<(), String> {
        use line6_devices::transport::usb::{macos, macos_inventory::inventory};

        if args != ["--owner-run"] {
            return Err("Usage: podxt-recall-evidence --owner-run".into());
        }
        let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
        let devices = inventory()?;
        let selected = macos::single_podxt(&devices)?;
        let exact = macos::ready_attachment(selected, &devices)?;
        let mut out = std::io::stdout().lock();
        writeln!(out, "Route: macOS USB interface 0/alt 1 at {}, USB address {}, registry ID {:#x}, location ID {:?}.",
            exact.path, exact.address, selected.registry_id, selected.location_id)
            .map_err(|error| error.to_string())?;
        let link = macos::open_ready_attachment(
            &rig,
            macos::PODXT_MIDI,
            selected.registry_id,
            &exact,
            || Ok(()),
        )?;
        run_open_link(
            link,
            &mut out,
            |mut link| link.finish(),
            || {
                let current = macos::ready_attachment(selected, &inventory()?)?;
                if current != exact {
                    return Err("PODxt USB route changed.".into());
                }
                macos::verify_usb_route(&current)
            },
        )
    }
}

#[cfg(target_os = "linux")]
fn valid_port_path(path: &str) -> bool {
    let is_number = |part: &str| {
        part.parse::<u8>().is_ok_and(|number| number > 0)
            && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    path.split_once('-')
        .is_some_and(|(bus, ports)| is_number(bus) && ports.split('.').all(is_number))
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn main() -> std::process::ExitCode {
    if line6_devices::transport::TEST_DEVICE_ACCESS_DISABLED {
        eprintln!("{}", line6_devices::transport::TEST_DEVICE_REFUSAL);
        return std::process::ExitCode::from(3);
    }
    match native::run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Evidence incomplete: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(all(not(test), not(any(target_os = "linux", target_os = "macos"))))]
fn main() -> std::process::ExitCode {
    eprintln!("The owner diagnostic requires Linux ALSA or macOS direct USB.");
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_read_still_checks_release_then_attachment_and_reports_both() {
        use std::cell::RefCell;

        let stages = RefCell::new(Vec::new());
        let error = checked_run(
            (),
            &mut (),
            |_, _| {
                stages.borrow_mut().push("read");
                Err("timeout".into())
            },
            |_| {
                stages.borrow_mut().push("release");
                Err("close failed".into())
            },
            || {
                stages.borrow_mut().push("revalidate");
                Err("changed".into())
            },
            |_, release, attachment| {
                assert!(release.is_err());
                assert!(attachment.is_err());
                stages.borrow_mut().push("report");
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(
            stages.into_inner(),
            ["read", "release", "revalidate", "report"]
        );
        assert_eq!(
            error,
            "Diagnostic: timeout. Checked release: close failed. Post-release attachment: changed"
        );
    }

    #[test]
    fn policy_admits_only_identity_and_globals_of_the_probe() {
        assert!(ReadOnly.allows(Operation::PodxtIdentity));
        assert!(ReadOnly.allows(Operation::PodxtGlobalRead));
        for operation in [
            Operation::PodxtRead,
            Operation::PodxtLibraryRead,
            Operation::PodxtChannelSwitch,
            Operation::PodxtStoreRestore,
            Operation::PodxtEditBufferWrite,
            Operation::PodxtTunerMode,
            Operation::VariaxIdentity,
            Operation::VariaxRead,
        ] {
            assert!(!ReadOnly.allows(operation));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_selection_requires_bus_and_ports() {
        assert!(valid_port_path("8-2.1"));
        for path in [
            "", "8-", "8-2.", "../8-2", "8-2.0", "8-2/1", "8-+2", "8-2:1.0",
        ] {
            assert!(!valid_port_path(path));
        }
    }
}
