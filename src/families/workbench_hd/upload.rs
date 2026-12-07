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
}
