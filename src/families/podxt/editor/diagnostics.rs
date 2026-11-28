use super::*;
pub(super) use variax_workbench::session_log::PodxtAction;
use variax_workbench::session_log::{Disposition, Endpoint, Operation};

pub(super) fn operation(_ctx: &egui::Context) -> Operation {
    #[cfg(test)]
    if let Some(log) = _ctx.data(|data| data.get_temp(egui::Id::new("podxt-test-log"))) {
        return Operation::with_log(&log, Endpoint::Podxt);
    }
    Operation::begin(Endpoint::Podxt)
}

pub(super) fn record(ctx: &egui::Context, action: PodxtAction, disposition: Disposition) {
    operation(ctx).podxt_action(action, disposition);
}

pub(super) trait PodxtClick {
    fn podxt_clicked(&self, action: PodxtAction) -> bool;
    fn podxt_cancelled(&self, action: PodxtAction) -> bool;
}

impl PodxtClick for egui::Response {
    fn podxt_clicked(&self, action: PodxtAction) -> bool {
        let clicked = self.clicked();
        if clicked {
            record(&self.ctx, action, Disposition::Accepted);
        }
        clicked
    }

    fn podxt_cancelled(&self, action: PodxtAction) -> bool {
        let clicked = self.clicked();
        if clicked {
            record(&self.ctx, action, Disposition::Cancelled);
        }
        clicked
    }
}

/// Observe the existing editor picker submission and completion without
/// logging the selected path or changing picker ownership.
pub(super) fn pick(
    services: &mut EditorServices<'_>,
    ctx: &egui::Context,
    action: PodxtAction,
    request: PickRequest,
    complete: impl FnOnce(&mut PodxtEditor, PathBuf, &mut EditorServices<'_>) + 'static,
) {
    let operation = operation(ctx);
    let pending = operation.clone();
    let started =
        services.request_picker::<PodxtEditor>(ctx, request, move |editor, path, services| {
            if let Some(path) = path {
                pending.podxt_action(action, Disposition::Accepted);
                complete(editor, path, services);
            } else {
                pending.podxt_action(action, Disposition::Cancelled);
            }
        });
    operation.podxt_action(
        action,
        if started {
            Disposition::Queued
        } else {
            Disposition::Blocked
        },
    );
}

#[cfg(all(test, feature = "usb"))]
pub(super) fn use_log(ctx: &egui::Context, log: variax_workbench::session_log::SessionLog) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("podxt-test-log"), log));
}
