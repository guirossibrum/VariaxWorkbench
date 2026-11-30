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
