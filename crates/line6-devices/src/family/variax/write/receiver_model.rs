//! Test-only projection of the 3.10 static receiver trace in
//! docs/research/firmware-variax-dispatch.md. Inputs start at a known handler
//! entry with bytes delivered to the handler. The session and DSP bypass
//! trailers use individual receive polls, including the empty-queue value.
//! Observations describe only the supplied prefix. Re-entry, timing,
//! asynchronous notifications, and effects beyond the modeled flags and
//! edit buffer are outside this projection.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Reply(u8),
    Reload,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Waiting,
    Complete(&'static [Effect]),
    Unknown,
}

pub(crate) struct EditReceiver {
    pub(crate) words: [u64; 1092],
    pub(crate) session_enabled: bool,
    pub(crate) dsp_bypass: u8,
}

impl EditReceiver {
    pub(crate) fn receive(&mut self, opcode: u8, body: &[u8]) -> Outcome {
        match opcode {
            0x2a | 0x4c => {
                let Some((&argument, rest)) = body.split_first() else {
                    return Outcome::Waiting;
                };
                if opcode == 0x2a {
                    self.session_enabled = argument & 1 == 1;
                } else {
                    self.dsp_bypass = argument;
                }
                // Empty queue polls deliver no trailer. The first received
                // byte completes the handler without an EOX check.
                if rest.iter().all(|&poll| poll == 0xff) {
                    Outcome::Waiting
                } else {
                    Outcome::Complete(&[])
                }
            }
            0x43 => self.full(body),
            0x3b => self.difference(body),
            _ => Outcome::Unknown,
        }
    }

    fn full(&mut self, mut body: &[u8]) -> Outcome {
        let Some(count) = read_word(&mut body) else {
            return Outcome::Waiting;
        };
        if let Err(outcome) = self.write_run(&mut body, 0, count) {
            return outcome;
        }
        match body.first() {
            None => Outcome::Waiting,
            Some(0xf7) => {
                let (checksum, data) = self.words.split_last().unwrap();
                if data.iter().sum::<u64>() & 0xff_ffff == *checksum {
                    Outcome::Complete(&[Effect::Reload])
                } else {
                    Outcome::Complete(&[])
                }
            }
            Some(_) => Outcome::Complete(&[Effect::Reply(0x66)]),
        }
    }

    fn difference(&mut self, mut body: &[u8]) -> Outcome {
        loop {
            if body.first() == Some(&0xf7) {
                return Outcome::Complete(&[Effect::Reply(0x71), Effect::Reload]);
            }
            let Some(count) = read_word(&mut body) else {
                return Outcome::Waiting;
            };
            let Some(start) = read_word(&mut body) else {
                return Outcome::Waiting;
            };
            if let Err(outcome) = self.write_run(&mut body, start, count) {
                return outcome;
            }
        }
    }

    fn write_run(&mut self, body: &mut &[u8], start: usize, count: usize) -> Result<(), Outcome> {
        // The traced emulator has a 16-bit loop counter. The installed
        // processor's effective limit outside these bounded cases is unknown.
        if count > usize::from(u16::MAX) {
            return Err(Outcome::Unknown);
        }
        for index in start..start + count {
            let Some(word) = read_word(body) else {
                return Err(Outcome::Waiting);
            };
            let Some(destination) = self.words.get_mut(index) else {
                return Err(Outcome::Unknown);
            };
            *destination = word as u64;
        }
        Ok(())
    }
}

fn read_word(bytes: &mut &[u8]) -> Option<usize> {
    let (word, rest) = bytes.split_first_chunk::<6>()?;
    *bytes = rest;
    // The reader masks six low-first nibbles, including a premature EOX.
    Some(word.iter().rev().fold(0, |value, &nibble| {
        (value << 4) | usize::from(nibble & 0x0f)
    }))
}
