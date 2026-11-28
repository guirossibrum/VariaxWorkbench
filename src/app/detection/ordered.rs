//! One exact Linux receiver serializes passive MIDI and foreground work.
//! The worker retains the same rig lease through checked descriptor release.
use super::AttachmentKey;
use super::notice::{self, Notice, PodxtProgram, SaveListener};
use line6_devices::{
    gate::{GatePolicy, Operation},
    midi::{Event, ReceiveObserver},
    session::{Link, Quiet, Session},
};
use std::{
    cell::{Cell, RefCell},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant},
};

type MidiSession<'a, 'link> = Session<'a, &'link mut dyn Link>;
type Complete = Box<dyn FnOnce(CompletionBoundary)>;
type Run =
    Box<dyn FnOnce(Option<(&mut MidiSession<'_, '_>, &SaveListener)>) -> (Complete, bool) + Send>;

struct Work {
    monitor_input: bool,
    run: Run,
}

type Offer = (AttachmentKey, SyncSender<Work>);
type WorkResult<T> = mpsc::Receiver<Option<Result<T, String>>>;

pub(in crate::editor) enum AfterExchange<T> {
    Retain(T),
    Release(T),
}

#[derive(Debug, Default)]
pub(in crate::editor) struct Dispatch {
    offer: Mutex<Option<Offer>>,
    program: Mutex<Option<PodxtProgram>>,
}

impl Dispatch {
    /// None means the operation never started and the owned link may be used.
    /// Once a callback starts, return its result even if the link fails.
    pub(in crate::editor) fn submit<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<variax_workbench::session_log::Operation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>) -> Result<T, String> + Send + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(false, policy, log, |session, _| {
            run(session).map(AfterExchange::Release)
        });
        self.send_and_receive(attachment, work, receive, Duration::ZERO, || false)
    }

    /// Retain the descriptor on a successful exchange. The listener passed
    /// to the callback owns this session's exact save observation window.
    pub(in crate::editor) fn submit_retained<T: Send + 'static>(
        &self,
        attachment: &AttachmentKey,
        policy: impl GatePolicy + Send + 'static,
        log: Option<variax_workbench::session_log::Operation>,
        await_offer: Duration,
        cancelled: impl Fn() -> bool,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> Option<Result<T, String>> {
        let (work, receive) = Self::work(true, policy, log, run);
        self.send_and_receive(attachment, work, receive, await_offer, cancelled)
    }

    fn work<T: Send + 'static>(
        monitor_input: bool,
        policy: impl GatePolicy + Send + 'static,
        log: Option<variax_workbench::session_log::Operation>,
        run: impl FnOnce(&mut MidiSession<'_, '_>, &SaveListener) -> Result<AfterExchange<T>, String>
        + Send
        + 'static,
    ) -> (Work, WorkResult<T>) {
        let (result, receive) = mpsc::channel();
        let run = Box::new(
            move |active: Option<(&mut MidiSession<'_, '_>, &SaveListener)>| {
                let outcome = active.map(|(session, saves)| {
                    let mut quiet = Quiet;
                    let mut operation = log.clone();
                    let logger: &mut dyn line6_devices::session::Log =
                        operation.as_mut().map_or(&mut quiet, |log| log);
                    session.exchange(&Foreground(policy), logger, |exchange| run(exchange, saves))
                });
                let retain = matches!(&outcome, Some(Ok(AfterExchange::Retain(_))));
                let outcome = outcome.map(|result| {
                    result.map(|after| match after {
                        AfterExchange::Retain(value) | AfterExchange::Release(value) => value,
                    })
                });
                let complete: Complete = Box::new(move |boundary| {
                    let checked = match boundary {
                        CompletionBoundary::Retained => Ok(()),
                        CompletionBoundary::Released(release) => {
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
                (complete, retain)
            },
        );
        (Work { monitor_input, run }, receive)
    }

    fn send_and_receive<T>(
        &self,
        attachment: &AttachmentKey,
        work: Work,
        receive: WorkResult<T>,
        await_offer: Duration,
        cancelled: impl Fn() -> bool,
    ) -> Option<Result<T, String>> {
        let deadline = Instant::now() + await_offer;
        loop {
            if cancelled() {
                return None;
            }
            {
                let mut offer = self.offer.lock().expect("ordered PODxt offer");
                if offer.as_ref().is_some_and(|(key, _)| key == attachment) {
                    let (_, send) = offer.take().expect("matching PODxt offer");
                    send.try_send(work).ok()?;
                    break;
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        receive.recv().unwrap_or_else(|_| {
            Some(Err(
                "The shared PODxt receiver stopped before validating the operation.".into(),
            ))
        })
    }

    fn advertise(&self, attachment: &AttachmentKey, send: &SyncSender<Work>) {
        *self.offer.lock().expect("ordered PODxt offer") = Some((attachment.clone(), send.clone()));
    }

    pub(super) fn clear(&self) {
        self.withdraw();
        self.take_program();
    }

    fn withdraw(&self) {
        self.offer.lock().expect("ordered PODxt offer").take();
    }

    pub(super) fn take_program(&self) -> Option<PodxtProgram> {
        self.program.lock().expect("ordered PODxt program").take()
    }

    fn publish_program(&self, program: PodxtProgram, saves: &SaveListener) {
        let mut latest = self.program.lock().expect("ordered PODxt program");
        if saves.covers_stream() {
            *latest = Some(program);
        }
    }
}

struct Withdraw<'a>(&'a Dispatch);

impl Drop for Withdraw<'_> {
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

// Limit the descriptor to PODxt reads and channel recall,
// even if another caller supplies a policy with more operations open.
struct Foreground<P>(P);

impl<P: GatePolicy> GatePolicy for Foreground<P> {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::PodxtIdentity
                | Operation::PodxtRead
                | Operation::PodxtGlobalRead
                | Operation::PodxtPackQuery
                | Operation::PodxtLibraryRead
                | Operation::PodxtChannelSwitch
        ) && self.0.allows(operation)
    }
}

struct Observe<'a> {
    saves: &'a SaveListener,
    dispatch: &'a Dispatch,
    passive: Cell<bool>,
    presence: RefCell<Vec<Notice>>,
}

impl ReceiveObserver for Observe<'_> {
    fn event(&self, event: &Event) {
        self.saves.event(event);
        match event {
            Event::Short(message) if self.passive.get() => {
                if let [status, channel] = message.as_slice()
                    && status & 0xf0 == 0xc0
                {
                    self.dispatch.publish_program(
                        PodxtProgram {
                            channel: *channel,
                            observed_at: Instant::now(),
                        },
                        self.saves,
                    );
                }
            }
            Event::Sysex(frame) => match notice::decode(frame) {
                Some(Ok(notice)) => {
                    let mut presence = self.presence.borrow_mut();
                    if presence.last() != Some(&notice) {
                        presence.push(notice);
                    }
                }
                Some(Err(error)) if self.passive.get() => {
                    eprintln!("PODxt Variax presence: {error}");
                }
                _ => {}
            },
            _ => {}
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

pub(super) struct Receiver<'a> {
    pub attachment: &'a AttachmentKey,
    pub dispatch: &'a Dispatch,
    pub saves: &'a SaveListener,
    pub pending_reply: &'a AtomicBool,
}

impl Receiver<'_> {
    /// Own the descriptor across retained exchanges, then close it before
    /// handing the rig back. Ordinary work is acknowledged after checked close.
    pub(super) fn run<L: Link>(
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
    pub(super) fn run_with_idle<L: Link>(
        self,
        mut link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
        mut idle: impl FnMut() -> Result<bool, String>,
    ) -> Vec<Notice> {
        let stopping = || cancelled() || yield_requested();
        let _withdraw = Withdraw(self.dispatch);
        let observe = Observe {
            saves: self.saves,
            dispatch: self.dispatch,
            passive: Cell::new(true),
            presence: RefCell::default(),
        };
        let mut quiet = Quiet;
        let mut session = Session::new(&mut link as &mut dyn Link, &Passive, &mut quiet)
            .with_receive_observer(&observe);
        session.log_packets = false;
        let (send, receive) = mpsc::sync_channel(1);
        if !stopping() && self.saves.covers_stream() && !self.pending_reply.load(Ordering::Acquire)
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
                    || work.monitor_input && session.monitor_receive_continuity().is_err()
                {
                    session.receive_gap();
                    break (Some((work.run)(None).0), admission);
                }
                observe.passive.set(false);
                let (complete, retain) = (work.run)(Some((&mut session, self.saves)));
                // A revoked attachment cannot publish an otherwise good result.
                let continuity = if cancelled() || !self.saves.is_current() {
                    Err("The shared PODxt attachment was revoked.".into())
                } else {
                    revalidate()
                };
                if !retain || continuity.is_err() {
                    break (Some(complete), continuity);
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

fn unsolicited_tone(event: &Event) -> bool {
    matches!(event, Event::Sysex(frame) if frame.starts_with(&[0xf0, 0, 1, 0x0c, 3, 0x74])
        || frame == &[0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7])
}

#[cfg(test)]
pub(in crate::editor) fn run_fixture<L: Link>(
    attachment: &AttachmentKey,
    ingress: &std::sync::Arc<super::PodxtSaveIngress>,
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

#[cfg(test)]
pub(in crate::editor) fn run_fixture_with_idle<L: Link>(
    attachment: &AttachmentKey,
    ingress: &std::sync::Arc<super::PodxtSaveIngress>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::detection::PodxtSaveIngress;
    use std::sync::Arc;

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
    fn exact_generation_admits_work_but_replacement_revokes_the_result() {
        let attachment = AttachmentKey {
            path: "fake-1".into(),
            address: Some(2),
            generation: 3,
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
