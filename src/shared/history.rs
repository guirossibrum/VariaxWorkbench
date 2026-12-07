//! Snapshot history for one editor document or live preset.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryAction {
    Undo,
    Redo,
    RevertToOriginal,
}

#[derive(Clone)]
pub struct History<T> {
    original: T,
    undo: Vec<T>,
    redo: Vec<T>,
    gesture: Option<T>,
}

impl<T: Clone> History<T> {
    pub fn new(original: T) -> Self {
        Self {
            original,
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
        }
    }

    pub fn reset(&mut self, original: T) {
        *self = Self::new(original);
    }

    pub fn has_undo_step(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn has_redo_step(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn original(&self) -> &T {
        &self.original
    }

    /// The uncommitted start of an ongoing grouped gesture, if any.
    pub fn gesture_start(&self) -> Option<&T> {
        self.gesture.as_ref()
    }

    /// The most recent completed Undo step, excluding an ongoing gesture.
    pub fn previous_undo(&self) -> Option<&T> {
        self.undo.last()
    }

    pub fn clear_redo(&mut self) {
        self.redo.clear();
    }

    pub fn clear_steps(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.gesture = None;
    }

    pub fn record(&mut self, before: T) {
        if self.gesture.is_none() {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    pub fn begin_gesture(&mut self, current: &T) {
        self.gesture.get_or_insert_with(|| current.clone());
    }

    pub fn end_gesture(&mut self, current: &T, equal: impl FnOnce(&T, &T) -> bool) {
        if let Some(before) = self.gesture.take()
            && !equal(&before, current)
        {
            self.record(before);
        }
    }

    /// Inspect a restore before applying it locally or sending it to a device.
    pub fn target(
        &self,
        action: HistoryAction,
        current: &T,
        equal: impl Fn(&T, &T) -> bool,
    ) -> Option<&T> {
        let gesture = self.gesture.as_ref().filter(|base| !equal(base, current));
        match action {
            HistoryAction::Undo => gesture.or_else(|| self.undo.last()),
            HistoryAction::Redo if gesture.is_none() => self.redo.last(),
            HistoryAction::Redo => None,
            HistoryAction::RevertToOriginal if !equal(&self.original, current) => {
                Some(&self.original)
            }
            HistoryAction::RevertToOriginal => None,
        }
    }

    /// Revert is itself one undoable edit.
    pub fn apply(
        &mut self,
        action: HistoryAction,
        current: &mut T,
        equal: impl Fn(&T, &T) -> bool,
    ) -> bool {
        self.end_gesture(current, &equal);
        match action {
            HistoryAction::Undo => {
                let Some(target) = self.undo.pop() else {
                    return false;
                };
                self.redo.push(std::mem::replace(current, target));
            }
            HistoryAction::Redo => {
                let Some(target) = self.redo.pop() else {
                    return false;
                };
                self.undo.push(std::mem::replace(current, target));
            }
            HistoryAction::RevertToOriginal => {
                if equal(current, &self.original) {
                    return false;
                }
                self.record(std::mem::replace(current, self.original.clone()));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{History, HistoryAction::*};

    #[test]
    fn multiple_steps_redo_branch_revert_and_reset() {
        let eq = i32::eq;
        let mut value = 0;
        let mut history = History::new(value);
        for next in [1, 2, 3] {
            history.record(std::mem::replace(&mut value, next));
        }
        for expected in [2, 1, 0] {
            assert!(history.apply(Undo, &mut value, eq));
            assert_eq!(value, expected);
        }
        assert!(!history.apply(Undo, &mut value, eq));
        assert!(history.apply(Redo, &mut value, eq));
        history.record(std::mem::replace(&mut value, 4));
        assert!(!history.apply(Redo, &mut value, eq));
        assert_eq!(history.target(RevertToOriginal, &value, eq), Some(&0));
        assert!(history.apply(RevertToOriginal, &mut value, eq));
        assert_eq!(value, 0);
        assert!(history.apply(Undo, &mut value, eq));
        assert_eq!(value, 4);

        history.reset(value);
        for action in [Undo, Redo, RevertToOriginal] {
            assert!(!history.apply(action, &mut value, eq));
        }
        history.record(std::mem::replace(&mut value, 5));
        assert!(history.apply(RevertToOriginal, &mut value, eq));
        assert_eq!(value, 4);
    }

    #[test]
    fn gesture_groups_samples_and_a_round_trip_preserves_redo() {
        let eq = i32::eq;
        let mut value = 0;
        let mut history = History::new(value);
        history.begin_gesture(&value);
        for next in [1, 2, 3] {
            history.record(std::mem::replace(&mut value, next));
        }
        assert_eq!(history.target(Undo, &value, eq), Some(&0));
        assert!(history.apply(Undo, &mut value, eq));
        assert_eq!(value, 0);
        assert!(!history.apply(Undo, &mut value, eq));

        history.begin_gesture(&value);
        for next in [2, 1, 0] {
            history.record(std::mem::replace(&mut value, next));
        }
        history.end_gesture(&value, eq);
        assert!(history.apply(Redo, &mut value, eq));
        assert_eq!(value, 3);
    }
}
