use super::*;
use crate::{
    cli_device::podxt_edit::{ResultRow, intent},
    hardware_gates::{PodxtEditorRead, PodxtEditorWrite},
};
use line6_devices::family::podxt::{self, EditorEdit, LiveTarget};

pub(in crate::cli_device) fn run<B: Backend>(
    request: &Request,
    target: LiveTarget,
    staged: bool,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    // The GUI also requires both G6 gates before it enables staging.
    PodxtEditorWrite::run(|| {
        run_if_unlocked(Gate::CurrentSettingsRead, || {
            let bridges = discover(trace, inventory)?;
            let candidates = list(&bridges).units;
            let index = select(request, &candidates)?[0];
            let mut row = candidates.into_iter().nth(index).unwrap();
            let bridge = crate::cli_device::bridge_for(&bridges, index);
            let control = target.control();
            let intent = intent(staged, control);
            let values = std::cell::Cell::new(None);
            let stopping = || backend.stopping();
            let result = trace.observe_device(|| {
                let location = bridge.location.as_ref().ok_or_else(|| {
                    Failure::refused(bridge.detail.as_deref().unwrap_or("Device route unavailable."))
                })?;
                let lease = backend.begin()?;
                if stopping() {
                    return Err(Failure::cancelled());
                }
                let edited = backend.with_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    trace,
                    |link| {
                        let policy: &dyn GatePolicy = if staged { &PodxtEditorRead } else { &PodxtEditorWrite };
                        on_link(link, policy, target, staged, &stopping, |old, new| {
                            values.set(Some((old, new)));
                            trace.podxt_control(control, intent(Some(old), Some(new)), Disposition::Queued);
                        }, trace)
                    },
                )?;
                if stopping() {
                    return Err(Failure::cancelled());
                }
                Ok(edited)
            });
            let (old, new) = values.get().map_or((None, None), |(old, new)| (Some(old), Some(new)));
            let mut error = None;
            match result {
                Ok(edit) => {
                    trace.podxt_control(
                        control,
                        intent(old, edit.observed.or(new)),
                        if staged { Disposition::Accepted } else { Disposition::Applied },
                    );
                    row.state = if staged { State::Staged } else { State::Verified };
                    row.firmware = Some("3.01".into());
                    row.detail = None;
                    row.edit = Some(edit);
                }
                Err(failure) => {
                    trace.podxt_control(control, intent(old, new), match failure.state {
                        State::Refused | State::Unverified => Disposition::Blocked,
                        State::Cancelled => Disposition::Cancelled,
                        _ => Disposition::Failed,
                    });
                    row.state = failure.state;
                    let mut detail = failure.detail;
                    if !staged && values.get().is_some() {
                        detail.push_str(" The playing edit may be unsaved or unverified. Read the buffer before retrying or restoring.");
                    }
                    row.detail = Some(detail);
                    error = Some("PODxt Live edit command stopped. See the unit result.".into());
                }
            }
            Ok(Report { units: vec![row], error })
        })
    })
    .unwrap_or_else(|detail| Report::failed(admission_error(detail)))
}

pub(super) fn on_link(
    link: &mut dyn Link,
    policy: &dyn GatePolicy,
    target: LiveTarget,
    staged: bool,
    stopping: &dyn Fn() -> bool,
    validated: impl FnOnce(u16, u16),
    trace: &Trace,
) -> Result<ResultRow, Failure> {
    if !staged {
        podxt::check_editor_write(|operation| policy.allows(operation))
            .map_err(Failure::refused)?;
    }
    let control = target.control();
    let mut log = trace.clone();
    let mut session = Session::new(link, policy, &mut log);
    session.log_packets = false;
    let mut outstanding = false;
    let before = podxt::get_editor_buffer_tracking_reply(&mut session, stopping, &mut outstanding)
        .map_err(|error| {
            if stopping() {
                Failure::cancelled()
            } else if outstanding {
                incomplete(format!(
                    "{error} A PODxt reply may still be pending. Reconnect the PODxt Live."
                ))
            } else {
                incomplete(error)
            }
        })?;
    let (old, requested) = before.preview_control(target).map_err(Failure::refused)?;
    if stopping() {
        return Err(Failure::cancelled());
    }
    validated(old, requested);

    let (observed, unsaved) = if staged {
        (None, false)
    } else {
        let after = podxt::edit_editor_buffer(
            &mut session,
            &before,
            EditorEdit::Controls(&[target]),
            stopping,
        )
        .map_err(|error| {
            if stopping() {
                Failure::cancelled()
            } else {
                incomplete(error)
            }
        })?;
        (
            Some(control.read(&after.tone)),
            after.changed_draft_from(&before).is_some(),
        )
    };
    Ok(ResultRow {
        control: control.name(),
        channel: before.channel.label(),
        before: old,
        requested,
        observed,
        unsaved,
    })
}
