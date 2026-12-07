//! Presentation state for the offline-tested HD download worker.

use std::sync::mpsc::TryRecvError;

use line6_devices::family::workbench_hd::worker::{DownloadWorker, Message, SlotResult};

use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};

/// Shared progress and checked-release outcome for the GUI and CLI.
pub struct Download {
    worker: Option<DownloadWorker>,
    operation: Operation,
    completed: usize,
    outcome: Option<Result<Vec<SlotResult>, String>>,
    cancelling: bool,
}

pub fn unavailable(operation: &Operation, input: WidgetInput) {
    operation.workbench_hd_editor(
        input,
        WorkbenchHdIntent::DownloadHdLibrary,
        Disposition::Blocked,
    );
}

impl Download {
    pub fn start(worker: DownloadWorker, operation: Operation, input: WidgetInput) -> Self {
        operation.workbench_hd_editor(
            input,
            WorkbenchHdIntent::DownloadHdLibrary,
            Disposition::Queued,
        );
        Self {
            worker: Some(worker),
            operation,
            completed: 0,
            outcome: None,
            cancelling: false,
        }
    }

    pub fn cancel(&mut self, input: WidgetInput) {
        if let Some(worker) = &self.worker
            && !self.cancelling
        {
            self.cancelling = true;
            worker.cancel();
            self.operation.workbench_hd_editor(
                input,
                WorkbenchHdIntent::CancelHdDownload,
                Disposition::Queued,
            );
        }
    }

    pub fn poll(&mut self) {
        let Some(worker) = &self.worker else { return };
        loop {
            let next = worker.try_recv();
            let finished = worker.is_finished();
            let next = if matches!(next, Err(TryRecvError::Empty)) && finished {
                worker.try_recv()
            } else {
                next
            };
            match next {
                Ok(Message::Progress { completed, .. }) => self.completed = completed,
                Ok(Message::CancelRequested) => self.cancelling = true,
                Ok(Message::Finished(result)) => {
                    let outcome = result;
                    self.operation.workbench_hd_editor(
                        WidgetInput::Other,
                        WorkbenchHdIntent::DownloadHdLibrary,
                        if outcome.is_ok() {
                            Disposition::Applied
                        } else {
                            Disposition::Failed
                        },
                    );
                    self.outcome = Some(outcome);
                    // The final message is sent at the end of the worker.
                    let worker = self.worker.take().expect("active worker");
                    let _ = worker.join();
                    break;
                }
                Err(TryRecvError::Empty) if !finished => break,
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => {
                    self.operation.workbench_hd_editor(
                        WidgetInput::Other,
                        WorkbenchHdIntent::DownloadHdLibrary,
                        Disposition::Failed,
                    );
                    self.outcome = Some(Err(
                        "Download worker stopped; guitar state is unverified.".into(),
                    ));
                    let worker = self.worker.take().expect("active worker");
                    let _ = worker.join();
                    break;
                }
            }
        }
    }

    pub fn completed(&self) -> usize {
        self.completed
    }
    pub fn outcome(&self) -> Option<&Result<Vec<SlotResult>, String>> {
        self.outcome.as_ref()
    }
    pub fn cancelling(&self) -> bool {
        self.cancelling
    }
    pub fn running(&self) -> bool {
        self.worker.is_some()
    }
}

#[cfg(test)]
#[path = "../../../tests/common/workbench_hd_download.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{Endpoint, SessionLog, Severity};
    use std::{
        fs,
        sync::atomic::Ordering,
        time::{Duration, Instant},
    };

    #[test]
    fn fake_progress_and_cancel_log_only_redacted_actions() {
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
        let (worker, reads, releases) = super::fake::worker_after(Some(1), false);
        let mut download = Download::start(
            worker,
            Operation::with_log(&log, Endpoint::WorkbenchHd),
            WidgetInput::Other,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while reads.load(Ordering::SeqCst) == 0 {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        download.cancel(WidgetInput::Other);
        while download.running() {
            assert!(Instant::now() < deadline);
            download.poll();
            std::thread::yield_now();
        }
        assert!(download.outcome().unwrap().is_err());
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        drop(guard);
        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(text.contains("download_hd_library"));
        assert!(text.contains("cancel_hd_download"));
        assert!(!text.contains("f0 00 01 0c"));
    }
}
