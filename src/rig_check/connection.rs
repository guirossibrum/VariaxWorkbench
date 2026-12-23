//! Steps 1.1 and 1.2 (#253): see the PODxt Live on USB, then open and give
//! back the guitar interface, verifying the driver binding (#239).

use super::computer::{UsbDevice, linux};
use super::record::Mode;
use super::runner::Ctx;
use crate::device_probe::{EXPECTED_POD_DRIVER, EXPECTED_VARIAX_DRIVER};

pub const ABSENT: &str = "Device absent: no PODxt Live (USB 0e41:4650) is connected. Connect it by USB, switch it on, wait 10 seconds and run step 0.2 again.";
pub const MORE_THAN_ONE: &str = "More than one PODxt Live is connected. Rig Check tests one rig at a time: disconnect the others.";
pub const PERMISSION: &str = "Permission denied: this user may not open the PODxt Live. Step 0.2 shows the device node permissions.";
pub const BUSY: &str = "Interface busy: another program (Variax Workbench, Line 6 Edit, a DAW or a second Rig Check) is using the guitar interface. Close it and try again.";
pub const NOT_RETURNED: &str = "Driver not returned: after release, the guitar interface has no snd-usb-variax driver. Unplug and replug the PODxt Live USB cable.";

/// A plain-language text for an error from opening the guitar interface.
pub fn classify_open_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    let text = if lower.contains("found 0")
        || lower.contains("no pod")
        || lower.contains("no such device")
    {
        ABSENT
    } else if lower.contains("access") || lower.contains("permission") {
        PERMISSION
    } else if lower.contains("busy") {
        BUSY
    } else {
        return format!("Could not open the guitar interface: {error}");
    };
    format!("{text} (system: {error})")
}

fn the_podxt(ctx: &Ctx<'_>) -> Result<UsbDevice, String> {
    let view = ctx.data.usb.as_ref().ok_or("No USB list (step 0.2).")?;
    match view.podxt_lives()[..] {
        [] => Err(ABSENT.into()),
        [device] => Ok(device.clone()),
        _ => Err(MORE_THAN_ONE.into()),
    }
}

#[cfg(any(test, all(windows, feature = "usb")))]
pub(super) fn select_windows_standalone<T>(
    podxt_present: Result<bool, String>,
    select: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    match podxt_present {
        Ok(false) => select(),
        Ok(true) => Err(
            "A PODxt Live is connected. Disconnect it before checking the standalone Variax USB Interface.".into(),
        ),
        Err(error) => Err(format!("Could not confirm that the PODxt Live is absent: {error}")),
    }
}

pub fn see_podxt(ctx: &mut Ctx<'_>) -> Result<(), String> {
    if ctx
        .data
        .usb
        .as_ref()
        .is_some_and(|view| view.podxt_lives().is_empty())
    {
        let standalone = ctx.port.select_standalone_variax(ctx.step())?;
        ctx.data.no_podxt = true;
        if standalone {
            ctx.data.standalone_variax = true;
            ctx.rec
                .show("Standalone Variax USB Interface found. Hardware untested.");
            ctx.data.devices.push((
                "Variax USB".into(),
                "Standalone interface (hardware untested)".into(),
            ));
            return Ok(());
        }
        return Err(format!(
            "{}No PODxt Live found",
            super::runner::NOT_APPLICABLE
        ));
    }
    let device = the_podxt(ctx)?;
    ctx.rec
        .show(format!("PODxt Live found on port {}.", device.port));
    ctx.rec.note(device.describe());
    if ctx.port.direct_usb() {
        ctx.rec
            .note("Direct USB checks interface ownership before making a claim.");
    } else {
        for (interface, expected) in [(0, EXPECTED_POD_DRIVER), (1, EXPECTED_VARIAX_DRIVER)] {
            match device.driver(interface) {
                Some(driver) if driver.replace('_', "-") == expected => ctx
                    .rec
                    .note(format!("Interface {interface}: {driver} (expected).")),
                Some(driver) => ctx.rec.note(format!(
                    "Interface {interface}: {driver}, expected {expected}. Another driver holds it."
                )),
                None => ctx.rec.note(format!(
                    "Interface {interface}: no driver, expected {expected}."
                )),
            }
        }
    }
    if let Some(node) = &device.node {
        ctx.rec.note(format!("Device node: {node}."));
        if !node.contains("rw-rw-rw") && ctx.mode == Mode::Real {
            ctx.rec.note("The device node is not open to every user; if a later step says permission denied, check your group membership for this node.");
        }
    }
    ctx.data
        .devices
        .push(("PODxt USB".into(), format!("port {}", device.port)));
    Ok(())
}

fn guitar_driver(ctx: &Ctx<'_>, port: &str) -> Option<String> {
    let system = ctx.port.system();
    let view = linux::usb(&*system, "");
    view.devices
        .into_iter()
        .find(|d| d.port == port)
        .and_then(|d| d.driver(1).map(str::to_owned))
}

pub fn open_and_release(ctx: &mut Ctx<'_>) -> Result<(), String> {
    if ctx.data.standalone_variax {
        let step = ctx.step();
        super::port::claim_variax(ctx.port, step)?;
        ctx.rec
            .show("Variax USB Interface opened. No message was sent.");
        for line in super::port::checked_variax_release(ctx.port)? {
            ctx.rec.show(line);
        }
        return Ok(());
    }
    let device = the_podxt(ctx)?;
    let linux_view =
        !ctx.port.direct_usb() && (cfg!(target_os = "linux") || ctx.mode == Mode::Practice);
    if linux_view {
        let before = guitar_driver(ctx, &device.port);
        ctx.rec.note(format!(
            "Before: interface 1 driver {}.",
            before.as_deref().unwrap_or("(none)")
        ));
    }
    let step = ctx.step();
    super::port::claim_variax(ctx.port, step)
        .map(|_| ())
        .map_err(|error| classify_open_error(&error))?;
    ctx.rec
        .show("Guitar interface opened (interface 1 claimed). No message was sent.");
    let released = super::port::checked_variax_release(ctx.port);
    let lines = released.map_err(|error| {
        if error.to_ascii_lowercase().contains("driver") {
            format!("{NOT_RETURNED} ({error})")
        } else {
            format!("Release failed: {error}")
        }
    })?;
    for line in lines {
        ctx.rec.show(line);
    }
    if linux_view {
        let after = guitar_driver(ctx, &device.port);
        ctx.rec.show(format!(
            "After: interface 1 driver {}.",
            after.as_deref().unwrap_or("(none)")
        ));
        if after.as_deref().map(|d| d.replace('_', "-")) != Some(EXPECTED_VARIAX_DRIVER.into()) {
            return Err(NOT_RETURNED.into());
        }
    }
    ctx.rec
        .result
        .push("Guitar interface opened and given back.".into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_check::catalogue::StepId;
    use crate::rig_check::practice::Faults;
    use crate::rig_check::record::Outcome;
    use crate::rig_check::run_practice;
    use crate::rig_check::runner::NoReport;
    use crate::rig_check::steps::RunData;
    use crate::rig_check::testing::Script;

    fn failure(faults: Faults, step: StepId) -> String {
        let mut person = Script::run_all();
        let (run, _, _) = run_practice(faults, &mut person, &mut NoReport, RunData::default());
        match &run.step(step).outcome {
            Outcome::Failed(reason) => reason.clone(),
            other => panic!("{step}: {other:?}"),
        }
    }

    #[test]
    fn standalone_variax_runs_without_podxt_and_preserves_save_rules() {
        check_standalone_variax_steps(false);
    }

    #[test]
    fn windows_standalone_variax_runs_without_podxt_and_preserves_save_rules() {
        check_standalone_variax_steps(true);
    }

    #[test]
    fn windows_standalone_selection_requires_confirmed_podxt_absence() {
        for (presence, expected) in [
            (Ok(true), "A PODxt Live is connected"),
            (Err("inventory unavailable".into()), "Could not confirm"),
        ] {
            let result = select_windows_standalone::<bool>(presence, || {
                panic!("The standalone interface may be selected only after confirmed absence")
            });
            assert!(result.unwrap_err().starts_with(expected));
        }
        assert!(select_windows_standalone(Ok(false), || Ok(true)).unwrap());
    }

    #[test]
    fn windows_standalone_is_refused_for_a_podxt_hidden_from_the_locked_route() {
        use crate::rig_check::{port::PracticePort, practice::SimRig, run_on};

        let rig = SimRig::shared(Faults::default());
        let mut port = PracticePort::new(rig.clone());
        port.use_windows_standalone_interface();
        let (run, data) = run_on(
            &mut port,
            &mut Script::run_all(),
            &mut NoReport,
            RunData::default(),
        );
        assert!(data.usb.unwrap().podxt_lives().is_empty());
        assert!(!data.no_podxt && !data.standalone_variax);
        assert!(matches!(
            &run.step(StepId(1, 1)).outcome,
            Outcome::Failed(reason) if reason.contains("A PODxt Live is connected")
        ));
        assert!(rig.borrow().written.is_empty());
    }

    fn check_standalone_variax_steps(windows: bool) {
        use crate::rig_check::{port::PracticePort, practice::SimRig, run_on};

        for skip_backup in [false, true] {
            let rig = SimRig::shared(Faults {
                podxt_absent: true,
                ..Faults::default()
            });
            let mut port = PracticePort::new(rig.clone());
            if windows {
                port.use_windows_standalone_interface();
            } else {
                port.use_standalone_interface();
            }
            let mut person = Script::run_all();
            if skip_backup {
                person
                    .overrides
                    .push((StepId(3, 4), super::super::runner::Decision::Skip));
            }
            let (run, data) = run_on(&mut port, &mut person, &mut NoReport, RunData::default());
            assert!(data.standalone_variax && data.podxt_identity.is_none());
            assert!(matches!(
                run.step(StepId(2, 1)).outcome,
                Outcome::SkippedNotApplicable(_)
            ));
            for id in [
                StepId(1, 2),
                StepId(3, 1),
                StepId(3, 2),
                StepId(3, 3),
                StepId(6, 2),
            ] {
                assert!(
                    run.step(id).outcome.passed(),
                    "{id}: {:?}",
                    run.step(id).outcome
                );
            }
            assert!(!rig.borrow().variax_claimed);
            if skip_backup {
                assert_eq!(rig.borrow().variax.stores, 0);
            } else {
                assert_eq!(data.variax_library.len(), 60);
                for id in [
                    StepId(3, 4),
                    StepId(3, 5),
                    StepId(5, 1),
                    StepId(5, 3),
                    StepId(5, 4),
                ] {
                    assert!(
                        run.step(id).outcome.passed(),
                        "{id}: {:?}",
                        run.step(id).outcome
                    );
                }
                assert_eq!(rig.borrow().variax.stores, 5);
            }
        }
    }

    #[test]
    fn clear_failure_texts() {
        assert!(
            failure(
                Faults {
                    interface_busy: true,
                    ..Faults::default()
                },
                StepId(1, 2)
            )
            .starts_with("Interface busy")
        );
        assert!(
            failure(
                Faults {
                    permission_denied: true,
                    ..Faults::default()
                },
                StepId(1, 2)
            )
            .starts_with("Permission denied")
        );
        assert!(
            failure(
                Faults {
                    driver_not_returned: true,
                    ..Faults::default()
                },
                StepId(1, 2)
            )
            .starts_with("Driver not returned")
        );
        assert!(
            classify_open_error("Expected one USB device 0e41:4650, found 0.")
                .starts_with("Device absent")
        );
        assert!(
            classify_open_error("claim interface 1: Resource busy").starts_with("Interface busy")
        );
        assert!(
            classify_open_error("open: Access denied (insufficient permissions)")
                .starts_with("Permission denied")
        );
    }

    #[test]
    fn the_report_records_port_speed_and_drivers() {
        let mut person = Script::run_all();
        let (run, _, rig) = run_practice(
            Faults::default(),
            &mut person,
            &mut NoReport,
            RunData::default(),
        );
        let see = run.step(StepId(1, 1));
        assert!(
            see.evidence
                .iter()
                .any(|l| l == "PODxt Live found on port 1-2.")
        );
        assert!(see.evidence.iter().any(|l| l.contains("speed 12 Mbit/s")));
        let open = run.step(StepId(1, 2));
        assert!(
            open.evidence
                .iter()
                .any(|l| l == "After: interface 1 driver snd-usb-variax.")
        );
        assert!(open.messages.is_empty(), "1.2 sends nothing");
        assert!(rig.borrow().driver_bound);
    }
}
