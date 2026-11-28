//! Bounded, read-only evidence for the globals used by cached recall.
//! This diagnostic holds one receiver and produces observations, not cache proof.

use super::*;
use crate::midi::Event;
use crate::session::POLL;

const BASELINE: Duration = Duration::from_millis(200);
const ACTION_WINDOW: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Baseline,
    Identity,
    Before(Global),
    OwnerObservation,
    After(Global),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Identity {
        bytes: Vec<u8>,
        decoded: Option<Identity>,
    },
    Global {
        bytes: Vec<u8>,
        value_for_query: Option<u16>,
    },
    Save {
        bytes: Vec<u8>,
        location: Option<Location>,
    },
    Program {
        status: u8,
        program: u8,
    },
    Controller {
        number: u8,
        value: u8,
    },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    ObservationComplete,
    Identity301,
    GlobalValue(u16),
    MissingReply,
    WrongIdentity,
    UnexpectedReply,
    AmbiguousReply,
    LateReply,
    IncompleteFraming,
    IoError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    Start {
        window: Window,
        at: Duration,
        budget: Duration,
    },
    Sent {
        window: Window,
        at: Duration,
        bytes: Vec<u8>,
    },
    Received {
        window: Window,
        at: Duration,
        frame: Frame,
    },
    End {
        window: Window,
        at: Duration,
        outcome: Outcome,
    },
}

/// Hold one caller-verified link from the baseline through the last sample.
/// A complete run sends identity, 17, 28, 17, 28. Any failed exchange stops
/// the sequence, so a late reply cannot satisfy a second query for the same ID.
pub fn observe<L: Link>(
    session: &mut Session<L>,
    mut record: impl FnMut(Evidence),
) -> Result<(), String> {
    if session.link.path() != Path::PodxtMidi
        || !session.allows(Operation::PodxtIdentity)
        || !session.allows(Operation::PodxtGlobalRead)
    {
        return Err("PODxt diagnostics require the PODxt MIDI link and identity and global-read permissions.".into());
    }

    for (window, budget) in [
        (Window::Baseline, BASELINE),
        (Window::Identity, WINDOW),
        (Window::Before(Global::CurrentChannel), GLOBAL_WINDOW),
        (Window::Before(Global::Edited), GLOBAL_WINDOW),
        (Window::OwnerObservation, ACTION_WINDOW),
        (Window::After(Global::CurrentChannel), GLOBAL_WINDOW),
        (Window::After(Global::Edited), GLOBAL_WINDOW),
    ] {
        let request = match window {
            Window::Identity => Some(PodxtRequest::Identity),
            Window::Before(global) | Window::After(global) => {
                Some(PodxtRequest::QueryGlobal(global))
            }
            Window::Baseline | Window::OwnerObservation => None,
        };
        record(Evidence::Start {
            window,
            at: session.link.elapsed(),
            budget,
        });
        let result = observe_window(session, window, request, budget, &mut record);
        let outcome = result.as_ref().copied().unwrap_or(Outcome::IoError);
        record(Evidence::End {
            window,
            at: session.link.elapsed(),
            outcome,
        });
        result?;
        if !matches!(
            outcome,
            Outcome::ObservationComplete | Outcome::Identity301 | Outcome::GlobalValue(_)
        ) {
            return Err(format!(
                "{window:?} ended with {outcome:?}. Stop and reconnect before another query."
            ));
        }
    }
    Ok(())
}

fn observe_window<L: Link>(
    session: &mut Session<L>,
    window: Window,
    request: Option<PodxtRequest>,
    budget: Duration,
    record: &mut impl FnMut(Evidence),
) -> Result<Outcome, String> {
    let start = if let Some(request) = request {
        session.send(request)?;
        let at = session.link.elapsed();
        record(Evidence::Sent {
            window,
            at,
            bytes: request.bytes(),
        });
        at
    } else {
        session.link.elapsed()
    };
    let end = start + budget;
    let mut reply = None;
    let mut ambiguous = false;
    let mut unexpected = false;
    let mut late = false;
    let orphans = session.assembler.orphans;
    while let Some(left) = remaining(session, end) {
        let events = session.poll(left.min(POLL))?;
        let at = session.link.elapsed();
        for event in events.into_iter().flatten() {
            let frame = classify(event, window);
            let candidate = match &frame {
                Frame::Identity {
                    decoded: Some(identity),
                    ..
                } if window == Window::Identity => Some(if check_live_identity(identity).is_ok() {
                    Outcome::Identity301
                } else {
                    Outcome::WrongIdentity
                }),
                Frame::Global {
                    value_for_query: Some(value),
                    ..
                } => Some(Outcome::GlobalValue(*value)),
                Frame::Identity { .. } | Frame::Global { .. } => {
                    unexpected = true;
                    None
                }
                _ => None,
            };
            if let Some(candidate) = candidate {
                late |= at > end;
                ambiguous |= reply.replace(candidate).is_some();
            }
            record(Evidence::Received { window, at, frame });
        }
    }
    Ok(
        if session.assembler.orphans != orphans || session.assembler.partial_sysex().is_some() {
            Outcome::IncompleteFraming
        } else if late {
            Outcome::LateReply
        } else if ambiguous {
            Outcome::AmbiguousReply
        } else if unexpected {
            Outcome::UnexpectedReply
        } else {
            reply.unwrap_or(if request.is_some() {
                Outcome::MissingReply
            } else {
                Outcome::ObservationComplete
            })
        },
    )
}

fn classify(event: Event, window: Window) -> Frame {
    if let Event::Short(bytes) = &event
        && let [status @ 0xc0..=0xcf, program] = bytes.as_slice()
    {
        return Frame::Program {
            status: *status,
            program: *program,
        };
    }
    if let Some((number, value)) = controller_notification(&event) {
        return Frame::Controller { number, value };
    }
    if let Event::Sysex(bytes) = event {
        if bytes.starts_with(&[0xf0, 0, 1, 0x0c, 3, 0x24]) {
            return Frame::Save {
                location: save_notification(&bytes),
                bytes,
            };
        }
        if matches!(bytes.as_slice(), [0xf0, 0x7e, _, 0x06, 0x02, ..]) {
            return Frame::Identity {
                decoded: Identity::parse(&bytes),
                bytes,
            };
        }
        if matches!(bytes.as_slice(), [0xf0, 0, 1, 0x0c, 3, 0x56 | 0x57, ..]) {
            let value_for_query = match window {
                Window::Before(global) | Window::After(global) => {
                    strict_global_value(&bytes, global)
                }
                _ => None,
            };
            return Frame::Global {
                bytes,
                value_for_query,
            };
        }
    }
    Frame::Other
}

#[cfg(test)]
mod tests;
