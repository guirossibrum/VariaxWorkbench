use super::*;
use detection::SaveListener;
use line6_devices::session::{PodxtFollowMode, RouteClass};
use podxt::EditorBuffer;

#[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
const SCOPED_ROUTE: RouteClass = RouteClass::Unspecified;

fn uses_scoped_usb_follow(route: RouteClass) -> bool {
    route.capabilities().podxt_follow == Some(PodxtFollowMode::UsbListen)
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
const RETRY: Duration = Duration::from_millis(200);
#[cfg(test)]
pub(super) const CHANNEL_SETTLE: Duration = Duration::from_millis(100);

enum Outcome {
    #[cfg(any(test, target_os = "linux", target_os = "macos"))]
    Changed(Update),
    #[cfg(any(test, target_os = "linux", target_os = "macos"))]
    Yielded,
    Stopped,
}

pub(super) struct Update {
    pub(super) buffer: EditorBuffer,
    pub(super) program_target: Option<Location>,
    pub(super) log: Option<CommandLog>,
}

struct Worker {
    log: Option<CommandLog>,
    device: detection::DeviceKey,
    saves: Arc<SaveListener>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<Outcome, String>>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.saves.gap();
        if let Some(thread) = self.thread.take() {
            crate::editor::worker_release::defer(thread);
        }
    }
}

#[derive(Default)]
pub(super) struct Follow {
    worker: Option<Worker>,
    retry_at: Option<Instant>,
    retry_log: Option<CommandLog>,
    reconcile: bool,
    failed: bool,
}

impl Follow {
    pub(super) fn pause(&mut self) {
        if let Some(worker) = &self.worker
            && !worker.stop.swap(true, Ordering::AcqRel)
        {
            worker.saves.gap();
            self.reconcile = true;
        }
    }

    #[cfg(any(test, target_os = "linux", target_os = "macos"))]
    pub(super) fn pause_for_notification(&mut self, ctx: &egui::Context) -> bool {
        self.pause();
        self.reconcile = false;
        if self.worker.is_some() {
            ctx.request_repaint_after(REPAINT_WHILE_READING);
        }
        self.worker.is_none()
    }

    pub(super) fn reset(&mut self) {
        self.pause();
        self.failed = false;
        self.retry_at = None;
        if let Some(log) = self.retry_log.take() {
            log.finish(Disposition::Cancelled);
        }
        self.reconcile = false;
    }

    pub(super) fn poll_close(&mut self) -> std::task::Poll<tabs::CloseRelease> {
        use std::task::Poll;
        use tabs::CloseRelease;

        let Some(worker) = self.worker.as_ref() else {
            return Poll::Ready(CloseRelease::Idle);
        };
        if !worker.thread.as_ref().expect("Follow worker").is_finished() {
            return Poll::Pending;
        }
        let mut worker = self.worker.take().expect("finished Follow worker");
        let result = worker
            .thread
            .take()
            .expect("Follow worker")
            .join()
            .unwrap_or_else(|_| Err("PODxt Follow stopped unexpectedly.".into()));
        if let Some(log) = &worker.log {
            if result.is_ok() {
                log.finish(Disposition::Cancelled);
            } else {
                log.result(false);
            }
        }
        Poll::Ready(CloseRelease::Checked(result.map(|_| ())))
    }

    pub(super) fn poll(
        &mut self,
        device: Option<&detection::DeviceKey>,
        saves: &Arc<detection::PodxtSaveIngress>,
        reply_pending: &Arc<AtomicBool>,
        ctx: &egui::Context,
    ) -> Result<Option<Update>, String> {
        if let Some(worker) = &self.worker {
            if !worker.thread.as_ref().expect("Follow worker").is_finished() {
                ctx.request_repaint_after(REPAINT_WHILE_READING);
                return Ok(None);
            }
            let mut worker = self.worker.take().expect("finished Follow worker");
            let stopped = worker.stop.load(Ordering::Acquire);
            let result = worker
                .thread
                .take()
                .expect("Follow worker")
                .join()
                .unwrap_or_else(|_| Err("PODxt Follow stopped unexpectedly.".into()));
            if stopped || device != Some(&worker.device) || !worker.saves.is_current() {
                if let Some(log) = &worker.log {
                    log.finish(Disposition::Cancelled);
                }
                if device.is_some() {
                    ctx.request_repaint();
                }
                return Ok(None);
            }
            match result {
                #[cfg(any(test, target_os = "linux", target_os = "macos"))]
                Ok(Outcome::Changed(mut update)) => {
                    if let Some(log) = &worker.log {
                        log.result(true);
                    }
                    update.log = worker.log.clone();
                    self.reconcile = false;
                    self.retry_at = None;
                    ctx.request_repaint();
                    return Ok(Some(update));
                }
                #[cfg(any(test, target_os = "linux", target_os = "macos"))]
                Ok(Outcome::Yielded) => {
                    if let Some(log) = &worker.log {
                        log.record(Disposition::Queued);
                    }
                    self.retry_log = worker.log.clone();
                    self.reconcile = true;
                    self.retry_at = Some(Instant::now() + RETRY);
                    ctx.request_repaint_after(RETRY);
                }
                Ok(Outcome::Stopped) => {
                    if let Some(log) = &worker.log {
                        log.finish(Disposition::Cancelled);
                    }
                }
                Err(error) => {
                    if let Some(log) = &worker.log {
                        log.result(false);
                    }
                    self.failed = true;
                    return Err(error);
                }
            }
            return Ok(None);
        }

        if let Some(device) = device.filter(|_| {
            !self.failed && uses_scoped_usb_follow(SCOPED_ROUTE) && platform_available()
        }) {
            if let Some(at) = self.retry_at {
                let wait = at.saturating_duration_since(Instant::now());
                if !wait.is_zero() {
                    ctx.request_repaint_after(wait);
                    return Ok(None);
                }
            }
            let endpoint = device.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop);
            let pending = Arc::clone(reply_pending);
            let repaint = ctx.clone();
            let reconcile = self.reconcile;
            let saves = Arc::new(saves.begin());
            let worker_saves = Arc::clone(&saves);
            let log = self
                .retry_log
                .take()
                .unwrap_or_else(|| CommandLog::begin(ctx, PodxtAction::FollowPlayingTone));
            log.record(Disposition::Accepted);
            let operation = log.operation.clone();
            let thread = std::thread::Builder::new()
                .name("podxt-follow".into())
                .spawn(move || {
                    let result = platform_follow(
                        &endpoint,
                        &worker_stop,
                        &pending,
                        reconcile,
                        &worker_saves,
                        &operation,
                    );
                    worker_saves.gap();
                    repaint.request_repaint();
                    result
                })
                .map_err(|error| {
                    log.result(false);
                    self.failed = true;
                    format!("Could not start PODxt Follow: {error}")
                })?;
            self.worker = Some(Worker {
                log: Some(log),
                device: device.clone(),
                saves,
                stop,
                thread: Some(thread),
            });
        }
        Ok(None)
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn listen(
    session: &mut MidiSession<'_, &mut dyn Link>,
    stop: impl Fn() -> bool,
    reply_pending: &AtomicBool,
    reconcile: bool,
    saves: &SaveListener,
) -> Result<Outcome, String> {
    use line6_devices::session::POLL;
    if reconcile && !stop() {
        // A new receiver after a coverage gap may still need the existing
        // checked reconciliation. A physical PC never triggers this read.
        saves.gap();
        return track_reply(reply_pending, |outstanding| {
            podxt::get_editor_buffer_tracking_reply(session, || false, outstanding)
        })
        .map(|buffer| {
            Outcome::Changed(Update {
                buffer,
                program_target: None,
                log: None,
            })
        });
    }
    while !stop() {
        let Some(events) = session.poll(POLL)? else {
            continue;
        };
        let now = Instant::now();
        for event in &events {
            line6_devices::midi::ReceiveObserver::event(saves, event);
            if let Some(notice) = podxt::follow_notification(event) {
                saves.observe_follow(notice, now);
            }
        }
        if events.iter().any(podxt::unsolicited_tone) {
            reply_pending.store(true, Ordering::Release);
            return Err("An unsolicited PODxt tone reply arrived while following.".into());
        }
    }
    Ok(Outcome::Stopped)
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn follow_on_link(
    stop: impl Fn() -> bool,
    reply_pending: &AtomicBool,
    reconcile: bool,
    saves: &SaveListener,
    with_link: impl FnOnce(
        RunOnLink<'_, Result<Outcome, String>>,
    ) -> Result<Result<Outcome, String>, String>,
    cleanup_failed: impl FnOnce(),
) -> Result<Outcome, String> {
    let opened = std::cell::Cell::new(false);
    let result = with_link(Box::new(|link| {
        opened.set(true);
        let mut quiet = Quiet;
        let policy = edit::ReadBufferPolicy;
        let mut session = MidiSession::new(link, &policy, &mut quiet);
        session.log_packets = false;
        // Keep operation and release results separate until the link has closed.
        let outcome = listen(&mut session, stop, reply_pending, reconcile, saves);
        saves.gap();
        Ok(outcome)
    }));
    if result.is_err() && opened.get() {
        reply_pending.store(true, Ordering::Release);
        cleanup_failed();
    }
    result?
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn platform_follow(
    device: &detection::DeviceKey,
    stop: &AtomicBool,
    reply_pending: &AtomicBool,
    reconcile: bool,
    saves: &SaveListener,
    operation: &variax_workbench::session_log::Operation,
) -> Result<Outcome, String> {
    use line6_devices::device_lock::{FollowDeviceLock, LockError};
    use std::cell::Cell;

    let run = || {
        if stop.load(Ordering::Acquire)
            || reply_pending.load(Ordering::Acquire)
            || !saves.is_current()
        {
            return Ok(Outcome::Stopped);
        }
        let lease = match FollowDeviceLock::acquire() {
            Ok(lease) => lease,
            Err(LockError::Busy | LockError::BusyHere) => return Ok(Outcome::Yielded),
            Err(error) => return Err(error.to_string()),
        };
        let yielded = Cell::new(false);
        let cancelled = || {
            if !yielded.get() && lease.yield_requested() {
                yielded.set(true);
            }
            yielded.get() || stop.load(Ordering::Acquire) || !saves.is_current()
        };
        if cancelled() || reply_pending.load(Ordering::Acquire) {
            return Ok(if yielded.get() {
                Outcome::Yielded
            } else {
                Outcome::Stopped
            });
        }

        let outcome = follow_on_link(
            cancelled,
            reply_pending,
            reconcile,
            saves,
            |run| with_platform_link(device, lease.rig(), reply_pending, Some(operation), run),
            || lease.cleanup_failed(),
        )?;
        Ok(if yielded.get() || lease.yield_requested() {
            Outcome::Yielded
        } else {
            outcome
        })
    };
    operation.observe_device(|| {
        hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
            hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, run)
        })
    })
}

#[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
fn platform_follow(
    _device: &detection::DeviceKey,
    _stop: &AtomicBool,
    _reply_pending: &AtomicBool,
    _reconcile: bool,
    _saves: &SaveListener,
    _operation: &variax_workbench::session_log::Operation,
) -> Result<Outcome, String> {
    Ok(Outcome::Stopped)
}

// Switch path: PODxt Live notification reads including post-save re-read
// Owner decision 2026-11-29 (#438): enable Line 6 Edit notification reads on
// the checked receiver, including the post-save re-read.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
const NOTIFICATION_READS_APPROVED: bool = true;

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(super) fn notification_reads_approved() -> bool {
    NOTIFICATION_READS_APPROVED
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(super) enum NotificationUpdate {
    #[cfg(any(not(test), target_os = "linux", target_os = "macos"))]
    Read(ReadUpdate),
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    OrderedSave(Option<detection::FreshSavedSlot>),
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl NotificationUpdate {
    pub(super) fn into_read(self, _ingress: &detection::PodxtSaveIngress) -> Option<ReadUpdate> {
        match self {
            #[cfg(any(not(test), target_os = "linux", target_os = "macos"))]
            Self::Read(update) => Some(update),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::OrderedSave(saved) => Some(ReadUpdate::Stored(saved?.into_current(_ingress)?)),
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn notification_cancelled(error: &str) -> bool {
    // Release errors are appended by the transport and must still surface.
    matches!(
        error,
        "PODxt Live operation cancelled." | "PODxt read cancelled."
    )
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
type ReadResult = (
    Result<NotificationUpdate, String>,
    VecDeque<(Instant, podxt::FollowNotice)>,
);

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(super) struct NotificationRead {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<ReadResult>>,
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl Drop for NotificationRead {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            crate::editor::worker_release::defer(thread);
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl NotificationRead {
    pub(super) fn start(
        device: detection::DeviceKey,
        ordered: Option<Arc<detection::PodxtSaveIngress>>,
        reply_pending: Arc<AtomicBool>,
        request: podxt::FollowRead,
        log: CommandLog,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let repaint = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("podxt-notification-read".into())
            .spawn(move || {
                log.record(Disposition::Accepted);
                let result = notification_read_on_route(
                    &device,
                    ordered,
                    &reply_pending,
                    request,
                    &worker_stop,
                    &log,
                );
                if worker_stop.load(Ordering::Acquire)
                    && (result.0.is_ok()
                        || result
                            .0
                            .as_ref()
                            .is_err_and(|error| notification_cancelled(error)))
                {
                    log.finish(Disposition::Cancelled);
                } else {
                    log.result(result.0.is_ok());
                }
                repaint.request_repaint();
                result
            })
            .map_err(|error| format!("Could not start PODxt Follow read: {error}"))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    pub(super) fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }

    pub(super) fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<ReadResult> {
        if !self.is_finished() {
            ctx.request_repaint_after(REPAINT_WHILE_READING);
            return None;
        }
        Some(self.finish())
    }

    pub(super) fn finish_close(&mut self) -> Result<(), String> {
        let (result, _) = self.finish();
        result.map(|_| ()).or_else(|error| {
            if self.cancelled() && notification_cancelled(&error) {
                Ok(())
            } else {
                Err(error)
            }
        })
    }

    fn finish(&mut self) -> ReadResult {
        self.thread
            .take()
            .expect("finished notification read")
            .join()
            .unwrap_or_else(|_| {
                (
                    Err("PODxt notification read stopped unexpectedly.".into()),
                    VecDeque::new(),
                )
            })
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn notification_request<L: Link>(
    approved: bool,
    session: &mut MidiSession<'_, L>,
    request: podxt::FollowRead,
    stop: &AtomicBool,
    pending: &AtomicBool,
    mut publish: impl FnMut(podxt::FollowNotice),
) -> Result<ReadUpdate, String> {
    if !approved {
        return Err("PODxt notification reads await the owner's first rig test.".into());
    }
    let cancelled = || stop.load(Ordering::Acquire);
    hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
        hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, || {
            let mut read = || {
                check_session_admission(cancelled, pending)?;
                track_reply(pending, |outstanding| {
                    podxt::read_follow_notification(
                        session,
                        request,
                        cancelled,
                        outstanding,
                        |notice, _| publish(notice),
                    )
                })
            };
            if matches!(request, podxt::FollowRead::Saved(_)) {
                hardware_gates::run_if_unlocked(Gate::FullBackupRead, read)
            } else {
                read()
            }
        })
    })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn ordered_notification_read(
    attachment: &detection::AttachmentKey,
    ingress: Arc<detection::PodxtSaveIngress>,
    reply_pending: &Arc<AtomicBool>,
    request: podxt::FollowRead,
    stop: &Arc<AtomicBool>,
    operation: Option<TraceOperation>,
) -> ReadResult {
    use detection::ordered::AfterExchange;
    use variax_workbench::device_stream::PodxtEditorReadPolicy;

    let notices = Arc::new(Mutex::new(VecDeque::new()));
    let captured = Arc::clone(&notices);
    let pending = Arc::clone(reply_pending);
    let cancelled = Arc::clone(stop);
    let observed = Arc::clone(&ingress);
    let result = ingress
        .ordered
        .submit_retained(
            attachment,
            PodxtEditorReadPolicy(ReadCommand::Follow),
            operation,
            Duration::from_secs(2),
            || stop.load(Ordering::Acquire),
            move |session, saves| {
                let refresh = match request {
                    podxt::FollowRead::Saved(slot) => Some(
                        saves
                            .begin_saved_slot_refresh(slot)
                            .ok_or("The PODxt save receiver lost coverage before the slot read.")?,
                    ),
                    podxt::FollowRead::MergeCurrent => None,
                };
                let update = notification_request(
                    NOTIFICATION_READS_APPROVED,
                    session,
                    request,
                    &cancelled,
                    &pending,
                    |notice| {
                        // The ordered observer already queues saves during every exchange.
                        if !matches!(notice, podxt::FollowNotice::Save(_)) {
                            captured
                                .lock()
                                .expect("Follow notices")
                                .push_back((Instant::now(), notice));
                        }
                    },
                )?;
                Ok(match (refresh, update) {
                    (Some(refresh), ReadUpdate::Stored(stored)) => {
                        let saved = observed.reconcile_saved_slot(refresh, stored);
                        AfterExchange::RetainLibrary(NotificationUpdate::OrderedSave(saved))
                    }
                    (_, update) => AfterExchange::Retain(NotificationUpdate::Read(update)),
                })
            },
        )
        .unwrap_or_else(|| {
            Err(if stop.load(Ordering::Acquire) {
                "PODxt Live operation cancelled.".into()
            } else {
                "The PODxt Follow receiver became unavailable.".into()
            })
        });
    let notices = std::mem::take(&mut *notices.lock().expect("Follow notices"));
    (result, notices)
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn notification_read_on_route(
    device: &detection::DeviceKey,
    ordered: Option<Arc<detection::PodxtSaveIngress>>,
    reply_pending: &Arc<AtomicBool>,
    request: podxt::FollowRead,
    stop: &Arc<AtomicBool>,
    log: &CommandLog,
) -> ReadResult {
    use line6_devices::device_lock::DeviceLock;
    use variax_workbench::device_stream::PodxtEditorReadPolicy;

    if let Some(ingress) = ordered {
        return ordered_notification_read(
            &device.attachment,
            ingress,
            reply_pending,
            request,
            stop,
            Some(log.operation.clone()),
        );
    }

    let mut notices = VecDeque::new();
    let result = with_session(
        || stop.load(Ordering::Acquire),
        reply_pending,
        || DeviceLock::acquire().map_err(|error| error.to_string()),
        |rig, run| {
            with_verified_platform_link(device, rig, reply_pending, Some(&log.operation), run)
        },
        PodxtEditorReadPolicy(ReadCommand::Follow),
        Some(log.operation.clone()),
        |session| {
            notification_request(
                NOTIFICATION_READS_APPROVED,
                session,
                request,
                stop,
                reply_pending,
                |notice| notices.push_back((Instant::now(), notice)),
            )
        },
    );
    (result.map(NotificationUpdate::Read), notices)
}

#[cfg(test)]
fn notification_read_on_route(
    _device: &detection::DeviceKey,
    _ordered: Option<Arc<detection::PodxtSaveIngress>>,
    _reply_pending: &Arc<AtomicBool>,
    _request: podxt::FollowRead,
    _stop: &Arc<AtomicBool>,
    _log: &CommandLog,
) -> ReadResult {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Some(ingress) = _ordered {
        return ordered_notification_read(
            &_device.attachment,
            ingress,
            _reply_pending,
            _request,
            _stop,
            Some(_log.operation.clone()),
        );
    }
    (
        Err("PODxt notification reads are unavailable in test builds.".into()),
        VecDeque::new(),
    )
}

#[cfg(test)]
pub(super) use tests::quiet_poll_then_release;
#[cfg(test)]
mod tests;
