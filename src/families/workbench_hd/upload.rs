//! Shared presentation and redacted logging for synthetic HD uploads.
use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};
use line6_devices::family::workbench_hd::upload_worker::{Message, UploadWorker};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Edit,
    Store,
    All,
}
impl Kind {
    fn intent(self) -> WorkbenchHdIntent {
        match self {
            Self::Edit => WorkbenchHdIntent::SendHdEdit,
            Self::Store => WorkbenchHdIntent::StoreHdSlot,
            Self::All => WorkbenchHdIntent::UploadHdAll,
        }
    }
}
pub fn unavailable(operation: &Operation, kind: Kind, input: WidgetInput) {
    operation.workbench_hd_editor(input, kind.intent(), Disposition::Blocked);
}
pub struct Upload {
    worker: Option<UploadWorker>,
    operation: Operation,
    kind: Kind,
    completed: usize,
    total: usize,
    cancelling: bool,
    outcome: Option<Result<(), String>>,
    backup: Option<Result<(), String>>,
}
impl Upload {
    pub fn start(
        worker: UploadWorker,
        operation: Operation,
        kind: Kind,
        input: WidgetInput,
    ) -> Self {
        operation.workbench_hd_editor(input, kind.intent(), Disposition::Queued);
        Self {
            worker: Some(worker),
            operation,
            kind,
            completed: 0,
            total: if kind == Kind::All { 60 } else { 1 },
            cancelling: false,
            outcome: None,
            backup: None,
        }
    }
    pub fn cancel(&mut self, input: WidgetInput) {
        if let Some(worker) = &self.worker
            && !self.cancelling
        {
            worker.cancel();
            self.cancelling = true;
            self.operation.workbench_hd_editor(
                input,
                WorkbenchHdIntent::CancelHdUpload,
                Disposition::Queued,
            );
        }
    }
    pub fn poll(&mut self) {
        let Some(worker) = &self.worker else { return };
        loop {
            let next = worker.try_recv();
            let finished = worker.is_finished();
            let next = if matches!(next, Err(std::sync::mpsc::TryRecvError::Empty)) && finished {
                worker.try_recv()
            } else {
                next
            };
            match next {
                Ok(Message::Progress { completed, total }) => {
                    self.completed = completed;
                    self.total = total;
                }
                Ok(Message::Finished { result, backup, .. }) => {
                    self.backup = backup;
                    self.operation.workbench_hd_editor(
                        WidgetInput::Other,
                        self.kind.intent(),
                        if result.is_ok() {
                            Disposition::Applied
                        } else {
                            Disposition::Failed
                        },
                    );
                    self.outcome = Some(result);
                    let _ = self.worker.take().expect("worker").join();
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) if !finished => break,
                Err(_) => {
                    self.operation.workbench_hd_editor(
                        WidgetInput::Other,
                        self.kind.intent(),
                        Disposition::Failed,
                    );
                    self.outcome = Some(Err(
                        "Upload worker stopped; guitar state is unverified.".into()
                    ));
                    let _ = self.worker.take().expect("worker").join();
                    break;
                }
            }
        }
    }
    pub fn running(&self) -> bool {
        self.worker.is_some()
    }
    pub fn cancelling(&self) -> bool {
        self.cancelling
    }
    pub fn completed(&self) -> usize {
        self.completed
    }
    pub fn total(&self) -> usize {
        self.total
    }
    pub fn outcome(&self) -> Option<&Result<(), String>> {
        self.outcome.as_ref()
    }
    pub fn backup(&self) -> Option<&Result<(), String>> {
        self.backup.as_ref()
    }
}

/// Run the CLI's upload lifecycle using the same worker and typed events as
/// the editor. A missing worker is the ordinary unavailable-route state.
pub fn run_cli(
    worker: Option<UploadWorker>,
    operation: Operation,
    kind: Kind,
    mut stop: impl FnMut() -> bool,
    mut progress: impl FnMut(usize, usize) -> Result<(), crate::cli_output::CommandError>,
    mut backup_failed: impl FnMut() -> Result<(), crate::cli_output::CommandError>,
) -> Result<(), crate::cli_output::CommandError> {
    use crate::cli_output::CommandError;
    let Some(worker) = worker else {
        unavailable(&operation, kind, WidgetInput::Other);
        return Err(CommandError::refused(
            "Workbench HD upload is unavailable on native routes.",
        ));
    };
    let mut upload = Upload::start(worker, operation, kind, WidgetInput::Other);
    let mut displayed = 0;
    let mut output_error = None;
    loop {
        if stop() {
            upload.cancel(WidgetInput::Other);
        }
        upload.poll();
        if upload.completed() != displayed {
            displayed = upload.completed();
            if output_error.is_none()
                && let Err(error) = progress(displayed, upload.total())
            {
                output_error = Some(error);
                upload.cancel(WidgetInput::Other);
            }
        }
        if let Some(outcome) = upload.outcome() {
            if let Some(error) = output_error {
                return Err(error);
            }
            if matches!(upload.backup(), Some(Err(_))) {
                backup_failed()?;
            }
            return outcome
                .as_ref()
                .map(|_| ())
                .map_err(|_| CommandError::refused("Upload stopped; guitar state is unverified."));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{Endpoint, SessionLog, Severity};
    use line6_devices::family::workbench_hd::{
        upload::{PROGRAM_WORDS, Reply, Transfer, fake::Wire},
        upload_worker::{Mode, UploadWorker},
    };
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn synthetic_store_records_typed_intent_without_preset_data() {
        let temp = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(temp.path().into()), Severity::Trace);
        let worker = UploadWorker::start(
            Mode::Edit,
            vec![Transfer::edit(&[0x123456; PROGRAM_WORDS]).unwrap()],
            Wire {
                replies: vec![Reply::Ack].into(),
                ..Wire::default()
            },
            None,
            || Ok(()),
        );
        let mut upload = Upload::start(
            worker,
            Operation::with_log(&log, Endpoint::WorkbenchHd),
            Kind::Edit,
            WidgetInput::Other,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while upload.running() {
            assert!(Instant::now() < deadline);
            upload.poll();
            std::thread::yield_now();
        }
        assert!(upload.outcome().unwrap().is_ok());
        drop(guard);
        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(text.contains("send_hd_edit"));
        assert!(!text.contains("123456"));
        assert!(!text.contains("f0 00 01 0c"));
    }

    #[test]
    fn cli_runner_uses_the_byte_scripted_shared_store_and_checked_release() {
        use line6_devices::family::workbench_hd::PresetSlot;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let temp = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(temp.path().into()), Severity::Trace);
        let ack = vec![(Duration::ZERO, vec![0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7])];
        let mut checksum = vec![0; 35];
        checksum[..20].copy_from_slice(&[
            0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0, 9, 12, 12, 0, 0, 0, 11, 12, 12, 0, 0, 0,
        ]);
        checksum[34] = 0xf7;
        let releases = std::sync::Arc::new(AtomicUsize::new(0));
        let released = releases.clone();
        let worker = UploadWorker::start(
            Mode::Store,
            vec![
                Transfer::store(
                    &[0; PROGRAM_WORDS],
                    PresetSlot::new(0, 0).unwrap(),
                    0x0200_006a,
                )
                .unwrap(),
            ],
            Wire {
                packets: Some(vec![ack.clone(), ack, vec![(Duration::ZERO, checksum)]].into()),
                ..Wire::default()
            },
            None,
            move || {
                released.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        );
        let mut progress = Vec::new();
        run_cli(
            Some(worker),
            Operation::with_log(&log, Endpoint::WorkbenchHd),
            Kind::Store,
            || false,
            |done, total| {
                progress.push((done, total));
                Ok(())
            },
            || Ok(()),
        )
        .unwrap();
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert_eq!(progress, [(1, 1)]);
        drop(guard);
        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(text.contains("store_hd_slot"));
        assert!(!text.contains("f0 00 01 0c"));
    }

    #[test]
    fn cli_runner_cancellation_stops_the_fake_worker_and_checks_release() {
        use line6_devices::family::workbench_hd::PresetSlot;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        };
        let (resume, wait) = mpsc::channel();
        let releases = std::sync::Arc::new(AtomicUsize::new(0));
        let released = releases.clone();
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
        let worker = UploadWorker::start(
            Mode::All,
            transfers,
            Wire::default(),
            Some(Box::new(move || {
                wait.recv().unwrap();
                Ok(())
            })),
            move || {
                released.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        );
        let mut resume = Some(resume);
        let mut first_poll = true;
        let result = run_cli(
            Some(worker),
            Operation::begin(Endpoint::WorkbenchHd),
            Kind::All,
            || {
                if first_poll {
                    first_poll = false;
                } else if let Some(resume) = resume.take() {
                    resume.send(()).unwrap();
                }
                true
            },
            |_, _| Ok(()),
            || Ok(()),
        );
        assert!(result.is_err());
        assert_eq!(releases.load(Ordering::SeqCst), 1);
    }
}
