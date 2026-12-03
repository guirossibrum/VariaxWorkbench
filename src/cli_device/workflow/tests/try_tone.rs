use super::podxt_edits::{dump, fake, identity};
use super::*;

pub(super) fn transcript() -> Vec<Exchange> {
    let before = dump(40, 0);
    let mut after = before.clone();
    let changes = [
        (50, 127),
        (28, 127),
        (36, 127),
        (16, 20),
        (15, 20),
        (114, 10),
        (57, 127),
    ];
    let mut steps = vec![identity(), before.clone()];
    for (cc, value) in changes {
        after.1.as_mut().unwrap()[39 + usize::from(cc)] = value;
        steps.push((vec![0xb0, cc, value], None));
    }
    steps.push(after);
    for (cc, _) in changes.into_iter().rev() {
        steps.push((vec![0xb0, cc, 0], None));
    }
    steps.push(before);
    steps
}

fn run(
    flags: &[&str],
    backend: &Fake,
    inventory: impl FnOnce() -> Vec<Bridge>,
) -> Result<String, CommandError> {
    let args = flags.iter().map(OsString::from).collect::<Vec<_>>();
    crate::cli_device::try_tone::run_with(
        &args,
        &Trace::begin(Endpoint::Workbench),
        |unit, _, trace| {
            super::super::try_tone::run(unit, trace, || Ok(inventory()), backend)
                .map(|(summary, _)| summary)
        },
    )
}

#[test]
fn try_requires_confirmation_and_completes_verified_restore_even_when_stopped() {
    let missing = run(&["--yes"], &Fake::default(), || {
        panic!("discovery without confirmation")
    });
    assert!(missing.unwrap_err().contains("--confirm"));
    assert_eq!(
        run(&["--cancel"], &Fake::default(), || panic!(
            "cancelled discovery"
        ))
        .unwrap_err()
        .status,
        Status::Cancelled
    );

    for interrupted in [false, true] {
        let mut rig = fake(transcript());
        if interrupted {
            rig.cancel_on = Some(vec![0xb0, 50, 127]);
        }
        let result = run(&["--yes", "--confirm"], &rig, fixture);
        let outcome = if interrupted {
            let error = result.unwrap_err();
            assert!(error.contains("Stop requested."));
            assert_eq!(error.status, Status::Cancelled);
            error.detail
        } else {
            result.unwrap()
        };
        assert!(outcome.contains("accepted and then put back"), "{outcome}");
        assert_eq!(rig.closed.get(), 1);
    }
}

#[test]
fn try_reports_failed_restore_or_failed_release() {
    let flags = &["--yes", "--confirm"];
    let mut steps = transcript();
    steps.last_mut().unwrap().1.as_mut().unwrap()[39 + 50] = 127;
    let rig = fake(steps);
    assert!(run(flags, &rig, fixture).is_err());
    assert_eq!(rig.closed.get(), 1);
    let mut rig = fake(transcript());
    rig.release_fails = Some(ProductProfile::PodxtLive);
    assert!(run(flags, &rig, fixture).unwrap_err().contains("release"));
    assert_eq!(rig.closed.get(), 1);
}
