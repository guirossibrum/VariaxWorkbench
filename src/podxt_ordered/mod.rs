//! One ordered receiver serializes passive MIDI and foreground work.

mod primitives;
mod standalone;
pub use primitives::{AfterExchange, ChannelGeneration, RetainedCompletion};
pub use standalone::{RetainedLifecycle, StandaloneIngress};

use crate::attachment_key::AttachmentKey;
use crate::podxt_notice::{self as notice, Notice, PodxtProgram};
use crate::podxt_save_state::{SaveListener, SaveOwner};
use line6_devices::{
    family::podxt::{
        FollowNotice, LIVE_STATE_CCS, controller_notification,
        diagnostic::{Observation as PodxtFact, RecallPhase},
        follow_notification, unsolicited_tone,
    },
    gate::{GatePolicy, Operation},
    midi::{Event, ReceiveObserver},
    session::{Link, Observation, Outcome, Quiet, ReplyKind, RouteClass, Session, Stage},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use crate::session_log::{
    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage,
    Operation as TraceOperation,
};

type MidiSession<'a, 'link> = Session<'a, &'link mut dyn Link>;
type Complete = Box<dyn FnOnce(CompletionBoundary)>;
type InitialHook<'a> = &'a mut dyn FnMut(&mut MidiSession<'_, '_>) -> Result<(), String>;
type InitialReady<'a> = &'a mut dyn FnMut() -> Result<(), String>;
type PumpOptions<'a, 'b, 'c, Idle> = (
    Option<&'a dyn Fn(Notice)>,
    Idle,
    Option<(
        InitialHook<'b>,
        Option<InitialReady<'b>>,
        &'c mut Option<String>,
    )>,
);
type Run<O> = Box<
    dyn FnOnce(
            Option<(&mut MidiSession<'_, '_>, &SaveListener<O>)>,
        ) -> (Complete, Retention, Option<RecallEcho>)
        + Send,
>;

#[derive(PartialEq, Eq, Clone, Copy)]
enum InputMode {
    Released,
    Retained,
    Recall,
}

struct Work<O: SaveOwner> {
    channel_guard: Option<ChannelGeneration>,
    input: InputMode,
    run: Run<O>,
}

type Offer<O> = (AttachmentKey, SyncSender<Work<O>>);
type WorkResult<T> = mpsc::Receiver<Option<Result<T, String>>>;

#[derive(PartialEq, Eq)]
enum Retention {
    Release,
    PlayingState,
    Library,
}

#[derive(Debug)]
pub struct DispatchFor<O: SaveOwner> {
    offer: Mutex<Option<Offer<O>>>,
    channel_generation: AtomicU64,
    channel_owner: Arc<()>,
    connection: Mutex<Option<(AttachmentKey, Arc<ReceiverClose>)>>,
    program: Mutex<Option<PodxtProgram>>,
    presence: Mutex<Option<PresenceMailbox>>,
    presence_gate: Arc<RwLock<()>>,
}

impl<O: SaveOwner> Default for DispatchFor<O> {
    fn default() -> Self {
        Self {
            offer: Mutex::default(),
            channel_generation: AtomicU64::default(),
            channel_owner: Arc::default(),
            connection: Mutex::default(),
            program: Mutex::default(),
            presence: Mutex::default(),
            presence_gate: Arc::default(),
        }
    }
}

#[derive(Debug, Default)]
pub struct ReceiverClose {
    requested: AtomicBool,
    released: Mutex<Option<Result<(), String>>>,
}

impl ReceiverClose {
    pub fn result(&self) -> Option<Result<(), String>> {
        self.released.lock().expect("PODxt checked release").clone()
    }
}

struct ReceiverOwner<'a, O: SaveOwner + 'static> {
    dispatch: &'a DispatchFor<O>,
    close: Arc<ReceiverClose>,
}

impl<O: SaveOwner + 'static> Drop for ReceiverOwner<'_, O> {
    fn drop(&mut self) {
        self.dispatch
            .connection
            .lock()
            .expect("PODxt receiver owner")
            .take();
        let mut released = self.close.released.lock().expect("PODxt checked release");
        if released.is_none() {
            *released = Some(Err(
                "The PODxt receiver stopped before confirming release.".into()
            ));
        }
    }
}

#[derive(Debug)]
struct PresenceMailbox {
    attachment: AttachmentKey,
    last: Option<Notice>,
    events: Vec<Notice>,
}

impl<O: SaveOwner + 'static> DispatchFor<O> {
    pub fn presence_gate(&self) -> Arc<RwLock<()>> {
        Arc::clone(&self.presence_gate)
    }
    fn own_receiver(&self, attachment: &AttachmentKey) -> ReceiverOwner<'_, O> {
        let close = Arc::new(ReceiverClose::default());
        self.connection
            .lock()
            .expect("PODxt receiver owner")
            .replace((attachment.clone(), close.clone()));
        ReceiverOwner {
            dispatch: self,
            close,
        }
    }

    pub fn request_release(&self, attachment: &AttachmentKey) -> Option<Arc<ReceiverClose>> {
        let owner = self.connection.lock().expect("PODxt receiver owner");
        let (key, close) = owner.as_ref()?;
        if key != attachment {
            return None;
        }
        close.requested.store(true, Ordering::Release);
        Some(close.clone())
    }

    pub fn ready(&self, attachment: &AttachmentKey) -> bool {
        self.offer
            .lock()
            .expect("ordered PODxt offer")
            .as_ref()
            .is_some_and(|(key, _)| key == attachment)
    }

    /// None means the operation never started and the owned link may be used.
    /// Once a callback starts, return its result even if the link fails.
    pub fn submit<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<crate::session_log::Operation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>) -> Result<T, String> + Send + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(
            InputMode::Released,
            policy,
            log.clone(),
            None,
            |session, _| run(session).map(AfterExchange::Release),
        );
        self.send_and_receive(
            attachment,
            work,
            receive,
            Duration::ZERO,
            || false,
            log.as_ref(),
        )
    }

    /// Retain the descriptor on a successful exchange. The listener passed
    /// to the callback owns this session's exact save observation window.
    pub fn submit_retained<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<crate::session_log::Operation>,
        await_offer: Duration,
        cancelled: impl Fn() -> bool,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(InputMode::Retained, policy, log.clone(), None, run);
        self.send_and_receive(
            attachment,
            work,
            receive,
            await_offer,
            cancelled,
            log.as_ref(),
        )
    }

    /// Capture the epoch from inside the owning receiver's retained callback.
    /// The caller must still validate it against the offered receiver before use.
    pub fn capture_owner_generation(&self, attachment: &AttachmentKey) -> ChannelGeneration {
        ChannelGeneration::new(
            attachment.clone(),
            self.channel_generation.load(Ordering::Acquire),
            Arc::clone(&self.channel_owner),
        )
    }

    /// Capture the current receiver epoch while its matching attachment is offered.
    pub fn channel_generation(&self, attachment: &AttachmentKey) -> Option<ChannelGeneration> {
        let offer = self.offer.lock().expect("ordered PODxt offer");
        offer.as_ref().filter(|(key, _)| key == attachment)?;
        Some(ChannelGeneration::new(
            attachment.clone(),
            self.channel_generation.load(Ordering::Acquire),
            Arc::clone(&self.channel_owner),
        ))
    }

    /// Queue work bound to a specific observed playing-channel epoch.
    pub fn submit_guarded_retained<T: Send + 'static>(
        &self,
        guard: ChannelGeneration,
        policy: impl GatePolicy + Send + 'static,
        log: Option<TraceOperation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<RetainedCompletion<T>> {
        let (mut work, receive) = Self::work(InputMode::Retained, policy, log, None, run);
        let mut offer = self.offer.lock().expect("ordered PODxt offer");
        if !offer
            .as_ref()
            .is_some_and(|(key, _)| guard.is_attachment(key))
        {
            return None;
        }
        work.channel_guard = Some(guard);
        let (_, send) = offer.take().expect("matching PODxt offer");
        send.try_send(work).ok()?;
        Some(RetainedCompletion::from_receiver(receive))
    }

    /// Submit only to the currently offered matching receiver; completion is
    /// delivered after the same retention or checked-release boundary.
    pub fn submit_retained_nonblocking<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<TraceOperation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<RetainedCompletion<T>> {
        let (work, receive) = Self::work(InputMode::Retained, policy, log.clone(), None, run);
        let route = if attachment.usb_registry_id().is_some() {
            ConnectionRoute::MacPodxtInterrupt
        } else {
            ConnectionRoute::LinuxPodxtRawMidi
        };
        let mut offer = self.offer.lock().expect("ordered PODxt offer");
        if !offer.as_ref().is_some_and(|(key, _)| key == attachment) {
            if let Some(log) = &log {
                log.connection_reason(
                    route,
                    ConnectionStage::Follow,
                    ConnectionOutcome::Unavailable,
                    ConnectionReason::NoOffer,
                );
            }
            return None;
        }
        let (_, send) = offer.take().expect("matching PODxt offer");
        if send.try_send(work).is_err() {
            if let Some(log) = &log {
                log.connection_reason(
                    route,
                    ConnectionStage::Follow,
                    ConnectionOutcome::Unavailable,
                    ConnectionReason::LeaseLost,
                );
            }
            return None;
        }
        Some(RetainedCompletion::from_receiver(receive))
    }

    pub fn submit_retained_for_download<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<TraceOperation>,
        await_offer: Duration,
        (cancelled, cleanup_failed): (impl Fn() -> bool, Arc<AtomicBool>),
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(
            InputMode::Retained,
            policy,
            log.clone(),
            Some(cleanup_failed),
            run,
        );
        self.send_and_receive(
            attachment,
            work,
            receive,
            await_offer,
            cancelled,
            log.as_ref(),
        )
    }

    /// The existing receiver can send one local selection without a MIDI
    /// catch-up read. Native attachment and loss checks still apply.
    pub fn submit_cached_recall<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<TraceOperation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(InputMode::Recall, policy, log.clone(), None, run);
        self.send_and_receive(
            attachment,
            work,
            receive,
            Duration::ZERO,
            || false,
            log.as_ref(),
        )
    }

    fn work<T: Send + 'static>(
        input: InputMode,
        policy: impl GatePolicy + Send + 'static,
        log: Option<crate::session_log::Operation>,
        cleanup_failed: Option<Arc<AtomicBool>>,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener<O>) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> (Work<O>, WorkResult<T>) {
        let (result, receive) = mpsc::channel();
        let run = Box::new(
            move |active: Option<(&mut MidiSession<'_, '_>, &SaveListener<O>)>| {
                let outcome = active.map(|(session, saves)| {
                    let mut quiet = Quiet;
                    let mut operation = log.clone();
                    let logger: &mut dyn line6_devices::session::Log =
                        operation.as_mut().map_or(&mut quiet, |log| log);
                    session.exchange(&Foreground(policy), logger, |exchange| run(exchange, saves))
                });
                let echo = match &outcome {
                    Some(Ok(AfterExchange::RecallSent(_, target))) => Some(RecallEcho {
                        target: *target,
                        log: log.clone(),
                        sent: Instant::now(),
                        program_seen: false,
                    }),
                    _ => None,
                };
                let retention = match &outcome {
                    Some(Ok(AfterExchange::RetainLibrary(_))) => Retention::Library,
                    Some(Ok(AfterExchange::Retain(_) | AfterExchange::RecallSent(..))) => {
                        Retention::PlayingState
                    }
                    _ => Retention::Release,
                };
                let outcome = outcome.map(|result| {
                    result.map(|after| match after {
                        AfterExchange::Retain(value)
                        | AfterExchange::RetainLibrary(value)
                        | AfterExchange::RecallSent(value, _)
                        | AfterExchange::Release(value) => value,
                    })
                });
                let complete: Complete = Box::new(move |boundary| {
                    let checked = match boundary {
                        CompletionBoundary::Retained => Ok(()),
                        CompletionBoundary::Released(release) => {
                            if release.result.is_err()
                                && let Some(failed) = cleanup_failed
                            {
                                failed.store(true, Ordering::Release);
                            }
                            if outcome.is_some()
                                && let Some(log) = log
                            {
                                log.checked_release(release.result.is_ok(), release.elapsed);
                            }
                            release.result.and(release.continuity)
                        }
                    };
                    let outcome = match (outcome, checked) {
                        (outcome, Ok(())) => outcome,
                        (Some(Err(error)), Err(terminal)) => {
                            Some(Err(format!("{error} {terminal}")))
                        }
                        (_, Err(terminal)) => Some(Err(terminal)),
                    };
                    let _ = result.send(outcome);
                });
                (complete, retention, echo)
            },
        );
        (
            Work {
                channel_guard: None,
                input,
                run,
            },
            receive,
        )
    }

    fn send_and_receive<T>(
        &self,
        attachment: &AttachmentKey,
        work: Work<O>,
        receive: WorkResult<T>,
        await_offer: Duration,
        cancelled: impl Fn() -> bool,
        log: Option<&TraceOperation>,
    ) -> Option<Result<T, String>> {
        let route = if attachment.usb_registry_id().is_some() {
            ConnectionRoute::MacPodxtInterrupt
        } else {
            ConnectionRoute::LinuxPodxtRawMidi
        };
        let record = |outcome, reason| {
            if let Some(log) = log {
                log.connection_reason(route, ConnectionStage::Follow, outcome, reason);
            }
        };
        let deadline = Instant::now() + await_offer;
        loop {
            if cancelled() {
                record(
                    ConnectionOutcome::Cancelled,
                    ConnectionReason::UserCancelled,
                );
                return None;
            }
            {
                let mut offer = self.offer.lock().expect("ordered PODxt offer");
                if offer.as_ref().is_some_and(|(key, _)| key == attachment) {
                    let (_, send) = offer.take().expect("matching PODxt offer");
                    if send.try_send(work).is_err() {
                        record(ConnectionOutcome::Unavailable, ConnectionReason::LeaseLost);
                        return None;
                    }
                    break;
                }
            }
            if Instant::now() >= deadline {
                record(ConnectionOutcome::Unavailable, ConnectionReason::NoOffer);
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        receive.recv().unwrap_or_else(|_| {
            record(ConnectionOutcome::Stale, ConnectionReason::LeaseLost);
            Some(Err(
                "The shared PODxt receiver stopped before validating the operation.".into(),
            ))
        })
    }

    fn advertise(&self, attachment: &AttachmentKey, send: &SyncSender<Work<O>>) {
        *self.offer.lock().expect("ordered PODxt offer") = Some((attachment.clone(), send.clone()));
    }

    pub fn clear(&self) {
        self.channel_generation.fetch_add(1, Ordering::AcqRel);
        self.withdraw();
        self.take_program();
        self.presence.lock().expect("ordered VDI presence").take();
    }

    fn register_presence(&self, attachment: &AttachmentKey, saves: &SaveListener<O>) {
        let mut mailbox = self.presence.lock().expect("ordered VDI presence");
        if saves.covers_stream()
            && mailbox
                .as_ref()
                .is_none_or(|prior| prior.attachment != *attachment)
        {
            *mailbox = Some(PresenceMailbox {
                attachment: attachment.clone(),
                last: None,
                events: Vec::new(),
            });
        }
    }

    pub fn take_presence(&self, attachment: &AttachmentKey) -> Vec<Notice> {
        self.presence
            .lock()
            .expect("ordered VDI presence")
            .as_mut()
            .filter(|mailbox| mailbox.attachment == *attachment)
            .map(|mailbox| std::mem::take(&mut mailbox.events))
            .unwrap_or_default()
    }

    fn publish_presence(
        &self,
        attachment: &AttachmentKey,
        notice: Notice,
        saves: &SaveListener<O>,
        revoke: &dyn Fn(Notice),
    ) {
        const MAX_PENDING_PRESENCE: usize = 64;
        let mut mailbox = self.presence.lock().expect("ordered VDI presence");
        let Some(mailbox) = mailbox
            .as_mut()
            .filter(|mailbox| mailbox.attachment == *attachment)
        else {
            return;
        };
        if !saves.covers_stream() || mailbox.last == Some(notice) {
            return;
        }
        // Interface 1 must see a physical boundary before the UI can
        // consume the notice and register a newly verified guitar.
        revoke(notice);
        if mailbox.events.len() == MAX_PENDING_PRESENCE {
            // The detection thread can no longer account for the sequence.
            // Retire this stream and let the checked watcher rediscover it.
            mailbox.events.clear();
            mailbox.last = None;
            saves.gap();
            return;
        }
        mailbox.last = Some(notice);
        mailbox.events.push(notice);
    }

    fn withdraw(&self) {
        self.offer.lock().expect("ordered PODxt offer").take();
    }

    pub fn take_program(&self) -> Option<PodxtProgram> {
        self.program.lock().expect("ordered PODxt program").take()
    }

    fn publish_program(&self, program: PodxtProgram, saves: &SaveListener<O>) {
        let mut latest = self.program.lock().expect("ordered PODxt program");
        if saves.covers_stream() {
            *latest = Some(program);
        }
    }
}

pub struct Companion<Serve, Stop, Presence> {
    pub serve: Serve,
    pub stop: Stop,
    pub presence: Presence,
}

struct OnDrop<'a>(&'a dyn Fn());

impl Drop for OnDrop<'_> {
    fn drop(&mut self) {
        (self.0)();
    }
}

struct Withdraw<'a, O: SaveOwner + 'static>(&'a DispatchFor<O>);

impl<O: SaveOwner + 'static> Drop for Withdraw<'_, O> {
    fn drop(&mut self) {
        self.0.withdraw();
    }
}

struct Passive;

impl GatePolicy for Passive {
    fn allows(&self, _: Operation) -> bool {
        false
    }
}

struct ReceiverIdentity;

impl GatePolicy for ReceiverIdentity {
    fn allows(&self, operation: Operation) -> bool {
        operation == Operation::PodxtIdentity
            && !crate::hardware_gates::is_locked(crate::hardware_gates::Gate::IdentityRequest)
    }
}

pub fn verify_receiver(
    link: &mut dyn Link,
    attachment: &AttachmentKey,
    cancelled: impl Fn() -> bool,
) -> Result<line6_devices::family::podxt::VerifiedEditorIdentity, String> {
    if cancelled() {
        return Err("PODxt connection cancelled.".into());
    }
    let mut quiet = Quiet;
    let mut session = Session::new(link, &ReceiverIdentity, &mut quiet);
    let proof = line6_devices::family::podxt::verify_editor_identity(
        &mut session,
        attachment.clone(),
        || false,
    )?;
    if cancelled() {
        return Err("PODxt connection cancelled.".into());
    }
    Ok(proof)
}

// Limit the descriptor to ordinary editor operations. Each exchange's
// policy still has to admit every request.
struct Foreground<P>(P);

impl<P: GatePolicy> GatePolicy for Foreground<P> {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::PodxtIdentity
                | Operation::PodxtRead
                | Operation::PodxtGlobalRead
                | Operation::PodxtTunerMode
                | Operation::PodxtPackQuery
                | Operation::PodxtLibraryRead
                | Operation::PodxtChannelSwitch
                | Operation::PodxtEditBufferWrite
                | Operation::PodxtAdditionalEditBufferWrite
                | Operation::PodxtKeepEditBufferChanges
                | Operation::PodxtLinkedVariaxModelEdit
        ) && self.0.allows(operation)
    }
}

struct RecallEcho {
    target: u8,
    log: Option<TraceOperation>,
    sent: Instant,
    program_seen: bool,
}

impl RecallEcho {
    // The existing passive receiver remains in charge. This only bounds
    // attribution and never schedules a poll, sleep, or read-back.
    const WINDOW: Duration = Duration::from_millis(150);

    fn record(&self, route: RouteClass, phase: RecallPhase, reply: ReplyKind) {
        if let Some(log) = &self.log {
            log.transport(Observation {
                stage: Stage::Podxt(PodxtFact::RecallPhase { phase }),
                request: None,
                outcome: Outcome::Reply,
                duration: Some(self.sent.elapsed()),
                route,
                request_kind: None,
                send_size: None,
                received_bytes: None,
                reply_kind: Some(reply),
                sequence: None,
            });
        }
    }
}

struct Observe<'a, O: SaveOwner + 'static> {
    saves: &'a SaveListener<O>,
    dispatch: &'a DispatchFor<O>,
    passive: Cell<bool>,
    initial: Cell<bool>,
    route: RouteClass,
    echoes: RefCell<VecDeque<RecallEcho>>,
    forward_presence: Option<(&'a AttachmentKey, &'a dyn Fn(Notice))>,
    presence: RefCell<Vec<Notice>>,
}

impl<O: SaveOwner + 'static> Observe<'_, O> {
    fn program_echo(&self, channel: u8) -> bool {
        let mut echoes = self.echoes.borrow_mut();
        echoes.retain(|echo| echo.sent.elapsed() <= RecallEcho::WINDOW);
        let Some(echo) = echoes
            .iter_mut()
            .find(|echo| echo.target == channel && !echo.program_seen)
        else {
            return false;
        };
        echo.program_seen = true;
        echo.record(
            self.route,
            RecallPhase::ProgramEcho,
            ReplyKind::ProgramChange,
        );
        true
    }

    fn controller_echo(&self, event: &Event) -> bool {
        if !controller_notification(event).is_some_and(|(cc, _)| LIVE_STATE_CCS.contains(&cc)) {
            return false;
        }
        let mut echoes = self.echoes.borrow_mut();
        echoes.retain(|echo| echo.sent.elapsed() <= RecallEcho::WINDOW);
        if let Some(index) = echoes.iter().rposition(|echo| echo.program_seen)
            && let Some(echo) = echoes.remove(index)
        {
            echo.record(
                self.route,
                RecallPhase::ControllerEcho,
                ReplyKind::Controller,
            );
            return true;
        }
        false
    }
}

impl<O: SaveOwner + 'static> ReceiveObserver for Observe<'_, O> {
    fn event(&self, event: &Event) {
        self.saves.event(event);
        // A playing-channel or control change invalidates the snapshot even
        // while the foreground exchange suppresses ordinary follow updates.
        if !self.passive.get()
            && !self.initial.get()
            && matches!(
                follow_notification(event),
                Some(
                    FollowNotice::Channel(_)
                        | FollowNotice::Controller(..)
                        | FollowNotice::WrappedController(..)
                )
            )
        {
            self.dispatch
                .channel_generation
                .fetch_add(1, Ordering::AcqRel);
        }
        if let Some(notice) = follow_notification(event)
            && (self.passive.get() || self.initial.get() || matches!(notice, FollowNotice::Save(_)))
        {
            let now = Instant::now();
            match notice {
                FollowNotice::Channel(slot) if !self.program_echo(slot.index() as u8) => {
                    self.dispatch
                        .channel_generation
                        .fetch_add(1, Ordering::AcqRel);
                    self.dispatch.publish_program(
                        PodxtProgram {
                            channel: slot.index() as u8,
                            observed_at: now,
                        },
                        self.saves,
                    );
                    self.saves.observe_follow(notice, now);
                }
                FollowNotice::Channel(_) => {}
                _ if !self.controller_echo(event) => {
                    if matches!(
                        notice,
                        FollowNotice::Controller(..) | FollowNotice::WrappedController(..)
                    ) {
                        self.dispatch
                            .channel_generation
                            .fetch_add(1, Ordering::AcqRel);
                    }
                    self.saves.observe_follow(notice, now);
                }
                _ => {}
            }
        }
        if let Event::Sysex(frame) = event {
            match notice::decode(frame) {
                Some(Ok(notice)) => {
                    if let Some((attachment, revoke)) = self.forward_presence {
                        self.dispatch
                            .publish_presence(attachment, notice, self.saves, revoke);
                        return;
                    }
                    let mut presence = self.presence.borrow_mut();
                    if presence.last() != Some(&notice) {
                        presence.push(notice);
                    }
                }
                Some(Err(error)) if self.passive.get() => {
                    eprintln!("PODxt Variax presence: {error}");
                }
                _ => {}
            }
        }
    }

    fn gap(&self) {
        self.saves.gap();
    }
}

enum CompletionBoundary {
    Retained,
    Released(Release),
}

struct Release {
    result: Result<(), String>,
    elapsed: Duration,
    continuity: Result<(), String>,
}

pub struct ReceiverFor<'a, O: SaveOwner + 'static> {
    pub attachment: &'a AttachmentKey,
    pub dispatch: &'a DispatchFor<O>,
    pub saves: &'a SaveListener<O>,
    pub pending_reply: &'a AtomicBool,
}

impl<O: SaveOwner + 'static> ReceiverFor<'_, O> {
    /// Own the descriptor across retained exchanges, then close it before
    /// handing the rig back. Ordinary work is acknowledged after checked close.
    #[cfg(test)]
    pub fn run<L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
    ) -> Vec<Notice> {
        self.run_with_idle(link, cancelled, yield_requested, revalidate, finish, || {
            Ok(false)
        })
    }

    /// A checked idle job may use the existing rig lease while this exact
    /// descriptor stays open. The caller decides when it is due and reports
    /// whether it ran. Revalidate the attachment and sample any enabled input
    /// loss counter before accepting more work through the retained observer.
    #[cfg(test)]
    pub fn run_with_idle<L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        idle: impl FnMut() -> Result<bool, String>,
    ) -> Vec<Notice> {
        self.pump(
            link,
            cancelled,
            yield_requested,
            revalidate,
            finish,
            (None, idle, None),
        )
    }

    /// Run the same ordered receiver without a companion when a caller owns
    /// only the PODxt route. The caller retains its existing rig lease and
    /// supplies the checked finalizer for the descriptor.
    pub fn run_unaccompanied<L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
    ) -> Result<(), String> {
        self.run_unaccompanied_with_initial(
            link,
            cancelled,
            yield_requested,
            revalidate,
            finish,
            None,
        )
    }

    /// Run an initial exchange on the observing session before publishing an offer.
    pub fn run_unaccompanied_with_initial<L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        initial: Option<InitialHook<'_>>,
    ) -> Result<(), String> {
        self.run_unaccompanied_with_ready(
            link,
            cancelled,
            yield_requested,
            revalidate,
            finish,
            initial.map(|hook| (hook, None)),
        )
    }

    /// Run a callback after the initial exchange has returned, before the offer.
    pub fn run_unaccompanied_with_ready<'a, L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        initial: Option<(InitialHook<'a>, Option<InitialReady<'a>>)>,
    ) -> Result<(), String> {
        let owner = self.dispatch.own_receiver(self.attachment);
        let requested = || owner.close.requested.load(Ordering::Acquire);
        let complete = |result: Result<(), String>| {
            *owner.close.released.lock().expect("PODxt checked release") = Some(result.clone());
            result
        };
        if requested() || cancelled() || yield_requested() || revalidate().is_err() {
            return complete(self.close_unstarted(link, finish));
        }
        let mut release = Ok(());
        let mut initial_error = None;
        self.pump(
            link,
            || requested() || cancelled(),
            yield_requested,
            revalidate,
            |link| {
                release = finish(link);
                release.clone()
            },
            (
                None,
                || Ok(false),
                initial.map(|(hook, ready)| (hook, ready, &mut initial_error)),
            ),
        );
        let result = match (initial_error, release) {
            (Some(error), Err(cleanup)) => {
                Err(format!("{error} Checked release also failed: {cleanup}"))
            }
            (Some(error), Ok(())) => Err(error),
            (None, release) => release,
        };
        complete(result)
    }

    /// Drive ALSA on the current thread and run interface 1 on a child
    /// scoped to the caller's rig lease. Checked completion waits for both
    /// finalizers. A live shared exchange can acknowledge without a close.
    pub fn run_scoped<L: Link>(
        self,
        link: L,
        cancelled: impl Fn() -> bool + Sync,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        companion: Companion<
            impl FnOnce(&dyn Fn() -> bool) -> Result<(), String> + Send,
            impl Fn(),
            impl Fn(Notice),
        >,
    ) -> Result<(), String> {
        let owner = self.dispatch.own_receiver(self.attachment);
        let requested = || owner.close.requested.load(Ordering::Acquire);
        let complete = |result: Result<(), String>| {
            *owner.close.released.lock().expect("PODxt checked release") = Some(result.clone());
            result
        };
        if requested() || cancelled() || yield_requested() || revalidate().is_err() {
            (companion.stop)();
            return complete(self.close_unstarted(link, finish));
        }

        let stop_child = AtomicBool::new(false);
        let child_finished = AtomicBool::new(false);
        let saves = self.saves;
        thread::scope(|scope| {
            let child_finished = &child_finished;
            let stopping_child = || cancelled() || stop_child.load(Ordering::Acquire);
            let stop = || {
                stop_child.store(true, Ordering::Release);
                (companion.stop)();
            };
            let _stop_on_drop = OnDrop(&stop);
            let child = thread::Builder::new()
                .name("variax-companion".into())
                .spawn_scoped(scope, move || {
                    let ended = || {
                        // A terminal or panicked companion cannot leave live
                        // proof visible to an already queued UI completion.
                        saves.gap();
                        child_finished.store(true, Ordering::Release);
                    };
                    let _ended_on_drop = OnDrop(&ended);
                    let result = (companion.serve)(&stopping_child);
                    if result.is_ok() && !stopping_child() {
                        return Err(
                            "The Variax companion stopped before its owner requested shutdown."
                                .into(),
                        );
                    }
                    result
                });
            let child = match child {
                Ok(child) => child,
                Err(error) => {
                    eprintln!("Could not start the shared Variax worker: {error}");
                    return complete(self.close_unstarted(link, finish));
                }
            };
            let mut release = Ok(());
            self.pump(
                link,
                || requested() || cancelled() || child_finished.load(Ordering::Acquire),
                yield_requested,
                revalidate,
                |link| {
                    stop();
                    let guitar = child.join().unwrap_or_else(|_| {
                        Err("The Variax companion panicked during ownership.".into())
                    });
                    let podxt = finish(link);
                    release = match (guitar, podxt) {
                        (Err(guitar), Err(podxt)) => Err(format!("{guitar} {podxt}")),
                        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                        (Ok(()), Ok(())) => Ok(()),
                    };
                    release.clone()
                },
                (Some(&companion.presence), || Ok(false), None),
            );
            complete(release)
        })
    }

    fn close_unstarted<L>(
        &self,
        link: L,
        finish: impl FnOnce(L) -> Result<(), String>,
    ) -> Result<(), String> {
        self.saves.gap();
        let result = finish(link);
        if result.is_err() {
            self.pending_reply.store(true, Ordering::Release);
        }
        result
    }

    fn pump<L: Link>(
        self,
        mut link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        (forward_presence, mut idle, initial): PumpOptions<
            '_,
            '_,
            '_,
            impl FnMut() -> Result<bool, String>,
        >,
    ) -> Vec<Notice> {
        let stopping = || cancelled() || yield_requested();
        let _withdraw = Withdraw(self.dispatch);
        if forward_presence.is_some() {
            self.dispatch.register_presence(self.attachment, self.saves);
        }
        let observe = Observe {
            saves: self.saves,
            dispatch: self.dispatch,
            passive: Cell::new(true),
            initial: Cell::new(false),
            route: link.route_class(),
            echoes: RefCell::default(),
            forward_presence: forward_presence.map(|callback| (self.attachment, callback)),
            presence: RefCell::default(),
        };
        let mut quiet = Quiet;
        let mut session = Session::new(&mut link as &mut dyn Link, &Passive, &mut quiet)
            .with_receive_observer(&observe);
        session.log_packets = false;
        let (send, receive) = mpsc::sync_channel(1);
        self.dispatch
            .channel_generation
            .fetch_add(1, Ordering::AcqRel);
        let has_initial = initial.is_some();
        if let Some((hook, ready, initial_error)) = initial {
            observe.initial.set(true);
            observe.passive.set(false);
            let result = hook(&mut session);
            observe.passive.set(true);
            observe.initial.set(false);
            let result = result.and_then(|()| {
                if stopping()
                    || !self.saves.covers_stream()
                    || self.pending_reply.load(Ordering::Acquire)
                {
                    return Err("The retained PODxt receiver stopped before readiness.".into());
                }
                self.dispatch.advertise(self.attachment, &send);
                match ready {
                    Some(ready) => ready(),
                    None => Ok(()),
                }
            });
            if let Err(error) = result {
                session.receive_gap();
                self.dispatch.withdraw();
                *initial_error = Some(error.clone());
                return self.release(
                    link,
                    finish,
                    None,
                    Err(error),
                    observe.presence.into_inner(),
                );
            }
        }
        if !has_initial
            && !stopping()
            && self.saves.covers_stream()
            && !self.pending_reply.load(Ordering::Acquire)
        {
            self.dispatch.advertise(self.attachment, &send);
        }

        let (complete, continuity) = loop {
            // Revoke a queued request before a new command is sent.
            if stopping() || !self.saves.covers_stream() {
                session.receive_gap();
                break (None, Ok(()));
            }
            if let Ok(work) = receive.try_recv() {
                let admission = revalidate();
                if admission.is_err()
                    || stopping()
                    || !self.saves.covers_stream()
                    || self.pending_reply.load(Ordering::Acquire)
                    || work.input != InputMode::Released
                        && session.monitor_receive_continuity().is_err()
                {
                    session.receive_gap();
                    break (Some((work.run)(None).0), admission);
                }
                if work.input == InputMode::Retained
                    && let Err(error) = self.check_pending_interrupts(&mut session, false)
                {
                    session.receive_gap();
                    break (Some((work.run)(None).0), Err(error));
                }
                if let Some(guard) = &work.channel_guard {
                    let checked = self.drain_before_guarded_send(&mut session).and_then(|()| {
                        if !guard.matches(
                            self.attachment,
                            self.dispatch.channel_generation.load(Ordering::Acquire),
                            &self.dispatch.channel_owner,
                        )
                        {
                            Err("The PODxt channel or controls changed before the queued edit was sent.".into())
                        } else {
                            Ok(())
                        }
                    });
                    if let Err(error) = checked {
                        session.receive_gap();
                        break (Some((work.run)(None).0), Err(error));
                    }
                }
                observe.passive.set(false);
                // A host exchange waits for an already-running guitar check;
                // new checks are deferred until this operation finishes.
                let presence_gate = self
                    .dispatch
                    .presence_gate
                    .write()
                    .expect("PODxt presence gate");
                let (complete, retention, echo) = (work.run)(Some((&mut session, self.saves)));
                drop(presence_gate);
                let sent_recall = echo.is_some();
                if let Some(echo) = echo {
                    let mut echoes = observe.echoes.borrow_mut();
                    echoes.retain(|prior| prior.sent.elapsed() <= RecallEcho::WINDOW);
                    if echoes.len() == 8 {
                        echoes.pop_front();
                    }
                    echoes.push_back(echo);
                }
                // A revoked attachment cannot publish an otherwise good result.
                let continuity = if cancelled() || !self.saves.is_current() {
                    Err("The shared PODxt attachment was revoked.".into())
                } else {
                    revalidate()
                };
                if retention == Retention::Release || continuity.is_err() {
                    break (Some(complete), continuity);
                }
                let library = retention == Retention::Library;
                // Addressed slots are independent of the playing channel.
                // Dispatch post-sweep short messages during macOS catch-up.
                if library {
                    observe.passive.set(true);
                }
                if !sent_recall
                    && let Err(error) = self.check_pending_interrupts(&mut session, !library)
                {
                    session.receive_gap();
                    break (Some(complete), Err(error));
                }
                if stopping()
                    || !self.saves.covers_stream()
                    || !observe.presence.borrow().is_empty()
                    || self.pending_reply.load(Ordering::Acquire)
                    || session.monitor_receive_continuity().is_err()
                {
                    break (Some(complete), Err("PODxt receive coverage ended before confirmation. Read the playing tone again.".into()));
                }
                observe.passive.set(true);
                self.dispatch.advertise(self.attachment, &send);
                complete(CompletionBoundary::Retained);
                continue;
            }
            match session.poll(Duration::from_millis(20)) {
                Ok(Some(events)) => {
                    if events.iter().any(unsolicited_tone) {
                        self.pending_reply.store(true, Ordering::Release);
                        session.receive_gap();
                        break (None, Err("An unsolicited PODxt tone reply arrived.".into()));
                    }
                    if !observe.presence.borrow().is_empty() {
                        session.receive_gap();
                        break (None, Ok(()));
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("PODxt Variax presence: {error}");
                    break (None, Ok(()));
                }
            }
            if !stopping() && self.saves.covers_stream() {
                let checked = idle().and_then(|ran| {
                    if ran {
                        session.check_receive_continuity()?;
                        revalidate()?;
                    }
                    Ok(())
                });
                if let Err(error) = checked {
                    session.receive_gap();
                    break (None, Err(error));
                }
            }
        };
        self.dispatch
            .channel_generation
            .fetch_add(1, Ordering::AcqRel);
        self.dispatch.withdraw();
        // A submission can race the last passive read. Reject it only after
        // releasing the rig descriptor, so fallback cannot overtake cleanup.
        let complete = complete.or_else(|| receive.try_recv().ok().map(|work| (work.run)(None).0));
        self.release(
            link,
            finish,
            complete,
            continuity,
            observe.presence.into_inner(),
        )
    }

    fn drain_before_guarded_send(&self, session: &mut MidiSession<'_, '_>) -> Result<(), String> {
        // A bounded drain prevents a continuously busy stream from allowing a stale send.
        for _ in 0..64 {
            match session.poll(Duration::ZERO)? {
                None if !session.has_partial_sysex() => return Ok(()),
                Some(events) if events.iter().any(unsolicited_tone) => {
                    self.pending_reply.store(true, Ordering::Release);
                    return Err("An unsolicited PODxt tone reply arrived.".into());
                }
                _ => {}
            }
        }
        Err("PODxt receive stream could not be drained before the queued edit.".into())
    }

    fn check_pending_interrupts(
        &self,
        session: &mut MidiSession<'_, '_>,
        confirm_playing_state: bool,
    ) -> Result<(), String> {
        if self.attachment.usb_registry_id().is_none() {
            return Ok(());
        }
        // Darwin has a pending native transfer rather than an ALSA loss
        // counter. Deliver ready completions through the same observer before
        // admitting work or publishing proof from a retained exchange.
        for _ in 0..8 {
            match session.poll(Duration::from_millis(1))? {
                None if !session.has_partial_sysex() => return Ok(()),
                Some(events) if events.iter().any(unsolicited_tone) => {
                    self.pending_reply.store(true, Ordering::Release);
                    return Err("An unsolicited PODxt tone reply arrived.".into());
                }
                Some(events) if confirm_playing_state && events.iter().any(|event| {
                    matches!(event, Event::Short(message) if message[0] & 0xf0 == 0xc0)
                }) => return Err("The PODxt channel changed before confirmation.".into()),
                _ => {}
            }
        }
        Err("PODxt USB receive coverage could not catch up before confirmation.".into())
    }

    fn release<L>(
        &self,
        link: L,
        finish: impl FnOnce(L) -> Result<(), String>,
        complete: Option<Complete>,
        continuity: Result<(), String>,
        notices: Vec<Notice>,
    ) -> Vec<Notice> {
        self.saves.gap();
        let started = Instant::now();
        let result = finish(link);
        if result.is_err() {
            self.pending_reply.store(true, Ordering::Release);
        }
        let released = result.is_ok() && continuity.is_ok();
        if let Some(complete) = complete {
            complete(CompletionBoundary::Released(Release {
                result,
                elapsed: started.elapsed(),
                continuity,
            }));
        }
        if released { notices } else { Vec::new() }
    }
}

#[cfg(all(test, feature = "gui"))]
type Dispatch = DispatchFor<crate::editor::detection::PodxtSaveIngress>;
#[cfg(all(test, feature = "gui"))]
type Receiver<'a> = ReceiverFor<'a, crate::editor::detection::PodxtSaveIngress>;

#[cfg(all(test, feature = "gui"))]
pub(crate) fn run_fixture<L: Link>(
    attachment: &AttachmentKey,
    ingress: &std::sync::Arc<crate::editor::detection::PodxtSaveIngress>,
    pending_reply: &AtomicBool,
    link: L,
    yield_requested: impl Fn() -> bool,
    finish: impl FnOnce(L) -> Result<(), String>,
) {
    run_fixture_with_idle(
        attachment,
        ingress,
        pending_reply,
        link,
        yield_requested,
        finish,
        || Ok(false),
    );
}

#[cfg(all(test, feature = "gui"))]
pub(crate) fn run_fixture_with_idle<L: Link>(
    attachment: &AttachmentKey,
    ingress: &std::sync::Arc<crate::editor::detection::PodxtSaveIngress>,
    pending_reply: &AtomicBool,
    link: L,
    yield_requested: impl Fn() -> bool,
    finish: impl FnOnce(L) -> Result<(), String>,
    idle: impl FnMut() -> Result<bool, String>,
) {
    let saves = ingress.begin();
    Receiver {
        attachment,
        dispatch: &ingress.ordered,
        saves: &saves,
        pending_reply,
    }
    .run_with_idle(link, || false, yield_requested, || Ok(()), finish, idle);
}

#[cfg(all(test, feature = "gui"))]
pub(crate) fn run_fixture_with_companion<L: Link>(
    attachment: &AttachmentKey,
    ingress: &std::sync::Arc<crate::editor::detection::PodxtSaveIngress>,
    pending_reply: &AtomicBool,
    link: L,
    yield_requested: impl Fn() -> bool,
    finish: impl FnOnce(L) -> Result<(), String>,
    companion: Companion<
        impl FnOnce(&dyn Fn() -> bool) -> Result<(), String> + Send,
        impl Fn(),
        impl Fn(Notice),
    >,
) -> Result<(), String> {
    let saves = ingress.begin();
    Receiver {
        attachment,
        dispatch: &ingress.ordered,
        saves: &saves,
        pending_reply,
    }
    .run_scoped(
        link,
        || false,
        yield_requested,
        || Ok(()),
        finish,
        companion,
    )
}

#[cfg(all(test, feature = "gui"))]
mod tests {
    use super::*;
    use crate::editor::detection::PodxtSaveIngress;
    use std::sync::Arc;

    #[test]
    fn nonblocking_retained_completion_uses_receiver_boundary() {
        use line6_devices::family::podxt::{Control, PodxtRequest, Value};
        struct AllowEditor;
        impl GatePolicy for AllowEditor {
            fn allows(&self, _: Operation) -> bool {
                true
            }
        }
        struct Wire {
            ready: Option<mpsc::Sender<()>>,
            writes: Arc<Mutex<Vec<Vec<u8>>>>,
            lost: Arc<AtomicBool>,
        }
        impl Link for Wire {
            fn path(&self) -> line6_devices::session::Path {
                line6_devices::session::Path::PodxtMidi
            }
            fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
                self.writes.lock().unwrap().push(bytes.to_vec());
                Ok(())
            }
            fn check_receive_continuity(&mut self) -> Result<(), String> {
                if self.lost.load(Ordering::Acquire) {
                    Err("fake receive gap".into())
                } else {
                    Ok(())
                }
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                if let Some(ready) = self.ready.take() {
                    ready.send(()).unwrap();
                }
                std::thread::sleep(wait);
                Ok(None)
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {}
        }
        for mode in [
            "success",
            "failed",
            "revoked",
            "release_failed",
            "receive_gap",
        ] {
            let key = AttachmentKey {
                path: "fake-1".into(),
                address: Some(2),
                generation: 3,
                standalone_variax: false,
                routes: Default::default(),
                registry_id: None,
            };
            let ingress = Arc::new(PodxtSaveIngress::default());
            let revoked = Arc::new(AtomicBool::new(false));
            let lost = Arc::new(AtomicBool::new(false));
            let stopping = Arc::new(AtomicBool::new(false));
            let writes = Arc::new(Mutex::new(Vec::new()));
            let (ready, wait_ready) = mpsc::channel();
            let worker = std::thread::spawn({
                let ingress = Arc::clone(&ingress);
                let key = key.clone();
                let revoked = Arc::clone(&revoked);
                let stopping = Arc::clone(&stopping);
                let writes = Arc::clone(&writes);
                let lost = Arc::clone(&lost);
                move || {
                    let saves = ingress.begin();
                    Receiver {
                        attachment: &key,
                        dispatch: &ingress.ordered,
                        saves: &saves,
                        pending_reply: &AtomicBool::new(false),
                    }
                    .run(
                        Wire {
                            ready: Some(ready),
                            writes,
                            lost,
                        },
                        || stopping.load(Ordering::Acquire),
                        || false,
                        || {
                            if revoked.load(Ordering::Acquire) {
                                Err("attachment revoked".into())
                            } else {
                                Ok(())
                            }
                        },
                        move |_| {
                            if mode == "release_failed" {
                                Err("release failed".into())
                            } else {
                                Ok(())
                            }
                        },
                    )
                }
            });
            wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let replacement = AttachmentKey {
                generation: 4,
                ..key.clone()
            };
            assert!(
                ingress
                    .ordered
                    .submit_retained_nonblocking::<()>(&replacement, Passive, None, |_, _| panic!(
                        "wrong attachment"
                    ))
                    .is_none()
            );
            let (started, wait_started) = mpsc::channel();
            let (release, wait_release) = mpsc::channel();
            let ticket = ingress
                .ordered
                .submit_retained_nonblocking(&key, AllowEditor, None, move |session, _| {
                    session.send(PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()))?;
                    started.send(()).unwrap();
                    wait_release.recv_timeout(Duration::from_secs(5)).unwrap();
                    if mode == "failed" {
                        Err("send failed".into())
                    } else if mode == "release_failed" {
                        Ok(AfterExchange::Release(17))
                    } else {
                        Ok(AfterExchange::Retain(17))
                    }
                })
                .expect("offered receiver");
            if wait_started.recv_timeout(Duration::from_secs(5)).is_err() {
                panic!("send did not start: {:?}", ticket.try_result());
            }
            assert!(matches!(
                ticket.try_result(),
                Err(mpsc::TryRecvError::Empty)
            ));
            assert_eq!(*writes.lock().unwrap(), [vec![0xb0, 13, 64]]);
            if mode == "revoked" {
                revoked.store(true, Ordering::Release);
            }
            if mode == "receive_gap" {
                lost.store(true, Ordering::Release);
            }
            release.send(()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let result = loop {
                match ticket.try_result() {
                    Err(mpsc::TryRecvError::Empty) => {
                        assert!(Instant::now() < deadline);
                        std::thread::yield_now();
                    }
                    result => break result.unwrap(),
                }
            };
            match mode {
                "success" => {
                    assert_eq!(result, Some(Ok(17)));
                    stopping.store(true, Ordering::Release);
                }
                "failed" => assert_eq!(result, Some(Err("send failed".into()))),
                "revoked" => assert_eq!(result, Some(Err("attachment revoked".into()))),
                "release_failed" => assert_eq!(result, Some(Err("release failed".into()))),
                "receive_gap" => assert!(result.is_some_and(|value| value.is_err())),
                _ => unreachable!(),
            }
            worker.join().unwrap();
        }
    }

    #[test]
    fn guarded_retained_drains_channel_changes_before_sending() {
        use line6_devices::family::podxt::{Control, PodxtRequest, Value};
        struct AllowEditor;
        impl GatePolicy for AllowEditor {
            fn allows(&self, _: Operation) -> bool {
                true
            }
        }
        struct Wire {
            ready: Option<mpsc::Sender<()>>,
            resume: mpsc::Receiver<()>,
            packets: Arc<Mutex<VecDeque<Vec<u8>>>>,
            writes: Arc<Mutex<Vec<Vec<u8>>>>,
        }
        impl Link for Wire {
            fn path(&self) -> line6_devices::session::Path {
                line6_devices::session::Path::PodxtMidi
            }
            fn check_receive_continuity(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
                self.writes.lock().unwrap().push(bytes.to_vec());
                Ok(())
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                if let Some(ready) = self.ready.take() {
                    ready.send(()).unwrap();
                    self.resume.recv_timeout(Duration::from_secs(5)).unwrap();
                    return Ok(None);
                }
                if let Some(packet) = self.packets.lock().unwrap().pop_front() {
                    return Ok(Some(packet));
                }
                if !wait.is_zero() {
                    thread::sleep(wait);
                }
                Ok(None)
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {}
        }
        for (packets_to_deliver, expected_error) in [
            (vec![], None),
            (vec![vec![0xc0, 1]], Some("changed before")),
            (vec![vec![0xc0, 1], vec![0xc0, 0]], Some("changed before")),
            (vec![vec![0xb0, 7, 20]], Some("changed before")),
            (vec![vec![0xb0, 7, 20]; 65], Some("could not be drained")),
        ] {
            let key = AttachmentKey {
                path: "fake".into(),
                address: Some(2),
                generation: 1,
                standalone_variax: false,
                routes: Default::default(),
                registry_id: None,
            };
            let ingress = Arc::new(PodxtSaveIngress::default());
            let writes = Arc::new(Mutex::new(Vec::new()));
            let packets = Arc::new(Mutex::new(VecDeque::new()));
            let stopping = Arc::new(AtomicBool::new(false));
            let (ready, wait_ready) = mpsc::channel();
            let (resume, wait_resume) = mpsc::channel();
            let worker = thread::spawn({
                let key = key.clone();
                let ingress = Arc::clone(&ingress);
                let packets = Arc::clone(&packets);
                let writes = Arc::clone(&writes);
                let stopping = Arc::clone(&stopping);
                move || {
                    let saves = ingress.begin();
                    Receiver {
                        attachment: &key,
                        dispatch: &ingress.ordered,
                        saves: &saves,
                        pending_reply: &AtomicBool::new(false),
                    }
                    .run(
                        Wire {
                            ready: Some(ready),
                            resume: wait_resume,
                            packets,
                            writes,
                        },
                        || stopping.load(Ordering::Acquire),
                        || false,
                        || Ok(()),
                        |_| Ok(()),
                    );
                }
            });
            wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let guard = ingress.ordered.channel_generation(&key).unwrap();
            let ticket = ingress
                .ordered
                .submit_guarded_retained(guard, AllowEditor, None, |session, _| {
                    session.send(PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()))?;
                    Ok(AfterExchange::Retain(17))
                })
                .unwrap();
            packets.lock().unwrap().extend(packets_to_deliver);
            resume.send(()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let result = loop {
                match ticket.try_result() {
                    Err(mpsc::TryRecvError::Empty) => {
                        assert!(Instant::now() < deadline);
                        thread::yield_now();
                    }
                    result => break result.unwrap(),
                }
            };
            if let Some(expected_error) = expected_error {
                assert!(
                    matches!(result, Some(Err(ref error)) if error.contains(expected_error)),
                    "{result:?}"
                );
                assert!(writes.lock().unwrap().is_empty());
            } else {
                assert_eq!(result, Some(Ok(17)));
                assert_eq!(*writes.lock().unwrap(), [vec![0xb0, 13, 64]]);
            }
            stopping.store(true, Ordering::Release);
            worker.join().unwrap();
        }
    }

    #[test]
    fn generation_is_bound_to_its_own_dispatch_even_when_numbers_match() {
        let key = AttachmentKey {
            path: "fake".into(),
            address: Some(2),
            generation: 3,
            standalone_variax: false,
            routes: Default::default(),
            registry_id: None,
        };
        let first = Dispatch::default();
        let second = Dispatch::default();
        let original = first.capture_owner_generation(&key);
        assert_eq!(original, first.capture_owner_generation(&key));
        assert_ne!(original, second.capture_owner_generation(&key));
    }

    #[test]
    fn nonblocking_retained_no_offer_and_lost_receiver_do_not_start() {
        let dispatch = Dispatch::default();
        let key = AttachmentKey {
            path: "fake-1".into(),
            address: Some(2),
            generation: 3,
            standalone_variax: false,
            routes: Default::default(),
            registry_id: None,
        };
        assert!(
            dispatch
                .submit_retained_nonblocking::<()>(&key, Passive, None, |_, _| panic!("no offer"))
                .is_none()
        );
        let (sender, receiver) = mpsc::sync_channel(1);
        dispatch.advertise(&key, &sender);
        drop(receiver);
        assert!(
            dispatch
                .submit_retained_nonblocking::<()>(&key, Passive, None, |_, _| panic!(
                    "lost receiver"
                ))
                .is_none()
        );
        assert!(!dispatch.ready(&key));

        let (sender, receiver) = mpsc::sync_channel(1);
        dispatch.advertise(&key, &sender);
        let ticket = dispatch
            .submit_retained_nonblocking::<()>(&key, Passive, None, |_, _| {
                panic!("work was dropped")
            })
            .unwrap();
        drop(receiver.recv().unwrap());
        assert!(matches!(
            ticket.try_result(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn managed_completion_records_checked_release_failure_separately() {
        for failed in [false, true] {
            let cleanup = Arc::new(AtomicBool::new(false));
            let (work, result) = Dispatch::work(
                InputMode::Retained,
                Passive,
                None,
                Some(Arc::clone(&cleanup)),
                |_, _| Ok(AfterExchange::Release(())),
            );
            let (complete, _, _) = (work.run)(None);
            complete(CompletionBoundary::Released(Release {
                result: if failed {
                    Err("release".into())
                } else {
                    Ok(())
                },
                elapsed: Duration::ZERO,
                continuity: Ok(()),
            }));
            assert_eq!(cleanup.load(Ordering::Acquire), failed);
            let _ = result.recv().unwrap();
        }
    }

    struct Idle(Option<mpsc::Sender<()>>);

    impl Link for Idle {
        fn path(&self) -> line6_devices::session::Path {
            line6_devices::session::Path::PodxtMidi
        }

        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("this handoff must not send MIDI")
        }

        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if let Some(ready) = self.0.take() {
                ready.send(()).unwrap();
            }
            std::thread::sleep(wait);
            Ok(None)
        }

        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn pause(&mut self, _: Duration) {
            panic!("this handoff does not run a protocol exchange")
        }
    }

    #[test]
    fn initial_hook_observes_changes_before_offer_and_closes_on_error() {
        struct NoticeLink;
        impl Link for NoticeLink {
            fn path(&self) -> line6_devices::session::Path {
                line6_devices::session::Path::PodxtMidi
            }
            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("no writes")
            }
            fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                Ok(Some(vec![0xc0, 1]))
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {
                panic!("no pause")
            }
        }
        let key = AttachmentKey {
            path: "fake".into(),
            address: Some(2),
            generation: 1,
            registry_id: None,
            standalone_variax: false,
            routes: Default::default(),
        };
        let ingress = Arc::new(PodxtSaveIngress::default());
        let saves = ingress.begin();
        let pending = AtomicBool::new(false);
        let closed = std::sync::atomic::AtomicUsize::new(0);
        let mut hook = |session: &mut MidiSession<'_, '_>| {
            assert!(!ingress.ordered.ready(&key));
            let before = ingress.ordered.capture_owner_generation(&key);
            session.poll(Duration::ZERO)?;
            assert_ne!(before, ingress.ordered.capture_owner_generation(&key));
            Err("initial read superseded".into())
        };
        let result = Receiver {
            attachment: &key,
            dispatch: &ingress.ordered,
            saves: &saves,
            pending_reply: &pending,
        }
        .run_unaccompanied_with_initial(
            NoticeLink,
            || false,
            || false,
            || Ok(()),
            |_| {
                closed.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            Some(&mut hook),
        );
        assert_eq!(result, Err("initial read superseded".into()));
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        assert!(!ingress.ordered.ready(&key));
    }

    #[test]
    fn unaccompanied_receiver_reports_checked_release_and_clears_offer() {
        for release_fails in [false, true] {
            let key = AttachmentKey {
                path: "fake".into(),
                address: Some(2),
                generation: 1,
                registry_id: None,
                standalone_variax: false,
                routes: Default::default(),
            };
            let ingress = Arc::new(PodxtSaveIngress::default());
            let (ready, wait_ready) = mpsc::channel();
            let worker = std::thread::spawn({
                let ingress = Arc::clone(&ingress);
                let key = key.clone();
                move || {
                    let saves = ingress.begin();
                    Receiver {
                        attachment: &key,
                        dispatch: &ingress.ordered,
                        saves: &saves,
                        pending_reply: &AtomicBool::new(false),
                    }
                    .run_unaccompanied(
                        Idle(Some(ready)),
                        || false,
                        || false,
                        || Ok(()),
                        |_| {
                            if release_fails {
                                Err("checked close failed".into())
                            } else {
                                Ok(())
                            }
                        },
                    )
                }
            });
            wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let close = ingress
                .ordered
                .request_release(&key)
                .expect("owned receiver");
            let result = worker.join().unwrap();
            assert_eq!(result.is_err(), release_fails);
            assert_eq!(close.result().unwrap(), result);
            assert!(!ingress.ordered.ready(&key));
        }
    }

    struct EditorWire {
        sent: Vec<Vec<u8>>,
        identity: Option<Vec<u8>>,
        now: Duration,
    }

    impl Link for EditorWire {
        fn path(&self) -> line6_devices::session::Path {
            line6_devices::session::Path::PodxtMidi
        }

        fn check_receive_continuity(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn elapsed(&self) -> Duration {
            self.now
        }

        fn pause(&mut self, duration: Duration) {
            self.now += duration;
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            if bytes == line6_devices::identity::REQUEST {
                self.identity = Some(variax_workbench::identity_stage::bridge_reply());
            }
            self.sent.push(bytes.to_vec());
            Ok(())
        }

        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if let Some(reply) = self.identity.take() {
                return Ok(Some(reply));
            }
            self.now += wait;
            if !self.sent.is_empty() {
                thread::sleep(Duration::from_millis(1));
            }
            Ok(None)
        }
    }

    #[test]
    fn held_editor_receiver_verifies_once_and_rearms_after_checked_release() {
        use line6_devices::family::podxt::{
            BankKind, EditorBuffer, Location, Packs, PodxtRequest, TonePayload,
        };
        use variax_workbench::podxt_live_actions::direct::Edit;
        struct EditorPolicy;
        impl GatePolicy for EditorPolicy {
            fn allows(&self, op: Operation) -> bool {
                matches!(
                    op,
                    Operation::PodxtEditBufferWrite
                        | Operation::PodxtKeepEditBufferChanges
                        | Operation::PodxtChannelSwitch
                )
            }
        }

        let playing = EditorBuffer {
            channel: Location::new(BankKind::Tones, 0).unwrap(),
            packs: Packs(0),
            tone: TonePayload::from_bytes([0; 160]).unwrap().edit_dump(),
        };
        let ingress = Arc::new(PodxtSaveIngress::default());
        let dispatch = &ingress.ordered;
        for generation in 1..=2 {
            let key = AttachmentKey {
                path: "fake-1".into(),
                address: Some(2),
                generation,
                standalone_variax: false,
                routes: Default::default(),
                registry_id: None,
            };
            assert!(!dispatch.ready(&key));
            let finished = AtomicBool::new(false);
            thread::scope(|scope| {
                scope.spawn(|| {
                    let mut wire = EditorWire {
                        sent: Vec::new(),
                        identity: None,
                        now: Duration::ZERO,
                    };
                    verify_receiver(&mut wire, &key, || false).unwrap();
                    assert_eq!(wire.now, Duration::from_millis(200));
                    run_fixture_with_companion(
                        &key,
                        &ingress,
                        &AtomicBool::new(false),
                        wire,
                        || false,
                        |wire| {
                            assert_eq!(
                                wire.sent,
                                [
                                    line6_devices::identity::REQUEST.to_vec(),
                                    vec![0xb0, 13, 64],
                                    vec![0xc0, 1],
                                    vec![0xb0, 13, 0]
                                ]
                            );
                            finished.store(true, Ordering::Release);
                            Ok(())
                        },
                        Companion {
                            serve: |cancelled: &dyn Fn() -> bool| {
                                while !cancelled() {
                                    thread::sleep(Duration::from_millis(1));
                                }
                                Ok(())
                            },
                            stop: || {},
                            presence: |_| {},
                        },
                    )
                    .unwrap();
                });
                let deadline = Instant::now() + Duration::from_secs(2);
                while !dispatch.ready(&key) {
                    assert!(Instant::now() < deadline);
                    thread::yield_now();
                }
                for (displayed, wire_value) in [(50.0, 64), (0.0, 0)] {
                    let edit = Edit::displayed(&playing, "DRIVE", displayed).unwrap();
                    assert_eq!(
                        dispatch.submit_retained(
                            &key,
                            EditorPolicy,
                            None,
                            Duration::ZERO,
                            || false,
                            move |session, _| {
                                let buffer = edit.send(session, false, &mut false)?;
                                assert_eq!(buffer.tone.cc(13), wire_value);
                                Ok(AfterExchange::Retain(()))
                            }
                        ),
                        Some(Ok(()))
                    );
                    if wire_value == 64 {
                        assert_eq!(
                            dispatch.submit_cached_recall(
                                &key,
                                EditorPolicy,
                                None,
                                |session, _| {
                                    let target = Location::new(BankKind::Tones, 1).unwrap();
                                    session.send(PodxtRequest::Program(target))?;
                                    Ok(AfterExchange::RecallSent((), 1))
                                }
                            ),
                            Some(Ok(()))
                        );
                    }
                }
                assert!(!finished.load(Ordering::Acquire));
                let close = dispatch.request_release(&key).unwrap();
                while close.result().is_none() {
                    assert!(Instant::now() < deadline);
                    thread::yield_now();
                }
                assert_eq!(close.result(), Some(Ok(())));
            });
            assert!(finished.load(Ordering::Acquire));
            assert!(!dispatch.ready(&key));
        }
    }

    #[test]
    fn exact_generation_admits_work_but_replacement_revokes_the_result() {
        let attachment = AttachmentKey {
            path: "fake-1".into(),
            address: Some(2),
            generation: 3,
            standalone_variax: false,
            routes: Default::default(),
            registry_id: None,
        };
        let replacement = AttachmentKey {
            generation: 4,
            ..attachment.clone()
        };
        let ingress = Arc::new(PodxtSaveIngress::default());
        let (ready, wait) = mpsc::channel();
        let worker = std::thread::spawn({
            let ingress = Arc::clone(&ingress);
            let attachment = attachment.clone();
            move || {
                let saves = ingress.begin();
                let revalidations = Cell::new(0);
                Receiver {
                    attachment: &attachment,
                    dispatch: &ingress.ordered,
                    saves: &saves,
                    pending_reply: &AtomicBool::new(false),
                }
                .run(
                    Idle(Some(ready)),
                    || false,
                    || false,
                    || {
                        let previous = revalidations.replace(revalidations.get() + 1);
                        if previous == 0 {
                            Ok(())
                        } else {
                            Err("The ALSA attachment changed.".into())
                        }
                    },
                    |_| {
                        assert!(!saves.covers_stream());
                        Ok(())
                    },
                )
            }
        });

        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        let baseline = ingress.revision();
        let mismatched = ingress
            .ordered
            .submit::<()>(&replacement, Passive, None, |_| {
                panic!("a later generation cannot borrow this receiver")
            });
        assert!(mismatched.is_none());
        let result = ingress
            .ordered
            .submit(&attachment, Passive, None, |_| Ok(17));
        assert_eq!(result, Some(Err("The ALSA attachment changed.".into())));
        assert!(worker.join().unwrap().is_empty());
        assert_eq!(ingress.revision(), baseline + 1);
    }
}

#[cfg(all(test, feature = "gui"))]
mod shared_tests {
    use super::*;
    use line6_devices::family::podxt::Location;
    use std::sync::Arc;

    struct Wire(mpsc::Receiver<Vec<u8>>);

    impl Link for Wire {
        fn path(&self) -> line6_devices::session::Path {
            line6_devices::session::Path::PodxtMidi
        }

        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("the passive scenario sends no device messages")
        }

        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            match self.0.recv_timeout(wait) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err("Fake ALSA disconnected.".into()),
            }
        }

        fn check_receive_continuity(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn pause(&mut self, _: Duration) {
            panic!("passive ALSA uses bounded polls")
        }
    }

    #[test]
    fn macos_library_confirmation_delivers_channel_notice_without_rejecting_download() {
        for library in [true, false] {
            let attachment = AttachmentKey {
                path: "fake-usb".into(),
                address: Some(3),
                generation: 1,
                standalone_variax: false,
                routes: Default::default(),
                registry_id: Some(17),
            };
            let ingress = Arc::<crate::editor::detection::PodxtSaveIngress>::default();
            ingress.set_follow_repaint(Some(&eframe::egui::Context::default()));
            let pending = AtomicBool::new(false);
            let stop = AtomicBool::new(false);
            let (bytes, input) = mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(|| {
                    run_fixture(
                        &attachment,
                        &ingress,
                        &pending,
                        Wire(input),
                        || stop.load(Ordering::Acquire),
                        |_| Ok(()),
                    );
                });
                let notifications = bytes.clone();
                let result = ingress.ordered.submit_retained(
                    &attachment,
                    Passive,
                    None,
                    Duration::from_secs(2),
                    || false,
                    move |_, _| {
                        notifications.send(vec![0xc0, 41, 0xb0, 7, 46]).unwrap();
                        Ok(if library {
                            AfterExchange::RetainLibrary(())
                        } else {
                            AfterExchange::Retain(())
                        })
                    },
                );
                stop.store(true, Ordering::Release);
                if library {
                    assert_eq!(result, Some(Ok(())));
                    assert!(matches!(
                        ingress.ordered.take_program(),
                        Some(PodxtProgram { channel: 41, .. })
                    ));
                    let follow: Vec<_> = ingress
                        .take_follow()
                        .into_iter()
                        .map(|(_, note)| note)
                        .collect();
                    assert!(matches!(
                        follow.as_slice(),
                        [FollowNotice::Channel(channel), FollowNotice::Controller(7, 46)]
                        if channel.index() == 41
                    ));
                } else {
                    assert!(matches!(
                        result,
                        Some(Err(error)) if error.contains("channel changed before confirmation")
                    ));
                }
                assert!(!pending.load(Ordering::Acquire));
            });
        }
    }

    #[test]
    fn shared_pump_forwards_vdi_and_saves_during_companion_work_and_joins_before_release() {
        for (companion_close_fails, alsa_close_fails) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let attachment = AttachmentKey {
                path: "fake-8-2.1".into(),
                address: Some(10),
                generation: 17,
                standalone_variax: false,
                routes: Default::default(),
                registry_id: None,
            };
            let replacement = AttachmentKey {
                generation: 18,
                ..attachment.clone()
            };
            let ingress = Arc::<crate::editor::detection::PodxtSaveIngress>::default();
            let pending = Arc::<AtomicBool>::default();
            let stop = Arc::<AtomicBool>::default();
            let (bytes, input) = mpsc::channel();
            let (ready, opened) = mpsc::channel();
            let (stopping, stop_seen) = mpsc::channel();
            let (release_guitar, allow_close) = mpsc::channel();
            let (retired, alsa_closed) = mpsc::channel();
            let (revoke, observed) = mpsc::channel();
            let parent = thread::spawn({
                let attachment = attachment.clone();
                let ingress = Arc::clone(&ingress);
                let pending = Arc::clone(&pending);
                let stop = Arc::clone(&stop);
                move || {
                    run_fixture_with_companion(
                        &attachment,
                        &ingress,
                        &pending,
                        Wire(input),
                        || stop.load(Ordering::Acquire),
                        |_| {
                            retired.send(()).unwrap();
                            if alsa_close_fails {
                                Err("Fake ALSA close failed.".into())
                            } else {
                                Ok(())
                            }
                        },
                        Companion {
                            serve: move |cancelled: &dyn Fn() -> bool| {
                                ready.send(()).unwrap();
                                while !cancelled() {
                                    thread::sleep(Duration::from_millis(1));
                                }
                                stopping.send(()).unwrap();
                                allow_close.recv_timeout(Duration::from_secs(5)).unwrap();
                                if companion_close_fails {
                                    Err("Fake Variax release failed.".into())
                                } else {
                                    Ok(())
                                }
                            },
                            stop: || {},
                            presence: move |notice| revoke.send(notice).unwrap(),
                        },
                    )
                }
            });
            let wait = Duration::from_secs(5);
            opened.recv_timeout(wait).unwrap();

            let slot = Location::tone_from_label("2B").unwrap();
            let baseline = ingress.revision();
            bytes
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0, 0, 0, 1, 0xf7])
                .unwrap();
            bytes
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, slot.index() as u8, 0xf7])
                .unwrap();
            bytes
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0, 0, 0, 0, 0xf7])
                .unwrap();

            let mut notices = Vec::new();
            let deadline = Instant::now() + wait;
            while notices.len() != 2 {
                assert!(
                    Instant::now() < deadline,
                    "ALSA stopped while the companion was active"
                );
                assert!(ingress.ordered.take_presence(&replacement).is_empty());
                notices.extend(ingress.ordered.take_presence(&attachment));
                thread::yield_now();
            }
            assert_eq!(notices, [Notice::Connected, Notice::Disconnected]);
            assert_eq!(observed.try_iter().collect::<Vec<_>>(), notices);
            assert!(ingress.saved_since(baseline));
            assert_eq!(
                ingress.revision(),
                baseline + 1,
                "only the save advanced the revision"
            );

            stop.store(true, Ordering::Release);
            stop_seen.recv_timeout(wait).unwrap();
            assert_eq!(
                ingress.revision(),
                baseline + 2,
                "true yield ended coverage"
            );
            assert!(
                alsa_closed.try_recv().is_err(),
                "ALSA closed before the interface-1 join"
            );
            release_guitar.send(()).unwrap();
            alsa_closed.recv_timeout(wait).unwrap();
            let release = parent.join().unwrap();
            match (companion_close_fails, alsa_close_fails) {
                (true, true) => assert_eq!(
                    release.unwrap_err(),
                    "Fake Variax release failed. Fake ALSA close failed."
                ),
                (true, false) => assert_eq!(release.unwrap_err(), "Fake Variax release failed."),
                (false, true) => assert_eq!(release.unwrap_err(), "Fake ALSA close failed."),
                (false, false) => assert_eq!(release, Ok(())),
            }
            assert_eq!(
                pending.load(Ordering::Acquire),
                companion_close_fails || alsa_close_fails
            );
        }
    }
}

#[cfg(all(test, feature = "gui"))]
mod admission_observation_tests {
    use super::*;
    use variax_workbench::session_log::{Endpoint, SessionLog, Severity};

    #[test]
    fn caller_observes_no_offer_cancellation_and_lost_receiver_without_running_work() {
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
        let trace = TraceOperation::with_log(&log, Endpoint::Podxt);
        let dispatch = Dispatch::default();
        let attachment = AttachmentKey {
            path: "private-alsa-node".into(),
            address: Some(42),
            generation: 1,
            standalone_variax: false,
            routes: Default::default(),
            registry_id: None,
        };
        assert!(
            dispatch
                .submit::<()>(&attachment, Passive, Some(trace.clone()), |_| {
                    panic!("no session offered")
                })
                .is_none()
        );
        assert!(
            dispatch
                .submit_retained::<()>(
                    &attachment,
                    Passive,
                    Some(trace.clone()),
                    Duration::ZERO,
                    || true,
                    |_, _| panic!("cancelled before admission"),
                )
                .is_none()
        );
        let (send, receive) = mpsc::sync_channel(1);
        dispatch.advertise(&attachment, &send);
        drop(receive);
        assert!(
            dispatch
                .submit::<()>(&attachment, Passive, Some(trace), |_| {
                    panic!("receiver disappeared")
                })
                .is_none()
        );
        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let facts = text
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["stage"] == "follow")
            .map(|row| {
                (
                    row["outcome"].as_str().unwrap().to_owned(),
                    row["reason"].as_str().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            facts,
            [
                ("unavailable".into(), "no_offer".into()),
                ("cancelled".into(), "user_cancelled".into()),
                ("unavailable".into(), "lease_lost".into()),
            ]
        );
        assert!(!text.contains("private-alsa-node"));
    }
}
