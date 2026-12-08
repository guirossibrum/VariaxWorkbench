//! Owned, offline dialog lists. No device, file publication or wire writes.

use std::collections::BTreeSet;

/// The macOS HD rename prompt accepts a nonempty name up to 18 UTF-16 units.
pub fn valid_dialog_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('\0') && name.encode_utf16().count() <= 18
}

/// A decoded name and the six original offset bit patterns in slot order.
/// The caller owns decoding the source's name framing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedTuning {
    pub name: Vec<u8>,
    pub offset_bits: [u32; 6],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionMode {
    Replace,
    Toggle,
    Range,
}

/// Local guitar and user lists with independent, ordered multi-selection.
/// Guitar-to-user copy is local; no device-bound actions are inferred here.
#[derive(Clone, Debug, Default)]
pub struct TuningLists {
    guitar: Vec<OwnedTuning>,
    user: Vec<OwnedTuning>,
    guitar_selection: BTreeSet<usize>,
    user_selection: BTreeSet<usize>,
    guitar_anchor: Option<usize>,
    user_anchor: Option<usize>,
}

impl TuningLists {
    pub fn new(guitar: Vec<OwnedTuning>, user: Vec<OwnedTuning>) -> Self {
        Self {
            guitar,
            user,
            ..Self::default()
        }
    }

    pub fn guitar(&self) -> &[OwnedTuning] {
        &self.guitar
    }
    pub fn user(&self) -> &[OwnedTuning] {
        &self.user
    }
    pub fn sync_user(&mut self, user: &[OwnedTuning]) -> bool {
        if self.user == user {
            return false;
        }
        self.user = user.to_vec();
        self.user_selection.clear();
        self.user_anchor = None;
        true
    }
    pub fn guitar_selection(&self) -> &BTreeSet<usize> {
        &self.guitar_selection
    }
    pub fn user_selection(&self) -> &BTreeSet<usize> {
        &self.user_selection
    }

    pub fn select_guitar(&mut self, index: usize, mode: SelectionMode) -> Result<(), &'static str> {
        select(
            &mut self.guitar_selection,
            &mut self.guitar_anchor,
            self.guitar.len(),
            index,
            mode,
        )
    }

    pub fn select_user(&mut self, index: usize, mode: SelectionMode) -> Result<(), &'static str> {
        select(
            &mut self.user_selection,
            &mut self.user_anchor,
            self.user.len(),
            index,
            mode,
        )
    }

    /// Append selected guitar entries in list order, as the copy button does.
    pub fn copy_guitar_to_user(&mut self) -> usize {
        let count = self.guitar_selection.len();
        self.user.extend(
            self.guitar_selection
                .iter()
                .map(|&index| self.guitar[index].clone()),
        );
        count
    }

    /// Rename one selected user entry. Unchanged names are a no-op; another
    /// exact match is rejected by the original dialog before the setter runs.
    pub fn rename_user(&mut self, name: Vec<u8>) -> Result<bool, &'static str> {
        if self.user_selection.len() != 1 {
            return Err("select one user tuning");
        }
        if !std::str::from_utf8(&name).is_ok_and(valid_dialog_name) {
            return Err("use a nonempty tuning name within the 18-unit limit");
        }
        let index = *self.user_selection.first().expect("one selected entry");
        if self.user[index].name == name {
            return Ok(false);
        }
        if self.user.iter().any(|entry| entry.name == name) {
            return Err("user tuning name already exists");
        }
        self.user[index].name = name;
        Ok(true)
    }

    /// Delete selected user entries without invalidating earlier indices.
    pub fn delete_user(&mut self) -> usize {
        let selected = std::mem::take(&mut self.user_selection);
        let count = selected.len();
        if count > 0 {
            self.user_anchor = None;
        }
        for index in selected.into_iter().rev() {
            self.user.remove(index);
        }
        count
    }
}

fn select(
    selection: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    len: usize,
    index: usize,
    mode: SelectionMode,
) -> Result<(), &'static str> {
    if index >= len {
        return Err("tuning index is out of range");
    }
    match mode {
        SelectionMode::Replace => {
            selection.clear();
            selection.insert(index);
            *anchor = Some(index);
        }
        SelectionMode::Toggle => {
            if !selection.remove(&index) {
                selection.insert(index);
            }
            *anchor = Some(index);
        }
        SelectionMode::Range => {
            if let Some(start) = *anchor {
                selection.clear();
                selection.extend(start.min(index)..=start.max(index));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning(name: &[u8], bits: u32) -> OwnedTuning {
        OwnedTuning {
            name: name.into(),
            offset_bits: [bits; 6],
        }
    }

    #[test]
    fn multi_selection_copy_preserves_list_order_and_exact_bits() {
        let mut lists = TuningLists::new(
            vec![tuning(b"A", 1), tuning(b"B", 0x7fc05312), tuning(b"C", 3)],
            vec![tuning(b"Existing", 4)],
        );
        lists.select_guitar(2, SelectionMode::Replace).unwrap();
        lists.select_guitar(0, SelectionMode::Toggle).unwrap();
        assert_eq!(lists.copy_guitar_to_user(), 2);
        assert_eq!(
            lists.user(),
            &[tuning(b"Existing", 4), tuning(b"A", 1), tuning(b"C", 3)]
        );
        assert_eq!(lists.guitar()[1].offset_bits, [0x7fc05312; 6]);
        assert_eq!(
            lists.guitar_selection().iter().copied().collect::<Vec<_>>(),
            [0, 2]
        );
    }

    #[test]
    fn rename_and_multi_delete_observe_selection_and_duplicate_rules() {
        let mut lists = TuningLists::new(
            vec![],
            vec![
                tuning(b"A", 1),
                tuning(b"B", 2),
                tuning(b"C", 3),
                tuning(b"D", 4),
            ],
        );
        assert!(lists.rename_user(b"X".to_vec()).is_err());
        lists.select_user(1, SelectionMode::Replace).unwrap();
        assert_eq!(lists.rename_user(b"B".to_vec()), Ok(false));
        assert!(lists.rename_user(Vec::new()).is_err());
        assert!(lists.rename_user(b"A".to_vec()).is_err());
        assert_eq!(lists.rename_user(b"b".to_vec()), Ok(true));
        lists.select_user(3, SelectionMode::Toggle).unwrap();
        assert!(lists.rename_user(b"X".to_vec()).is_err());
        assert_eq!(lists.delete_user(), 2);
        assert_eq!(lists.user(), &[tuning(b"A", 1), tuning(b"C", 3)]);
        assert!(lists.user_selection().is_empty());
        assert_eq!(lists.delete_user(), 0);
    }

    #[test]
    fn invalid_selection_preserves_existing_selection() {
        let mut lists = TuningLists::new(vec![tuning(b"A", 0)], vec![]);
        lists.select_guitar(0, SelectionMode::Replace).unwrap();
        assert!(lists.select_guitar(1, SelectionMode::Replace).is_err());
        assert_eq!(
            lists.guitar_selection().iter().copied().collect::<Vec<_>>(),
            [0]
        );
        assert!(lists.select_user(0, SelectionMode::Toggle).is_err());
    }

    #[test]
    fn syncing_another_tabs_changes_clears_stale_selection() {
        let mut first = TuningLists::new(vec![], vec![tuning(b"A", 0), tuning(b"B", 0)]);
        let mut second = first.clone();
        second.select_user(1, SelectionMode::Replace).unwrap();
        first.select_user(0, SelectionMode::Replace).unwrap();
        first.delete_user();
        assert!(second.sync_user(first.user()));
        assert!(second.user_selection().is_empty());
        assert_eq!(second.user(), &[tuning(b"B", 0)]);
        assert!(!second.sync_user(first.user()));
    }

    #[test]
    fn rename_prompt_rejects_empty_nul_and_names_over_18_utf16_units() {
        assert!(!valid_dialog_name(""));
        assert!(!valid_dialog_name("A\0B"));
        assert!(valid_dialog_name(&"é".repeat(18)));
        assert!(!valid_dialog_name(&"A".repeat(19)));
        assert!(valid_dialog_name(&"🎸".repeat(9)));
        assert!(!valid_dialog_name(&"🎸".repeat(10)));
    }

    #[test]
    fn range_selection_uses_the_last_anchor_and_replaces_the_range() {
        let mut lists = TuningLists::new(
            vec![tuning(b"A", 0), tuning(b"B", 0), tuning(b"C", 0)],
            vec![],
        );
        lists.select_guitar(1, SelectionMode::Range).unwrap();
        assert!(lists.guitar_selection().is_empty());
        lists.select_guitar(2, SelectionMode::Replace).unwrap();
        lists.select_guitar(0, SelectionMode::Range).unwrap();
        assert_eq!(
            lists.guitar_selection().iter().copied().collect::<Vec<_>>(),
            [0, 1, 2]
        );
        lists.select_guitar(1, SelectionMode::Range).unwrap();
        assert_eq!(
            lists.guitar_selection().iter().copied().collect::<Vec<_>>(),
            [1, 2]
        );
    }
}
