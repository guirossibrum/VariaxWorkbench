//! PODxt Live editor reads. The caller owns the rig lock and establishes
//! automatic identity before opening the port. Each operation also confirms
//! the identity of the open port before sending a domain request.

use super::current_read::TONE_HEADER;
use super::diagnostic::{Observation, RefreshPhase, StoredFailure};
use super::procedures::{
    StoredRead, missing_identity_reply, observe_attempt, observe_optional_reply,
    observe_stored_failure, read_stored_tone_observing, resend_identity,
};
use super::*;
use crate::midi::Event;
use crate::session::{Outcome, POLL, ReplyKind, Stage};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadCommand {
    Current,
    Library,
    ToneBank,
    Refresh {
        initial: bool,
    },
    /// First half of the initial refresh: library, then current program.
    RefreshProgram,
    /// Continue the initial refresh after the user has resolved the open tone.
    RefreshEdited {
        channel: Location,
    },
    Packs,
    Globals,
    Tuner,
    Follow,
}

impl EditBuffer {
    /// L6PatchManager.SetCurrentPatchData copies model data into the saved patch.
    pub fn with_refreshed_models(&self, edited: &Self) -> Self {
        let mut patch = self.clone();
        patch.raw[39..167].copy_from_slice(&edited.raw[39..167]);
        patch
    }
}

pub enum ReadUpdate {
    Current(EditBuffer),
    LibraryStarted,
    RefreshSelection {
        channel: Location,
        edited: Option<EditBuffer>,
    },
    RefreshProgram(Option<Location>),
    Stored(StoredTone),
    Packs(Packs),
    Globals(GlobalValues),
    Tuner(TunerReading),
    TunerMode(bool),
    Controller {
        number: u8,
        value: u8,
    },
    Clip,
    Tap,
    Channel(Location),
    /// A physical save notice, independent of any later addressed refresh.
    SaveNotice(Location),
    FollowWarning(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowNotice {
    Controller(u8, u8),
    WrappedController(u8, u8),
    Save(Location),
    Clip,
    Channel(Location),
}

// Line 6 Edit's WrapVariaxMessage sends this command and OnSysex routes
// its incoming controller/value pair to OnCC. It also carries POD controls.
pub(super) const WRAPPED_CONTROLLER: u8 = 0x10;

pub(crate) fn is_unsolicited_notification(event: &Event) -> bool {
    match event {
        Event::Short(_) => true,
        Event::Sysex(frame) => is_unsolicited_sysex(frame),
    }
}

/// Tone data or a stored-read terminator outside an expected reply.
pub fn unsolicited_tone(event: &Event) -> bool {
    matches!(event, Event::Sysex(frame)
        if frame.starts_with(TONE_HEADER) || frame == &STORED_READ_END)
}

const SAVE_NOTICE_HEADER: [u8; 6] = [0xf0, 0x00, 0x01, 0x0c, 0x03, 0x24];

pub(super) fn is_unsolicited_sysex(frame: &[u8]) -> bool {
    sysex_notification(frame).is_some()
        // L6SharcTonePatchManager.OnSysex dispatches saves only at nine bytes.
        || frame.starts_with(&SAVE_NOTICE_HEADER) && frame.len() != 9
        || matches!(
            frame,
            // Relayed guitar SysEx and the two Workbench presence notices.
            [0xf0, 0, 1, 0x0c, 0x07, .., 0xf7]
                | [0xf0, 0, 1, 0x0c, 0x03, 0x11, _, _, _, _, 0xf7]
                | [0xf0, 0, 1, 0x0c, 0x7f, 0x03, _, _, _, _, _, 0xf7]
        )
}

pub fn follow_notification(event: &Event) -> Option<FollowNotice> {
    match event {
        Event::Short(message) => match message.as_slice() {
            [status, number, value] if status & 0xf0 == 0xb0 => {
                Some(FollowNotice::Controller(*number, *value))
            }
            [status, program] if status & 0xf0 == 0xc0 => {
                Location::new(BankKind::Tones, u16::from(*program)).map(FollowNotice::Channel)
            }
            _ => None,
        },
        Event::Sysex(frame) => sysex_notification(frame),
    }
}

fn sysex_notification(frame: &[u8]) -> Option<FollowNotice> {
    match frame {
        // Line 6 Edit's OnSysex passes the controller and value to OnCC.
        [
            0xf0,
            0,
            1,
            0x0c,
            3,
            WRAPPED_CONTROLLER,
            _,
            number,
            value,
            0xf7,
        ] => Some(FollowNotice::WrappedController(*number, *value)),
        [0xf0, 0, 1, 0x0c, 3, 0x0f, 0xf7] => Some(FollowNotice::Clip),
        _ => save_notification(frame).map(FollowNotice::Save),
    }
}

/// Decode the addressed PODxt save notification for any supported bank.
pub fn save_notification(frame: &[u8]) -> Option<Location> {
    let [header @ .., bank, slot, 0xf7] = frame else {
        return None;
    };
    if header != SAVE_NOTICE_HEADER {
        return None;
    }
    let bank = BankKind::ALL.get(usize::from(bank.checked_sub(1)?))?;
    Location::new(*bank, u16::from(*slot))
}

/// Decode a physical controller notification using the editor's Follow parser.
pub fn controller_notification(event: &Event) -> Option<(u8, u8)> {
    follow_notification(event)?.controller()
}

const DEVICE_SAVE_SETTLE: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowRead {
    MergeCurrent,
    Saved(Location),
}

impl FollowNotice {
    fn controller(self) -> Option<(u8, u8)> {
        match self {
            Self::Controller(number, value) | Self::WrappedController(number, value) => {
                Some((number, value))
            }
            _ => None,
        }
    }

    pub fn update(self) -> Option<ReadUpdate> {
        // OnSysex routes wrapped CC through the same OnCC handler.
        if let Some((number, value)) = self.controller() {
            return match number {
                64 => Some(ReadUpdate::Tap),
                TUNER_CC => Some(ReadUpdate::TunerMode(value > 63)),
                number if is_follow_parameter(number) && value < 128 => {
                    Some(ReadUpdate::Controller { number, value })
                }
                _ => None,
            };
        }
        match self {
            Self::Save(location) => Some(ReadUpdate::SaveNotice(location)),
            Self::Clip => Some(ReadUpdate::Clip),
            Self::Channel(location) => Some(ReadUpdate::Channel(location)),
            _ => None,
        }
    }

    pub fn read(self) -> Option<(Duration, FollowRead)> {
        match (self.controller(), self) {
            // L6SharcToneEditor.OnTapTempo, OnFXSetup and OnParamChange.
            // Cab selection only refreshes local room/mic controls.
            (Some((2 | 3 | 11 | 12 | 19 | 37 | 58 | 64 | 75 | 88 | 91, _)), _) => {
                Some((Duration::ZERO, FollowRead::MergeCurrent))
            }
            // L6SharcTonePatchManager.OnSysex subtracts one from the wire bank.
            // Decoded bank 1 (Amp Setups) is notified without RequestDevicePatch.
            (_, Self::Save(location)) if location.kind() != BankKind::AmpSetups => {
                Some((DEVICE_SAVE_SETTLE, FollowRead::Saved(location)))
            }
            _ => None,
        }
    }
}

// Incoming PODxt Live parameters recognized by DecodeCCParamChange.
fn is_follow_parameter(cc: u8) -> bool {
    matches!(cc,
        1..=5 | 7 | 9 | 11..=18 | 21..=26 | 28..=31 | 33..=41 | 43..=45 |
        47..=57 | 58 | 61..=63 | 65 | 70 | 71 | 75 | 76 | 79..=91 |
        96..=101 | 105 | 107 | 108 | 111 | 114 | 116 | 117 | 119..=127 |
        20 | 42 | 60 | 77
    )
}

/// Execute one notification-driven request on an already verified Follow link.
pub fn read_follow_notification<L: Link>(
    session: &mut Session<L>,
    read: FollowRead,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    mut observe: impl FnMut(FollowNotice, Duration),
) -> Result<ReadUpdate, String> {
    read_follow_on(session, read, None, &cancelled, outstanding, &mut observe)
}

fn read_follow_on<L: Link>(
    session: &mut Session<L>,
    read: FollowRead,
    deadline: Option<Duration>,
    cancelled: &dyn Fn() -> bool,
    outstanding: &mut bool,
    observe: &mut dyn FnMut(FollowNotice, Duration),
) -> Result<ReadUpdate, String> {
    if *outstanding {
        return Err("An earlier PODxt reply may still be pending.".into());
    }
    match read {
        FollowRead::MergeCurrent => {
            // Tap and FX setup use one request. A deadline of one reply window
            // leaves the shared reader no time to start a recovery attempt.
            let end = (session.link.elapsed() + WINDOW).min(deadline.unwrap_or(Duration::MAX));
            let tone = read_verified_current_tone(
                session,
                || check_cancel(cancelled),
                Some(end),
                outstanding,
                |event, now, after| {
                    let notice = follow_notification(event);
                    if let Some(notice) = notice {
                        observe(notice, now);
                    }
                    // A channel/control change before the reply can invalidate
                    // the state this notification-driven merge was sampled for.
                    Ok(if after && notice.is_some() {
                        ToneReadEvent::Ignore
                    } else {
                        tone_event(event)
                    })
                },
            )?;
            Ok(ReadUpdate::Current(tone))
        }
        FollowRead::Saved(location) => {
            let tone = read_stored_tone_observing(
                session,
                location,
                || check_cancel(cancelled),
                StoredRead::Once(deadline),
                outstanding,
                |event, now| {
                    if let Some(notice) = follow_notification(event) {
                        observe(notice, now);
                    }
                },
            )?
            .ok_or("No addressed PODxt save reply arrived.")?;
            if tone.raw[6] != PODXT_LIVE_TONE_MEMBER {
                return Err("The stored reply is from an unexpected PODxt family member.".into());
            }
            *outstanding = false;
            Ok(ReadUpdate::Stored(StoredTone { location, tone }))
        }
    }
}
const CURRENT_SETTLE: Duration = Duration::from_millis(100);
const IDENTITY_WINDOW: Duration = Duration::from_secs(3);
const IDENTITY_ORPHAN_QUIET: Duration = Duration::from_millis(300);

/// Run a read through a session with the caller's gate policy. Stop checks
/// occur before writes and between MIDI polls. A tuner run always attempts
/// its off command after entering tuner mode, including on cancellation.
pub fn read_live<L: Link>(
    session: &mut Session<L>,
    command: ReadCommand,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    read_live_tracking_reply(session, command, cancelled, &mut false, &mut publish)
}

/// The Workbench reader keeps this reply state across a failed session. The
/// same attachment must not be used again if a late dump could still arrive.
pub fn read_live_tracking_reply<L: Link>(
    session: &mut Session<L>,
    command: ReadCommand,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    read_live_after_identity(session, command, cancelled, outstanding, publish, || true)
}

/// Ask whether to continue before sending any operation after identity.
pub fn read_live_after_identity<L: Link>(
    session: &mut Session<L>,
    command: ReadCommand,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    mut publish: impl FnMut(ReadUpdate),
    proceed: impl FnOnce() -> bool,
) -> Result<(), String> {
    let mut proceed = Some(proceed);
    let mut proceed = || proceed.take().expect("identity callback runs once")();
    read_live_on(
        session,
        command,
        None,
        true,
        cancelled,
        outstanding,
        Updates {
            proceed: Some(&mut proceed),
            ..Updates::new(&mut publish, command == ReadCommand::Follow)
        },
    )
}

/// Follow on the checked reader and apply an optional replacement for each
/// physical channel selection before publishing it. The caller owns the
/// working-buffer policy and can use this same verified session for replay.
pub fn follow_after_identity<L: Link>(
    session: &mut Session<L>,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    mut publish: impl FnMut(ReadUpdate),
    proceed: impl FnOnce() -> bool,
    mut select: impl FnMut(&mut Session<'_, L>, Location) -> Result<Option<EditBuffer>, String>,
) -> Result<(), String> {
    let mut proceed = Some(proceed);
    let mut proceed = || proceed.take().expect("identity callback runs once")();
    read_live_on(
        session,
        ReadCommand::Follow,
        None,
        true,
        cancelled,
        outstanding,
        Updates {
            proceed: Some(&mut proceed),
            select: Some(&mut select),
            ..Updates::new(&mut publish, true)
        },
    )
}

/// Read the editor library on the receiver that already verified this link.
pub fn read_library_on_verified_session<L: Link>(
    session: &mut Session<L>,
    command: ReadCommand,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    mut publish: impl FnMut(ReadUpdate),
    mut notification: impl FnMut(FollowNotice),
) -> Result<(), String> {
    if !matches!(
        command,
        ReadCommand::Library
            | ReadCommand::ToneBank
            | ReadCommand::Refresh { .. }
            | ReadCommand::RefreshProgram
            | ReadCommand::RefreshEdited { .. }
    ) {
        return Err("This operation is not a PODxt editor library read.".into());
    }
    read_live_on(
        session,
        command,
        None,
        false,
        cancelled,
        outstanding,
        Updates {
            notify: Some(&mut notification),
            ..Updates::new(&mut publish, false)
        },
    )
}

/// Run the editor Follow reader for a bounded interval on the caller's locked link.
pub fn follow_window<L: Link>(
    session: &mut Session<L>,
    window: Duration,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    read_live_on(
        session,
        ReadCommand::Follow,
        Some(window),
        true,
        cancelled,
        &mut false,
        Updates::new(&mut publish, true),
    )
}

/// Listen for a physical recall on the caller's verified, locked PODxt Live
/// link. Start with no outstanding requests. The latest channel notice must
/// match `expected` for the normal Follow settle interval within `window`.
/// Observations are reported during that passive interval.
///
/// A settled match allows one edit-buffer request with the normal reply
/// timeout. Any program change during the reply wait invalidates the read,
/// even in the same packet as the dump. There is no retry. The dump carries
/// no channel address, so the caller still compares it with the expected tone.
///
/// Returns `Ok(None)` if no matching notice settles in time. A missing dump,
/// a program change during readback, or cancellation returns an error.
/// After interruption, an outstanding dump may still arrive on the link.
pub fn listen_channel_recall<L: Link>(
    session: &mut Session<L>,
    expected: Location,
    window: Duration,
    cancelled: impl Fn() -> bool,
    mut observe_channel: impl FnMut(Location),
) -> Result<Option<EditBuffer>, String> {
    if expected.kind() != BankKind::Tones {
        return Err("Only PODxt tone channels can be observed for recall.".into());
    }
    if session.link.path() != crate::session::Path::PodxtMidi
        || !session.allows(Operation::PodxtIdentity)
        || !session.allows(Operation::PodxtRead)
    {
        return Err(
            "PODxt recall listening requires a PODxt MIDI link and identity and read permissions."
                .into(),
        );
    }

    let end = session.link.elapsed().saturating_add(window);
    let mut due = None;
    loop {
        check_cancel(&cancelled)?;
        let now = session.link.elapsed();
        if now >= end {
            return Ok(None);
        }
        if due.is_some_and(|due| due <= now) {
            break;
        }
        let wait = due.unwrap_or(end).min(end) - now;
        let events = session.poll(wait.min(POLL))?;
        check_cancel(&cancelled)?;
        for event in events.into_iter().flatten() {
            if let Some(FollowNotice::Channel(location)) = follow_notification(&event) {
                due = (location == expected).then(|| session.link.elapsed() + CURRENT_SETTLE);
                observe_channel(location);
            }
        }
    }

    let tone = request_tone(None, |request, window| {
        check_cancel(&cancelled)?;
        session.send(request)?;
        observe_optional_reply(session, ReplyKind::PodxtTone, |session| {
        let end = session.link.elapsed() + window;
        while let Some(left) = remaining(session, end) {
            check_cancel(&cancelled)?;
            let events = session.poll(left.min(POLL))?;
            check_cancel(&cancelled)?;
            let mut reply = None;
            for event in events.into_iter().flatten() {
                if let Some(FollowNotice::Channel(location)) = follow_notification(&event) {
                    return Err(format!(
                        "PODxt channel notification ({}) interrupted the edit-buffer readback for {}.",
                        location.label(),
                        expected.label(),
                    ));
                }
                if let Event::Sysex(frame) = event
                    && is_edit_buffer(&frame)
                    && reply.replace(frame).is_some()
                {
                    return Err("More than one PODxt edit-buffer dump arrived in a packet.".into());
                }
            }
            if reply.is_some() {
                return Ok(reply);
            }
        }
        check_cancel(&cancelled)?;
        Ok(None)
        })
    })?
    .ok_or("No 168-byte edit-buffer dump arrived.")?;
    Ok(Some(tone))
}

fn check_cancel(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("PODxt read cancelled.".into())
    } else {
        Ok(())
    }
}

/// Run the tuner for a bounded Rig Check window, including cleanup.
pub fn tuner_window<L: Link>(
    session: &mut Session<L>,
    window: Duration,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    read_live_on(
        session,
        ReadCommand::Tuner,
        Some(window),
        true,
        cancelled,
        &mut false,
        Updates::new(&mut publish, false),
    )
}

/// Run the interactive tuner on an already-verified, locked PODxt Live session.
/// The caller supplies the tuner gate policy. The first request is tuner on.
pub fn tuner_on_verified_session<L: Link>(
    session: &mut Session<L>,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(ReadUpdate),
    mut notification: impl FnMut(FollowNotice),
) -> Result<(), String> {
    read_live_on(
        session,
        ReadCommand::Tuner,
        None,
        false,
        cancelled,
        &mut false,
        Updates {
            notify: Some(&mut notification),
            ..Updates::new(&mut publish, false)
        },
    )
}

/// Use Follow on the same already-verified, locked PODxt Live link.
pub fn follow_action<L: Link>(
    session: &mut Session<L>,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    if session.link.path() != crate::session::Path::PodxtMidi
        || !session.allows(crate::gate::Operation::PodxtIdentity)
        || !session.allows(crate::gate::Operation::PodxtRead)
    {
        return Err(
            "PODxt Follow requires a PODxt MIDI link and identity and read permissions.".into(),
        );
    }
    read_live_on(
        session,
        ReadCommand::Follow,
        None,
        false,
        cancelled,
        &mut false,
        Updates::new(&mut publish, true),
    )
}

fn read_live_on<L: Link>(
    session: &mut Session<L>,
    command: ReadCommand,
    window: Option<Duration>,
    verify: bool,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
    updates: Updates<'_, L>,
) -> Result<(), String> {
    if *outstanding {
        return Err(
            "An earlier PODxt reply may still be pending. Reconnect the PODxt Live.".into(),
        );
    }
    if matches!(command, ReadCommand::RefreshEdited { channel } if channel.kind() != BankKind::Tones)
    {
        return Err("The current PODxt program must be a tone channel.".into());
    }
    let mut reader = Reader {
        session,
        cancelled: &cancelled,
        outstanding,
        recover: verify,
        updates,
    };
    if verify {
        reader.identify(command == ReadCommand::Tuner)?;
        if reader
            .updates
            .proceed
            .take()
            .is_some_and(|proceed| !proceed())
        {
            return Ok(());
        }
    }
    match command {
        ReadCommand::Current => reader.current(None),
        ReadCommand::Library => reader.library(&BankKind::ALL),
        ReadCommand::ToneBank => reader.library(&[BankKind::Tones]),
        ReadCommand::Refresh { initial } => reader.refresh(initial),
        ReadCommand::RefreshProgram => {
            let channel = reader.refresh_program()?;
            (reader.updates.publish)(ReadUpdate::RefreshProgram(channel));
            Ok(())
        }
        ReadCommand::RefreshEdited { channel } => reader.refresh_edited(channel),
        ReadCommand::Packs => reader.packs(WINDOW),
        ReadCommand::Globals => reader.globals(),
        ReadCommand::Tuner => reader.tuner(window.map(|duration| duration.min(TUNER_MAX))),
        ReadCommand::Follow => reader.follow(window),
    }
}

struct Reader<'a, 's, 'u, L: Link> {
    session: &'a mut Session<'s, L>,
    cancelled: &'a dyn Fn() -> bool,
    outstanding: &'a mut bool,
    recover: bool,
    updates: Updates<'u, L>,
}

type SelectChannel<'a, L> =
    dyn FnMut(&mut Session<'_, L>, Location) -> Result<Option<EditBuffer>, String> + 'a;

struct Updates<'a, L: Link> {
    publish: &'a mut dyn FnMut(ReadUpdate),
    follow: bool,
    notices: VecDeque<(Duration, FollowNotice)>,
    notify: Option<&'a mut dyn FnMut(FollowNotice)>,
    proceed: Option<&'a mut dyn FnMut() -> bool>,
    select: Option<&'a mut SelectChannel<'a, L>>,
}

impl<L: Link> Reader<'_, '_, '_, L> {
    fn check_cancel(&self) -> Result<(), String> {
        check_cancel(self.cancelled)
    }

    fn identify(&mut self, tuner: bool) -> Result<(), String> {
        // This short drain discards events queued before the port was verified.
        let before = self.session.link.elapsed() + Duration::from_millis(200);
        while self.session.link.elapsed() < before {
            self.check_cancel()?;
            self.session.poll(POLL)?;
        }
        self.check_cancel()?;
        observe_attempt(self.session, Read::Identity, 1, 2);
        self.session.send(PodxtRequest::Identity)?;
        let mut started = self.session.link.elapsed();
        self.session
            .observe_stage(Stage::WaitForReply, Outcome::Started);
        let mut last_packet = started;
        let mut end = last_packet + IDENTITY_WINDOW;
        let initial_orphans = self.session.assembler.orphans;
        let mut resent = false;
        let mut identity = None;
        let mut stale_tone = false;
        let mut incomplete_identity = false;
        while let Some(left) = self.remaining(end) {
            self.check_cancel()?;
            let now = self.session.link.elapsed();
            if identity.is_none()
                && !resent
                && self.session.assembler.orphans > initial_orphans
                && now - last_packet >= IDENTITY_ORPHAN_QUIET
            {
                self.session.observe_reply(
                    Outcome::OrphanQuiet,
                    None,
                    Some(now.saturating_sub(started)),
                );
                resend_identity(self.session)?;
                resent = true;
                incomplete_identity = false;
                started = self.session.link.elapsed();
                self.session
                    .observe_stage(Stage::WaitForReply, Outcome::Started);
                end = started + IDENTITY_WINDOW;
                continue;
            }
            let Some(events) = self.session.poll(left.min(POLL))? else {
                continue;
            };
            last_packet = self.session.link.elapsed();
            for event in events {
                stale_tone |= unsolicited_tone(&event);
                if let Event::Sysex(frame) = event {
                    match Identity::parse(&frame) {
                        Some(reply) => {
                            if identity.replace(reply).is_some() {
                                self.session.observe_reply(
                                    Outcome::Rejected,
                                    Some(ReplyKind::Identity),
                                    None,
                                );
                                return Err("More than one MIDI identity answered.".into());
                            }
                        }
                        None if frame.starts_with(&[0xf0, 0x7e])
                            && matches!(frame.get(3..5), Some([0x06, 0x02])) =>
                        {
                            incomplete_identity = true;
                        }
                        None => {}
                    }
                }
            }
        }
        self.check_cancel()?;
        let elapsed = Some(self.session.link.elapsed().saturating_sub(started));
        let missing = "The open MIDI port did not verify as PODxt Live 3.01.";
        let Some(identity) = identity else {
            let (outcome, kind) = missing_identity_reply(self.session, incomplete_identity);
            self.session.observe_reply(outcome, kind, elapsed);
            return Err(missing.into());
        };
        if stale_tone {
            self.session
                .observe_reply(Outcome::Rejected, Some(ReplyKind::Identity), elapsed);
            *self.outstanding = true;
            return Err(
                "An unsolicited PODxt tone reply arrived during identity verification.".into(),
            );
        }
        let identity = check_live_identity(&identity)
            .map_err(|error| if tuner { error } else { missing.into() });
        let outcome = if identity.is_ok() {
            Outcome::Reply
        } else {
            Outcome::Rejected
        };
        self.session
            .observe_reply(outcome, Some(ReplyKind::Identity), elapsed);
        identity
    }

    fn remaining(&self, end: Duration) -> Option<Duration> {
        remaining(self.session, end)
    }

    fn request(
        &mut self,
        request: PodxtRequest,
        window: Duration,
        matches: impl Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>, String> {
        self.check_cancel()?;
        self.session.send(request)?;
        let cancelled = self.cancelled;
        let kind = match request {
            PodxtRequest::QueryGlobal(_) => ReplyKind::PodxtGlobal,
            _ => ReplyKind::PodxtSysEx,
        };
        let updates = &mut self.updates;
        observe_optional_reply(self.session, kind, |session| {
            let end = session.link.elapsed() + window;
            while let Some(left) = remaining(session, end) {
                check_cancel(cancelled)?;
                let mut answer = None;
                for event in session.poll(left.min(POLL))?.into_iter().flatten() {
                    match event {
                        Event::Sysex(frame) if answer.is_none() && matches(&frame) => {
                            answer = Some(frame);
                        }
                        event => updates.incoming(&event, session.link.elapsed()),
                    }
                }
                check_cancel(cancelled)?;
                if answer.is_some() {
                    return Ok(answer);
                }
            }
            Ok(None)
        })
    }

    fn current(&mut self, deadline: Option<Duration>) -> Result<(), String> {
        let mut after_reply = Vec::new();
        let cancelled = self.cancelled;
        let updates = &mut self.updates;
        let tone = if self.recover {
            read_verified_current_tone(
                self.session,
                || check_cancel(cancelled),
                deadline,
                self.outstanding,
                |event, now, after| {
                    let disposition = if updates.follow {
                        tone_event(event)
                    } else {
                        read_tone_event(event)
                    };
                    if after && updates.follow {
                        if matches!(event, Event::Sysex(frame) if frame == &STORED_READ_END) {
                            return Ok(ToneReadEvent::Unexpected);
                        }
                        after_reply.push((event.clone(), now));
                        // A first-attempt dump precedes these notifications.
                        // Keep Follow's existing tolerance of other traffic after it.
                        return Ok(ToneReadEvent::Ignore);
                    }
                    updates.incoming(event, now);
                    Ok(disposition)
                },
            )
        } else {
            // This entry point borrows an existing session from an orchestrator.
            // Its prior request history is unknown, so use one request only.
            check_cancel(cancelled)?;
            self.session.send(PodxtRequest::EditBuffer)?;
            observe_optional_reply(self.session, ReplyKind::PodxtTone, |session| {
                let end = session.link.elapsed() + WINDOW;
                let mut reply = None;
                while let Some(left) = remaining(session, end) {
                    check_cancel(cancelled)?;
                    let events = session.poll(left.min(POLL))?;
                    check_cancel(cancelled)?;
                    let now = session.link.elapsed();
                    for event in events.into_iter().flatten() {
                        match event {
                            Event::Sysex(frame) if reply.is_none() && is_edit_buffer(&frame) => {
                                reply = Some(frame);
                            }
                            event if reply.is_some() => after_reply.push((event, now)),
                            event => {
                                updates.incoming(&event, now);
                            }
                        }
                    }
                    if reply.is_some() {
                        break;
                    }
                }
                reply.map(EditBuffer::parse).transpose()
            })
            .and_then(|reply| {
                reply.ok_or_else(|| "No 168-byte edit-buffer dump arrived.".to_owned())
            })
        };
        let result = tone.map(|tone| (updates.publish)(ReadUpdate::Current(tone)));
        for (event, now) in after_reply {
            updates.incoming(&event, now);
        }
        result
    }

    fn stored(&mut self, location: Location, mode: StoredRead) -> Result<(), String> {
        let cancelled = self.cancelled;
        let tone = read_stored_tone_observing(
            self.session,
            location,
            || check_cancel(cancelled),
            mode,
            self.outstanding,
            |event, now| self.updates.incoming(event, now),
        )?
        .ok_or_else(|| {
            observe_stored_failure(self.session, StoredFailure::MissingTone);
            format!(
                "{} {}: no stored dump.",
                location.kind().name(),
                location.label()
            )
        })?;
        if tone.raw[6] != PODXT_LIVE_TONE_MEMBER {
            observe_stored_failure(self.session, StoredFailure::WrongMember);
            return Err("The stored reply is from an unexpected PODxt family member.".into());
        }
        *self.outstanding = false;
        (self.updates.publish)(ReadUpdate::Stored(StoredTone { location, tone }));
        self.check_cancel()
    }

    fn wait(&mut self, duration: Duration) -> Result<(), String> {
        let end = self.session.link.elapsed() + duration;
        while let Some(left) = self.remaining(end) {
            self.check_cancel()?;
            for event in self.session.poll(left.min(POLL))?.into_iter().flatten() {
                self.updates.incoming(&event, self.session.link.elapsed());
            }
        }
        self.check_cancel()
    }

    fn library(&mut self, banks: &[BankKind]) -> Result<(), String> {
        self.check_cancel()?;
        (self.updates.publish)(ReadUpdate::LibraryStarted);
        self.session
            .observe_stage(crate::session::Stage::BulkRead, Outcome::Started);
        let result = (|| {
            for location in Location::all(banks) {
                self.stored(location, StoredRead::Library)?;
            }
            Ok(())
        })();
        self.session.observe_stage(
            crate::session::Stage::BulkRead,
            if result.is_ok() {
                Outcome::Succeeded
            } else {
                Outcome::Failed
            },
        );
        result
    }

    fn refresh_phase(&mut self, phase: RefreshPhase) {
        self.session
            .observe_podxt(Observation::Refresh { phase }, Outcome::Started);
    }

    fn refresh(&mut self, initial: bool) -> Result<(), String> {
        self.refresh_library()?;
        if initial && let Some(channel) = self.current_program()? {
            self.refresh_edited(channel)?;
        }
        Ok(())
    }

    fn refresh_program(&mut self) -> Result<Option<Location>, String> {
        self.refresh_library()?;
        self.current_program()
    }

    fn refresh_library(&mut self) -> Result<(), String> {
        // L6PODxtDevice.OnInit / UpdateInstalledPacks
        self.refresh_phase(RefreshPhase::InstalledPacks);
        self.wait(Duration::from_millis(1300))?;
        self.packs(Duration::from_secs(1))?;
        // L6PatchManager.RefreshBundle / L6SharcTonePatchManager.RequestDeviceBank
        self.refresh_phase(RefreshPhase::Library);
        self.library(&BankKind::ALL)?;
        Ok(())
    }

    fn current_program(&mut self) -> Result<Option<Location>, String> {
        // L6SharcToneEditor.OnPostRefresh
        self.refresh_phase(RefreshPhase::CurrentProgram);
        Ok(self
            .refresh_global(Global::CurrentChannel)?
            .and_then(|raw| Location::new(BankKind::Tones, raw)))
    }

    fn refresh_edited(&mut self, channel: Location) -> Result<(), String> {
        self.refresh_phase(RefreshPhase::EditedState);
        let edited = self
            .refresh_global(Global::Edited)?
            .is_some_and(|value| value != 0);
        let mut buffer = None;
        if edited {
            self.refresh_phase(RefreshPhase::EditBuffer);
            let cancelled = self.cancelled;
            let result = read_verified_current_tone(
                self.session,
                || check_cancel(cancelled),
                None,
                self.outstanding,
                |event, now, _| {
                    self.updates.incoming(event, now);
                    Ok(read_tone_event(event))
                },
            );
            self.check_cancel()?;
            match result {
                Ok(tone) => buffer = Some(tone),
                Err(error) => (self.updates.publish)(ReadUpdate::FollowWarning(error)),
            }
        }
        (self.updates.publish)(ReadUpdate::RefreshSelection {
            channel,
            edited: buffer,
        });
        Ok(())
    }

    fn refresh_global(&mut self, field: Global) -> Result<Option<u16>, String> {
        // L6SharcToneDevice.QueryGlobalValue waits for 100 ms of SysEx silence.
        const SILENCE: Duration = Duration::from_millis(100);
        self.check_cancel()?;
        self.session.send(PodxtRequest::QueryGlobal(field))?;
        let cancelled = self.cancelled;
        let outstanding = &mut *self.outstanding;
        let updates = &mut self.updates;
        observe_optional_reply(self.session, ReplyKind::PodxtGlobal, |session| {
            let mut end = session.link.elapsed() + SILENCE;
            let mut reply = None;
            while let Some(left) = remaining(session, end) {
                check_cancel(cancelled)?;
                let events = session.poll(left.min(POLL))?;
                check_cancel(cancelled)?;
                for event in events.into_iter().flatten() {
                    if let Event::Sysex(_) = event {
                        end = session.link.elapsed() + SILENCE;
                    }
                    if is_unsolicited_notification(&event) {
                        updates.incoming(&event, session.link.elapsed());
                        continue;
                    }
                    if unsolicited_tone(&event) {
                        *outstanding = true;
                        return Err(
                            "An unsolicited PODxt tone reply arrived after the library sweep."
                                .into(),
                        );
                    }
                    if let Event::Sysex(frame) = event {
                        reply = reply.or_else(|| strict_global_value(&frame, field));
                    }
                }
                if reply.is_some() && session.assembler.partial_sysex().is_none() {
                    return Ok(reply);
                }
            }
            if session.assembler.partial_sysex().is_some() {
                *outstanding = true;
                return Err("An incomplete PODxt reply remained after the library sweep.".into());
            }
            Ok(None)
        })
    }

    fn packs(&mut self, window: Duration) -> Result<(), String> {
        let frame = self
            .request(PodxtRequest::InstalledPacks, window, is_packs_reply)?
            .ok_or("No installed-pack reply arrived.")?;
        (self.updates.publish)(ReadUpdate::Packs(Packs(frame[7])));
        Ok(())
    }

    fn global(&mut self, field: Global) -> Result<Option<u16>, String> {
        let id = field.id();
        Ok(self
            .request(PodxtRequest::QueryGlobal(field), GLOBAL_WINDOW, |msg| {
                global_value(msg, id).is_some()
            })?
            .and_then(|reply| global_value(&reply, id)))
    }

    fn globals(&mut self) -> Result<(), String> {
        let values = Global::STATUS
            .into_iter()
            .map(|field| self.global(field).map(|value| (field, value)))
            .collect::<Result<Vec<_>, _>>()?;
        (self.updates.publish)(ReadUpdate::Globals(values));
        Ok(())
    }

    fn tuner(&mut self, window: Option<Duration>) -> Result<(), String> {
        // The original tuner thread sleeps four times for 250 / 4 ms,
        // using integer division, after each note/deviation pair.
        const CADENCE: Duration = Duration::from_millis(248);
        self.check_cancel()?;
        let on = self.session.send(PodxtRequest::TunerMode(true));
        let start = self.session.link.elapsed();
        let end = window.map(|window| start + window);
        // The editor and CLI recognize physical exits. Rig Check owns its
        // own bounded diagnostic and explicitly sends off at completion.
        let physical_exit = window.is_none();
        let result = on.and_then(|()| {
            while end.is_none_or(|end| self.remaining(end).is_some()) {
                self.check_cancel()?;
                let pitch = self.tuner_global(Global::TunerNote, physical_exit)?;
                let TunerInput::Value(note) = pitch else {
                    return Ok(true);
                };
                let pitch = self.tuner_global(Global::TunerDeviation, physical_exit)?;
                let TunerInput::Value(deviation) = pitch else {
                    return Ok(true);
                };
                (self.updates.publish)(ReadUpdate::Tuner(TunerReading {
                    at: self.session.link.elapsed().saturating_sub(start),
                    note,
                    deviation,
                }));
                if matches!(
                    tuner_input(
                        self.session,
                        CADENCE,
                        None,
                        physical_exit,
                        self.cancelled,
                        |_, _| {}
                    )?,
                    TunerInput::Off
                ) {
                    return Ok(true);
                }
            }
            Ok(false)
        });
        if matches!(result, Ok(true)) {
            // L6SharcToneEditor.HideTuner(false) suppresses a redundant off.
            (self.updates.publish)(ReadUpdate::TunerMode(false));
            return Ok(());
        }
        match (result, self.session.send(PodxtRequest::TunerMode(false))) {
            (result, Ok(())) => result.map(|_| ()),
            (Ok(_), Err(off)) => Err(format!("Tuner off failed: {off}")),
            (Err(error), Err(off)) => Err(format!("{error} Tuner off also failed: {off}")),
        }
    }

    fn tuner_global(&mut self, field: Global, physical_exit: bool) -> Result<TunerInput, String> {
        self.check_cancel()?;
        self.session.send(PodxtRequest::QueryGlobal(field))?;
        let cancelled = self.cancelled;
        // QueryGlobalValue waits for 100 ms of silence. WaitForSysexData
        // dispatches short MIDI and starts a new wait too.
        let started = self.session.link.elapsed();
        self.session
            .observe_stage(Stage::WaitForReply, Outcome::Started);
        let updates = &mut self.updates;
        let input = tuner_input(
            self.session,
            Duration::from_millis(100),
            Some(field),
            physical_exit,
            cancelled,
            |event, now| updates.incoming(event, now),
        );
        let (outcome, kind) = match &input {
            Ok(TunerInput::Value(Some(_))) => (Outcome::Reply, Some(ReplyKind::PodxtGlobal)),
            Ok(TunerInput::Value(None)) => (Outcome::Timeout, None),
            Ok(TunerInput::Off) => (Outcome::Cancelled, None),
            Err(_) => (Outcome::Failed, None),
        };
        let elapsed = self.session.link.elapsed().saturating_sub(started);
        self.session.observe_reply(outcome, kind, Some(elapsed));
        input
    }

    fn follow(&mut self, window: Option<Duration>) -> Result<(), String> {
        if let Err(error) = self.current(None) {
            self.updates.publish_pending();
            return Err(error);
        }
        let end = window.map(|window| self.session.link.elapsed() + window);
        let mut read_due = None;
        loop {
            let now = self.session.link.elapsed();
            if end.is_some_and(|end| end <= now) {
                return Ok(());
            }
            self.check_cancel()?;
            if read_due.is_none()
                && let Some((_, notice)) = self.updates.notices.pop_front()
            {
                let mut replacement = None;
                if let FollowNotice::Channel(channel) = notice
                    && let Some(select) = &mut self.updates.select
                    // A newer PC already in this receive queue has superseded this slot.
                    && !self.updates.notices.iter().any(|(_, next)| matches!(next, FollowNotice::Channel(_)))
                {
                    check_cancel(self.cancelled)?;
                    replacement = select(self.session, channel)?;
                }
                if let Some(update) = notice.update() {
                    (self.updates.publish)(update);
                }
                if let Some(tone) = replacement {
                    (self.updates.publish)(ReadUpdate::Current(tone));
                }
                read_due = notice.read().map(|(delay, read)| (now + delay, read));
                continue;
            }
            if let Some((due, read)) = read_due
                && due <= now
            {
                read_due = None;
                if matches!(read, FollowRead::Saved(_))
                    && !self.session.allows(Operation::PodxtLibraryRead)
                {
                    (self.updates.publish)(ReadUpdate::FollowWarning(
                        "A PODxt save was detected. The library read gate is closed.".into(),
                    ));
                } else {
                    let result = read_follow_on(
                        self.session,
                        read,
                        end,
                        self.cancelled,
                        self.outstanding,
                        &mut |notice, now| self.updates.receive(notice, now),
                    );
                    match result {
                        Ok(update) => (self.updates.publish)(update),
                        Err(error) => {
                            self.updates.publish_pending();
                            return Err(error);
                        }
                    }
                }
                continue;
            }
            let wait = read_due
                .map(|(due, _)| due)
                .into_iter()
                .chain(end)
                .min()
                .map_or(POLL, |due| due.saturating_sub(now).min(POLL));
            if !wait.is_zero() {
                for event in self.session.poll(wait)?.into_iter().flatten() {
                    if unsolicited_tone(&event) {
                        *self.outstanding = true;
                    } else {
                        self.updates.incoming(&event, self.session.link.elapsed());
                    }
                }
                if *self.outstanding {
                    self.updates.publish_pending();
                    return Err("An unsolicited PODxt tone reply arrived while following. The next read is ambiguous.".into());
                }
            }
        }
    }
}

impl<L: Link> Updates<'_, L> {
    fn new(publish: &mut dyn FnMut(ReadUpdate), follow: bool) -> Updates<'_, L> {
        Updates {
            publish,
            follow,
            notices: VecDeque::new(),
            notify: None,
            proceed: None,
            select: None,
        }
    }

    fn incoming(&mut self, event: &Event, now: Duration) {
        if let Some(notice) = follow_notification(event) {
            if let Some(notify) = &mut self.notify {
                notify(notice);
            }
            if self.follow {
                self.receive(notice, now);
            }
        }
    }

    fn receive(&mut self, notice: FollowNotice, now: Duration) {
        self.notices.push_back((now, notice));
    }

    fn publish_pending(&mut self) {
        while let Some((_, notice)) = self.notices.pop_front() {
            if let Some(update) = notice.update() {
                (self.publish)(update);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum TunerInput {
    Value(Option<u16>),
    Off,
}

fn tuner_input<L: Link>(
    session: &mut Session<L>,
    wait: Duration,
    field: Option<Global>,
    physical_exit: bool,
    cancelled: &dyn Fn() -> bool,
    mut observe: impl FnMut(&Event, Duration),
) -> Result<TunerInput, String> {
    let mut end = session.link.elapsed() + wait;
    while let Some(left) = remaining(session, end) {
        check_cancel(cancelled)?;
        let events = session.poll(left.min(POLL))?;
        let mut value = None;
        for event in events.into_iter().flatten() {
            if physical_exit
                && controller_notification(&event)
                    .is_some_and(|(cc, val)| cc == TUNER_CC && val <= 63)
            {
                return Ok(TunerInput::Off);
            }
            if let Some(field) = field {
                let now = session.link.elapsed();
                end = now + wait;
                if let Event::Sysex(frame) = &event {
                    value = value.or_else(|| global_value(frame, field.id()));
                }
                observe(&event, now);
            }
        }
        if value.is_some() {
            return Ok(TunerInput::Value(value));
        }
    }
    check_cancel(cancelled)?;
    Ok(TunerInput::Value(None))
}

pub(super) fn read_tone_event(event: &Event) -> ToneReadEvent {
    if is_unsolicited_notification(event) {
        ToneReadEvent::Ignore
    } else {
        ToneReadEvent::Unexpected
    }
}

/// Tuner mode, clip and save notices carry no edit-buffer change by themselves.
pub(super) fn tone_event(event: &Event) -> ToneReadEvent {
    match follow_notification(event) {
        Some(notice) if notice.controller().is_some_and(|(cc, _)| cc == TUNER_CC) => {
            ToneReadEvent::Ignore
        }
        Some(FollowNotice::Clip | FollowNotice::Save(_)) => ToneReadEvent::Ignore,
        Some(_) => ToneReadEvent::StateChanged,
        None if matches!(event, Event::Short(message) if message[0] & 0xf0 == 0xc0) => {
            ToneReadEvent::StateChanged
        }
        None => read_tone_event(event),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::GatePolicy;
    use crate::identity::tests::PODXT_LIVE;
    use crate::session::{
        Log, Quiet,
        testing::{AllowAll, Fake, packets},
    };
    use std::cell::Cell;

    mod passive_recall;

    struct ReadsOnly {
        stored: bool,
    }

    impl GatePolicy for ReadsOnly {
        fn allows(&self, operation: Operation) -> bool {
            match operation {
                Operation::PodxtIdentity
                | Operation::PodxtRead
                | Operation::PodxtPackQuery
                | Operation::PodxtGlobalRead
                | Operation::PodxtTunerMode => true,
                Operation::PodxtLibraryRead => self.stored,
                _ => false,
            }
        }
    }

    fn identity() -> Vec<u8> {
        let mut reply = PODXT_LIVE.to_vec();
        reply[12..16].copy_from_slice(&[0, 3, 0, 1]);
        reply
    }

    fn tone(name: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; EDIT_BUFFER_LEN];
        bytes[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
        bytes[7..7 + name.len()].copy_from_slice(name);
        bytes[167] = 0xf7;
        bytes
    }

    fn global_reply(field: Global, raw: u16) -> Vec<u8> {
        let [high, low] = raw.to_be_bytes();
        vec![
            0xf0,
            0,
            1,
            0x0c,
            3,
            0x57,
            field.id(),
            high >> 4,
            high & 15,
            low >> 4,
            low & 15,
            0xf7,
        ]
    }

    fn run(
        fake: &mut impl Link,
        command: ReadCommand,
        cancelled: impl Fn() -> bool,
        update: impl FnMut(ReadUpdate),
    ) -> Result<(), String> {
        let mut log = Quiet;
        let mut session = Session::new(fake, &ReadsOnly { stored: true }, &mut log);
        read_live(&mut session, command, cancelled, update)
    }

    #[test]
    fn current_tone_and_packs_use_the_verified_requests() {
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::EditBuffer, packets(&tone(b"Current"))),
            ],
        );
        let mut updates = Vec::new();
        run(
            &mut fake,
            ReadCommand::Current,
            || false,
            |event| updates.push(event),
        )
        .unwrap();
        assert!(
            matches!(updates.as_slice(), [ReadUpdate::Current(tone)] if tone.name() == "Current")
        );
        fake.assert_finished();

        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (
                    PodxtRequest::InstalledPacks,
                    vec![vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 4, 0xf7]],
                ),
            ],
        );
        let mut updates = Vec::new();
        run(
            &mut fake,
            ReadCommand::Packs,
            || false,
            |event| updates.push(event),
        )
        .unwrap();
        assert!(matches!(updates.as_slice(), [ReadUpdate::Packs(Packs(4))]));
        fake.assert_finished();
    }

    #[test]
    fn pack_diagnostic_publishes_only_the_complete_reply_mask() {
        let reply = [0xf0, 0, 1, 0x0c, 3, 0x0e, 1, 0x7f, 0xf7];
        let mut truncated = reply;
        truncated[7] = 0xf7;
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (
                    PodxtRequest::InstalledPacks,
                    vec![
                        truncated[..8].to_vec(),
                        [&reply[..7], &[0xf8]].concat(),
                        reply[7..].to_vec(),
                    ],
                ),
            ],
        );
        let mut updates = Vec::new();
        run(
            &mut fake,
            ReadCommand::Packs,
            || false,
            |event| updates.push(event),
        )
        .unwrap();
        assert!(matches!(
            updates.as_slice(),
            [ReadUpdate::Packs(Packs(0x7f))]
        ));
        fake.assert_finished();
    }

    #[test]
    fn all_twenty_one_globals_are_polled_and_timeouts_stay_unknown() {
        let mut script = vec![(PodxtRequest::Identity, packets(&identity()))];
        for field in Global::STATUS {
            let replies = if field == Global::ClipStatus {
                vec![]
            } else {
                vec![global_reply(field, 0xff00 | u16::from(field.id()))]
            };
            script.push((PodxtRequest::QueryGlobal(field), replies));
        }
        let mut fake = Fake::new(Path::PodxtMidi, script);
        run(
            &mut fake,
            ReadCommand::Globals,
            || false,
            |update| {
                let ReadUpdate::Globals(values) = update else {
                    panic!("unexpected update");
                };
                assert_eq!(values.len(), 21);
                assert_eq!(values[1], (Global::ClipStatus, None));
                assert_eq!(values[6], (Global::UiMode, Some(0xff12)));
            },
        )
        .unwrap();
        fake.assert_finished();
    }

    fn refresh_global_reply(field: Global, raw: u16) -> Vec<Vec<u8>> {
        let mut reply = global_reply(field, raw);
        reply[5] = 0x56;
        packets(&reply)
    }

    fn refresh_script(mask: u8) -> Vec<(PodxtRequest, Vec<Vec<u8>>)> {
        [
            (PodxtRequest::Identity, packets(&identity())),
            (
                PodxtRequest::InstalledPacks,
                packets(&[0xf0, 0, 1, 0x0c, 3, 0x0e, 0, mask, 0xf7]),
            ),
        ]
        .into_iter()
        .chain(Location::all(&BankKind::ALL).map(|slot| {
            let mut reply = packets(&tone(b"Saved slot"));
            reply.push(STORED_READ_END.to_vec());
            (PodxtRequest::Stored(slot), reply)
        }))
        .collect()
    }

    #[test]
    fn initial_refresh_probes_playing_after_all_banks_and_reads_only_an_edited_buffer() {
        for (program, edited) in [
            (None, None),
            (Some(17), None),
            (Some(17), Some(0)),
            (Some(17), Some(2)),
        ] {
            let mut script = refresh_script(0);
            script.push((
                PodxtRequest::QueryGlobal(Global::CurrentChannel),
                program.map_or_else(Vec::new, |raw| {
                    refresh_global_reply(Global::CurrentChannel, raw)
                }),
            ));
            if program.is_some() {
                script.push((
                    PodxtRequest::QueryGlobal(Global::Edited),
                    edited.map_or_else(Vec::new, |raw| refresh_global_reply(Global::Edited, raw)),
                ));
            }
            if edited == Some(2) {
                script.push((PodxtRequest::EditBuffer, packets(&tone(b"Edited buffer"))));
            }
            let expected: Vec<_> = script.iter().map(|(request, _)| request.bytes()).collect();
            let mut fake = Fake::new(Path::PodxtMidi, script);
            let mut stored = Vec::new();
            let mut selection = None;
            run(
                &mut fake,
                ReadCommand::Refresh { initial: true },
                || false,
                |event| match event {
                    ReadUpdate::Packs(packs) => {
                        assert_eq!(packs, Packs(0), "no optional packs are required");
                        assert!(stored.is_empty());
                    }
                    ReadUpdate::Stored(tone) => stored.push(tone.location),
                    ReadUpdate::RefreshSelection { channel, edited } => {
                        assert_eq!(stored.len(), 299);
                        selection = Some((channel.index(), edited.map(|tone| tone.name())));
                    }
                    ReadUpdate::LibraryStarted => (),
                    _ => panic!("unexpected refresh update"),
                },
            )
            .unwrap();
            assert!(stored.into_iter().eq(Location::all(&BankKind::ALL)));
            assert_eq!(
                selection,
                program.map(|index| (index, (edited == Some(2)).then(|| "Edited buffer".into())))
            );
            assert_eq!(fake.writes, expected);
            fake.assert_finished();
        }
    }

    #[test]
    fn split_initial_refresh_reads_program_before_decision_and_edited_buffer_afterward() {
        let mut first = refresh_script(0);
        first.push((
            PodxtRequest::QueryGlobal(Global::CurrentChannel),
            refresh_global_reply(Global::CurrentChannel, 17),
        ));
        let mut before = Fake::new(Path::PodxtMidi, first);
        let mut program = None;
        run(
            &mut before,
            ReadCommand::RefreshProgram,
            || false,
            |update| {
                if let ReadUpdate::RefreshProgram(found) = update {
                    program = found;
                }
            },
        )
        .unwrap();
        before.assert_finished();
        let channel = program.expect("current program");
        assert_eq!(channel.index(), 17);

        // The continuation uses the program read before the decision and
        // does not query the program a second time.
        let mut after = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (
                    PodxtRequest::QueryGlobal(Global::Edited),
                    refresh_global_reply(Global::Edited, 1),
                ),
                (PodxtRequest::EditBuffer, packets(&tone(b"Edited buffer"))),
            ],
        );
        let mut selected = None;
        run(
            &mut after,
            ReadCommand::RefreshEdited { channel },
            || false,
            |update| {
                if let ReadUpdate::RefreshSelection { channel, edited } = update {
                    selected = Some((channel.index(), edited.map(|tone| tone.name())));
                }
            },
        )
        .unwrap();
        assert_eq!(selected, Some((17, Some("Edited buffer".into()))));
        after.assert_finished();
    }

    #[test]
    fn split_refresh_does_not_read_buffer_for_unedited_or_missing_program() {
        let mut first = refresh_script(0);
        first.push((
            PodxtRequest::QueryGlobal(Global::CurrentChannel),
            Vec::new(),
        ));
        let mut before = Fake::new(Path::PodxtMidi, first);
        let mut queried = false;
        run(
            &mut before,
            ReadCommand::RefreshProgram,
            || false,
            |update| {
                if let ReadUpdate::RefreshProgram(program) = update {
                    assert!(program.is_none());
                    queried = true;
                }
            },
        )
        .unwrap();
        assert!(queried);
        before.assert_finished();

        let channel = Location::new(BankKind::Tones, 3).unwrap();
        let mut after = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (
                    PodxtRequest::QueryGlobal(Global::Edited),
                    refresh_global_reply(Global::Edited, 0),
                ),
            ],
        );
        let mut selected = false;
        run(
            &mut after,
            ReadCommand::RefreshEdited { channel },
            || false,
            |update| {
                if let ReadUpdate::RefreshSelection {
                    channel: found,
                    edited,
                } = update
                {
                    assert_eq!(found, channel);
                    assert!(edited.is_none());
                    selected = true;
                }
            },
        )
        .unwrap();
        assert!(selected);
        after.assert_finished();
    }

    #[test]
    fn manual_refresh_probes_packs_before_all_banks_and_has_no_post_refresh_queries() {
        let mut fake = Fake::new(Path::PodxtMidi, refresh_script(0x40));
        let mut count = 0;
        run(
            &mut fake,
            ReadCommand::Refresh { initial: false },
            || false,
            |update| match update {
                ReadUpdate::Stored(_) => count += 1,
                ReadUpdate::Packs(packs) => assert_eq!(packs, Packs(0x40)),
                ReadUpdate::LibraryStarted => (),
                _ => panic!("unexpected manual refresh update"),
            },
        )
        .unwrap();
        assert_eq!(count, 299);
        fake.assert_finished();
    }

    #[test]
    fn refresh_delivers_interleaved_device_notifications_through_all_299_stored_reads() {
        let notes = [
            (
                vec![0xf0, 0, 1, 0x0c, 3, WRAPPED_CONTROLLER, 0, 120, 20, 0xf7],
                FollowNotice::WrappedController(120, 20),
            ),
            (
                vec![0xf0, 0, 1, 0x0c, 3, WRAPPED_CONTROLLER, 0, 121, 127, 0xf7],
                FollowNotice::WrappedController(121, 127),
            ),
            (
                vec![0xc0, 41],
                FollowNotice::Channel(Location::new(BankKind::Tones, 41).unwrap()),
            ),
            (vec![0xb0, 7, 46], FollowNotice::Controller(7, 46)),
            (
                vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 41, 0xf7],
                FollowNotice::Save(Location::new(BankKind::Tones, 41).unwrap()),
            ),
        ];
        let mut script = refresh_script(0x40);
        script.remove(0); // The ordered receiver has already verified identity.
        for (index, position) in [(3, 0), (127, 1), (228, 2), (278, 0), (299, 1)] {
            let reply = &mut script[index].1;
            let mut interleaved: Vec<_> = notes.iter().map(|(bytes, _)| bytes.clone()).collect();
            interleaved.push(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 0xf7]);
            let last = reply.len() - 1;
            match position {
                0 => {
                    reply.splice(..0, interleaved);
                }
                1 => {
                    // Complete notifications share the packet containing the dump's end.
                    reply[last - 1].extend(interleaved.into_iter().flatten());
                }
                _ => reply.append(&mut interleaved),
            }
        }
        let mut log = Quiet;
        let mut session = Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
        let mut outstanding = false;
        let mut stored = Vec::new();
        let mut follow = Vec::new();
        read_library_on_verified_session(
            &mut session,
            ReadCommand::Refresh { initial: false },
            || false,
            &mut outstanding,
            |event| {
                if let ReadUpdate::Stored(tone) = event {
                    stored.push(tone.location);
                }
            },
            |notice| follow.push(notice),
        )
        .unwrap();
        assert!(!outstanding);
        assert_eq!(stored.len(), 299);
        assert!(stored.into_iter().eq(Location::all(&BankKind::ALL)));
        assert!(
            follow
                .into_iter()
                .eq((0..5).flat_map(|_| notes.iter().map(|(_, note)| *note)))
        );
        session.link.assert_finished();
    }

    #[test]
    fn refresh_reports_unexpected_reply_kind_and_length_and_leaves_reply_pending() {
        use crate::session::{self, Stage};
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut script = refresh_script(0);
        script.remove(0);
        script.truncate(229);
        // This is a genuine store receipt, not a front-panel save notice.
        script[228].1 = vec![vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]];
        let mut log = Quiet;
        let mut session = Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
        let evidence = Rc::new(RefCell::new(Vec::new()));
        let capture = Rc::clone(&evidence);
        let mut outstanding = false;
        let mut count = 0;
        let error = session::with_observer(
            Rc::new(move |event| capture.borrow_mut().push(event)),
            || {
                read_library_on_verified_session(
                    &mut session,
                    ReadCommand::Refresh { initial: false },
                    || false,
                    &mut outstanding,
                    |event| count += usize::from(matches!(event, ReadUpdate::Stored(_))),
                    |_| panic!("a store receipt must not go to Follow"),
                )
            },
        )
        .unwrap_err();
        assert!(error.contains("Unexpected SysEx reply"));
        assert!(outstanding);
        assert_eq!(count, 227);
        assert!(evidence.borrow().iter().any(|event| matches!(
            event.stage,
            Stage::Podxt(Observation::UnexpectedMessage {
                kind: ReplyKind::PodxtStoreAck,
                length: 7,
            })
        ) && event.outcome == Outcome::Rejected
            && event.sequence.is_some()));
        session.link.assert_finished();
    }

    #[test]
    fn incomplete_refresh_stops_before_post_refresh_probes() {
        let mut script = refresh_script(0);
        // The first amp setup goes silent after the complete tone bank.
        script.truncate(131);
        let (request, _) = script.pop().unwrap();
        script.extend((0..3).map(|_| (request, Vec::new())));
        let mut fake = Fake::new(Path::PodxtMidi, script);
        let mut count = 0;
        let result = run(
            &mut fake,
            ReadCommand::Refresh { initial: true },
            || false,
            |update| match update {
                ReadUpdate::Stored(_) => count += 1,
                ReadUpdate::LibraryStarted | ReadUpdate::Packs(_) => (),
                _ => panic!("unexpected partial refresh update"),
            },
        );
        assert!(result.is_err());
        assert_eq!(count, 128);
        fake.assert_finished();
    }

    #[test]
    fn library_reads_all_299_locations_and_cancels_after_the_last_published_entry() {
        for count in [7, 299] {
            let expected: Vec<_> = Location::all(&BankKind::ALL).take(count).collect();
            let mut script = vec![(PodxtRequest::Identity, packets(&identity()))];
            script.extend(
                expected
                    .iter()
                    .map(|&location| (PodxtRequest::Stored(location), packets(&tone(b"Saved")))),
            );
            let mut fake = Fake::new(Path::PodxtMidi, script);
            let stop = Cell::new(false);
            let mut locations = Vec::new();
            let mut starts = 0;
            let result = run(
                &mut fake,
                ReadCommand::Library,
                || stop.get(),
                |update| match update {
                    ReadUpdate::LibraryStarted => starts += 1,
                    ReadUpdate::Stored(stored) => {
                        locations.push(stored.location);
                        if count == 7 && locations.len() == count {
                            stop.set(true);
                        }
                    }
                    _ => panic!("unexpected update"),
                },
            );
            assert_eq!(result.is_ok(), count == 299);
            assert_eq!(starts, 1);
            assert_eq!(locations, expected);
            assert_eq!(fake.writes.len(), count + 1);
            fake.assert_finished();
        }
    }

    #[test]
    fn librarian_reads_only_the_128_tone_channels() {
        let expected: Vec<_> = Location::all(&[BankKind::Tones]).collect();
        let mut script = vec![(PodxtRequest::Identity, packets(&identity()))];
        script.extend(
            expected
                .iter()
                .map(|&slot| (PodxtRequest::Stored(slot), packets(&tone(b"Librarian")))),
        );
        let mut fake = Fake::new(Path::PodxtMidi, script);
        let mut seen = Vec::new();
        run(
            &mut fake,
            ReadCommand::ToneBank,
            || false,
            |update| {
                if let ReadUpdate::Stored(stored) = update {
                    seen.push(stored.location);
                }
            },
        )
        .unwrap();
        assert_eq!(seen, expected);
        assert_eq!(seen.len(), 128);
        fake.assert_finished();
    }

    struct Disconnect {
        fake: Fake,
        on_write_count: usize,
    }

    impl Link for Disconnect {
        fn path(&self) -> Path {
            self.fake.path()
        }
        fn elapsed(&self) -> Duration {
            self.fake.elapsed()
        }
        fn pause(&mut self, duration: Duration) {
            self.fake.pause(duration);
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.fake.write(bytes)
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if self.fake.writes.len() == self.on_write_count {
                Err("MIDI port disconnected".into())
            } else {
                self.fake.read(wait)
            }
        }
    }

    #[test]
    fn disconnect_stops_the_library_without_requesting_another_slot() {
        let addresses: Vec<_> = Location::all(&BankKind::ALL).take(2).collect();
        let mut fake = Disconnect {
            fake: Fake::new(
                Path::PodxtMidi,
                vec![
                    (PodxtRequest::Identity, packets(&identity())),
                    (
                        PodxtRequest::Stored(addresses[0]),
                        packets(&tone(b"First slot")),
                    ),
                    (PodxtRequest::Stored(addresses[1]), vec![]),
                ],
            ),
            on_write_count: 3,
        };
        let mut received = Vec::new();
        let error = run(
            &mut fake,
            ReadCommand::Library,
            || false,
            |event| {
                if let ReadUpdate::Stored(stored) = event {
                    received.push(stored.location);
                }
            },
        )
        .unwrap_err();
        assert_eq!(error, "MIDI port disconnected");
        assert_eq!(received, addresses[..1]);
        fake.fake.assert_finished();
    }

    #[test]
    fn tuner_stays_within_its_commands_and_sends_off_on_cancel_or_read_failure() {
        for (disconnected, off_fails) in [(false, false), (true, false), (true, true)] {
            let mut script = vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::TunerMode(true), vec![]),
                (PodxtRequest::QueryGlobal(Global::TunerNote), vec![]),
            ];
            if !disconnected {
                script[2].1.push(global_reply(Global::TunerNote, 1));
                script.push((
                    PodxtRequest::QueryGlobal(Global::TunerDeviation),
                    vec![global_reply(Global::TunerDeviation, 0xfffc)],
                ));
            }
            script.push((PodxtRequest::TunerMode(false), vec![]));
            let off_index = script.len() - 1;
            let mut fake = Disconnect {
                fake: Fake::new(Path::PodxtMidi, script),
                on_write_count: if disconnected { 3 } else { usize::MAX },
            };
            fake.fake.route = crate::session::RouteClass::WindowsPodxtUsb;
            if off_fails {
                fake.fake.fail_at.push(off_index);
            }
            let stop = Cell::new(false);
            let error = run(
                &mut fake,
                ReadCommand::Tuner,
                || stop.get(),
                |event| {
                    let ReadUpdate::Tuner(reading) = event else {
                        panic!("unexpected update");
                    };
                    assert_eq!(reading.note, Some(1));
                    assert_eq!(reading.deviation.map(tuner_cents), Some(-4.0));
                    stop.set(true);
                },
            )
            .unwrap_err();
            assert_eq!(stop.get(), !disconnected);
            assert!(error.contains(if disconnected {
                "disconnected"
            } else {
                "cancelled"
            }));
            assert_eq!(error.contains("Tuner off also failed"), off_fails);
            assert_eq!(fake.fake.writes.last().unwrap(), &[0xb0, 69, 0]);
            fake.fake.assert_finished();
        }
    }

    #[test]
    fn tuner_waits_for_silence_between_replies_and_keeps_polling_after_missing_pitch() {
        let note = PodxtRequest::QueryGlobal(Global::TunerNote);
        let deviation = PodxtRequest::QueryGlobal(Global::TunerDeviation);
        let mut traffic = vec![vec![0xb0, 69, 127]; 26];
        traffic.push(global_reply(Global::TunerNote, 5));
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::TunerMode(true), vec![]),
                (note, traffic),
                (deviation, vec![]),
                (note, vec![]),
                (deviation, vec![global_reply(Global::TunerDeviation, 9)]),
                (PodxtRequest::TunerMode(false), vec![]),
            ],
        );
        let mut readings = Vec::new();
        let count = Cell::new(0);
        assert_eq!(
            run(
                &mut fake,
                ReadCommand::Tuner,
                || count.get() == 2,
                |update| {
                    let ReadUpdate::Tuner(reading) = update else {
                        panic!("unexpected update")
                    };
                    readings.push((reading.at, reading.note, reading.deviation));
                    count.set(count.get() + 1);
                }
            ),
            Err("PODxt read cancelled.".into())
        );
        assert_eq!(
            readings,
            [
                (Duration::from_millis(208), Some(5), None),
                (Duration::from_millis(560), None, Some(9)),
            ]
        );
        fake.assert_finished();
    }

    #[test]
    fn verified_tuner_sends_on_without_an_identity_drain() {
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::TunerMode(true), vec![]),
                (
                    PodxtRequest::QueryGlobal(Global::TunerNote),
                    vec![vec![0xb0, 69, 0]],
                ),
            ],
        );
        fake.route = crate::session::RouteClass::WindowsPodxtUsb;
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
        let mut updates = Vec::new();
        tuner_on_verified_session(
            &mut session,
            || false,
            |update| updates.push(update),
            |_| {},
        )
        .unwrap();

        assert_eq!(fake.elapsed(), Duration::from_millis(4));
        assert_eq!(fake.writes.first().unwrap(), &[0xb0, 69, 127]);
        assert!(matches!(updates.as_slice(), [ReadUpdate::TunerMode(false)]));
        fake.assert_finished();
    }

    #[test]
    fn verified_tuner_delivers_interleaved_channel_and_relay_notices_in_order() {
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::TunerMode(true), vec![]),
                (
                    PodxtRequest::QueryGlobal(Global::TunerNote),
                    vec![
                        vec![0xc0, 41],
                        vec![0xf0, 0, 1, 0x0c, 3, WRAPPED_CONTROLLER, 0, 0x79, 127, 0xf7],
                        global_reply(Global::TunerNote, 5),
                    ],
                ),
                (
                    PodxtRequest::QueryGlobal(Global::TunerDeviation),
                    vec![global_reply(Global::TunerDeviation, 9), vec![0xb0, 69, 0]],
                ),
            ],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
        let mut updates = Vec::new();
        let mut notices = Vec::new();
        tuner_on_verified_session(
            &mut session,
            || false,
            |update| updates.push(update),
            |notice| notices.push(notice),
        )
        .unwrap();

        assert_eq!(
            notices,
            [
                FollowNotice::Channel(Location::new(BankKind::Tones, 41).unwrap()),
                FollowNotice::WrappedController(0x79, 127),
            ]
        );
        assert!(matches!(
            updates.as_slice(),
            [
                ReadUpdate::Tuner(TunerReading {
                    note: Some(5),
                    deviation: Some(9),
                    ..
                }),
                ReadUpdate::TunerMode(false),
            ]
        ));
        fake.assert_finished();
    }

    #[test]
    fn active_tuner_exits_on_plain_or_wrapped_off_without_echo() {
        for off in [
            vec![0xb0, 69, 63],
            vec![0xf0, 0, 1, 0x0c, 3, 0x10, 0, 69, 0, 0xf7],
        ] {
            let mut fake = Fake::new(
                Path::PodxtMidi,
                vec![
                    (PodxtRequest::Identity, packets(&identity())),
                    (PodxtRequest::TunerMode(true), vec![]),
                    (PodxtRequest::QueryGlobal(Global::TunerNote), vec![off]),
                ],
            );
            let mut updates = Vec::new();
            run(
                &mut fake,
                ReadCommand::Tuner,
                || false,
                |event| updates.push(event),
            )
            .unwrap();
            assert!(matches!(updates.as_slice(), [ReadUpdate::TunerMode(false)]));
            fake.assert_finished();
        }
    }

    #[test]
    fn editor_tuner_can_continue_past_the_diagnostic_limit() {
        let note = PodxtRequest::QueryGlobal(Global::TunerNote);
        let deviation = PodxtRequest::QueryGlobal(Global::TunerDeviation);
        let mut script = vec![
            (PodxtRequest::Identity, packets(&identity())),
            (PodxtRequest::TunerMode(true), vec![]),
        ];
        for _ in 0..135 {
            script.extend([(note, vec![]), (deviation, vec![])]);
        }
        script.push((PodxtRequest::TunerMode(false), vec![]));
        let mut fake = Fake::new(Path::PodxtMidi, script);
        let observed = Cell::new(Duration::ZERO);
        assert_eq!(
            run(
                &mut fake,
                ReadCommand::Tuner,
                || observed.get() > TUNER_MAX,
                |update| {
                    let ReadUpdate::Tuner(reading) = update else {
                        panic!("unexpected update")
                    };
                    observed.set(reading.at);
                }
            ),
            Err("PODxt read cancelled.".into())
        );
        fake.assert_finished();
    }

    #[test]
    fn bounded_follow_refresh_does_not_borrow_time_for_a_retry() {
        let initial = [tone(b"Before"), vec![0xb0, 64, 127]].concat();
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::EditBuffer, vec![initial]),
                (PodxtRequest::EditBuffer, vec![]),
            ],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
        let mut updates = Vec::new();
        let result = follow_window(
            &mut session,
            Duration::from_secs(3),
            || false,
            |update| updates.push(update),
        );
        assert!(result.unwrap_err().contains("dump arrived"));
        assert_eq!(fake.writes.len(), 3);
        assert!(matches!(
            updates.as_slice(),
            [ReadUpdate::Current(_), ReadUpdate::Tap]
        ));
        fake.assert_finished();
    }

    #[test]
    fn guided_follow_times_out_when_a_channel_notice_arrives_without_the_startup_dump() {
        let target = Location::new(BankKind::Tones, 41).unwrap();
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![(
                PodxtRequest::EditBuffer,
                vec![vec![0xc0, 41], vec![0xb0, 7, 50]],
            )],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
        let mut updates = Vec::new();
        let error =
            follow_action(&mut session, || false, |update| updates.push(update)).unwrap_err();

        assert_eq!(error, "No 168-byte edit-buffer dump arrived.");
        assert_eq!(session.link.elapsed(), WINDOW);
        assert!(matches!(
            updates.as_slice(),
            [ReadUpdate::Channel(channel), ReadUpdate::Controller { number: 7, value: 50 }]
                if *channel == target
        ));
        assert_eq!(session.link.writes, [PodxtRequest::EditBuffer.bytes()]);
        session.link.assert_finished();
    }

    #[test]
    fn guided_follow_reports_rapid_program_notices_without_any_read_or_echo() {
        let starting_tone = tone(b"Starting tone");
        let mut startup_packets = packets(&starting_tone);
        startup_packets.extend([vec![0xc0, 41, 42], vec![0xb0, 7, 50]]);
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![(PodxtRequest::EditBuffer, startup_packets)],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
        let stop = Cell::new(false);
        let mut updates = Vec::new();
        let result = follow_action(
            &mut session,
            || stop.get(),
            |update| {
                if matches!(&update, ReadUpdate::Controller { number: 7, .. }) {
                    stop.set(true);
                }
                updates.push(update);
            },
        );
        assert_eq!(result, Err("PODxt read cancelled.".into()));
        assert!(matches!(
            updates.as_slice(),
            [ReadUpdate::Current(first), ReadUpdate::Channel(a), ReadUpdate::Channel(b),
             ReadUpdate::Controller { number: 7, value: 50 }]
                if first.raw == starting_tone && a.index() == 41 && b.index() == 42
        ));
        assert_eq!(session.link.writes, [PodxtRequest::EditBuffer.bytes()]);
        session.link.assert_finished();
    }

    #[test]
    fn follow_delivers_controller_clip_tap_and_rereads_saved_slot_without_writing_tones() {
        let slot = Location::new(BankKind::Tones, 80).unwrap();
        let mut current = tone(b"Current");
        current.extend([0xb4, 13, 37, 0xb4, 71, 20, 0xb4, 64, 127]);
        current.extend([0xf0, 0, 1, 0x0c, 3, 0x0f, 0xf7]);
        current.extend([0xf0, 0, 1, 0x0c, 3, 0x24, 1, 80, 0xf7]);
        current.extend([0xc2, 80]);
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::EditBuffer, vec![current]),
                (PodxtRequest::EditBuffer, packets(&tone(b"New current"))),
                (PodxtRequest::Stored(slot), packets(&tone(b"Stored 80"))),
            ],
        );
        let stop = Cell::new(false);
        let mut events = Vec::new();
        let error = run(
            &mut fake,
            ReadCommand::Follow,
            || stop.get(),
            |event| {
                if matches!(event, ReadUpdate::Channel(_)) {
                    stop.set(true);
                }
                events.push(event);
            },
        )
        .unwrap_err();
        assert!(error.contains("cancelled"));
        assert!(matches!(events.as_slice(), [
            ReadUpdate::Current(first), ReadUpdate::Controller { number: 13, value: 37 },
            ReadUpdate::Controller { number: 71, value: 20 },
            ReadUpdate::Tap, ReadUpdate::Current(next), ReadUpdate::Clip, ReadUpdate::SaveNotice(saved),
            ReadUpdate::Stored(stored), ReadUpdate::Channel(channel)
        ] if first.name() == "Current" && *saved == slot && *channel == slot && next.name() == "New current"
            && stored.location == slot && stored.tone.name() == "Stored 80"));
        fake.assert_finished();
    }

    #[test]
    fn follow_decodes_plain_and_wrapped_cc_and_refreshes_after_fx_setup_recall() {
        // Test plain and wrapped FX recall separately so each must request its own dump.
        for fx_recall in [
            vec![0xb4, 19, 3],
            vec![0xf0, 0, 1, 0x0c, 3, 0x10, 5, 19, 3, 0xf7],
        ] {
            let mut current = tone(b"Before FX recall");
            current.extend([0xb4, 69, 64, 0xb4, 69, 63]);
            current.extend([0xf0, 0, 1, 0x0c, 3, 0x10, 2, 69, 127, 0xf7]);
            current.extend([0xf0, 0, 1, 0x0c, 3, 0x10, 2, 69, 0, 0xf7]);
            current.extend([0xf0, 0, 1, 0x0c, 3, 0x10, 2, 13, 21, 0xf7]);
            // Wrong manufacturer or length is not a PODxt controller frame.
            current.extend([0xf0, 0, 1, 0x0d, 3, 0x10, 2, 13, 99, 0xf7]);
            current.extend([0xf0, 0, 1, 0x0c, 3, 0x10, 2, 13, 99, 0, 0xf7]);
            current.extend(fx_recall);
            let mut fake = Fake::new(
                Path::PodxtMidi,
                vec![
                    (PodxtRequest::Identity, packets(&identity())),
                    (PodxtRequest::EditBuffer, vec![current]),
                    (PodxtRequest::EditBuffer, packets(&tone(b"After FX recall"))),
                ],
            );
            let mut log = Quiet;
            let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut log);
            let mut updates = Vec::new();
            follow_window(
                &mut session,
                Duration::from_millis(400),
                || false,
                |update| updates.push(update),
            )
            .unwrap();
            assert!(matches!(updates.as_slice(), [
                ReadUpdate::Current(first),
                ReadUpdate::TunerMode(true), ReadUpdate::TunerMode(false),
                ReadUpdate::TunerMode(true), ReadUpdate::TunerMode(false),
                ReadUpdate::Controller { number: 13, value: 21 },
                ReadUpdate::Current(next),
            ] if first.name() == "Before FX recall" && next.name() == "After FX recall"));
            fake.assert_finished();
        }
    }

    #[test]
    fn model_follow_requests_each_merge_and_cab_updates_locally() {
        let cc = [11, 12, 75, 58, 88, 37, 91, 2, 3, 71];
        let mut current = tone(b"Before");
        for number in cc {
            current.extend([0xb0, number, 12]);
        }
        let mut script = vec![
            (PodxtRequest::Identity, packets(&identity())),
            (PodxtRequest::EditBuffer, vec![current]),
        ];
        script.extend((0..9).map(|_| (PodxtRequest::EditBuffer, packets(&tone(b"Model")))));
        let mut fake = Fake::new(Path::PodxtMidi, script);
        let mut quiet = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut quiet);
        let mut controllers = Vec::new();
        let mut dumps = 0;
        follow_window(
            &mut session,
            Duration::from_secs(3),
            || false,
            |update| match update {
                ReadUpdate::Controller { number, .. } => controllers.push(number),
                ReadUpdate::Current(_) => dumps += 1,
                _ => panic!("unexpected update"),
            },
        )
        .unwrap();
        assert_eq!(controllers, cc);
        assert_eq!(dumps, 10);
        fake.assert_finished();
    }

    #[derive(Default)]
    struct Traffic(Vec<String>);

    impl Log for Traffic {
        fn line(&mut self, line: String) {
            self.0.push(line);
        }
    }

    impl Traffic {
        fn time_of(&self, kind: &str, bytes: &[u8]) -> Duration {
            let message = format!("{kind} {}", crate::midi::hex(bytes));
            self.0
                .iter()
                .find_map(|line| {
                    let (timestamp, payload) = line.trim_start().split_once("s ")?;
                    (payload == message)
                        .then(|| Duration::from_secs_f64(timestamp.parse().unwrap()))
                })
                .unwrap_or_else(|| panic!("missing {message}: {:?}", self.0))
        }
    }

    #[test]
    fn follow_rereads_tone_and_fx_saves_at_2500ms_and_skips_amp_setup_saves() {
        for (kind, bank, slot) in [(BankKind::Tones, 1, 80), (BankKind::FxSetups, 3, 11)] {
            let location = Location::new(kind, slot.into()).unwrap();
            let request = PodxtRequest::Stored(location);
            let saved = [0xf0, 0, 1, 0x0c, 3, 0x24, bank, slot, 0xf7];
            let amp_saved = [0xf0, 0, 1, 0x0c, 3, 0x24, 2, 12, 0xf7];
            let mut current = packets(&tone(b"Current"));
            current.extend([saved.to_vec(), amp_saved.to_vec()]);
            let mut fake = Fake::new(
                Path::PodxtMidi,
                vec![
                    (PodxtRequest::Identity, packets(&identity())),
                    (PodxtRequest::EditBuffer, current),
                    (request, packets(&tone(b"Saved"))),
                ],
            );
            let mut log = Traffic::default();
            let mut session = Session::new(&mut fake, &ReadsOnly { stored: true }, &mut log);
            let mut updated_slots = Vec::new();
            follow_window(
                &mut session,
                Duration::from_secs(3),
                || false,
                |update| {
                    if let ReadUpdate::Stored(stored) = update {
                        updated_slots.push(stored.location);
                    }
                },
            )
            .unwrap();
            assert_eq!(updated_slots, [location]);
            assert_eq!(
                log.time_of("OUT", &request.bytes()) - log.time_of("IN ", &saved),
                Duration::from_millis(2500)
            );
            fake.assert_finished();
        }
    }

    #[test]
    fn follow_window_ending_before_save_settles_sends_no_addressed_read() {
        let mut current = tone(b"Current");
        current.extend([0xf0, 0, 1, 0x0c, 3, 0x24, 1, 80, 0xf7]);
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::EditBuffer, vec![current]),
            ],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: true }, &mut log);
        follow_window(
            &mut session,
            Duration::from_millis(2499),
            || false,
            |update| {
                assert!(matches!(
                    update,
                    ReadUpdate::Current(_) | ReadUpdate::SaveNotice(_)
                ))
            },
        )
        .unwrap();
        fake.assert_finished();
    }

    #[test]
    fn an_unverified_or_ambiguous_port_sends_identity_only_and_cancel_can_stop_before_identity() {
        for replies in [
            vec![],
            vec![PODXT_LIVE.to_vec()],
            vec![identity(), identity()],
        ] {
            let mut fake = Fake::new(Path::PodxtMidi, vec![(PodxtRequest::Identity, replies)]);
            assert!(
                run(
                    &mut fake,
                    ReadCommand::Current,
                    || false,
                    |_| panic!("unexpected update")
                )
                .is_err()
            );
            assert_eq!(fake.writes, [identity::REQUEST]);
            fake.assert_finished();
        }
        let mut fake = Fake::new::<PodxtRequest>(Path::PodxtMidi, vec![]);
        assert!(
            run(
                &mut fake,
                ReadCommand::Current,
                || true,
                |_| panic!("unexpected update")
            )
            .is_err()
        );
        assert!(fake.writes.is_empty());
    }

    #[test]
    fn a_save_notification_obeys_the_library_read_gate_even_while_following() {
        let mut current = tone(b"Current");
        current.extend([0xf0, 0, 1, 0x0c, 3, 0x24, 1, 80, 0xf7]);
        let mut fake = Fake::new(
            Path::PodxtMidi,
            vec![
                (PodxtRequest::Identity, packets(&identity())),
                (PodxtRequest::EditBuffer, vec![current]),
            ],
        );
        let stop = Cell::new(false);
        let mut quiet = Quiet;
        let mut session = Session::new(&mut fake, &ReadsOnly { stored: false }, &mut quiet);
        assert!(
            read_live(
                &mut session,
                ReadCommand::Follow,
                || stop.get(),
                |update| {
                    if matches!(update, ReadUpdate::FollowWarning(_)) {
                        stop.set(true);
                    }
                }
            )
            .is_err()
        );
        fake.assert_finished();
    }
}
