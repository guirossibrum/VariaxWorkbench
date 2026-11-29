use super::*;
use line6_devices::family::podxt::TonePayload;
#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
use variax_workbench::podxt_edit_buffer::{Exchange, Policy};

#[derive(Clone)]
pub(in super::super) enum PatchExchange {
    Read,
    Send(TonePayload),
}

pub(in super::super) type PatchResult = Result<Option<TonePayload>, String>;

pub(in super::super) struct PatchJob {
    device: detection::DeviceKey,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<PatchResult>>,
}

impl PatchJob {
    pub(super) fn finished(&self) -> bool {
        self.thread.as_ref().expect("transfer worker").is_finished()
    }
}

impl Drop for PatchJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl LivePanel {
    pub(in super::super) fn cached_packs(&self) -> Option<Packs> {
        self.snapshot.packs
    }

    pub(in super::super) fn patch_error(&mut self, error: String) {
        self.message = Some(error);
    }

    pub(in super::super) fn can_exchange_patch(&self) -> bool {
        self.device_ready() && !self.busy() && platform_available()
    }

    pub(in super::super) fn start_patch(
        &mut self,
        ctx: &egui::Context,
        exchange: PatchExchange,
        log: &CommandLog,
    ) -> Result<(), String> {
        if !self.can_exchange_patch() {
            return Err("The PODxt Live is busy or unavailable.".into());
        }
        if matches!(exchange, PatchExchange::Send(_)) {
            variax_workbench::podxt_edit_buffer::send_admission()?;
        }
        self.follow.pause();
        let device = self.device.clone().expect("verified device");
        let endpoint = device.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let pending = Arc::clone(&self.editor.reply_pending);
        let trace = log.operation.clone();
        #[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
        let ingress = self.editor.ordered_ingress.clone();
        let repaint = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("podxt-patch-transfer".into())
            .spawn(move || {
                let result = trace.observe_device(|| {
                    #[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
                    if let Some(ingress) = ingress {
                        let command = exchange.clone();
                        let stop = Arc::clone(&stopped);
                        let pending = Arc::clone(&pending);
                        if let Some(result) = ingress.ordered.submit(
                            &endpoint.attachment,
                            Policy,
                            Some(trace.clone()),
                            move |session| run_exchange(session, &command, &stop, &pending),
                        ) {
                            return result;
                        }
                    }
                    transfer(&endpoint, exchange, &stopped, &pending, &trace)
                });
                repaint.request_repaint();
                result
            })
            .map_err(|error| error.to_string())?;
        log.record(Disposition::Queued);
        self.patch_job = Some(PatchJob {
            device,
            stop,
            thread: Some(thread),
        });
        Ok(())
    }

    pub(super) fn stop_patch(&self) {
        if let Some(job) = &self.patch_job {
            job.stop.store(true, Ordering::Release);
        }
    }

    pub(in super::super) fn take_patch_result(&mut self) -> Option<(bool, PatchResult)> {
        if !self.patch_job.as_ref()?.finished() {
            return None;
        }
        let mut job = self.patch_job.take().expect("finished transfer");
        let result = job
            .thread
            .take()
            .expect("transfer worker")
            .join()
            .unwrap_or_else(|_| Err("PODxt patch transfer worker stopped.".into()));
        let same_attachment =
            self.device.as_ref() == Some(&job.device) && !job.stop.load(Ordering::Acquire);
        Some((same_attachment, result))
    }

    pub(in super::super) fn apply_patch_models(
        &mut self,
        patch: pod_preset::PodTone,
        payload: TonePayload,
    ) {
        if let Some(slot) = self.snapshot.channel {
            self.patch_models = Some((slot, patch));
        }
        self.editor.apply_patch_models(payload);
        self.invalidate_patch_cache();
    }

    pub(in super::super) fn patch_send_attempted(&mut self) {
        self.editor.invalidate_patch_read();
        self.invalidate_patch_cache();
    }

    fn invalidate_patch_cache(&mut self) {
        self.store.clear_preparation();
        if let Some(bank) = self.snapshot.recall_bank.take() {
            bank.invalidate();
        }
    }
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn transfer(
    device: &detection::DeviceKey,
    command: PatchExchange,
    stop: &AtomicBool,
    pending: &AtomicBool,
    trace: &TraceOperation,
) -> PatchResult {
    use line6_devices::device_lock::{DeviceLock, wait_for_edit_lock};

    let stopped = || stop.load(Ordering::Acquire);
    with_session(
        stopped,
        pending,
        || wait_for_edit_lock(stopped, DeviceLock::acquire, std::thread::sleep),
        |rig, run| edit::with_checked_edit_link(device, rig, stop, pending, Some(trace), run),
        Policy,
        Some(trace.clone()),
        |session| run_exchange(session, &command, stop, pending),
    )
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn run_exchange(
    session: &mut MidiSession<'_, &mut dyn Link>,
    command: &PatchExchange,
    stop: &AtomicBool,
    pending: &AtomicBool,
) -> PatchResult {
    let stopped = || stop.load(Ordering::Acquire);
    check_session_admission(stopped, pending)?;
    let exchange = match command {
        PatchExchange::Read => Exchange::Request,
        PatchExchange::Send(payload) => Exchange::Send(payload),
    };
    track_reply(pending, |outstanding| {
        exchange.run(session, stopped, outstanding)
    })
}

#[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
fn transfer(
    _: &detection::DeviceKey,
    command: PatchExchange,
    _: &AtomicBool,
    _: &AtomicBool,
    _: &TraceOperation,
) -> PatchResult {
    if let PatchExchange::Send(payload) = command {
        let _ = payload;
    }
    Err("PODxt editor transfers require a supported USB route.".into())
}
