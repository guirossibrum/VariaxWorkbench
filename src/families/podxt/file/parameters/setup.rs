use super::*;

const AMP: &[&str] = &[
    "AMP_MODEL",
    "DRIVE",
    "BASS",
    "MID",
    "TREBLE",
    "PRESENCE",
    "CHANVOL",
    "CAB_MODEL",
    "MIC_MODEL",
    "ROOM_LEVEL",
    "BYPASS_VOL",
    "EQ_FREQ1",
    "EQ_FREQ2",
    "EQ_FREQ3",
    "EQ_FREQ4",
    "EQ_FREQ5",
    "EQ_FREQ6",
    "EQ_GAIN1",
    "EQ_GAIN2",
    "EQ_GAIN3",
    "EQ_GAIN4",
    "EQ_GAIN5",
    "EQ_GAIN6",
];

const FX: &[&str] = &[
    "COMP_ENABLE",
    "COMP_THRESH",
    "COMP_GAIN",
    "GATE_ENABLE",
    "GATE_THRESH",
    "GATE_DECAY",
    "STOMP_ENABLE",
    "STOMP_MODEL",
    "STOMP_PARAM2",
    "STOMP_PARAM3",
    "STOMP_PARAM4",
    "MOD_ENABLE",
    "MOD_MIX",
    "MOD_MODEL",
    "MOD_NOTE",
    "MOD_PARAM2",
    "MOD_PARAM3",
    "MOD_PARAM4",
    "MOD_PARAM5",
    "MOD_PREPOST",
    "MOD_SPEED",
    "DELAY_ENABLE",
    "DELAY_MIX",
    "DELAY_MODEL",
    "DELAY_NOTE",
    "DELAY_PARAM2",
    "DELAY_PARAM3",
    "DELAY_PARAM4",
    "DELAY_PARAM5",
    "DELAY_PREPOST",
    "DELAY_TIME",
    "REVERB_DECAY",
    "REVERB_ENABLE",
    "REVERB_MIX",
    "REVERB_MODEL",
    "REVERB_PREPOST",
    "REVERB_PREDELAY",
    "REVERB_TONE",
];

impl PodTone {
    /// L6SharcToneEditor.OnSetCurrentPatch copies this subset through
    /// CopyParam and L6SharcToneParamMap.SetParam, without sending individual
    /// parameter changes or running the editor knob/default routines.
    pub(in crate::families::podxt) fn with_librarian_setup(
        &self,
        setup: &Self,
    ) -> Result<Self, ToneError> {
        let fields = match (self.container(), setup.container()) {
            (ContainerKind::L6pa, ContainerKind::L6as) => AMP,
            (ContainerKind::L6pa, ContainerKind::L6fs) => FX,
            _ => {
                return Err(ToneError::format(
                    "Select an Amp or FX setup and a current PODxt tone.",
                ));
            }
        };
        self.require_live_target()?;
        setup.require_live_target()?;
        self.editable_table_tone()?;
        setup.editable_table_tone()?;
        let table = pod_parameter_table();
        let mut applied = self.clone();
        let mut source = setup.clone();

        for key in fields {
            let row = table.parameter(key).expect("PODxt setup parameter");
            if source.table_model(&row.slots)?.is_none() {
                source.create_table_model(row)?;
            }
            if row.file_field != Some(FileField::Parameter) {
                let bits = source.read_table_bits(row, None)?.expect("setup model");
                applied.write_table_bits(row, None, bits)?;
                continue;
            }

            let id = row.parm.expect("setup PARM");
            let source_index = source.table_model(&row.slots)?.expect("setup model");
            let source_parameter = source.find_table_parm(source_index, id)?;
            let bits = source_parameter.map_or(0, |position| {
                match source.models[source_index].parameters[position] {
                    ModelParameter::Recorded {
                        value: ParameterValue::Int { bits } | ParameterValue::Float { bits },
                        ..
                    } => bits,
                    _ => unreachable!("PARM type checked"),
                }
            });
            let target = applied.table_model(&row.slots)?;
            let definition = if row.availability.as_deref() == Some("bass-only") {
                // PODxt Live has no wire fields or definitions for EQ bands 5 and 6.
                // The Sharc map still copies these PARM words in memory.
                None
            } else {
                wire::definition(row, target.map(|index| applied.models[index].model_id))
            };
            applied.write_table_bits_inner(row, definition, bits, true)?;
        }
        Ok(applied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amp_setup_copies_extra_eq_records_without_changing_the_device_encoding() {
        let bytes = [0; 160];
        let mut current = PodTone::from_podxt_payload(&bytes, ContainerKind::L6pa).unwrap();
        let mut setup = PodTone::from_podxt_payload(&bytes, ContainerKind::L6as).unwrap();
        let mut expected = Vec::new();
        for (key, word) in [
            ("EQ_FREQ5", 0.25f32),
            ("EQ_FREQ6", 0.75),
            ("EQ_GAIN5", 0.5),
            ("EQ_GAIN6", 0.125),
        ] {
            let row = pod_parameter_table().parameter(key).unwrap();
            let definition = wire::definition(row, None);
            if key == "EQ_FREQ5" {
                current.write_table_bits(row, definition, 0).unwrap();
            }
            setup
                .write_table_bits(row, definition, word.to_bits())
                .unwrap();
            expected.push((row, word.to_bits()));
        }
        let applied = current.with_librarian_setup(&setup).unwrap();
        for (row, bits) in expected {
            let index = applied.table_model(&row.slots).unwrap().unwrap();
            let id = row.parm.unwrap();
            let parameter = applied.find_table_parm(index, id).unwrap().unwrap();
            assert!(matches!(
                applied.models[index].parameters[parameter],
                ModelParameter::Recorded { value: ParameterValue::Int { bits: value }, .. } if value == bits
            ));
        }
        assert_eq!(
            applied.to_podxt_payload().unwrap(),
            current.to_podxt_payload().unwrap()
        );
    }
}
