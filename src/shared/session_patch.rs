//! Selection policy for a session copy of a device patch.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotSync {
    Synchronized,
    Unsynchronized,
}

impl SlotSync {
    pub fn from_modified(modified: bool) -> Self {
        if modified {
            Self::Unsynchronized
        } else {
            Self::Synchronized
        }
    }

    pub fn selection(self, source: SelectionSource) -> PatchSelection {
        match (self, source) {
            (Self::Unsynchronized, _) => PatchSelection::EditBuffer,
            (Self::Synchronized, SelectionSource::Editor) => PatchSelection::ProgramChange,
            (Self::Synchronized, SelectionSource::Hardware) => PatchSelection::Follow,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionSource {
    Editor,
    Hardware,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchSelection {
    ProgramChange,
    EditBuffer,
    Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowSelectionDecision {
    AskSave,
    RestoreLibrary,
    Resume,
}

pub const fn follow_standalone_needs_save(dirty: bool, is_library: bool) -> bool {
    dirty && !is_library
}

/// Match the editor's choice before a physical selector change replaces a
/// dirty standalone model with the parked guitar library.
pub const fn follow_physical_selection_decision(
    parked_library: bool,
    standalone_needs_save: bool,
    replay_locked: bool,
) -> FollowSelectionDecision {
    if parked_library && !replay_locked {
        if standalone_needs_save {
            FollowSelectionDecision::AskSave
        } else {
            FollowSelectionDecision::RestoreLibrary
        }
    } else {
        FollowSelectionDecision::Resume
    }
}

/// The modified working copies associated with one library or attachment.
/// Families retain their own saved baselines and history. The caller supplies
/// positions in the library's display and Sync order.
pub trait SessionCopies<Position> {
    type Patch;

    fn modified_copy(&self, position: Position) -> Option<&Self::Patch>;

    fn slot_sync(&self, position: Position) -> SlotSync {
        SlotSync::from_modified(self.modified_copy(position).is_some())
    }

    fn modified_items<'a>(
        &'a self,
        positions: impl IntoIterator<Item = Position>,
    ) -> impl Iterator<Item = (Position, &'a Self::Patch)>
    where
        Position: Copy,
        Self::Patch: 'a,
    {
        positions
            .into_iter()
            .filter_map(|position| Some((position, self.modified_copy(position)?)))
    }
}

impl<Position: Ord, Patch> SessionCopies<Position> for std::collections::BTreeMap<Position, Patch> {
    type Patch = Patch;

    fn modified_copy(&self, position: Position) -> Option<&Patch> {
        self.get(&position)
    }
}

#[cfg(test)]
mod tests {
    use super::{FollowSelectionDecision as Decision, follow_physical_selection_decision};

    #[test]
    fn physical_follow_prompts_only_for_a_dirty_standalone_document() {
        assert_eq!(
            follow_physical_selection_decision(true, true, false),
            Decision::AskSave
        );
        assert_eq!(
            follow_physical_selection_decision(true, false, false),
            Decision::RestoreLibrary
        );
        assert_eq!(
            follow_physical_selection_decision(false, true, false),
            Decision::Resume
        );
        assert_eq!(
            follow_physical_selection_decision(true, true, true),
            Decision::Resume
        );
    }
}
