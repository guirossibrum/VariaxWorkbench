//! Workbench HD Pitch FX controls, restricted to synthetic exchanges.

use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};

/// Presentation of the two-band pitch control. Values outside a band are
/// clamped only for display; constructing this value never edits the preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PitchDisplay {
    pub octave: bool,
    pub cents: i32,
}

pub fn pitch_display(value: f32) -> PitchDisplay {
    let octave = value >= 11.0;
    let start = if octave { 11.0 } else { -1.0 };
    let top = if octave { 0 } else { 100 };
    let mapped = ((value - start) * 100.0 + 0.5).trunc().clamp(0.0, 200.0) as i32;
    let cents = (mapped - 100).clamp(-100, top);
    PitchDisplay { octave, cents }
}

fn cents_value(octave: bool, cents: i32) -> f32 {
    if octave {
        12.0 + cents as f32 / 100.0
    } else {
        cents as f32 / 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PitchFxAction {
    Octave { string: usize, enabled: bool },
    Cents { string: usize, cents: i32 },
    Mix { string: usize, percent: i32 },
    CentsLock(bool),
    MixLock(bool),
    Preset { pitch: [f32; 6], mix: [f32; 6] },
}

/// Logical synthetic messages, with full six-string contents and no native transport.
#[derive(Clone, Debug, PartialEq)]
pub enum SyntheticSend {
    Pitch([f32; 6]),
    Mix([f32; 6]),
}

#[derive(Clone, Debug)]
pub struct PitchFx {
    pitch: [f32; 6],
    mix: [f32; 6],
    cents_lock: bool,
    mix_lock: bool,
    sends: Vec<SyntheticSend>,
}

impl PitchFx {
    pub fn record_start(input: WidgetInput, operation: &Operation) {
        operation.workbench_hd_editor(
            input,
            WorkbenchHdIntent::StartHdPitchSimulation,
            Disposition::Applied,
        );
    }

    pub fn new(pitch: [f32; 6], mix: [f32; 6]) -> Result<Self, &'static str> {
        if pitch.iter().chain(mix.iter()).any(|x| !x.is_finite()) {
            return Err("synthetic Pitch FX values must be finite");
        }
        Ok(Self {
            pitch,
            mix,
            cents_lock: false,
            mix_lock: false,
            sends: Vec::new(),
        })
    }
    pub fn pitch(&self) -> &[f32; 6] {
        &self.pitch
    }
    pub fn mix(&self) -> &[f32; 6] {
        &self.mix
    }
    pub fn cents_lock(&self) -> bool {
        self.cents_lock
    }
    pub fn mix_lock(&self) -> bool {
        self.mix_lock
    }
    pub fn sends(&self) -> &[SyntheticSend] {
        &self.sends
    }
    pub fn mix_percent(&self, string: usize) -> i32 {
        (self.mix[string] * 100.0 + 0.5).trunc().clamp(0.0, 100.0) as i32
    }
    pub fn apply(
        &mut self,
        action: PitchFxAction,
        input: WidgetInput,
        operation: &Operation,
    ) -> Result<(), &'static str> {
        let result = self.apply_inner(action);
        let intent = match action {
            PitchFxAction::Octave { string, .. } => WorkbenchHdIntent::HdPitchOctave { string },
            PitchFxAction::Cents { string, .. } => WorkbenchHdIntent::HdPitchCents { string },
            PitchFxAction::Mix { string, .. } => WorkbenchHdIntent::HdPitchMix { string },
            PitchFxAction::CentsLock(_) => WorkbenchHdIntent::HdPitchCentsLock,
            PitchFxAction::MixLock(_) => WorkbenchHdIntent::HdPitchMixLock,
            PitchFxAction::Preset { .. } => WorkbenchHdIntent::HdPitchPreset,
        };
        operation.workbench_hd_editor(
            input,
            intent,
            if result.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
        result
    }
    fn apply_inner(&mut self, action: PitchFxAction) -> Result<(), &'static str> {
        match action {
            PitchFxAction::CentsLock(value) => self.cents_lock = value,
            PitchFxAction::MixLock(value) => self.mix_lock = value,
            PitchFxAction::Octave { string, enabled } => {
                let old = *self.pitch.get(string).ok_or("invalid string")?;
                let view = pitch_display(old);
                if view.octave != enabled {
                    self.pitch[string] = if enabled {
                        (old.clamp(-1.0, 1.0) + 12.0).clamp(11.0, 12.0)
                    } else {
                        old.clamp(11.0, 12.0) - 12.0
                    };
                    self.sends.push(SyntheticSend::Pitch(self.pitch));
                }
            }
            PitchFxAction::Cents { string, cents } => {
                let old = *self.pitch.get(string).ok_or("invalid string")?;
                let selected = pitch_display(old);
                if !(-100..=if selected.octave { 0 } else { 100 }).contains(&cents) {
                    return Err("cents outside field range");
                }
                let delta = cents - selected.cents;
                let mut next = self.pitch;
                for (i, value) in next.iter_mut().enumerate() {
                    if i == string || self.cents_lock {
                        let view = pitch_display(self.pitch[i]);
                        let target = if i == string {
                            cents
                        } else {
                            view.cents + delta
                        };
                        if !(-100..=if view.octave { 0 } else { 100 }).contains(&target) {
                            return Err("cents lock would exceed a field range");
                        }
                        *value = cents_value(view.octave, target);
                    }
                }
                self.pitch = next;
                self.sends.push(SyntheticSend::Pitch(self.pitch));
            }
            PitchFxAction::Mix { string, percent } => {
                if string >= 6 {
                    return Err("invalid string");
                }
                if !(0..=100).contains(&percent) {
                    return Err("mix outside field range");
                }
                let delta = percent - self.mix_percent(string);
                let mut next = self.mix;
                for (i, value) in next.iter_mut().enumerate() {
                    if i == string || self.mix_lock {
                        let target = if i == string {
                            percent
                        } else {
                            self.mix_percent(i) + delta
                        };
                        if !(0..=100).contains(&target) {
                            return Err("mix lock would exceed a field range");
                        }
                        *value = target as f32 / 100.0;
                    }
                }
                self.mix = next;
                self.sends.push(SyntheticSend::Mix(self.mix));
            }
            PitchFxAction::Preset { pitch, mix } => {
                if pitch.iter().chain(mix.iter()).any(|x| !x.is_finite()) {
                    return Err("synthetic Pitch FX values must be finite");
                }
                self.pitch = pitch;
                self.mix = mix;
                self.sends.push(SyntheticSend::Pitch(pitch));
                self.sends.push(SyntheticSend::Mix(mix));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::Endpoint;

    fn apply(model: &mut PitchFx, action: PitchFxAction) -> Result<(), &'static str> {
        model.apply(
            action,
            WidgetInput::Other,
            &Operation::begin(Endpoint::WorkbenchHd),
        )
    }

    #[test]
    fn all_sixteen_trace_examples_display_without_mutating_and_commit_the_shown_value() {
        let examples = [
            (0.0, false, 0, 0.0),
            (0.20, false, 20, 0.20),
            (0.25, false, 25, 0.25),
            (-0.50, false, -50, -0.50),
            (0.004, false, 0, 0.0),
            (0.005, false, 1, 0.01),
            (-0.005, false, 0, 0.0),
            (-0.006, false, -1, -0.01),
            (1.0, false, 100, 1.0),
            (11.0, true, -100, 11.0),
            (11.5, true, -50, 11.5),
            (11.6, true, -40, 11.6),
            (12.0, true, 0, 12.0),
            (10.99, false, 100, 1.0),
            (-11.2, false, -100, -1.0),
            (12.2, true, 0, 12.0),
        ];
        for (original, octave, cents, committed) in examples {
            let mut model = PitchFx::new([original; 6], [0.0; 6]).unwrap();
            assert_eq!(
                pitch_display(original),
                PitchDisplay { octave, cents },
                "{original}"
            );
            assert_eq!(model.pitch()[0].to_bits(), original.to_bits());
            apply(&mut model, PitchFxAction::Cents { string: 0, cents }).unwrap();
            assert!((model.pitch()[0] - committed).abs() < 0.00001, "{original}");
        }
    }

    #[test]
    fn toggle_locks_and_send_order() {
        let mut m = PitchFx::new([0.2, -0.2, 11.8, 0.0, 0.0, 0.0], [0.5; 6]).unwrap();
        apply(
            &mut m,
            PitchFxAction::Octave {
                string: 0,
                enabled: true,
            },
        )
        .unwrap();
        apply(
            &mut m,
            PitchFxAction::Octave {
                string: 1,
                enabled: true,
            },
        )
        .unwrap();
        apply(
            &mut m,
            PitchFxAction::Octave {
                string: 2,
                enabled: false,
            },
        )
        .unwrap();
        assert_eq!(pitch_display(m.pitch()[0]).cents, 0);
        assert_eq!(pitch_display(m.pitch()[1]).cents, -20);
        assert_eq!(pitch_display(m.pitch()[2]).cents, -20);
        apply(&mut m, PitchFxAction::CentsLock(true)).unwrap();
        let before = *m.pitch();
        let sends = m.sends().len();
        assert!(
            apply(
                &mut m,
                PitchFxAction::Cents {
                    string: 2,
                    cents: 10
                }
            )
            .is_err()
        );
        assert_eq!(*m.pitch(), before);
        assert_eq!(m.sends().len(), sends);
        apply(&mut m, PitchFxAction::MixLock(true)).unwrap();
        apply(
            &mut m,
            PitchFxAction::Mix {
                string: 0,
                percent: 80,
            },
        )
        .unwrap();
        assert!(m.mix().iter().all(|x| (*x - 0.8).abs() < 0.00001));
        assert!(matches!(m.sends().last(), Some(SyntheticSend::Mix(_))));
        apply(
            &mut m,
            PitchFxAction::Preset {
                pitch: [0.0; 6],
                mix: [0.0; 6],
            },
        )
        .unwrap();
        assert!(matches!(
            &m.sends()[m.sends().len() - 2..],
            [SyntheticSend::Pitch(_), SyntheticSend::Mix(_)]
        ));
    }
}
