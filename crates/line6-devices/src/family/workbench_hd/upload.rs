//! Offline Workbench HD 2.15 upload frame construction.
//!
//! This encoder does not open a route or send to hardware. Device response
//! and receiver behavior remain unresolved under #506.

/// Number of 24-bit words in a Workbench HD program.
pub const PROGRAM_WORDS: usize = 1092;
/// Complete SysEx frame size including header and terminator.
pub const EDIT_FRAME_LEN: usize = 6572;
/// The original transfer machine waits this long for each guitar event.
pub const EVENT_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Construct the source-traced `WB2GuitarComm::SendEditBuffer` / `SendPreset`
/// 0x43 frame from a complete image. Each word's low six nibbles are sent
/// least-significant first, matching the source-traced payload layout.
///
/// Reject non-24-bit words rather than silently discarding data.
pub fn edit_buffer_frame(words: &[u32]) -> Result<Vec<u8>, String> {
    if words.len() != PROGRAM_WORDS {
        return Err(format!(
            "Workbench HD program must contain {PROGRAM_WORDS} words."
        ));
    }
    if words.iter().any(|word| *word > 0x00ff_ffff) {
        return Err("Workbench HD program words must fit in 24 bits.".into());
    }
    let mut frame = Vec::with_capacity(EDIT_FRAME_LEN);
    frame.extend_from_slice(&[
        0xf0, 0, 1, 0x0c, 7, 5, 0x43, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    for word in words {
        for shift in [0, 4, 8, 12, 16, 20] {
            frame.push(((word >> shift) & 0xf) as u8);
        }
    }
    frame.push(0xf7);
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn zero_program_matches_the_source_traced_digest() {
        let frame = edit_buffer_frame(&[0; PROGRAM_WORDS]).unwrap();
        assert_eq!(frame.len(), EDIT_FRAME_LEN);
        assert_eq!(
            format!("{:x}", Sha256::digest(&frame)),
            "059fcf144e7b4b697696ce8d12634babe43847039a6ce8746a94088d2b07a16d"
        );
    }

    #[test]
    fn words_are_encoded_low_nibble_first_without_changing_neighbors() {
        let mut words = [0; PROGRAM_WORDS];
        words[0] = 0xabcdef;
        words[1] = 0x123456;
        words[PROGRAM_WORDS - 1] = 0xfedcba;
        let frame = edit_buffer_frame(&words).unwrap();
        assert_eq!(&frame[19..31], &[15, 14, 13, 12, 11, 10, 6, 5, 4, 3, 2, 1]);
        assert_eq!(
            &frame[EDIT_FRAME_LEN - 7..],
            &[10, 11, 12, 13, 14, 15, 0xf7]
        );
    }

    #[test]
    fn rejects_incomplete_and_non_24_bit_programs() {
        assert!(edit_buffer_frame(&[0; PROGRAM_WORDS - 1]).is_err());
        assert!(edit_buffer_frame(&[0; PROGRAM_WORDS + 1]).is_err());
        let mut words = [0; PROGRAM_WORDS];
        words[5] = 0x0100_0000;
        assert!(edit_buffer_frame(&words).is_err());
    }
}

/// Synthetic transfer event. This state machine performs no transport I/O.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Ack,
    Negative,
    Timeout,
    SendFailed,
}

/// Classify a complete reply for the source-traced upload transaction.
/// An unrelated or incomplete frame does not satisfy the current wait.
pub fn classify_reply(request: &[u8], frame: &[u8]) -> Option<Reply> {
    match request.get(6) {
        Some(0x43 | 0x61) => match frame {
            [0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7] => Some(Reply::Ack),
            [0xf0, 0, 1, 0x0c, 7, 5, 0x66, 0xf7] => Some(Reply::Negative),
            _ => None,
        },
        Some(0x21)
            if request.len() == 21
                && frame.len() == 35
                && frame.starts_with(&request[..20])
                && frame.last() == Some(&0xf7) =>
        {
            Some(Reply::Ack)
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Succeeded,
    Failed,
}

/// The next message in a synthetic source-traced transfer. The consumer must
/// wait up to five seconds for the associated event and pass the result back.
#[derive(Debug, PartialEq, Eq)]
pub enum TransferStep {
    Send(Vec<u8>),
    Finished(TransferStatus),
}

#[derive(Clone, Copy)]
enum Phase {
    Edit,
    Store,
    Checksum,
    Finished(TransferStatus),
}

/// Host-side sequencing model. This has no native link or gate admission.
pub struct Transfer {
    frame: Vec<u8>,
    slot: Option<super::PresetSlot>,
    firmware: u32,
    phase: Phase,
    status: TransferStatus,
}

impl Transfer {
    pub fn slot(&self) -> Option<super::PresetSlot> {
        self.slot
    }

    pub fn is_store(&self) -> bool {
        self.slot.is_some()
    }

    pub fn edit(words: &[u32]) -> Result<Self, String> {
        Ok(Self {
            frame: edit_buffer_frame(words)?,
            slot: None,
            firmware: 0,
            phase: Phase::Edit,
            status: TransferStatus::Succeeded,
        })
    }

    pub fn store(words: &[u32], slot: super::PresetSlot, firmware: u32) -> Result<Self, String> {
        Ok(Self {
            frame: edit_buffer_frame(words)?,
            slot: Some(slot),
            firmware,
            phase: Phase::Edit,
            status: TransferStatus::Succeeded,
        })
    }

    pub fn step(&self) -> TransferStep {
        match self.phase {
            Phase::Edit => TransferStep::Send(self.frame.clone()),
            Phase::Store => TransferStep::Send(vec![
                0xf0,
                0,
                1,
                0x0c,
                7,
                5,
                0x61,
                self.slot.expect("store has a slot").0,
                0xf7,
            ]),
            Phase::Checksum => TransferStep::Send(vec![
                0xf0,
                0,
                1,
                0x0c,
                7,
                5,
                0x21,
                self.slot.expect("checksum has a slot").0,
                9,
                12,
                12,
                0,
                0,
                0,
                11,
                12,
                12,
                0,
                0,
                0,
                0xf7,
            ]),
            Phase::Finished(status) => TransferStep::Finished(status),
        }
    }

    /// Advance after one send and its event. On the 0x61 event, HD attempts
    /// checksum even for a negative reply; timeout and send failure stop it.
    /// A checksum failure does not replace the preceding store status.
    pub fn complete(&mut self, reply: Reply) {
        match self.phase {
            Phase::Edit => {
                if reply != Reply::Ack {
                    self.phase = Phase::Finished(TransferStatus::Failed);
                } else if self.slot.is_some() {
                    self.phase = Phase::Store;
                } else {
                    self.phase = Phase::Finished(TransferStatus::Succeeded);
                }
            }
            Phase::Store => {
                if matches!(reply, Reply::Timeout | Reply::SendFailed) {
                    self.phase = Phase::Finished(TransferStatus::Failed);
                } else {
                    if reply == Reply::Negative {
                        self.status = TransferStatus::Failed;
                    }
                    self.phase = if self.firmware >= 0x0200_006a {
                        Phase::Checksum
                    } else {
                        Phase::Finished(self.status)
                    };
                }
            }
            Phase::Checksum => self.phase = Phase::Finished(self.status),
            Phase::Finished(_) => {}
        }
    }
}

#[cfg(test)]
mod sequence_tests {
    use super::*;

    fn opcode(step: TransferStep) -> u8 {
        let TransferStep::Send(frame) = step else {
            panic!("expected message")
        };
        frame[6]
    }

    #[test]
    fn edit_ends_after_one_43_with_no_store_or_readback() {
        let mut transfer = Transfer::edit(&[0; PROGRAM_WORDS]).unwrap();
        assert_eq!(opcode(transfer.step()), 0x43);
        transfer.complete(Reply::Ack);
        assert_eq!(
            transfer.step(),
            TransferStep::Finished(TransferStatus::Succeeded)
        );
    }

    #[test]
    fn store_waits_for_successful_43_before_61_and_checksum() {
        assert_eq!(EVENT_WAIT, std::time::Duration::from_millis(5000));
        let slot = super::super::PresetSlot::new(11, 4).unwrap();
        let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
        assert_eq!(opcode(transfer.step()), 0x43);
        transfer.complete(Reply::Ack);
        assert_eq!(
            transfer.step(),
            TransferStep::Send(vec![0xf0, 0, 1, 0x0c, 7, 5, 0x61, 59, 0xf7])
        );
        transfer.complete(Reply::Ack);
        assert_eq!(
            transfer.step(),
            TransferStep::Send(vec![
                0xf0, 0, 1, 0x0c, 7, 5, 0x21, 59, 9, 12, 12, 0, 0, 0, 11, 12, 12, 0, 0, 0, 0xf7
            ])
        );
        transfer.complete(Reply::Timeout);
        assert_eq!(
            transfer.step(),
            TransferStep::Finished(TransferStatus::Succeeded)
        );
    }

    #[test]
    fn failures_stop_or_keep_checksum_as_the_original_does() {
        let slot = super::super::PresetSlot::new(0, 0).unwrap();
        for reply in [Reply::Negative, Reply::Timeout, Reply::SendFailed] {
            let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
            transfer.complete(reply);
            assert_eq!(
                transfer.step(),
                TransferStep::Finished(TransferStatus::Failed)
            );
        }
        for reply in [Reply::Timeout, Reply::SendFailed] {
            let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
            transfer.complete(Reply::Ack);
            transfer.complete(reply);
            assert_eq!(
                transfer.step(),
                TransferStep::Finished(TransferStatus::Failed)
            );
        }
        let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
        transfer.complete(Reply::Ack);
        transfer.complete(Reply::Negative);
        assert_eq!(opcode(transfer.step()), 0x21);
        transfer.complete(Reply::Ack);
        assert_eq!(
            transfer.step(),
            TransferStep::Finished(TransferStatus::Failed)
        );
        let mut old = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_0069).unwrap();
        old.complete(Reply::Ack);
        old.complete(Reply::Ack);
        assert_eq!(
            old.step(),
            TransferStep::Finished(TransferStatus::Succeeded)
        );
    }

    #[test]
    fn reply_classifier_requires_the_matching_complete_frame() {
        let request = edit_buffer_frame(&[0; PROGRAM_WORDS]).unwrap();
        let ack = [0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7];
        assert_eq!(classify_reply(&request, &ack), Some(Reply::Ack));
        let mut negative = ack;
        negative[6] = 0x66;
        assert_eq!(classify_reply(&request, &negative), Some(Reply::Negative));
        let mut wrong_guitar = ack;
        wrong_guitar[5] = 4;
        assert_eq!(classify_reply(&request, &wrong_guitar), None);
        assert_eq!(classify_reply(&request, &ack[..7]), None);
        let slot = super::super::PresetSlot::new(0, 0).unwrap();
        let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
        transfer.complete(Reply::Ack);
        transfer.complete(Reply::Ack);
        let TransferStep::Send(checksum) = transfer.step() else {
            panic!("checksum request")
        };
        assert_eq!(classify_reply(&checksum, &ack), None);
        let mut response = vec![0; 35];
        response[..20].copy_from_slice(&checksum[..20]);
        response[34] = 0xf7;
        assert_eq!(classify_reply(&checksum, &response), Some(Reply::Ack));
        response[7] = 1;
        assert_eq!(classify_reply(&checksum, &response), None);
    }
}

/// A fake-only transport for exercising the sequencing model without a device.
pub mod fake {
    use super::{EVENT_WAIT, Reply, Transfer, TransferStatus, TransferStep, classify_reply};
    use crate::midi::{Assembler, Event};
    use std::{collections::VecDeque, time::Duration};

    /// Delayed packet chunks for one synthetic request and reply window.
    pub type Exchange = Vec<(Duration, Vec<u8>)>;

    #[derive(Debug, PartialEq, Eq)]
    pub struct Sent {
        pub bytes: Vec<u8>,
        pub wait: Duration,
    }

    /// All sends and replies are in-memory. An exhausted script fails closed.
    #[derive(Debug, Default)]
    pub struct Wire {
        pub sent: Vec<Sent>,
        pub replies: VecDeque<Reply>,
        /// Per-send packet scripts. Delays are relative to the prior packet.
        pub packets: Option<VecDeque<Exchange>>,
        /// Simulated time spent waiting for each event.
        pub elapsed: Vec<Duration>,
    }

    impl Wire {
        pub fn send(&mut self, bytes: Vec<u8>) -> Reply {
            let request = bytes.clone();
            self.sent.push(Sent {
                bytes,
                wait: EVENT_WAIT,
            });
            let Some(scripts) = &mut self.packets else {
                return self.replies.pop_front().unwrap_or(Reply::Timeout);
            };
            let mut decoder = Assembler::default();
            let mut elapsed = Duration::ZERO;
            for (delay, bytes) in scripts.pop_front().unwrap_or_default() {
                elapsed = elapsed.saturating_add(delay);
                if elapsed >= EVENT_WAIT {
                    break;
                }
                let Ok(events) = decoder.feed(&bytes) else {
                    break;
                };
                for event in events {
                    if let Event::Sysex(frame) = event
                        && let Some(reply) = classify_reply(&request, &frame)
                    {
                        self.elapsed.push(elapsed);
                        return reply;
                    }
                }
            }
            self.elapsed.push(EVENT_WAIT);
            Reply::Timeout
        }

        pub fn run(&mut self, transfer: &mut Transfer) -> TransferStatus {
            loop {
                match transfer.step() {
                    TransferStep::Finished(status) => return status,
                    TransferStep::Send(bytes) => {
                        let reply = self.send(bytes);
                        transfer.complete(reply);
                    }
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::family::workbench_hd::{PresetSlot, upload::PROGRAM_WORDS};

        #[test]
        fn packet_wait_ignores_unrelated_frames_and_expires_at_five_seconds() {
            let ack = vec![0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7];
            let mut wrong = ack.clone();
            wrong[5] = 4;
            let mut wire = Wire {
                packets: Some(
                    vec![vec![
                        (Duration::from_secs(1), wrong),
                        (Duration::from_secs(4), ack),
                    ]]
                    .into(),
                ),
                ..Wire::default()
            };
            let mut transfer = Transfer::edit(&[0; PROGRAM_WORDS]).unwrap();
            assert_eq!(wire.run(&mut transfer), TransferStatus::Failed);
            assert_eq!(wire.elapsed, [Duration::from_secs(5)]);
            assert_eq!(wire.sent.len(), 1);
        }

        #[test]
        fn fake_wire_exercises_message_order_and_failure_without_device_io() {
            let slot = PresetSlot::new(0, 1).unwrap();
            let mut wire = Wire {
                replies: [Reply::Ack, Reply::Negative, Reply::Ack].into(),
                ..Wire::default()
            };
            let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
            assert_eq!(wire.run(&mut transfer), TransferStatus::Failed);
            assert_eq!(
                wire.sent
                    .iter()
                    .map(|send| send.bytes[6])
                    .collect::<Vec<_>>(),
                [0x43, 0x61, 0x21]
            );
            assert!(
                wire.sent
                    .iter()
                    .all(|send| send.wait == Duration::from_secs(5))
            );
            let mut wire = Wire::default();
            let mut transfer = Transfer::store(&[0; PROGRAM_WORDS], slot, 0x0200_006a).unwrap();
            assert_eq!(wire.run(&mut transfer), TransferStatus::Failed);
            assert_eq!(wire.sent.len(), 1);
        }
    }
}
