use crate::{
    cli_actions::{Command, LegacyCommand},
    cli_output::{CommandError, Status},
};

fn read_current(args: &[&str]) -> Result<(), CommandError> {
    let args = std::iter::once("read-current")
        .chain(args.iter().copied())
        .map(Into::into)
        .collect::<Vec<_>>();
    assert_eq!(
        Command::resolve(&args),
        Some(Command::Legacy(LegacyCommand::ReadCurrent))
    );
    // The library test build rejects USB reads before enumeration. Reaching
    // that guard would fail both the successful help and refusal assertions.
    super::legacy_cli::run(Some(LegacyCommand::ReadCurrent), args)
}

#[test]
fn flag_like_read_current_arguments_show_help_without_opening_usb() {
    for args in [
        &["--help"][..],
        &["-h"],
        &["--unknown"],
        &["--yes"],
        &["current.vwm", "--unknown"],
    ] {
        assert!(read_current(args).is_ok(), "{args:?}");
    }
}

#[test]
fn read_current_without_consent_refuses_and_points_to_checked_workflow() {
    let error = read_current(&["current.vwm"]).unwrap_err();
    assert_eq!(error.status, Status::Refused);
    assert_eq!(error.status.exit_code(), 3);
    assert!(
        error.contains("device read-current variax --yes"),
        "{error}"
    );
    assert!(
        error.contains("--edit-buffer --output FILE --yes"),
        "{error}"
    );
}
