//! Run one explicitly accepted Device Check stage and return its original session.
use super::*;
use std::{sync::mpsc, thread};
use variax_workbench::session_log::Endpoint;

const START_FAILED: &str = "Could not start the Device Check worker. Nothing was run.";

#[derive(Clone, Copy, Default)]
enum AfterStage {
    #[default]
    ShowResult,
    Close,
    Restart,
}

pub(in crate::editor) struct DeviceCheckStage {
    task: Option<thread::JoinHandle<ProbeSession<RigBackend>>>,
    stage: Stage,
    operation: Operation,
    after: AfterStage,
    pub(in crate::editor) firmware_notice: Option<FirmwareNotice>,
}

impl Drop for DeviceCheckStage {
    fn drop(&mut self) {
        // Normal window Close and Quit poll completion over successive frames.
        // If the app is dropped by the host, still wait for the stage to return.
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

impl Workbench {
    pub(in crate::editor) fn device_check_operation(&self) -> Operation {
        self.session_log_panel.log().map_or_else(
            || Operation::begin(Endpoint::Workbench),
            |log| Operation::with_log(log, Endpoint::Workbench),
        )
    }

    pub(in crate::editor) fn device_check_aux_invocation(
        &self,
        choice: impl Into<DeviceCheckAuxAction>,
    ) -> DeviceCheckAux {
        let action = choice.into();
        let endpoint = action.endpoint();
        let operation = self.session_log_panel.log().map_or_else(
            || Operation::begin(endpoint),
            |log| Operation::with_log(log, endpoint),
        );
        DeviceCheckAux { action, operation }
    }

    pub(in crate::editor) fn device_check_aux(
        &self,
        choice: impl Into<DeviceCheckAuxAction>,
        consent: Consent,
    ) -> DeviceCheckAux {
        let invocation = self.device_check_aux_invocation(choice);
        invocation.record(
            DeviceCheckAuxEvent::Consent { choice: consent },
            if consent == Consent::Yes {
                Disposition::Accepted
            } else {
                Disposition::Cancelled
            },
        );
        invocation
    }

    pub(in crate::editor) fn answer_device_check(&mut self, ctx: &egui::Context, consent: Consent) {
        let Some(stage) = self.device_check().awaiting() else {
            return;
        };
        let operation = self.device_check_operation();
        let intent = DeviceCheckIntent::Consent {
            stage,
            choice: consent,
        };
        if consent != Consent::Yes {
            self.device_check.as_mut().unwrap().answer(consent);
            operation.device_check(intent, Disposition::Cancelled);
        } else {
            if self.backup_rx.is_some() || self.tone_rx.is_some() {
                return;
            }
            // Create the thread before giving up the session. If the OS
            // refuses the spawn, the question is still unanswered.
            let (send, receive) = mpsc::channel::<ProbeSession<RigBackend>>();
            #[cfg(test)]
            let before_stage = self.device_check_before_stage.take();
            let stage_operation = operation.clone();
            let task = thread::Builder::new()
                .name("device-check".into())
                .spawn(move || {
                    let mut session = receive.recv().expect("Device Check session");
                    #[cfg(test)]
                    if let Some(before_stage) = before_stage {
                        before_stage();
                    }
                    stage_operation.observe_device_check_stage(|| session.run_consented_stage());
                    session
                });
            let Ok(task) = task else {
                self.device_check_notice = START_FAILED.into();
                operation.device_check(intent, Disposition::Failed);
                return;
            };
            let session = self.device_check.take().unwrap();
            let firmware_notice = session.firmware_notice();
            // The receiver does nothing before accepting this session.
            operation.device_check(intent, Disposition::Queued);
            operation.device_check_stage_started(stage);
            send.send(session)
                .unwrap_or_else(|_| unreachable!("new Device Check worker"));
            self.device_check_stage = Some(DeviceCheckStage {
                task: Some(task),
                stage,
                operation,
                after: AfterStage::ShowResult,
                firmware_notice,
            });
            if self.device_check_notice == START_FAILED {
                self.device_check_notice.clear();
            }
            ctx.request_repaint_after(Duration::from_millis(25));
        }
        if stage == Stage::Identification {
            self.device_check_step_two_saved = false;
        }
    }

    pub(in crate::editor) fn close_running_device_check(&mut self) -> bool {
        let Some(job) = &mut self.device_check_stage else {
            return false;
        };
        job.after = AfterStage::Close;
        self.discard_device_check_picker();
        true
    }

    fn discard_device_check_picker(&mut self) {
        self.picker.discard_if(|action| match action {
            PickerAction::SaveReport { restart, operation } => {
                operation.device_check(
                    DeviceCheckIntent::SaveReport { restart: *restart },
                    Disposition::Cancelled,
                );
                true
            }
            PickerAction::Backup { invocation, .. } => {
                invocation.record(DeviceCheckAuxEvent::PickerResult, Disposition::Cancelled);
                true
            }
            _ => false,
        });
    }

    pub(in crate::editor) fn finish_device_check_close(&mut self) {
        self.device_check.as_mut().unwrap().answer(Consent::Cancel);
        self.device_check_open = false;
        self.device_check_focus = None;
        self.last_stage_yes_click = None;
        self.discard_device_check_picker();
    }

    pub(in crate::editor) fn device_check_running_window(&mut self, ctx: &egui::Context) {
        let job = self.device_check_stage.as_ref().unwrap();
        let mut open = true;
        let mut restart = false;
        let message = match job.after {
            AfterStage::ShowResult => format!("Step {} is running.", job.stage.number()),
            AfterStage::Close => "Waiting for Device Check to finish before closing.".into(),
            AfterStage::Restart => {
                "Waiting for Device Check to finish before starting over.".into()
            }
        };
        let can_restart = matches!(job.after, AfterStage::ShowResult)
            && job.stage == Stage::UsbRecognition
            && !self.has_prompt()
            && !self.picker.is_open();
        Self::device_check_frame(ctx)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(&message);
                if can_restart {
                    restart = self
                        .device_check_button(ui, "restart", "Start over")
                        .clicked();
                }
            });
        #[cfg(test)]
        {
            self.device_check_visible = message;
        }
        if !open {
            let job = self.device_check_stage.as_ref().unwrap();
            if !matches!(job.after, AfterStage::Close) {
                job.operation.device_check(
                    DeviceCheckIntent::Close {
                        stage: Some(job.stage),
                    },
                    Disposition::Queued,
                );
            }
            self.close_running_device_check();
        } else if restart {
            let job = self.device_check_stage.as_mut().unwrap();
            job.after = AfterStage::Restart;
            job.operation.device_check(
                DeviceCheckIntent::Restart {
                    stage: Some(job.stage),
                },
                Disposition::Queued,
            );
        }
        self.poll_device_check_stage(ctx);
    }

    fn poll_device_check_stage(&mut self, ctx: &egui::Context) {
        let job = self.device_check_stage.as_mut().unwrap();
        if !job.task.as_ref().unwrap().is_finished() {
            ctx.request_repaint_after(Duration::from_millis(25));
            return;
        }
        let session =
            job.task.take().unwrap().join().unwrap_or_else(|_| {
                unreachable!("the Device Check runner captures backend failure")
            });
        let stage = job.stage;
        let after = job.after;
        job.operation
            .device_check_stage_completed(stage, session.status(stage));
        self.device_check_stage = None;
        self.device_check = Some(session);
        match after {
            AfterStage::ShowResult => {}
            AfterStage::Close => {
                if self.device_check().status(stage) == StageStatus::Stopped
                    && let Some(detail) = self.device_check().detail(stage)
                {
                    self.connections.report_diagnostic(format!(
                        "Device Check step {}: {detail}",
                        stage.number(),
                    ));
                }
                // Preserve the completed stage's report while withdrawing
                // consent for any next stage in the closed window.
                self.finish_device_check_close();
            }
            AfterStage::Restart => self.restart_device_check(),
        }
        ctx.request_repaint();
    }
}
