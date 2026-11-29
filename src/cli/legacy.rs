use std::{ffi::OsString, fs, io::Read, path::Path};
use variax_workbench::cli_actions::LegacyCommand;
use variax_workbench::cli_output::CommandError;
use variax_workbench::preset::PresetFile;
use variax_workbench::{PODXT_ROUTING_ENABLE, PresetMetadata, metadata_requests, midi_enable};
use variax_workbench::{output, outputln};

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn read_preset(path: &str) -> Result<PresetFile, String> {
    PresetFile::parse(fs::read(path).map_err(|e| format!("{path}: {e}"))?)
}

fn write_new(path: &str, bytes: &[u8]) -> Result<(), String> {
    variax_workbench::document::save_new(Path::new(path), bytes)
}

pub(super) fn parse_id(value: &str) -> Result<u32, String> {
    u32::from_str_radix(value.strip_prefix("0x").unwrap_or(value), 16)
        .map_err(|_| format!("invalid hexadecimal ID: {value}"))
}

const READ_CURRENT_REDIRECT: &str = "The top-level read-current command is retired.\n\
     To view current guitar settings, use 'variax-workbench device read-current variax --yes'.\n\
     To save a new .vwm file, use 'variax-workbench device download variax --edit-buffer --output FILE --yes'.";

pub(super) fn run(command: Option<LegacyCommand>, args: Vec<OsString>) -> Result<(), CommandError> {
    if command == Some(LegacyCommand::ReadCurrent) {
        if args
            .iter()
            .skip(1)
            .any(|arg| arg == "-h" || arg.as_encoded_bytes().starts_with(b"--"))
        {
            outputln!(
                "Usage: variax-workbench {}\n{READ_CURRENT_REDIRECT}",
                LegacyCommand::ReadCurrent.spec().usage()
            )?;
            return Ok(());
        }
        return Err(CommandError::refused(READ_CURRENT_REDIRECT));
    }
    let args: Vec<_> = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| CommandError::usage("Arguments must be valid Unicode."))
        })
        .collect::<Result<_, _>>()?;
    match command {
        Some(LegacyCommand::MathProfile) if args.len() == 1 => {
            outputln!("{}", variax_workbench::math::PROFILE)?;
        }
        Some(LegacyCommand::AudioCapabilities) if args.len() == 1 => {
            variax_workbench::rig::audio::Registry::frozen()?
                .write_tsv(std::io::stdout().lock())
                .map_err(CommandError::stdout)?;
        }
        Some(LegacyCommand::AudioRouteDeclarations) if args.len() == 1 => {
            variax_workbench::rig::audio::write_declaration_tsv(std::io::stdout().lock())
                .map_err(CommandError::stdout)?;
        }
        Some(LegacyCommand::Preview) if args.len() == 1 => {
            outputln!("Offline byte preview; no device opened. Live access is locked.")?;
            outputln!("PODxt routing enable: {}", hex(&PODXT_ROUTING_ENABLE))?;
            outputln!("Variax MIDI enable:   {}", hex(&midi_enable()))?;
            for (i, request) in metadata_requests().iter().enumerate() {
                outputln!("Metadata block {}:    {}", i + 1, hex(request))?;
            }
        }
        Some(LegacyCommand::Decode) if args.len() == 3 => {
            let first = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let second = fs::read(&args[2]).map_err(|e| format!("{}: {e}", args[2]))?;
            outputln!("{:#?}", PresetMetadata::from_replies(&first, &second)?)?;
        }
        Some(LegacyCommand::RenderPreset) if matches!(args.len(), 4 | 5) => {
            let preset = read_preset(&args[1])?;
            let parameters = variax_workbench::host::HostParameters::from_preset(&preset)?;
            let settings = parameters.map(variax_workbench::host::HostOptions {
                muted: if args.len() == 5 {
                    match args[4].as_str() {
                        "muted" => true,
                        _ => return Err("optional mode must be muted".into()),
                    }
                } else {
                    false
                },
                ..Default::default()
            })?;
            let library = variax_workbench::host::ModelLibrary::load_manifest(
                std::path::Path::new(&args[2]),
            )?;
            let generated =
                variax_workbench::host::HostEngine::new(&library).generate(&settings)?;
            let output = parameters.finish(preset.name(), &settings, generated.packed());
            write_new(&args[3], &output)?;
        }
        Some(LegacyCommand::HostGenerateBatch) if args.len() == 4 => {
            let raw = fs::read(&args[1]).map_err(|e| e.to_string())?;
            if raw.is_empty() || !raw.len().is_multiple_of(192) || raw.len() > 192 * 4096 {
                return Err("expected 1..4096 complete 192-byte native input records".into());
            }
            let library = variax_workbench::host::ModelLibrary::load_manifest(
                std::path::Path::new(&args[2]),
            )?;
            let mut engine = variax_workbench::host::HostEngine::new(&library);
            let mut packed = Vec::new();
            for (i, native) in raw.as_chunks::<192>().0.iter().enumerate() {
                let output = engine
                    .generate(&variax_workbench::host::WorkbenchSettings {
                        native: *native,
                        block_mask: u32::MAX,
                    })
                    .map_err(|e| format!("host record {i}: {e}"))?;
                packed.extend_from_slice(&output.packed());
            }
            write_new(&args[3], &packed)?;
        }
        Some(LegacyCommand::HostGenerate) if args.len() == 4 => {
            let raw = fs::read(&args[1]).map_err(|e| e.to_string())?;
            let native = raw
                .try_into()
                .map_err(|_| "expected exactly 192 native input bytes")?;
            let library = variax_workbench::host::ModelLibrary::load_manifest(
                std::path::Path::new(&args[2]),
            )?;
            let output = variax_workbench::host::HostEngine::new(&library).generate(
                &variax_workbench::host::WorkbenchSettings {
                    native,
                    block_mask: u32::MAX,
                },
            )?;
            write_new(&args[3], &output.packed())?;
        }
        Some(LegacyCommand::Inspect) if args.len() == 2 => {
            output!("{}", read_preset(&args[1])?.summary())?;
        }
        Some(LegacyCommand::InspectWorkbenchAsset) if args.len() == 2 => {
            let file = fs::File::open(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let mut bytes = Vec::new();
            file.take((variax_workbench::workbench_asset::MAX_ASSET_FILE_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("{}: {e}", args[1]))?;
            let inspection =
                variax_workbench::workbench_asset::WorkbenchAssetInspection::parse(&bytes)
                    .map_err(|e| format!("{}: {e}", args[1]))?;
            output!("{}", inspection.summary())?;
        }
        Some(
            command @ (LegacyCommand::DspBlock
            | LegacyCommand::DspFilterBlock
            | LegacyCommand::DspResonanceBlock
            | LegacyCommand::DspEqBlock),
        ) if args.len() == 4 => {
            let mut seed = u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?;
            let mut patch = variax_workbench::dsp::NativePatch::default();
            for word in &mut patch.words {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *word = seed;
            }
            let bytes = fs::read(&args[3]).map_err(|e| e.to_string())?;
            if command == LegacyCommand::DspBlock {
                variax_workbench::dsp::write_simple_analysis(&mut patch, &args[2], &bytes)?;
            } else if command == LegacyCommand::DspFilterBlock {
                variax_workbench::dsp::write_filter_analysis(&mut patch, &args[2], &bytes)?;
            } else if command == LegacyCommand::DspResonanceBlock {
                variax_workbench::dsp::write_resonance_analysis(&mut patch, &args[2], &bytes)?;
            } else {
                variax_workbench::dsp::write_eq_analysis(&mut patch, &args[2], &bytes)?;
            }
            outputln!(
                "{}",
                patch
                    .words
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::DspBodyVariant) if args.len() == 4 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let index = args[2].parse::<usize>().map_err(|e| e.to_string())?;
            let variant = body
                .variants
                .get(index)
                .ok_or("body variant index exceeds five")?;
            let patch = variax_workbench::dsp::NativePatch::from_body_variant(
                variant,
                variax_workbench::dsp::LEGACY_SAMPLE_RATE,
                Default::default(),
            )?;
            write_new(
                &args[3],
                &patch
                    .words
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<_>>(),
            )?;
        }
        Some(LegacyCommand::DspEqualizer) if args.len() == 7 => {
            let values = args[1..]
                .iter()
                .map(|v| u32::from_str_radix(v, 16))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let p = variax_workbench::dsp::EqParameters {
                kind: values[0],
                frequency: f32::from_bits(values[1]),
                q: f32::from_bits(values[2]),
                gain_db: f32::from_bits(values[3]),
                mix: f32::from_bits(values[4]),
            };
            let c = variax_workbench::dsp::equalizer_coefficients(p, f32::from_bits(values[5]))?;
            outputln!(
                "{}",
                c.iter()
                    .map(|v| format!("{:08x}", v.to_bits()))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::DspBiquad) if args.len() == 5 => {
            let values = args[1..]
                .iter()
                .map(|v| u32::from_str_radix(v, 16))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let output = variax_workbench::dsp::biquad_coefficients(
                values[0],
                f32::from_bits(values[1]),
                f32::from_bits(values[2]),
                f32::from_bits(values[3]),
            )?;
            outputln!(
                "{}",
                output
                    .iter()
                    .map(|v| format!("{:08x}", v.to_bits()))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::DspResponse) if args.len() == 3 => {
            let mut seed = u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?;
            let (response, controls) = variax_workbench::dsp::response_from_analysis(
                &fs::read(&args[2]).map_err(|e| e.to_string())?,
            )?;
            let mut patch = variax_workbench::dsp::NativePatch::default();
            for word in &mut patch.words {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *word = seed;
            }
            patch.write_pickup_response(&response, controls)?;
            outputln!(
                "{}",
                patch
                    .words
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::DspGeometry) if args.len() == 3 => {
            let mut seed = u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?;
            let input = variax_workbench::pickup::GeometryInput::parse(
                &fs::read(&args[2]).map_err(|e| e.to_string())?,
            )?;
            let mut patch = variax_workbench::dsp::NativePatch::default();
            for word in &mut patch.words {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *word = seed;
            }
            patch.write_pickup_geometry(&input.project()?)?;
            outputln!(
                "{}",
                patch
                    .words
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(command @ (LegacyCommand::DspScalar | LegacyCommand::DspCoefficient))
            if args.len() >= 3 =>
        {
            let mut seed = u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?;
            let mut patch = variax_workbench::dsp::NativePatch::default();
            for word in &mut patch.words {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *word = seed;
            }
            let values = args[3..]
                .iter()
                .map(|v| u32::from_str_radix(v, 16))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            if command == LegacyCommand::DspScalar {
                patch.apply_scalar(&args[2], &values)?;
            } else {
                patch.apply_coefficient(&args[2], &values)?;
            }
            outputln!(
                "{}",
                patch
                    .words
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::VxFloat) if args.len() == 2 => {
            let bits = u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?;
            let result = variax_workbench::dsp::vx_float_words(f32::from_bits(bits));
            outputln!("{:08x} {:08x}", result[0], result[1])?;
        }
        Some(LegacyCommand::PickupLevels) if args.len() == 9 => {
            use variax_workbench::pickup::{BalancedLevels, PickupLevel};
            let value = |i: usize| -> Result<f32, String> {
                Ok(f32::from_bits(
                    u32::from_str_radix(&args[i], 16).map_err(|e| e.to_string())?,
                ))
            };
            let offset = |i: usize| -> Result<Option<f32>, String> {
                if args[i] == "none" {
                    Ok(None)
                } else {
                    Ok(Some(value(i)?))
                }
            };
            let swap = match args[8].as_str() {
                "0" => false,
                "1" => true,
                _ => return Err("swap must be 0 or 1".into()),
            };
            let r = BalancedLevels::electric(
                PickupLevel {
                    model_offset_db: offset(1)?,
                    level_db: value(3)?,
                },
                PickupLevel {
                    model_offset_db: offset(2)?,
                    level_db: value(4)?,
                },
                offset(5)?,
                value(6)?,
                value(7)?,
                swap,
            )?;
            outputln!(
                "{:08x} {:08x} {:08x}",
                r.pickup_db[0].to_bits(),
                r.pickup_db[1].to_bits(),
                r.trim_db.to_bits()
            )?;
        }
        Some(LegacyCommand::PickupPlace) if args.len() == 7 => {
            let pickup = variax_workbench::models::PickupDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[2]).map_err(|e| e.to_string())?,
            )?;
            let f = |i: usize| -> Result<f32, String> {
                Ok(f32::from_bits(
                    u32::from_str_radix(&args[i], 16).map_err(|e| e.to_string())?,
                ))
            };
            let phase = match args[5].as_str() {
                "0" => false,
                "1" => true,
                _ => return Err("phase must be 0 or 1".into()),
            };
            let single = match args[6].as_str() {
                "0" => false,
                "1" => true,
                _ => return Err("single must be 0 or 1".into()),
            };
            let position = f(3)?;
            let offsets = body.pole_offsets_at(body.normalized_pickup_position(position)?)?;
            let placed = pickup.place_coils(offsets, position, f(4)?, phase, single)?;
            let mut words = vec![placed.positions.len() as u32];
            for coil in placed.positions {
                words.extend(coil.map(f32::to_bits));
                words.extend([u32::from(placed.reverse_phase); 6]);
            }
            outputln!(
                "{}",
                words
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::PickupProject) if args.len() == 2 => {
            let input = variax_workbench::pickup::GeometryInput::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let projection = input.project()?;
            outputln!(
                "{}",
                projection
                    .words()
                    .iter()
                    .map(|v| format!("{v:08x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::BodyPoleOffsets) if args.len() == 3 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let position =
                f32::from_bits(u32::from_str_radix(&args[2], 16).map_err(|e| e.to_string())?);
            outputln!(
                "{}",
                body.pole_offsets_at(position)?
                    .iter()
                    .map(|v| format!("{:08x}", v.to_bits()))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(command @ (LegacyCommand::PickupTables | LegacyCommand::PickupCalculated))
            if (command == LegacyCommand::PickupTables && (6..=7).contains(&args.len()))
                || (command == LegacyCommand::PickupCalculated
                    && (7..=8).contains(&args.len())) =>
        {
            use variax_workbench::{
                models::{PickupCircuit, PickupDefinition, PickupWiring},
                pickup::{TableSettings, VolumeTaper, WiringProperties},
            };
            let left = PickupCircuit::from(&PickupDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?);
            let right = PickupCircuit::from(&PickupDefinition::parse(
                &fs::read(&args[2]).map_err(|e| e.to_string())?,
            )?);
            let wiring_mode = match args[3].as_str() {
                "series" => PickupWiring::Series,
                "parallel" => PickupWiring::Parallel,
                _ => return Err("expected series or parallel".into()),
            };
            let taper = match args[4].as_str() {
                "linear" => VolumeTaper::Linear,
                "log" => VolumeTaper::Logarithmic,
                _ => return Err("expected linear or log taper".into()),
            };
            let sample_rate =
                f32::from_bits(u32::from_str_radix(&args[5], 16).map_err(|e| e.to_string())?);
            let wiring = WiringProperties {
                load_capacitance: 3.5e-10,
                load_resistance: 1e6,
                tone_resistance: 500000.,
                volume_resistance: 500000.,
                tone_capacitance: 2.2e-8,
            };
            let extra = if command == LegacyCommand::PickupCalculated {
                7
            } else {
                6
            };
            let wiring = if let Some(path) = args.get(extra) {
                let raw = fs::read(path).map_err(|e| e.to_string())?;
                if raw.len() != 40 {
                    return Err("expected 40-byte little-endian wiring analysis input".into());
                }
                let value = |i| f64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
                WiringProperties {
                    load_capacitance: value(0),
                    load_resistance: value(8),
                    tone_resistance: value(16),
                    volume_resistance: value(24),
                    tone_capacitance: value(32),
                }
            } else {
                wiring
            };
            if command == LegacyCommand::PickupCalculated {
                let mut wiring = wiring;
                wiring.tone_capacitance =
                    f64::from_bits(u64::from_str_radix(&args[6], 16).map_err(|e| e.to_string())?);
                match left.calculated_response(
                    right,
                    wiring,
                    TableSettings {
                        sample_rate,
                        wiring: wiring_mode,
                        taper,
                    },
                )? {
                    Some(response) => outputln!(
                        "{}",
                        response
                            .fields()
                            .iter()
                            .map(|(offset, bits)| format!("{offset:x}:{bits:08x}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )?,
                    None => outputln!("inactive")?,
                }
                return Ok(());
            }
            match left.response_tables(
                right,
                wiring,
                TableSettings {
                    sample_rate,
                    wiring: wiring_mode,
                    taper,
                },
            )? {
                Some(table) => outputln!(
                    "{}",
                    table
                        .0
                        .iter()
                        .map(|v| format!("{:016x}", v.to_bits()))
                        .collect::<Vec<_>>()
                        .join(" ")
                )?,
                None => outputln!("inactive")?,
            }
        }
        Some(LegacyCommand::PickupFilter2) if args.len() == 9 => {
            let definition = variax_workbench::models::PickupDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let rate =
                f32::from_bits(u32::from_str_radix(&args[2], 16).map_err(|e| e.to_string())?);
            let values = args[3..]
                .iter()
                .map(|v| u64::from_str_radix(v, 16).map(f64::from_bits))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let primary = variax_workbench::pickup::FilterParameters {
                frequency: values[3],
                q: values[4],
                gain: values[5],
            };
            let settings = variax_workbench::pickup::SecondaryFit {
                sample_rate: rate,
                volume: values[0],
                tone: values[1],
                frequency_limit: values[2],
            };
            let wiring = variax_workbench::pickup::WiringProperties {
                load_capacitance: 3.5e-10,
                load_resistance: 1e6,
                tone_resistance: 500000.,
                volume_resistance: 500000.,
                tone_capacitance: 2.2e-8,
            };
            let result = variax_workbench::models::PickupCircuit::from(&definition)
                .fit_secondary_filter(wiring, primary, settings)?;
            outputln!(
                "{:016x} {:016x} {:016x}",
                result.frequency.to_bits(),
                result.q.to_bits(),
                result.gain.to_bits()
            )?;
        }
        Some(LegacyCommand::PickupBandpass) if args.len() == 5 => {
            let rate =
                f32::from_bits(u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?);
            let values = args[2..]
                .iter()
                .map(|v| u64::from_str_radix(v, 16).map(f64::from_bits))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let result = variax_workbench::pickup::Biquad::bandpass(
                rate,
                variax_workbench::pickup::FilterParameters {
                    frequency: values[0],
                    q: values[1],
                    gain: values[2],
                },
            );
            outputln!(
                "{}",
                result
                    .0
                    .iter()
                    .map(|v| format!("{:016x}", v.to_bits()))
                    .collect::<Vec<_>>()
                    .join(" ")
            )?;
        }
        Some(LegacyCommand::PickupBiquadResponse) if args.len() == 8 => {
            let rate =
                f32::from_bits(u32::from_str_radix(&args[1], 16).map_err(|e| e.to_string())?);
            let values = args[2..]
                .iter()
                .map(|v| u64::from_str_radix(v, 16).map(f64::from_bits))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let coefficients: [f64; 5] = values[1..]
                .try_into()
                .map_err(|e: std::array::TryFromSliceError| e.to_string())?;
            let response = variax_workbench::pickup::Biquad(coefficients).response(rate, values[0]);
            outputln!(
                "{:016x} {:016x}",
                response.real.to_bits(),
                response.imaginary.to_bits()
            )?;
        }
        Some(command @ (LegacyCommand::PickupResponse | LegacyCommand::PickupFilter1))
            if (command == LegacyCommand::PickupResponse && args.len() == 5)
                || (command == LegacyCommand::PickupFilter1 && args.len() == 4) =>
        {
            use variax_workbench::{
                models::{PickupCircuit, PickupDefinition},
                pickup::WiringProperties,
            };
            let pickup = PickupCircuit::from(&PickupDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?);
            let value = |index: usize| -> Result<f64, String> {
                Ok(f64::from_bits(
                    u64::from_str_radix(&args[index], 16).map_err(|_| "expected float64 bits")?,
                ))
            };
            let wiring = WiringProperties {
                load_capacitance: 3.5e-10,
                load_resistance: 1e6,
                tone_resistance: 500000.0,
                volume_resistance: 500000.0,
                tone_capacitance: 2.2e-8,
            };
            if command == LegacyCommand::PickupFilter1 {
                let filter = pickup.fit_primary_filter(wiring, value(2)?, value(3)?)?;
                outputln!(
                    "{:016x} {:016x} {:016x}",
                    filter.frequency.to_bits(),
                    filter.q.to_bits(),
                    filter.gain.to_bits()
                )?;
            } else {
                let response = pickup.response(wiring, value(2)?, value(3)?, value(4)?);
                outputln!(
                    "{:016x} {:016x}",
                    response.real.to_bits(),
                    response.imaginary.to_bits()
                )?;
            }
        }
        Some(LegacyCommand::CombinePickups) if args.len() == 4 => {
            use variax_workbench::models::{PickupCircuit, PickupDefinition, PickupWiring};
            let load = |path: &str| -> Result<PickupCircuit, String> {
                Ok(PickupCircuit::from(&PickupDefinition::parse(
                    &fs::read(path).map_err(|e| e.to_string())?,
                )?))
            };
            let wiring = match args[3].as_str() {
                "series" => PickupWiring::Series,
                "parallel" => PickupWiring::Parallel,
                _ => return Err("expected series or parallel".into()),
            };
            let result = load(&args[1])?.combine(load(&args[2])?, wiring);
            let c = result.circuit;
            outputln!(
                "{} {:016x} {:016x} {:016x} {:016x}",
                u8::from(result.active),
                c.dc_resistance.to_bits(),
                c.magnetic_resistance.to_bits(),
                c.inductance.to_bits(),
                c.capacitance.to_bits()
            )?;
        }
        Some(LegacyCommand::BlendBody) if args.len() == 6 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let first = args[3]
                .parse::<usize>()
                .map_err(|_| "expected variant index")?;
            let second = args[4]
                .parse::<usize>()
                .map_err(|_| "expected variant index")?;
            let left = body
                .variants
                .get(first)
                .ok_or("body variant index out of range")?;
            let right = body
                .variants
                .get(second)
                .ok_or("body variant index out of range")?;
            let result = left.interpolate_with(right, f32::from_bits(parse_id(&args[5])?))?;
            write_new(&args[2], &result.canonical_bytes())?;
        }
        Some(LegacyCommand::InterpolateBody) if args.len() == 5 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let variant = body.interpolate_normalized(
                f32::from_bits(parse_id(&args[3])?),
                f32::from_bits(parse_id(&args[4])?),
            )?;
            write_new(&args[2], &variant.canonical_bytes())?;
        }
        Some(LegacyCommand::BodyRoundtrip) if args.len() == 3 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            write_new(&args[2], &body.canonical_bytes())?;
        }
        Some(LegacyCommand::NormalizeBody) if args.len() == 3 => {
            let body = variax_workbench::body::BodyDefinition::parse(
                &fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let normalized =
                body.normalized_pickup_position(f32::from_bits(parse_id(&args[2])?))?;
            outputln!("{:08x}", normalized.to_bits())?;
        }
        Some(LegacyCommand::BodyPlan) if args.len() == 4 => {
            let mode = args[1]
                .parse::<u32>()
                .map_err(|_| "expected numeric interpolation mode")?;
            let plan = variax_workbench::body::BodyBlendPlan::from_normalized(
                mode,
                f32::from_bits(parse_id(&args[2])?),
                f32::from_bits(parse_id(&args[3])?),
            )?;
            outputln!("{plan}")?;
        }
        Some(LegacyCommand::InspectBundle) if args.len() == 2 => {
            let bundle = variax_workbench::bundle::BundleFile::parse(
                fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            output!("{}", bundle.summary())?;
        }
        Some(LegacyCommand::ExtractPreset) if args.len() == 5 => {
            let bundle = variax_workbench::bundle::BundleFile::parse(
                fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let bank = args[3]
                .parse::<usize>()
                .map_err(|_| "expected bank index")?;
            let preset = args[4]
                .parse::<usize>()
                .map_err(|_| "expected preset index")?;
            let preset = bundle
                .banks()
                .get(bank)
                .and_then(|b| b.presets().get(preset))
                .ok_or("bank/preset index is out of range")?;
            write_new(&args[2], preset.as_bytes())?;
        }
        Some(LegacyCommand::ReplacePreset) if args.len() == 6 => {
            return Err(CommandError::refused(
                "Replacing a slot requires --confirm.",
            ));
        }
        Some(LegacyCommand::ReplacePreset) if args.len() == 7 && args[6] == "--confirm" => {
            let mut bundle = variax_workbench::bundle::BundleFile::parse(
                fs::read(&args[1]).map_err(|e| e.to_string())?,
            )?;
            let preset = read_preset(&args[2])?;
            let bank = args[4]
                .parse::<usize>()
                .map_err(|_| "expected bank index")?;
            let index = args[5]
                .parse::<usize>()
                .map_err(|_| "expected preset index")?;
            bundle.replace(bank, index, &preset)?;
            write_new(&args[3], bundle.as_bytes())?;
        }
        Some(LegacyCommand::Roundtrip) if args.len() == 3 => {
            let preset = read_preset(&args[1])?;
            write_new(&args[2], preset.as_bytes())?;
        }
        Some(LegacyCommand::Rename) if args.len() == 4 => {
            let mut preset = read_preset(&args[1])?;
            preset.rename(&args[3])?;
            write_new(&args[2], preset.as_bytes())?;
        }
        Some(LegacyCommand::Set) if args.len() == 7 => {
            let mut preset = read_preset(&args[1])?;
            let (kind, bits) = match args[5].as_str() {
                "int" => (
                    0,
                    args[6]
                        .parse::<i32>()
                        .map_err(|_| "expected a signed 32-bit integer")?
                        as u32,
                ),
                "float" => {
                    let value = args[6]
                        .parse::<f32>()
                        .map_err(|_| "expected a finite float")?;
                    if !value.is_finite() {
                        return Err("expected a finite float".into());
                    }
                    (1, value.to_bits())
                }
                _ => return Err("parameter type must be int or float".into()),
            };
            preset.set_parameter(parse_id(&args[3])?, parse_id(&args[4])?, kind, bits)?;
            write_new(&args[2], preset.as_bytes())?;
        }
        _ => {
            return Err(CommandError::usage(
                "Usage: variax-workbench audio-capabilities | audio-route-declarations | preview | decode FIRST.syx SECOND.syx | inspect PRESET.vwm | inspect-workbench-asset FILE.ast | render-preset INPUT.vwm MODELS.tsv NEW.packed [muted] | pickup-response INPUT.bin FREQ_BITS VOL_BITS TONE_BITS | pickup-filter1 INPUT.bin VOL_BITS TONE_BITS | combine-pickups LEFT.bin RIGHT.bin series|parallel | interpolate-body INPUT.bin OUTPUT.bin X_BITS_HEX Y_BITS_HEX | blend-body INPUT.bin OUTPUT.bin LEFT_INDEX RIGHT_INDEX WEIGHT_BITS_HEX | body-roundtrip INPUT.bin OUTPUT.bin | normalize-body INPUT.bin POSITION_BITS_HEX | body-plan MODE X_BITS_HEX Y_BITS_HEX | inspect-bundle BANK.vwb | extract-preset BANK.vwb OUTPUT.vwm BANK_INDEX PRESET_INDEX | replace-preset BANK PRESET NEW_BANK BANK_INDEX PRESET_INDEX --confirm | roundtrip INPUT OUTPUT | rename INPUT OUTPUT NAME | set INPUT OUTPUT SLOT_HEX PARAM_HEX int|float VALUE\nAll commands are offline. Output files must not exist. Explicit edits enforce recovered legacy UI domains; imported unknown settings remain lossless.",
            ));
        }
    }
    Ok(())
}
