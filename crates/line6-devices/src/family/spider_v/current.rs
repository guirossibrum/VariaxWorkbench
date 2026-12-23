//! Parker librarian handshake and current-buffer read. See #708 for the port binding.

use super::{BufferedReply, IDENTITY_PATH, IdentityLink, ReadError, USB_ID};
use crate::{
    gate::{GatePolicy, Operation},
    session::{Path, Quiet, Request, Session},
};
use std::time::Duration;

const LIBRARIAN: [u8; 8] = [0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1];
const MAX_FRAGMENT: usize = 210;
const MAX_PAYLOAD: usize = 32_768;
const WAIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug)]
enum LibrarianRequest {
    Hello,
    Handshake,
    ReadCurrent,
}

impl Request for LibrarianRequest {
    fn path(self) -> Path {
        IDENTITY_PATH
    }

    fn operation(self) -> Operation {
        Operation::SpiderV30CurrentRead
    }

    fn bytes(self) -> Vec<u8> {
        let body: &[u8] = match self {
            Self::Hello => &[1, 0, 0, 0, 0, 0, 0, 0],
            Self::Handshake => &[5, 0, 0, 0, 0, 0, 0, 0],
            Self::ReadCurrent => &[0x0b, 0, 0, 0, 4, 0, 0, 0, 0xff, 0xff, 0xff, 0xff],
        };
        let mut frame = LIBRARIAN.to_vec();
        frame.extend([0, 0, 0, body.len() as u8 - 1]);
        for group in body.chunks(7) {
            let mut packed = [0; 8];
            for (index, &value) in group.iter().enumerate() {
                packed[0] |= (value >> 7) << (6 - index);
                packed[index + 1] = value & 0x7f;
            }
            frame.extend(packed);
        }
        frame.push(0xf7);
        frame
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadFailure {
    WrongAttachment,
    Stopped,
    Timeout,
    Disconnected,
    Transport(String),
    InvalidReply,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CurrentReply {
    pub status: i32,
    pub body: Vec<u8>,
}

/// Send the librarian hello on a verified normal-mode V30 attachment.
pub fn librarian_hello<L: IdentityLink>(
    link: &mut L,
    policy: &dyn GatePolicy,
    stopping: impl Fn() -> bool,
) -> Result<u32, ReadFailure> {
    exchange_word(link, policy, stopping, LibrarianRequest::Hello)
}

/// Send the librarian handshake after receiving the hello reply.
pub fn librarian_handshake<L: IdentityLink>(
    link: &mut L,
    policy: &dyn GatePolicy,
    stopping: impl Fn() -> bool,
) -> Result<u32, ReadFailure> {
    exchange_word(link, policy, stopping, LibrarianRequest::Handshake)
}

fn exchange_word<L: IdentityLink>(
    link: &mut L,
    policy: &dyn GatePolicy,
    stopping: impl Fn() -> bool,
    request: LibrarianRequest,
) -> Result<u32, ReadFailure> {
    let reply = exchange(link, policy, stopping, request)?;
    if !reply.body.is_empty() {
        return Err(ReadFailure::InvalidReply);
    }
    Ok(reply.status as u32)
}

/// Read the working buffer after receiving the librarian handshake reply.
pub fn read_current<L: IdentityLink>(
    link: &mut L,
    policy: &dyn GatePolicy,
    stopping: impl Fn() -> bool,
) -> Result<CurrentReply, ReadFailure> {
    exchange(link, policy, stopping, LibrarianRequest::ReadCurrent)
}

fn exchange<L: IdentityLink>(
    link: &mut L,
    policy: &dyn GatePolicy,
    stopping: impl Fn() -> bool,
    request: LibrarianRequest,
) -> Result<CurrentReply, ReadFailure> {
    if link.usb_id() != USB_ID {
        return Err(ReadFailure::WrongAttachment);
    }
    if stopping() {
        return Err(ReadFailure::Stopped);
    }
    let mut quiet = Quiet;
    let mut session = Session::new(link, policy, &mut quiet);
    session.log_packets = false;
    session.send(request).map_err(ReadFailure::Transport)?;

    let until = session.link.elapsed() + WAIT;
    let mut frame = [0; 256];
    let mut reply = Reply::default();
    while session.link.elapsed() < until {
        if stopping() {
            return Err(ReadFailure::Stopped);
        }
        match session.link.read_buffered(&mut frame) {
            Ok(BufferedReply::Received(count)) => {
                let bytes = frame.get(..count).ok_or(ReadFailure::InvalidReply)?;
                if let Some(reply) = reply.push(bytes)? {
                    return Ok(reply);
                }
            }
            Ok(BufferedReply::Empty | BufferedReply::Late) => session
                .link
                .pause(POLL.min(until.saturating_sub(session.link.elapsed()))),
            Err(ReadError::Disconnected) => return Err(ReadFailure::Disconnected),
            Err(ReadError::InvalidFrame(_)) => return Err(ReadFailure::InvalidReply),
            Err(ReadError::Transport(error)) => return Err(ReadFailure::Transport(error)),
        }
    }
    Err(ReadFailure::Timeout)
}

#[derive(Default)]
struct Reply {
    bytes: Vec<u8>,
    position: Option<(u8, u8)>,
}

impl Reply {
    fn push(&mut self, frame: &[u8]) -> Result<Option<CurrentReply>, ReadFailure> {
        if !frame.starts_with(&LIBRARIAN) {
            return Ok(None);
        }
        let [
            sequence @ 0..=127,
            fragment @ 0..=127,
            high @ 0..=15,
            low @ 0..=15,
            packed @ ..,
            0xf7,
        ] = &frame[LIBRARIAN.len()..]
        else {
            return Err(ReadFailure::InvalidReply);
        };
        let position = (*sequence, *fragment);
        let follows = match self.position {
            None => *fragment == 0,
            Some((prior, index)) => {
                (prior == *sequence && index.checked_add(1) == Some(*fragment))
                    || (prior.wrapping_add(1) & 0x7f == *sequence && *fragment == 0)
            }
        };
        let count = usize::from(*high) * 16 + usize::from(*low) + 1;
        if !follows
            || count > MAX_FRAGMENT
            || packed.len() != count.div_ceil(7) * 8
            || self.bytes.len() + count > 8 + MAX_PAYLOAD
            || packed.iter().any(|&byte| byte >= 128)
        {
            return Err(ReadFailure::InvalidReply);
        }
        self.position = Some(position);
        self.bytes.extend(
            packed
                .as_chunks::<8>()
                .0
                .iter()
                .flat_map(|group| {
                    group[1..]
                        .iter()
                        .enumerate()
                        .map(|(index, &value)| value | (((group[0] >> (6 - index)) & 1) << 7))
                })
                .take(count),
        );

        let Some((header, payload)) = self.bytes.split_at_checked(8) else {
            return Ok(None);
        };
        let kind = u32::from_le_bytes(header[..4].try_into().unwrap());
        let length = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        if kind != 1 || !(4..=MAX_PAYLOAD).contains(&length) || payload.len() > length {
            return Err(ReadFailure::InvalidReply);
        }
        if payload.len() < length {
            return Ok(None);
        }
        let status = i32::from_le_bytes(payload[..4].try_into().unwrap());
        Ok(Some(CurrentReply {
            status,
            body: payload[4..].to_vec(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_one_current_buffer_request_to_the_librarian() {
        assert_eq!(
            LibrarianRequest::ReadCurrent.bytes(),
            [
                0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 0, 0, 0, 11, 0, 0x0b, 0, 0, 0, 4, 0, 0, 0x3c, 0,
                0x7f, 0x7f, 0x7f, 0x7f, 0, 0, 0xf7,
            ]
        );
    }

    // Separate fragments carry an inner reply header and payload. The body
    // consists of synthetic bytes, including one that needs high-bit restore.
    const HEADER: &[u8] = &[
        0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 9, 0, 0, 7, 0, 1, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0xf7,
    ];
    const BODY: &[u8] = &[
        0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 9, 1, 0, 6, 4, 0, 0, 0, 0, 3, 0, 1, 0xf7,
    ];

    #[test]
    fn accepts_matching_fragments_and_rejects_gaps() {
        let mut reply = Reply::default();
        let mut unrelated = HEADER.to_vec();
        unrelated[7] = 0;
        assert_eq!(reply.push(&unrelated), Ok(None));
        assert_eq!(reply.push(HEADER), Ok(None));
        assert_eq!(
            reply.push(BODY),
            Ok(Some(CurrentReply {
                status: 0,
                body: vec![0x83, 0, 1]
            }))
        );

        let mut reply = Reply::default();
        assert_eq!(reply.push(BODY), Err(ReadFailure::InvalidReply));
    }
}
