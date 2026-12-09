use super::*;
use line6_devices::family::podxt::{ConfirmedStore, TonePayload};
#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
use variax_workbench::podxt_edit_buffer::{Exchange, Policy};
use variax_workbench::podxt_patch_transfer as targeted;

pub(in super::super) enum PatchExchange {
    Read,
    Send(TonePayload),
    TargetedSend(TonePayload),
    AmpFlash(ConfirmedStore),
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
#[derive(Clone, Copy)]
enum ExchangePolicy {
    EditBuffer,
    TargetedBuffer,
    AmpFlash,
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
impl GatePolicy for ExchangePolicy {
    fn allows(&self, operation: Operation) -> bool {
        match self {
            Self::EditBuffer => Policy.allows(operation),
            Self::TargetedBuffer => targeted::BufferPolicy.allows(operation),
            Self::AmpFlash => hardware_gates::PodxtStorePolicy.allows(operation),
        }
    }
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
impl PatchExchange {
    fn policy(&self) -> ExchangePolicy {
        match self {
            Self::Read | Self::Send(_) => ExchangePolicy::EditBuffer,
            Self::TargetedSend(_) => ExchangePolicy::TargetedBuffer,
            Self::AmpFlash(_) => ExchangePolicy::AmpFlash,
        }
    }

    fn for_ordered_session(&self) -> Option<Self> {
        Some(match self {
            Self::Read => Self::Read,
            Self::Send(payload) => Self::Send(payload.clone()),
            Self::TargetedSend(payload) => Self::TargetedSend(payload.clone()),
            Self::AmpFlash(_) => return None,
        })
    }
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
    pub(in super::super) fn patch_attachment(&self) -> Option<detection::DeviceKey> {
        self.device.clone()
    }

    pub(in super::super) fn cached_packs(&self) -> Option<Packs> {
        self.snapshot.packs
    }

    pub(in super::super) fn patch_error(&mut self, error: String) {
        self.message = Some(error);
    }

    pub(in super::super) fn can_exchange_patch(&self) -> bool {
        self.patch_menu_available() && !self.busy()
    }

    pub(in super::super) fn patch_menu_available(&self) -> bool {
        let available = platform_available();
        #[cfg(test)]
        let available = available || self.test_patch_capture.is_some();
        self.menu_device_ready() && !self.menu_busy() && available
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
        match &exchange {
            PatchExchange::Read => {}
            PatchExchange::Send(_) => variax_workbench::podxt_edit_buffer::send_admission()?,
            PatchExchange::TargetedSend(_) => targeted::buffer_admission()?,
            PatchExchange::AmpFlash(_) => targeted::flash_admission()?,
        }
        self.follow.pause();
        let device = self.device.clone().expect("verified device");
        let endpoint = device.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let pending = Arc::clone(&self.editor.reply_pending);
        let trace = log.operation.clone();
        #[cfg(test)]
        let capture = self.test_patch_capture.clone();
        #[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
        let ingress = self.editor.ordered_ingress.clone();
        let repaint = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("podxt-patch-transfer".into())
            .spawn(move || {
                let result = trace.observe_device(|| {
                    #[cfg(test)]
                    if let Some(capture) = capture
                        && let PatchExchange::Send(payload) = &exchange
                    {
                        return hardware_gates::PodxtEditorWrite::run(|| {
                            capture.lock().unwrap().push(payload.clone());
                            Ok(None)
                        });
                    }
                    #[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
                    if let Some(ingress) = ingress
                        && let Some(command) = exchange.for_ordered_session()
                    {
                        let stop = Arc::clone(&stopped);
                        let pending = Arc::clone(&pending);
                        if let Some(result) = ingress.ordered.submit(
                            &endpoint.attachment,
                            command.policy(),
                            Some(trace.clone()),
                            move |session| run_exchange(session, command, &stop, &pending),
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
        command.policy(),
        Some(trace.clone()),
        |session| run_exchange(session, command, stop, pending),
    )
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn run_exchange(
    session: &mut MidiSession<'_, &mut dyn Link>,
    command: PatchExchange,
    stop: &AtomicBool,
    pending: &AtomicBool,
) -> PatchResult {
    let stopped = || stop.load(Ordering::Acquire);
    check_session_admission(stopped, pending)?;
    match command {
        PatchExchange::TargetedSend(payload) => {
            targeted::send_buffer(session, &payload, stopped).map(|()| None)
        }
        PatchExchange::AmpFlash(confirmed) => {
            targeted::send_flash(session, confirmed, &podxt::StoreControl::default())
                .and_then(|stored| TonePayload::from_dump(&stored))
                .map(Some)
        }
        PatchExchange::Read => track_reply(pending, |outstanding| {
            Exchange::Request.run(session, stopped, outstanding)
        }),
        PatchExchange::Send(payload) => track_reply(pending, |outstanding| {
            Exchange::Send(&payload).run(session, stopped, outstanding)
        }),
    }
}

#[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
fn transfer(
    _: &detection::DeviceKey,
    command: PatchExchange,
    _: &AtomicBool,
    _: &AtomicBool,
    _: &TraceOperation,
) -> PatchResult {
    match command {
        PatchExchange::Read => {}
        PatchExchange::Send(payload) | PatchExchange::TargetedSend(payload) => {
            let _ = payload;
        }
        PatchExchange::AmpFlash(confirmed) => {
            let _ = confirmed;
        }
    }
    Err("PODxt editor transfers require a supported USB route.".into())
}
