//! Owned, in-memory-only upload worker. It cannot open a native route.
use super::upload::{Transfer, TransferStatus, TransferStep, fake::Wire};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Edit,
    Store,
    All,
}

#[derive(Debug)]
pub enum Message {
    Progress {
        completed: usize,
        total: usize,
    },
    Finished {
        result: Result<(), String>,
        backup: Option<Result<(), String>>,
        wire: Wire,
    },
}

pub struct UploadWorker {
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Message>,
    thread: Option<JoinHandle<()>>,
}

impl UploadWorker {
    /// `backup` is attempted before any messages; an ordinary backup failure is
    /// reported and does not abort the original HD upload-all sequence.
    pub fn start(
        mode: Mode,
        transfers: Vec<Transfer>,
        wire: Wire,
        backup: Option<Box<dyn FnOnce() -> Result<(), String> + Send>>,
        release: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Self {
        Self::start_observed(mode, transfers, wire, backup, release, || {})
    }

    fn start_observed(
        mode: Mode,
        mut transfers: Vec<Transfer>,
        mut wire: Wire,
        backup: Option<Box<dyn FnOnce() -> Result<(), String> + Send>>,
        release: impl FnOnce() -> Result<(), String> + Send + 'static,
        mut after_send: impl FnMut() + Send + 'static,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let (sender, receiver) = mpsc::channel();
        let thread = thread::spawn(move || {
            let valid = match mode {
                Mode::Edit => transfers.len() == 1 && !transfers[0].is_store() && backup.is_none(),
                Mode::Store => transfers.len() == 1 && transfers[0].is_store() && backup.is_none(),
                Mode::All => {
                    transfers.len() == 60
                        && transfers.iter().enumerate().all(|(index, transfer)| {
                            transfer.slot() == super::PresetSlot::new(index / 5, index % 5).ok()
                        })
                        && backup.is_some()
                }
            };
            let backup = if valid {
                backup.map(|save| save())
            } else {
                None
            };
            let total = transfers.len();
            let mut result = if valid {
                Ok(())
            } else {
                Err("Invalid synthetic upload plan; no messages sent.".to_owned())
            };
            for (index, transfer) in transfers.iter_mut().enumerate() {
                if result.is_err() {
                    break;
                }
                loop {
                    if stop.load(Ordering::SeqCst) {
                        result = Err("Upload cancelled; guitar state is unverified.".into());
                        break;
                    }
                    match transfer.step() {
                        TransferStep::Send(bytes) => {
                            let reply = wire.send(bytes);
                            after_send();
                            transfer.complete(reply);
                        }
                        TransferStep::Finished(TransferStatus::Succeeded) => break,
                        TransferStep::Finished(TransferStatus::Failed) => {
                            result = Err("Upload failed; guitar state is unverified.".into());
                            break;
                        }
                    }
                }
                if result.is_err() {
                    break;
                }
                let _ = sender.send(Message::Progress {
                    completed: index + 1,
                    total,
                });
            }
            if let Err(error) = release() {
                result = Err(format!(
                    "Checked release failed; guitar state is unverified: {error}"
                ));
            }
            let _ = sender.send(Message::Finished {
                result,
                backup,
                wire,
            });
        });
        Self {
            cancel,
            receiver,
            thread: Some(thread),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn try_recv(&self) -> Result<Message, mpsc::TryRecvError> {
        self.receiver.try_recv()
    }
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub fn join(mut self) -> thread::Result<()> {
        self.thread.take().expect("worker exists").join()
    }
}
impl Drop for UploadWorker {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::workbench_hd::{
        PresetSlot,
        upload::{PROGRAM_WORDS, Reply},
    };
    use std::sync::{Barrier, atomic::AtomicUsize};
    use std::time::Duration;
    const ACK: &[u8] = &[0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7];

    fn ack_packets() -> Vec<(Duration, Vec<u8>)> {
        vec![
            (Duration::from_millis(10), ACK[..4].to_vec()),
            (Duration::from_millis(10), ACK[4..].to_vec()),
        ]
    }

    fn checksum_packets() -> Vec<(Duration, Vec<u8>)> {
        let mut transfer = store();
        transfer.complete(Reply::Ack);
        transfer.complete(Reply::Ack);
        let TransferStep::Send(request) = transfer.step() else {
            panic!("checksum request")
        };
        let mut response = vec![0; 35];
        response[..20].copy_from_slice(&request[..20]);
        response[34] = 0xf7;
        vec![(Duration::from_millis(1), response)]
    }
    fn store() -> Transfer {
        Transfer::store(
            &[0; PROGRAM_WORDS],
            PresetSlot::new(0, 0).unwrap(),
            0x0200_006a,
        )
        .unwrap()
    }
    fn finish(worker: &UploadWorker) -> (Result<(), String>, Option<Result<(), String>>, Wire) {
        loop {
            match worker
                .receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
            {
                Message::Progress { .. } => {}
                Message::Finished {
                    result,
                    backup,
                    wire,
                } => return (result, backup, wire),
            }
        }
    }
    #[test]
    fn success_negative_and_timeout_stop_and_release() {
        for (replies, ok, expected) in [
            (
                vec![Reply::Ack, Reply::Ack, Reply::Ack],
                true,
                vec![0x43, 0x61, 0x21],
            ),
            (vec![Reply::Negative], false, vec![0x43]),
            (vec![Reply::Timeout], false, vec![0x43]),
        ] {
            let releases = Arc::new(AtomicUsize::new(0));
            let counter = Arc::clone(&releases);
            let worker = UploadWorker::start(
                Mode::Store,
                vec![store()],
                Wire {
                    replies: replies.into(),
                    ..Wire::default()
                },
                None,
                move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            );
            let (result, _, wire) = finish(&worker);
            assert_eq!(result.is_ok(), ok);
            assert_eq!(
                wire.sent
                    .iter()
                    .map(|sent| sent.bytes[6])
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(releases.load(Ordering::SeqCst), 1);
            worker.join().unwrap();
        }
    }

    #[test]
    fn packet_scripts_drive_shared_edit_store_and_timeout() {
        for (mode, scripts, expected, succeeds) in [
            (Mode::Edit, vec![ack_packets()], vec![0x43], true),
            (
                Mode::Store,
                vec![ack_packets(), ack_packets(), checksum_packets()],
                vec![0x43, 0x61, 0x21],
                true,
            ),
            (
                Mode::Store,
                vec![ack_packets(), vec![]],
                vec![0x43, 0x61],
                false,
            ),
            (Mode::Store, vec![vec![]], vec![0x43], false),
        ] {
            let transfer = if mode == Mode::Edit {
                Transfer::edit(&[0; PROGRAM_WORDS]).unwrap()
            } else {
                store()
            };
            let releases = Arc::new(AtomicUsize::new(0));
            let released = Arc::clone(&releases);
            let worker = UploadWorker::start(
                mode,
                vec![transfer],
                Wire {
                    packets: Some(scripts.into()),
                    ..Wire::default()
                },
                None,
                move || {
                    released.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            );
            let (result, _, wire) = finish(&worker);
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(
                wire.sent
                    .iter()
                    .map(|send| send.bytes[6])
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(releases.load(Ordering::SeqCst), 1);
            if !succeeds {
                assert_eq!(wire.elapsed.last(), Some(&Duration::from_secs(5)));
            }
            worker.join().unwrap();
        }
    }

    #[test]
    fn packet_negative_reply_stops_edit_or_retains_failed_store_after_checksum() {
        let negative = vec![(Duration::ZERO, vec![0xf0, 0, 1, 0x0c, 7, 5, 0x66, 0xf7])];
        for (scripts, expected) in [
            (vec![negative.clone()], vec![0x43]),
            (
                vec![ack_packets(), negative, checksum_packets()],
                vec![0x43, 0x61, 0x21],
            ),
        ] {
            let worker = UploadWorker::start(
                Mode::Store,
                vec![store()],
                Wire {
                    packets: Some(scripts.into()),
                    ..Wire::default()
                },
                None,
                || Ok(()),
            );
            let (result, _, wire) = finish(&worker);
            assert!(result.is_err());
            assert_eq!(
                wire.sent
                    .iter()
                    .map(|send| send.bytes[6])
                    .collect::<Vec<_>>(),
                expected
            );
            worker.join().unwrap();
        }
    }

    #[test]
    fn checksum_timeout_does_not_replace_the_acknowledged_store_status() {
        let worker = UploadWorker::start(
            Mode::Store,
            vec![store()],
            Wire {
                packets: Some(vec![ack_packets(), ack_packets(), vec![]].into()),
                ..Wire::default()
            },
            None,
            || Ok(()),
        );
        let (result, _, wire) = finish(&worker);
        assert!(result.is_ok());
        assert_eq!(
            wire.sent
                .iter()
                .map(|send| send.bytes[6])
                .collect::<Vec<_>>(),
            [0x43, 0x61, 0x21]
        );
        assert_eq!(wire.elapsed.last(), Some(&Duration::from_secs(5)));
        worker.join().unwrap();
    }
    #[test]
    fn cancel_after_inflight_message_stops_before_next_and_checks_release() {
        let entered = Arc::new(Barrier::new(2));
        let resume = Arc::new(Barrier::new(2));
        let releases = Arc::new(AtomicUsize::new(0));
        let release_count = Arc::clone(&releases);
        let a = Arc::clone(&entered);
        let b = Arc::clone(&resume);
        let worker = UploadWorker::start_observed(
            Mode::Store,
            vec![store()],
            Wire {
                packets: Some(vec![ack_packets(), ack_packets()].into()),
                ..Wire::default()
            },
            None,
            move || {
                release_count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            move || {
                a.wait();
                b.wait();
            },
        );
        entered.wait();
        worker.cancel();
        resume.wait();
        let (result, _, wire) = finish(&worker);
        assert!(result.unwrap_err().starts_with("Upload cancelled;"));
        assert_eq!(wire.sent.len(), 1);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        worker.join().unwrap();
    }

    #[test]
    fn cancel_after_store_ack_does_not_send_checksum_and_releases() {
        let entered = Arc::new(Barrier::new(2));
        let resume = Arc::new(Barrier::new(2));
        let releases = Arc::new(AtomicUsize::new(0));
        let a = Arc::clone(&entered);
        let b = Arc::clone(&resume);
        let released = Arc::clone(&releases);
        let mut count = 0;
        let worker = UploadWorker::start_observed(
            Mode::Store,
            vec![store()],
            Wire {
                packets: Some(vec![ack_packets(), ack_packets(), checksum_packets()].into()),
                ..Wire::default()
            },
            None,
            move || {
                released.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            move || {
                count += 1;
                if count == 2 {
                    a.wait();
                    b.wait();
                }
            },
        );
        entered.wait();
        worker.cancel();
        resume.wait();
        let (result, _, wire) = finish(&worker);
        assert!(result.is_err());
        assert_eq!(
            wire.sent
                .iter()
                .map(|send| send.bytes[6])
                .collect::<Vec<_>>(),
            [0x43, 0x61]
        );
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        worker.join().unwrap();
    }
    #[test]
    fn all_requires_every_slot_and_a_backup_before_sending() {
        let transfers = (0..60)
            .map(|index| {
                Transfer::store(
                    &[0; PROGRAM_WORDS],
                    PresetSlot::new(index / 5, index % 5).unwrap(),
                    0x0200_006a,
                )
                .unwrap()
            })
            .collect();
        let worker = UploadWorker::start(Mode::All, transfers, Wire::default(), None, || Ok(()));
        let (result, backup, wire) = finish(&worker);
        assert!(result.is_err());
        assert_eq!(backup, None);
        assert!(wire.sent.is_empty());
        worker.join().unwrap();
    }
    #[test]
    fn backup_runs_first_and_release_error_overrides_success() {
        let done = Arc::new(AtomicBool::new(false));
        let for_backup = Arc::clone(&done);
        let for_release = Arc::clone(&done);
        let worker = UploadWorker::start(
            Mode::All,
            (0..60)
                .map(|index| {
                    Transfer::store(
                        &[0; PROGRAM_WORDS],
                        PresetSlot::new(index / 5, index % 5).unwrap(),
                        0x0200_006a,
                    )
                    .unwrap()
                })
                .collect(),
            Wire {
                replies: vec![Reply::Ack; 180].into(),
                ..Wire::default()
            },
            Some(Box::new(move || {
                for_backup.store(true, Ordering::SeqCst);
                Err("collision".into())
            })),
            move || {
                assert!(for_release.load(Ordering::SeqCst));
                Err("release".into())
            },
        );
        let (result, backup, wire) = finish(&worker);
        assert!(result.unwrap_err().starts_with("Checked release failed"));
        assert_eq!(backup, Some(Err("collision".into())));
        assert_eq!(wire.sent.len(), 180);
        worker.join().unwrap();
    }
}
