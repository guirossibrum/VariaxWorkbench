//! Ordered file-browser deletion and per-folder decisions.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderDecision {
    Yes,
    YesToAll,
    No,
    NoToAll,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeleteStep {
    Folder(PathBuf),
    Finished,
    Cancelled,
}

/// Preserves the source order. Ordinary failures are recorded and processing
/// continues; Cancel stops later items and does not undo earlier moves.
pub struct FileDeleteQueue {
    remaining: VecDeque<PathBuf>,
    pending: Option<PathBuf>,
    folder_policy: Option<bool>,
    multi: bool,
    errors: Vec<String>,
}

impl FileDeleteQueue {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            multi: paths.len() > 1,
            remaining: paths.into(),
            pending: None,
            folder_policy: None,
            errors: Vec::new(),
        }
    }
    pub fn multiple(&self) -> bool {
        self.multi
    }
    pub fn errors(&self) -> &[String] {
        &self.errors
    }
    pub fn advance(
        &mut self,
        is_folder: impl Fn(&Path) -> bool,
        mut trash: impl FnMut(&Path) -> Result<(), String>,
    ) -> DeleteStep {
        if let Some(path) = &self.pending {
            return DeleteStep::Folder(path.clone());
        }
        while let Some(path) = self.remaining.pop_front() {
            if is_folder(&path) {
                match self.folder_policy {
                    None => {
                        self.pending = Some(path.clone());
                        return DeleteStep::Folder(path);
                    }
                    Some(false) => continue,
                    Some(true) => {}
                }
            }
            if let Err(error) = trash(&path) {
                self.errors.push(error);
            }
        }
        DeleteStep::Finished
    }
    pub fn decide(
        &mut self,
        decision: FolderDecision,
        mut trash: impl FnMut(&Path) -> Result<(), String>,
    ) -> DeleteStep {
        let Some(path) = self.pending.take() else {
            return DeleteStep::Finished;
        };
        match decision {
            FolderDecision::Cancel => {
                self.remaining.clear();
                return DeleteStep::Cancelled;
            }
            FolderDecision::YesToAll => self.folder_policy = Some(true),
            FolderDecision::NoToAll => self.folder_policy = Some(false),
            FolderDecision::Yes | FolderDecision::No => {}
        }
        if matches!(decision, FolderDecision::Yes | FolderDecision::YesToAll)
            && let Err(error) = trash(&path)
        {
            self.errors.push(error);
        }
        DeleteStep::Finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_folder_decisions_preserve_order_and_cancel_keeps_prior_moves() {
        for (choice, expected) in [
            (FolderDecision::YesToAll, vec!["a", "d1", "d2", "b"]),
            (FolderDecision::NoToAll, vec!["a", "b"]),
            (FolderDecision::Cancel, vec!["a"]),
        ] {
            let mut queue = FileDeleteQueue::new(
                ["a", "d1", "d2", "b"]
                    .into_iter()
                    .map(PathBuf::from)
                    .collect(),
            );
            let moved = std::cell::RefCell::new(Vec::new());
            let trash = |p: &Path| {
                moved.borrow_mut().push(p.to_string_lossy().to_string());
                Ok(())
            };
            let is_folder = |p: &Path| p.to_string_lossy().starts_with('d');
            assert_eq!(
                queue.advance(is_folder, trash),
                DeleteStep::Folder("d1".into())
            );
            let step = queue.decide(choice, trash);
            if choice != FolderDecision::Cancel {
                assert_eq!(queue.advance(is_folder, trash), DeleteStep::Finished);
            } else {
                assert_eq!(step, DeleteStep::Cancelled);
            }
            assert_eq!(*moved.borrow(), expected);
        }
    }
    #[test]
    fn no_skips_one_folder_and_failures_do_not_stop_later_files() {
        let mut queue = FileDeleteQueue::new(
            ["d1", "a", "d2", "b"]
                .into_iter()
                .map(PathBuf::from)
                .collect(),
        );
        let moved = std::cell::RefCell::new(Vec::new());
        let trash = |p: &Path| {
            moved.borrow_mut().push(p.to_path_buf());
            if p == Path::new("a") {
                Err("failed".into())
            } else {
                Ok(())
            }
        };
        let is_folder = |p: &Path| p.to_string_lossy().starts_with('d');
        assert_eq!(
            queue.advance(is_folder, trash),
            DeleteStep::Folder("d1".into())
        );
        queue.decide(FolderDecision::No, trash);
        assert_eq!(
            queue.advance(is_folder, trash),
            DeleteStep::Folder("d2".into())
        );
        queue.decide(FolderDecision::Yes, trash);
        assert_eq!(queue.advance(is_folder, trash), DeleteStep::Finished);
        assert_eq!(
            *moved.borrow(),
            [PathBuf::from("a"), "d2".into(), "b".into()]
        );
        assert_eq!(queue.errors(), ["failed"]);
    }
}
