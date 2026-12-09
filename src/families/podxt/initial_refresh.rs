//! Decisions between the checked program read and edited-buffer continuation.

use line6_devices::family::podxt::{BankKind, Location};

/// Choice made for the open, dirty file or new tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Save,
    Discard,
    Cancel,
}

/// The next operation. The caller performs saves and device I/O.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    AskSave,
    Save,
    SendOpenBuffer,
    ReadEdited(Location),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ask,
    Save,
    Send,
    Read,
    Done,
}

/// A first refresh after the program-read link has been checked and released.
/// A missing program ends the refresh without asking or issuing another read.
pub struct InitialRefresh {
    program: Option<Location>,
    state: State,
}

impl InitialRefresh {
    pub fn after_program_release(
        program: Option<Location>,
        dirty: bool,
        checked_release: Result<(), String>,
    ) -> Result<Self, String> {
        checked_release?;
        if program.is_some_and(|channel| channel.kind() != BankKind::Tones) {
            return Err("The current PODxt program must be a tone channel.".into());
        }
        Ok(Self {
            program,
            state: if program.is_none() {
                State::Done
            } else if dirty {
                State::Ask
            } else {
                State::Read
            },
        })
    }

    pub fn next(&self) -> Next {
        match self.state {
            State::Ask => Next::AskSave,
            State::Save => Next::Save,
            State::Send => Next::SendOpenBuffer,
            State::Read => Next::ReadEdited(self.program.expect("read requires a program")),
            State::Done => Next::Done,
        }
    }

    pub fn choose(&mut self, choice: Choice) -> Result<(), &'static str> {
        if self.state != State::Ask {
            return Err("No save decision is pending.");
        }
        self.state = match choice {
            Choice::Save => State::Save,
            Choice::Discard => State::Read,
            Choice::Cancel => State::Send,
        };
        Ok(())
    }

    /// The caller applies the original save-result policy. A cancelled save
    /// has the same continuation as Cancel in AskSave.
    pub fn saved(&mut self, continue_transition: bool) -> Result<(), &'static str> {
        if self.state != State::Save {
            return Err("No save is pending.");
        }
        self.state = if continue_transition {
            State::Read
        } else {
            State::Send
        };
        Ok(())
    }

    /// A failed send ends the continuation; it must not read edited state.
    pub fn sent(&mut self, result: Result<(), String>) -> Result<(), String> {
        if self.state != State::Send {
            return Err("No working-buffer send is pending.".into());
        }
        match result {
            Ok(()) => {
                self.state = State::Read;
                Ok(())
            }
            Err(error) => {
                self.state = State::Done;
                Err(error)
            }
        }
    }

    pub fn take_edited_read(&mut self) -> Option<Location> {
        if self.state != State::Read {
            return None;
        }
        self.state = State::Done;
        self.program
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(index: u16) -> Location {
        Location::new(BankKind::Tones, index).unwrap()
    }

    #[test]
    fn dirty_choices_preserve_order_and_use_the_initial_program() {
        for choice in [Choice::Save, Choice::Discard, Choice::Cancel] {
            let mut refresh =
                InitialRefresh::after_program_release(Some(channel(2)), true, Ok(())).unwrap();
            assert_eq!(refresh.next(), Next::AskSave);
            assert_eq!(refresh.take_edited_read(), None);
            refresh.choose(choice).unwrap();
            if choice == Choice::Save {
                assert_eq!(refresh.next(), Next::Save);
                refresh.saved(true).unwrap();
            } else if choice == Choice::Cancel {
                assert_eq!(refresh.next(), Next::SendOpenBuffer);
                assert_eq!(refresh.take_edited_read(), None);
                refresh.sent(Ok(())).unwrap();
            }
            assert_eq!(refresh.take_edited_read(), Some(channel(2)));
            assert_eq!(refresh.take_edited_read(), None);
        }
    }

    #[test]
    fn absent_program_and_failed_send_never_start_the_edited_read() {
        assert!(matches!(
            InitialRefresh::after_program_release(Some(channel(0)), true, Err("release failed".into())),
            Err(error) if error == "release failed"
        ));
        let mut absent = InitialRefresh::after_program_release(None, true, Ok(())).unwrap();
        assert_eq!(absent.next(), Next::Done);
        assert_eq!(absent.take_edited_read(), None);
        let mut refresh =
            InitialRefresh::after_program_release(Some(channel(0)), true, Ok(())).unwrap();
        refresh.choose(Choice::Save).unwrap();
        refresh.saved(false).unwrap();
        assert_eq!(refresh.next(), Next::SendOpenBuffer);
        assert_eq!(
            refresh.sent(Err("send failed".into())).unwrap_err(),
            "send failed"
        );
        assert_eq!(refresh.next(), Next::Done);
        assert_eq!(refresh.take_edited_read(), None);
    }

    #[test]
    fn clean_tone_continues_without_a_save_decision() {
        let mut refresh =
            InitialRefresh::after_program_release(Some(channel(7)), false, Ok(())).unwrap();
        assert_eq!(refresh.next(), Next::ReadEdited(channel(7)));
        assert!(refresh.choose(Choice::Discard).is_err());
        assert_eq!(refresh.take_edited_read(), Some(channel(7)));
    }
}
