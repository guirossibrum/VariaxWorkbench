//! The PODxt Live editor's wrapped Variax controls.
use super::{Link, Operation, Path, Request, Session};

const EDITOR_SEND_LOCKED: bool = true;

pub fn admission() -> Result<(), &'static str> {
    if EDITOR_SEND_LOCKED {
        Err("Linked Variax editor sends await the owner-run rig test (#392).")
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ElectricControl {
    Model,
    Tone,
}

impl ElectricControl {
    pub fn new(key: &str) -> Option<Self> {
        [Self::Model, Self::Tone]
            .into_iter()
            .find(|control| control.key() == key)
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Model => "VARIAX_FAMILY_0_MODEL",
            Self::Tone => "VARIAX_FAMILY_0_PARAM1",
        }
    }

    pub const fn maximum(self) -> u8 {
        match self {
            Self::Model => 110,
            Self::Tone => 127,
        }
    }

    fn cc(self) -> u8 {
        match self {
            Self::Model => 120,
            Self::Tone => 121,
        }
    }
}

// Line 6 Edit 3.06 L6SharcToneMIDITranscoder.WrapVariaxMessage.
pub(super) fn wrapped_electric_control(control: ElectricControl, value: u8) -> Vec<u8> {
    vec![
        0xf0,
        0,
        1,
        0x0c,
        3,
        super::live_read::WRAPPED_CONTROLLER,
        0,
        control.cc(),
        value,
        0xf7,
    ]
}

#[derive(Clone, Copy, Debug)]
struct EditorControl(ElectricControl, u8);

impl Request for EditorControl {
    fn bytes(self) -> Vec<u8> {
        wrapped_electric_control(self.0, self.1)
    }

    fn path(self) -> Path {
        Path::PodxtMidi
    }

    fn operation(self) -> Operation {
        Operation::PodxtEditBufferWrite
    }
}

/// Send an electric editor gesture on the caller's identified PODxt Live
/// session. The editor owns the attachment and checked release.
pub fn send<L: Link>(
    session: &mut Session<L>,
    control: ElectricControl,
    value: u8,
) -> Result<(), String> {
    admission()?;
    send_control(session, control, value)
}

fn send_control<L: Link>(
    session: &mut Session<L>,
    control: ElectricControl,
    value: u8,
) -> Result<(), String> {
    if !session.allows(Operation::PodxtKeepEditBufferChanges) {
        return Err("Keeping PODxt edit-buffer changes is closed.".into());
    }
    if value > control.maximum() {
        return Err("Value is outside the linked Variax control domain.".into());
    }
    session.send(EditorControl(control, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{
        Quiet,
        testing::{AllowAll, Fake},
    };

    #[test]
    fn model_and_tone_use_only_the_original_wrapped_frames() {
        let script = vec![
            (vec![0xf0, 0, 1, 0x0c, 3, 0x10, 0, 120, 15, 0xf7], vec![]),
            (vec![0xf0, 0, 1, 0x0c, 3, 0x10, 0, 121, 92, 0xf7], vec![]),
        ];
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut quiet,
        );
        send_control(&mut session, ElectricControl::Model, 15).unwrap();
        send_control(&mut session, ElectricControl::Tone, 92).unwrap();
        session.link.assert_finished();
    }

    #[test]
    fn closed_switch_and_out_of_domain_values_send_nothing() {
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![]),
            &AllowAll,
            &mut quiet,
        );
        assert!(
            send(&mut session, ElectricControl::Model, 15)
                .unwrap_err()
                .contains("#392")
        );
        assert!(send_control(&mut session, ElectricControl::Model, 111).is_err());
        assert!(send_control(&mut session, ElectricControl::Tone, 128).is_err());
        session.link.assert_finished();
    }
}
