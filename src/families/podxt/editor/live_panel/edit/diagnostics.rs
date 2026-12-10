use super::*;
use variax_workbench::session_log::{
    Control as LogControl, PodxtChannel, PodxtEditScope, PodxtEditValue, PodxtGesture, UiAction,
};

#[derive(Clone)]
pub(in crate::editor::podxt_panel::live_panel) struct RecallLog {
    operation: SessionOperation,
    target: PodxtChannel,
}

fn channel(slot: Location) -> Option<PodxtChannel> {
    if slot.kind() != BankKind::Tones {
        return None;
    }
    // Program Change and Current Channel use the contiguous channel index.
    PodxtChannel::new(u8::try_from(slot.index()).ok()?)
}

impl RecallLog {
    pub(super) fn requested(operation: SessionOperation, target: Location) -> Option<Self> {
        let log = Self {
            operation,
            target: channel(target)?,
        };
        log.button(Disposition::Accepted);
        log.sync(None, Reason::Requested, Evidence::None);
        Some(log)
    }

    pub(in crate::editor::podxt_panel::live_panel) fn operation(&self) -> &SessionOperation {
        &self.operation
    }

    pub(super) fn button(&self, disposition: Disposition) {
        self.operation
            .ui(LogControl::PodxtChannel, UiAction::Button, disposition);
    }

    pub(super) fn sync(&self, source: Option<Location>, reason: Reason, evidence: Evidence) {
        self.operation.podxt_sync(
            source.and_then(channel),
            self.target,
            reason,
            evidence,
            None,
        );
    }

    pub(super) fn draft_finished(&self, source: Option<Location>, applied: bool, stopped: bool) {
        let (reason, evidence, disposition) = if applied {
            (Reason::Sent, Evidence::CachedSlot, Disposition::Applied)
        } else if stopped {
            (Reason::Cancelled, Evidence::None, Disposition::Cancelled)
        } else {
            (Reason::Failed, Evidence::None, Disposition::Failed)
        };
        self.sync(source, reason, evidence);
        self.operation
            .ui(LogControl::PodxtChannel, UiAction::Button, disposition);
        self.operation.finished(applied);
    }

    pub(in crate::editor::podxt_panel::live_panel) fn queued(&self) {
        self.button(Disposition::Queued);
    }

    pub(in crate::editor::podxt_panel::live_panel) fn no_op(&self) {
        self.button(Disposition::NoOp);
        self.operation.finished(true);
    }

    pub(in crate::editor::podxt_panel::live_panel) fn cancel_queued(&self) {
        self.button(Disposition::Cancelled);
        self.sync(None, Reason::Cancelled, Evidence::EditorQueue);
    }
}

#[derive(Clone, Copy)]
pub(super) struct ControlChange {
    pub(super) control: LiveControl,
    pub(super) old: u16,
    pub(super) new: u16,
    pub(super) gesture: Option<PodxtGesture>,
}

impl ControlChange {
    fn action(self) -> UiAction {
        if let Some(gesture) = self.gesture {
            return UiAction::PodxtEdit {
                scope: PodxtEditScope::Staged,
                gesture,
                old: Some(PodxtEditValue::Controller(self.old)),
                new: PodxtEditValue::Controller(self.new),
            };
        }
        match self.control {
            LiveControl::Basic(control) if control.is_switch() => UiAction::Switch {
                old: control.is_on(self.old as u8),
                new: control.is_on(self.new as u8),
            },
            LiveControl::Additional(
                Setting::AmpModel
                | Setting::CabModel
                | Setting::StompModel
                | Setting::ModModel
                | Setting::DelayModel
                | Setting::ReverbModel
                | Setting::WahModel
                | Setting::Mic
                | Setting::ModNote
                | Setting::DelayNote
                | Setting::TweakParam
                | Setting::PedalAssign,
            ) => UiAction::Choice {
                old: self.old,
                new: self.new,
            },
            _ => UiAction::Dial {
                old: i32::from(self.old),
                new: i32::from(self.new),
            },
        }
    }
}

pub(super) struct ControlBatch {
    pub(super) operation: SessionOperation,
    changes: Vec<ControlChange>,
}

impl ControlBatch {
    pub(super) fn new(operation: SessionOperation) -> Self {
        Self {
            operation,
            changes: Vec::new(),
        }
    }

    pub(super) fn queue(&mut self, change: ControlChange) {
        self.event(change, Disposition::Queued);
        if let Some(index) = self
            .changes
            .iter()
            .position(|prior| prior.control == change.control)
        {
            self.event(self.changes[index], Disposition::Coalesced);
            self.changes[index] = change;
        } else {
            self.changes.push(change);
        }
    }

    pub(super) fn record(&self, disposition: Disposition, observed: Option<&EditorBuffer>) {
        for &change in &self.changes {
            self.event(
                ControlChange {
                    new: observed.map_or(change.new, |buffer| change.control.read(&buffer.tone)),
                    ..change
                },
                disposition,
            );
        }
    }

    fn event(&self, change: ControlChange, disposition: Disposition) {
        self.operation
            .podxt_control(change.control, change.action(), disposition);
    }
}
