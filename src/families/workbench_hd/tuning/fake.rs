//! Synthetic-only HD tuning reads and local list actions.

use std::time::Duration;

use line6_devices::family::workbench_hd::dialog_frames;

use super::{OwnedTuning, SelectionMode, TuningLists};
use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};

#[derive(Debug)]
pub struct FakeTuningLink {
    replies: Vec<Option<Vec<u8>>>,
    fail_write: Option<usize>,
    fail_release: bool,
    writes: Vec<Vec<u8>>,
    read_windows: Vec<Duration>,
    release_attempted: bool,
    released: bool,
}

impl FakeTuningLink {
    pub fn new(
        replies: Vec<Option<Vec<u8>>>,
        fail_write: Option<usize>,
        fail_release: bool,
    ) -> Self {
        Self {
            replies,
            fail_write,
            fail_release,
            writes: Vec::new(),
            read_windows: Vec::new(),
            release_attempted: false,
            released: false,
        }
    }

    fn request(&mut self, index: usize) -> Result<OwnedTuning, String> {
        if self.release_attempted {
            return Err("fake tuning release already attempted".into());
        }
        let index_byte = u8::try_from(index).map_err(|_| "fake tuning index exceeds range")?;
        self.writes.push(dialog_frames::read_tuning(index_byte));
        if self.fail_write == Some(self.writes.len()) {
            return Err("synthetic tuning write failed".into());
        }
        self.read_windows.push(Duration::from_secs(5));
        let reply = self.replies[index]
            .as_ref()
            .ok_or("synthetic tuning read timed out")?;
        decode_reply(reply)
    }

    fn release(&mut self) -> Result<(), String> {
        if self.release_attempted {
            return Err("fake tuning release already attempted".into());
        }
        self.release_attempted = true;
        if self.fail_release {
            Err("synthetic tuning release failed".into())
        } else {
            self.released = true;
            Ok(())
        }
    }

    pub fn writes(&self) -> &[Vec<u8>] {
        &self.writes
    }
    pub fn read_windows(&self) -> &[Duration] {
        &self.read_windows
    }
    pub fn release_attempted(&self) -> bool {
        self.release_attempted
    }
    pub fn released(&self) -> bool {
        self.released
    }
    pub fn fixture_count(&self) -> usize {
        self.replies.len()
    }
}

/// A fake-backed dialog; this type has no native transport or discovery path.
#[derive(Debug)]
pub struct FakeTuningSession {
    link: FakeTuningLink,
    lists: TuningLists,
    active: bool,
    error: Option<String>,
    renaming: bool,
}

#[derive(Clone, Debug)]
pub enum TuningAction {
    SelectGuitar { index: usize, mode: SelectionMode },
    SelectUser { index: usize, mode: SelectionMode },
    CopyToUser,
    BeginRename,
    CancelRename,
    RenameUser(Vec<u8>),
    DeleteUsers,
    Close,
}

impl FakeTuningSession {
    pub fn open(mut link: FakeTuningLink, user: Vec<OwnedTuning>) -> Self {
        let mut guitar = Vec::new();
        let result = (0..link.replies.len()).try_for_each(|index| {
            if index > 10 {
                Err("synthetic tuning index is out of range".into())
            } else {
                link.request(index).map(|tuning| guitar.push(tuning))
            }
        });
        let error = result
            .err()
            .map(|error| combine_release(error, link.release()));
        Self {
            link,
            lists: TuningLists::new(guitar, user),
            active: error.is_none(),
            error,
            renaming: false,
        }
    }

    pub fn lists(&self) -> &TuningLists {
        &self.lists
    }
    pub fn sync_user(&mut self, user: &[OwnedTuning]) -> bool {
        if self.lists.sync_user(user) {
            self.renaming = false;
            true
        } else {
            false
        }
    }
    pub fn link(&self) -> &FakeTuningLink {
        &self.link
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn intent(&self, action: &TuningAction) -> WorkbenchHdIntent {
        match action {
            TuningAction::SelectGuitar { index, mode } => WorkbenchHdIntent::SelectHdGuitarTuning {
                index: *index,
                mode: *mode,
            },
            TuningAction::SelectUser { index, mode } => WorkbenchHdIntent::SelectHdUserTuning {
                index: *index,
                mode: *mode,
            },
            TuningAction::CopyToUser => WorkbenchHdIntent::CopyHdTuningToUser {
                count: self.lists.guitar_selection().len(),
            },
            TuningAction::BeginRename => WorkbenchHdIntent::BeginHdUserTuningRename,
            TuningAction::CancelRename => WorkbenchHdIntent::CancelHdUserTuningRename,
            TuningAction::RenameUser(_) => WorkbenchHdIntent::RenameHdUserTuning,
            TuningAction::DeleteUsers => WorkbenchHdIntent::DeleteHdUserTunings {
                count: self.lists.user_selection().len(),
            },
            TuningAction::Close => WorkbenchHdIntent::CloseHdTuningSimulation,
        }
    }

    pub fn apply(
        &mut self,
        action: TuningAction,
        input: WidgetInput,
        operation: &Operation,
    ) -> Result<(), String> {
        if !self.active {
            let intent = self.intent(&action);
            operation.workbench_hd_editor(input, intent, Disposition::Failed);
            return Err("synthetic tuning session is not active".into());
        }
        let mut no_op = false;
        if self.renaming
            && !matches!(
                &action,
                TuningAction::RenameUser(_) | TuningAction::CancelRename | TuningAction::Close
            )
        {
            operation.workbench_hd_editor(input, self.intent(&action), Disposition::Failed);
            return Err("finish or cancel the tuning rename first".into());
        }
        let (intent, result): (WorkbenchHdIntent, Result<(), String>) = match action {
            TuningAction::SelectGuitar { index, mode } => (
                WorkbenchHdIntent::SelectHdGuitarTuning { index, mode },
                self.lists.select_guitar(index, mode).map_err(str::to_owned),
            ),
            TuningAction::SelectUser { index, mode } => (
                WorkbenchHdIntent::SelectHdUserTuning { index, mode },
                self.lists.select_user(index, mode).map_err(str::to_owned),
            ),
            TuningAction::CopyToUser => {
                let count = self.lists.guitar_selection().len();
                no_op = count == 0;
                self.lists.copy_guitar_to_user();
                (WorkbenchHdIntent::CopyHdTuningToUser { count }, Ok(()))
            }
            TuningAction::BeginRename => {
                let result = if self.lists.user_selection().len() == 1 {
                    self.renaming = true;
                    Ok(())
                } else {
                    Err("select one user tuning".into())
                };
                (WorkbenchHdIntent::BeginHdUserTuningRename, result)
            }
            TuningAction::CancelRename => {
                no_op = !self.renaming;
                self.renaming = false;
                (WorkbenchHdIntent::CancelHdUserTuningRename, Ok(()))
            }
            TuningAction::RenameUser(name) => {
                let result = if !self.renaming {
                    Err("begin the tuning rename first".into())
                } else {
                    self.lists
                        .rename_user(name)
                        .map(|changed| {
                            no_op = !changed;
                            self.renaming = false;
                        })
                        .map_err(str::to_owned)
                };
                (WorkbenchHdIntent::RenameHdUserTuning, result)
            }
            TuningAction::DeleteUsers => {
                let count = self.lists.delete_user();
                no_op = count == 0;
                (WorkbenchHdIntent::DeleteHdUserTunings { count }, Ok(()))
            }
            TuningAction::Close => {
                self.active = false;
                self.renaming = false;
                let result = self.link.release();
                self.error = result.as_ref().err().cloned();
                (WorkbenchHdIntent::CloseHdTuningSimulation, result)
            }
        };
        let disposition = if no_op {
            Disposition::NoOp
        } else if result.is_ok() {
            Disposition::Applied
        } else {
            Disposition::Failed
        };
        operation.workbench_hd_editor(input, intent, disposition);
        result
    }
}

fn combine_release(error: String, release: Result<(), String>) -> String {
    match release {
        Ok(()) => error,
        Err(release) => format!("{error}; {release}"),
    }
}

/// Decode one synthetic reply from the 2.23 emulated framing. The original
/// host copies the 72 nibble bytes at offset eight into FromSysEx.
fn decode_reply(bytes: &[u8]) -> Result<OwnedTuning, String> {
    if bytes.len() != 81 || !bytes.starts_with(&[0xf0, 0, 1, 0x0c, 7, 5, 0x1b]) || bytes[80] != 0xf7
    {
        return Err("invalid synthetic tuning reply".into());
    }
    let mut words = [0u32; 12];
    for (word, nibbles) in words.iter_mut().zip(bytes[8..80].as_chunks::<6>().0) {
        for (offset, &nibble) in nibbles.iter().enumerate() {
            *word |= u32::from(nibble & 0x0f) << (offset * 4);
        }
    }
    let mut offset_bits = [0; 6];
    for (target, &word) in offset_bits.iter_mut().zip(&words[..6]) {
        let signed = ((word << 8) as i32) >> 8;
        *target = (((f64::from(signed) / 8_388_607.0) as f32) * 12.0).to_bits();
    }
    let mut name = Vec::with_capacity(18);
    for &word in &words[6..] {
        name.extend_from_slice(&[(word >> 16) as u8, (word >> 8) as u8, word as u8]);
    }
    while name.last() == Some(&b' ') {
        name.pop();
    }
    if let Some(end) = name.iter().position(|&byte| byte == 0) {
        name.truncate(end);
    }
    for byte in &mut name {
        if *byte < b' ' || *byte >= 0x80 {
            *byte = b'?';
        }
    }
    Ok(OwnedTuning { name, offset_bits })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::Endpoint;

    fn reply(index: u8, name: &[u8]) -> Vec<u8> {
        let mut bytes =
            dialog_frames::write_tuning(index, [0x800001, 0, 0x7fffff, 0, 0, 0], name).unwrap();
        bytes[6] = 0x1b;
        bytes
    }

    #[test]
    fn reads_and_local_multiselect_edits_do_not_write_guitar() {
        let link = FakeTuningLink::new(
            vec![Some(reply(0, b"Drop D")), Some(reply(1, b"Open G"))],
            None,
            false,
        );
        let mut session = FakeTuningSession::open(link, vec![]);
        assert!(session.active());
        assert_eq!(session.link().read_windows(), &[Duration::from_secs(5); 2]);
        assert_eq!(
            session.link().writes(),
            &[dialog_frames::read_tuning(0), dialog_frames::read_tuning(1)]
        );
        assert_eq!(session.lists().guitar()[0].name, b"Drop D");
        assert_eq!(
            f32::from_bits(session.lists().guitar()[0].offset_bits[0]),
            -12.0
        );
        assert_eq!(
            f32::from_bits(session.lists().guitar()[0].offset_bits[2]),
            12.0
        );
        let op = Operation::begin(Endpoint::WorkbenchHd);
        let run = |session: &mut FakeTuningSession, action| {
            session.apply(action, WidgetInput::Other, &op).unwrap()
        };
        run(
            &mut session,
            TuningAction::SelectGuitar {
                index: 1,
                mode: SelectionMode::Replace,
            },
        );
        run(
            &mut session,
            TuningAction::SelectGuitar {
                index: 0,
                mode: SelectionMode::Toggle,
            },
        );
        run(&mut session, TuningAction::CopyToUser);
        assert_eq!(session.lists().user()[0].name, b"Drop D");
        assert_eq!(session.lists().user()[1].name, b"Open G");
        run(
            &mut session,
            TuningAction::SelectUser {
                index: 0,
                mode: SelectionMode::Replace,
            },
        );
        run(&mut session, TuningAction::BeginRename);
        assert!(
            session
                .apply(
                    TuningAction::RenameUser(b"Open G".to_vec()),
                    WidgetInput::Other,
                    &op
                )
                .is_err()
        );
        run(&mut session, TuningAction::RenameUser(b"Custom".to_vec()));
        run(
            &mut session,
            TuningAction::SelectUser {
                index: 1,
                mode: SelectionMode::Toggle,
            },
        );
        run(&mut session, TuningAction::DeleteUsers);
        assert!(session.lists().user().is_empty());
        assert_eq!(session.link().writes().len(), 2);
        run(&mut session, TuningAction::Close);
        assert!(session.link().released());
        assert!(
            session
                .apply(TuningAction::CopyToUser, WidgetInput::Other, &op)
                .is_err()
        );
        assert_eq!(session.link().writes().len(), 2);
    }

    #[test]
    fn timeout_bad_frame_write_and_release_failures_stop_without_retry() {
        for link in [
            FakeTuningLink::new(vec![None], None, true),
            FakeTuningLink::new(vec![Some(vec![0; 81])], None, false),
            FakeTuningLink::new(vec![Some(reply(0, b"A"))], Some(1), false),
        ] {
            let session = FakeTuningSession::open(link, vec![]);
            assert!(!session.active());
            assert!(session.link().release_attempted());
            assert_eq!(session.link().writes().len(), 1);
            assert!(session.error().is_some());
        }
        let replies = (0..12).map(|index| Some(reply(index, b"A"))).collect();
        let too_many = FakeTuningSession::open(FakeTuningLink::new(replies, None, false), vec![]);
        assert!(!too_many.active());
        assert_eq!(too_many.link().writes().len(), 11);
        assert_eq!(too_many.lists().guitar().len(), 11);
        assert!(too_many.link().released());
        let mut malformed = reply(1, b"B");
        malformed[6] = 0x57;
        let session = FakeTuningSession::open(
            FakeTuningLink::new(
                vec![Some(reply(0, b"A")), Some(malformed), Some(reply(2, b"C"))],
                None,
                false,
            ),
            vec![],
        );
        assert!(!session.active());
        assert_eq!(session.lists().guitar().len(), 1);
        assert_eq!(session.lists().guitar()[0].name, b"A");
        assert_eq!(session.link().writes().len(), 2);
        assert_eq!(session.link().read_windows(), &[Duration::from_secs(5); 2]);
        assert!(session.link().released());
        let mut session = FakeTuningSession::open(
            FakeTuningLink::new(vec![Some(reply(0, b"A"))], None, true),
            vec![],
        );
        let op = Operation::begin(Endpoint::WorkbenchHd);
        assert!(
            session
                .apply(TuningAction::Close, WidgetInput::Other, &op)
                .is_err()
        );
        assert!(session.link().release_attempted());
        assert!(!session.link().released());
        assert!(
            session
                .apply(TuningAction::Close, WidgetInput::Other, &op)
                .is_err()
        );
        assert_eq!(session.link().writes().len(), 1);
    }

    #[test]
    fn callback_does_not_add_a_selector_match_the_original_did_not_make() {
        let mut bytes = reply(0, b"A");
        bytes[7] = 42;
        bytes[8] |= 0x10;
        let mut session =
            FakeTuningSession::open(FakeTuningLink::new(vec![Some(bytes)], None, false), vec![]);
        assert!(session.active());
        assert_eq!(session.lists().guitar()[0].name, b"A");
        assert_eq!(
            f32::from_bits(session.lists().guitar()[0].offset_bits[0]),
            -12.0
        );
        let op = Operation::begin(Endpoint::WorkbenchHd);
        session
            .apply(TuningAction::Close, WidgetInput::Other, &op)
            .unwrap();
        assert!(session.link().released());
    }

    #[test]
    fn list_actions_record_typed_redacted_outcomes() {
        use crate::session_log::{SessionLog, Severity};
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
        let op = Operation::with_log(&log, Endpoint::WorkbenchHd);
        let mut session = FakeTuningSession::open(
            FakeTuningLink::new(vec![], None, false),
            vec![OwnedTuning {
                name: b"Private name".to_vec(),
                offset_bits: [0; 6],
            }],
        );
        session
            .apply(
                TuningAction::SelectUser {
                    index: 0,
                    mode: SelectionMode::Replace,
                },
                WidgetInput::Pointer,
                &op,
            )
            .unwrap();
        session
            .apply(TuningAction::BeginRename, WidgetInput::Pointer, &op)
            .unwrap();
        session
            .apply(
                TuningAction::RenameUser(b"Secret name".to_vec()),
                WidgetInput::Keyboard,
                &op,
            )
            .unwrap();
        session
            .apply(TuningAction::Close, WidgetInput::Other, &op)
            .unwrap();
        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        for intent in [
            "select_hd_user_tuning",
            "begin_hd_user_tuning_rename",
            "rename_hd_user_tuning",
            "close_hd_tuning_simulation",
        ] {
            assert!(rows.iter().any(|row| row["action"]["intent"] == intent && row["disposition"] == "applied"));
        }
        assert!(!text.contains("Private name"));
        assert!(!text.contains("Secret name"));
    }
}
