//! Owned background wrapper for the synthetic HD library exchange.
//!
//! The response parser describes the synthetic fixtures only. Native source
//! buffer and transport semantics remain under #540.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
};

use crate::{
    family::workbench_hd::{self, BANKS_PER_BUNDLE, Guitar, PRESETS_PER_BANK},
    gate::GatePolicy,
    session::{Link, Quiet, Session},
};

#[derive(Debug, PartialEq, Eq)]
pub struct SlotResult {
    pub bank: usize,
    pub slot: usize,
    /// Synthetic unpacked bytes, not a decoded native preset.
    pub bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    Progress { completed: usize, total: usize },
    CancelRequested,
    Finished(Result<Vec<SlotResult>, String>),
}

pub struct DownloadWorker {
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Message>,
    sender: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl DownloadWorker {
    /// Own the supplied link, policy and checked release for the entire run.
    pub fn start<L, P, R>(link: L, policy: P, firmware: u32, release: R) -> Self
    where
        L: Link + Send + 'static,
        P: GatePolicy + Send + 'static,
        R: FnOnce(&mut L) -> Result<(), String> + Send + 'static,
    {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (sender, receiver) = mpsc::channel();
        let worker_sender = sender.clone();
        let thread = thread::spawn(move || {
            let mut log = Quiet;
            let mut session = Session::new(link, &policy, &mut log);
            let result = match Guitar::identify(&mut session) {
                Ok(mut guitar) => workbench_hd::download_all(
                    &mut guitar,
                    firmware,
                    &worker_cancel,
                    |completed| {
                        let _ = worker_sender.send(Message::Progress {
                            completed,
                            total: BANKS_PER_BUNDLE * PRESETS_PER_BANK,
                        });
                    },
                    release,
                )
                .and_then(parse_slots),
                Err(error) => match release(&mut session.link) {
                    Ok(()) => Err(format!("{error} Guitar state is unverified.")),
                    Err(release_error) => Err(format!(
                        "Checked release failed; guitar state is unverified: {release_error}"
                    )),
                },
            };
            let _ = worker_sender.send(Message::Finished(result));
        });
        Self {
            cancel,
            receiver,
            sender,
            thread: Some(thread),
        }
    }

    pub fn cancel(&self) -> Message {
        self.cancel.store(true, Ordering::Relaxed);
        let _ = self.sender.send(Message::CancelRequested);
        Message::CancelRequested
    }

    pub fn try_recv(&self) -> Result<Message, mpsc::TryRecvError> {
        self.receiver.try_recv()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Join after receiving the final message, or when the caller can wait.
    pub fn join(mut self) -> thread::Result<()> {
        self.thread.take().expect("worker thread exists").join()
    }
}

impl Drop for DownloadWorker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn parse_slots(frames: Vec<Vec<Vec<u8>>>) -> Result<Vec<SlotResult>, String> {
    if frames.len() != BANKS_PER_BUNDLE * PRESETS_PER_BANK {
        return Err("Synthetic HD library is incomplete; guitar state is unverified.".into());
    }
    frames
        .into_iter()
        .enumerate()
        .map(|(index, chunks)| {
            let mut bytes = Vec::with_capacity(3276);
            for frame in chunks {
                match frame.get(6) {
                    Some(0x21) if frame.len() == 963 => {
                        for group in frame[26..962].as_chunks::<8>().0 {
                            if group.iter().any(|byte| *byte > 0x7f) {
                                return Err(
                                    "Synthetic HD payload is invalid; guitar state is unverified."
                                        .into(),
                                );
                            }
                            for (index, byte) in group[..7].iter().enumerate() {
                                bytes.push(*byte | (((group[7] >> (6 - index)) & 1) << 7));
                            }
                        }
                    }
                    Some(0x44) if frame.len() == 0x19a1 => {
                        for pair in frame[8..frame.len() - 1].as_chunks::<2>().0 {
                            if pair[0] > 15 || pair[1] > 15 {
                                return Err(
                                    "Synthetic HD nibble is invalid; guitar state is unverified."
                                        .into(),
                                );
                            }
                            bytes.push(pair[0] | (pair[1] << 4));
                        }
                    }
                    _ => {
                        return Err(
                            "Synthetic HD frame is invalid; guitar state is unverified.".into()
                        );
                    }
                }
            }
            if bytes.len() != 3276 {
                return Err(
                    "Synthetic HD preset is incomplete; guitar state is unverified.".into(),
                );
            }
            Ok(SlotResult {
                bank: index / PRESETS_PER_BANK,
                slot: index % PRESETS_PER_BANK,
                bytes,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
