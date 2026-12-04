//! Direct gestures from Line 6 Edit's editor and MIDI transcoder.
use super::super::*;

// Switch path: PODxt Live direct editor controls
// Open for the first owner run of the ordinary editor (#410 decision 1).
const DIRECT_EDIT_LOCKED: bool = false;

pub fn admission() -> Result<(), &'static str> {
    if DIRECT_EDIT_LOCKED {
        Err("Direct PODxt editing awaits its owner-run rig test (#391).")
    } else {
        Ok(())
    }
}

/// The editor also has several Bass Pack parameters which are absent from
/// the checked live-edit probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Control(LiveControl),
    DelayCrossover,
    DiToModel,
    DiDelay,
}

impl Parameter {
    pub fn from_cc(cc: u8) -> Option<Self> {
        match cc {
            45 => Some(Self::DelayCrossover),
            48 => Some(Self::DiToModel),
            49 => Some(Self::DiDelay),
            _ => Control::ALL
                .into_iter()
                .map(LiveControl::Basic)
                .chain(Setting::ALL.into_iter().map(LiveControl::Additional))
                .find(|control| control.cc() == cc)
                .map(Self::Control),
        }
    }

    pub fn cc(self) -> u8 {
        match self {
            Self::Control(control) => control.cc(),
            Self::DelayCrossover => 45,
            Self::DiToModel => 48,
            Self::DiDelay => 49,
        }
    }

    fn merges(self) -> bool {
        matches!(
            self,
            Self::Control(LiveControl::Additional(
                Setting::AmpModel
                    | Setting::StompModel
                    | Setting::ModModel
                    | Setting::DelayModel
                    | Setting::ReverbModel
                    | Setting::WahModel
            ))
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub parameter: Parameter,
    pub value: u16,
}

impl Change {
    fn validate(self, packs: Packs) -> Result<(), String> {
        match self.parameter {
            Parameter::Control(LiveControl::Additional(Setting::TweakParam))
                if self.value <= 20 =>
            {
                Ok(())
            }
            Parameter::Control(LiveControl::Additional(setting))
                if setting.valid_target(self.value) =>
            {
                setting.check_model(self.value, packs, "requested")
            }
            Parameter::Control(LiveControl::Additional(_)) => {
                Err("The value is outside the PODxt editor domain.".into())
            }
            _ if self.value <= 127 => Ok(()),
            _ => Err("The value is outside the seven-bit PODxt editor domain.".into()),
        }
    }

    fn requests(self, load_amp_defaults: bool) -> impl Iterator<Item = PodxtRequest> {
        let cc = self.parameter.cc();
        let low_cc = match self.parameter {
            Parameter::Control(control) => control.low_cc(),
            _ => None,
        };
        let high = if low_cc.is_some() {
            self.value >> 7
        } else {
            self.value
        };
        let high_cc = if cc == 12 && load_amp_defaults {
            11
        } else {
            cc
        };
        let request = |cc, value| PodxtRequest::SetAdditional(SettingMessage { cc, value });
        let high_request = match self.parameter {
            Parameter::Control(LiveControl::Basic(control)) => {
                PodxtRequest::Set(control, Value(high as u8))
            }
            _ => request(high_cc, high as u8),
        };
        [high_request]
            .into_iter()
            .chain(low_cc.map(|cc| request(cc, (self.value & 127) as u8)))
    }
}

#[derive(Clone, Copy)]
pub enum Gesture<'a> {
    /// All changes from a single event, in the editor's order. An EQ graph
    /// drag sends frequency and gain together. Other controls send one value.
    Parameters(&'a [Change]),
    /// EQ Reset updates the local model and sends one complete edit buffer.
    ResetEq(&'a TonePayload),
}

/// Dispatch against an already identified PODxt Live session. The caller
/// owns the link and provides its current pack snapshot and outstanding-read
/// state. A read is issued only for a model change the original merges.
pub fn send<L: Link>(
    session: &mut Session<L>,
    gesture: Gesture<'_>,
    packs: Packs,
    load_amp_defaults: bool,
    outstanding: &mut bool,
) -> Result<Option<EditBuffer>, String> {
    admission()?;
    if *outstanding {
        return Err("An earlier PODxt edit-buffer reply is still pending.".into());
    }
    if !session.allows(Operation::PodxtKeepEditBufferChanges) {
        return Err("Keeping PODxt edit-buffer changes is closed.".into());
    }

    match gesture {
        Gesture::ResetEq(payload) => {
            session.send(transfer::EditFrame::live(payload))?;
        }
        Gesture::Parameters(changes) => {
            let merge = changes.iter().any(|change| change.parameter.merges());
            if merge && !session.allows(Operation::PodxtRead) {
                return Err("PODxt edit-buffer merge is closed.".into());
            }
            for change in changes {
                change.validate(packs)?;
            }
            for change in changes {
                for message in change.requests(load_amp_defaults) {
                    session.send(message)?;
                }
            }
            if merge {
                session.require_expected_sysex();
                *outstanding = true;
                let tone = read_edit_buffer(session)?;
                *outstanding = false;
                TonePayload::from_dump(&tone)?;
                return Ok(Some(tone));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{
        Quiet,
        testing::{AllowAll, Fake},
    };

    fn change(cc: u8, value: u16) -> Change {
        Change {
            parameter: Parameter::from_cc(cc).unwrap(),
            value,
        }
    }

    fn cc(number: u8, value: u8) -> (Vec<u8>, Vec<Vec<u8>>) {
        (vec![0xb0, number, value], vec![])
    }

    #[test]
    fn tempo_note_and_manual_time_send_only_their_encoder_messages() {
        let script = [cc(89, 9), cc(90, 48), cc(31, 4), cc(30, 32), cc(62, 1)];
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script.into()),
            &AllowAll,
            &mut quiet,
        );
        for change in [change(89, 1200), change(31, 4), change(30, 4097)] {
            assert!(
                send(
                    &mut session,
                    Gesture::Parameters(&[change]),
                    Packs(0),
                    true,
                    &mut false,
                )
                .unwrap()
                .is_none()
            );
        }
        session.link.assert_finished();
    }

    #[test]
    fn amp_modes_merge_once_and_cab_and_mic_keep_separate_ordinals() {
        let payload = TonePayload::from_bytes([0; 160]).unwrap();
        let merge = (
            PodxtRequest::EditBuffer.bytes(),
            vec![transfer::EditFrame::live(&payload).bytes()],
        );
        let script = [
            cc(11, 22),
            merge.clone(),
            cc(12, 22),
            merge,
            cc(71, 0),
            cc(70, 3),
        ];
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script.into()),
            &AllowAll,
            &mut quiet,
        );
        for (change, defaults, read) in [
            (change(12, 22), true, true),
            (change(12, 22), false, true),
            (change(71, 0), true, false),
            (change(70, 3), true, false),
        ] {
            let response = send(
                &mut session,
                Gesture::Parameters(&[change]),
                Packs(0),
                defaults,
                &mut false,
            )
            .unwrap();
            assert_eq!(response.as_ref() == Some(&payload.edit_dump()), read);
        }
        session.link.assert_finished();
    }

    #[test]
    fn eq_drag_sends_frequency_then_gain_and_reset_sends_one_whole_buffer() {
        let payload = TonePayload::from_bytes([0; 160]).unwrap();
        let script = [
            cc(42, 32),
            cc(116, 89),
            (transfer::EditFrame::live(&payload).bytes(), vec![]),
        ];
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script.into()),
            &AllowAll,
            &mut quiet,
        );
        send(
            &mut session,
            Gesture::Parameters(&[change(42, 32), change(116, 89)]),
            Packs(0),
            true,
            &mut false,
        )
        .unwrap();
        send(
            &mut session,
            Gesture::ResetEq(&payload),
            Packs(0),
            true,
            &mut false,
        )
        .unwrap();
        session.link.assert_finished();
    }
    #[test]
    fn public_dispatch_still_requires_permission_to_keep_edit_buffer_changes() {
        struct NoKeep;
        impl crate::gate::GatePolicy for NoKeep {
            fn allows(&self, operation: Operation) -> bool {
                operation != Operation::PodxtKeepEditBufferChanges
            }
        }

        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![]),
            &NoKeep,
            &mut quiet,
        );
        let result = send(
            &mut session,
            Gesture::Parameters(&[change(13, 32)]),
            Packs(0),
            true,
            &mut false,
        );
        assert_eq!(
            result.unwrap_err(),
            "Keeping PODxt edit-buffer changes is closed."
        );
        session.link.assert_finished();
    }
}
