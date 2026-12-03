use std::path::Path;
use variax_workbench::cli_output::CommandError;
use variax_workbench::outputln;
use variax_workbench::{
    document::save_new,
    firmware::{VARIAX_300_600_PRODUCT_ID, VARIAX_500_700_PRODUCT_ID},
    open_candidate,
    pod_preset::{PodTone, TONE_BYTES_CEILING, ToneError},
    preset::PresetFile,
    rig::ProductProfile,
    workbench_hd_bank_bundle::PRESETS_PER_BANK,
    workbench_hd_preview::{FILE_BYTES_CEILING, FileKind},
};

enum OfflinePreset {
    Variax(PresetFile),
    GuitarXt(PodTone),
}

impl OfflinePreset {
    fn parse(bytes: Vec<u8>) -> Result<Self, String> {
        // The containers are shared. PodTone validates the framing and unique
        // PINF before reporting the target; only known Variax IDs allow fallback.
        match PodTone::parse(bytes.clone()) {
            Ok(tone) => Ok(Self::GuitarXt(tone)),
            Err(ToneError::WrongTarget {
                device_id: VARIAX_300_600_PRODUCT_ID | VARIAX_500_700_PRODUCT_ID,
            }) => PresetFile::parse(bytes).map(Self::Variax),
            Err(ToneError::WrongTarget { device_id }) => {
                Err(format!("unsupported preset target {device_id:08x}"))
            }
            Err(error) => Err(error.detail()),
        }
    }
}

const LEGACY_SIZE_ERROR: &str = "preset exceeds the 1 MiB offline file limit";

fn with_path(path: &Path, detail: &str) -> String {
    format!("{}: {detail}", path.display())
}

fn read_input(path: &Path, ceiling: u64, size_error: &str) -> Result<Vec<u8>, String> {
    open_candidate(path, ceiling).map_err(|error| match error.as_str() {
        "Choose a regular preset, bank, or collection file." => {
            with_path(path, "input must be a regular file")
        }
        "File exceeds the offline open size limit." => with_path(path, size_error),
        _ => error,
    })
}

pub(super) fn print_formats() -> Result<(), CommandError> {
    outputln!(
        "\nLegacy preset files use FORM/L6PA, FORM/L6FS or FORM/L6AS with a validated preset target.\n\
         Inputs must be regular files. The legacy preset limit is 1 MiB. Rename writes to a new path.\n\
         Workbench HD inspect lists names from FORM/WB2P, FORM/WB2K or FORM/WB2B\n\
         files up to 16 MiB, with banks and slots numbered from one.\n\n\
         Offline preset commands by product:"
    )?;
    for profile in ProductProfile::ALL {
        let support = match profile {
            ProductProfile::Variax600 => "inspect, rename (also Variax 300/500/700)",
            ProductProfile::PodxtLive => "inspect, rename (also PODxt and PODxt Pro)",
            ProductProfile::WorkbenchHd => "inspect (read-only preset, bank and bundle names)",
            ProductProfile::Jtv69 | ProductProfile::PodHd500x => "unavailable for this product",
        };
        outputln!("  {:<25} {support}", profile.label())?;
    }
    Ok(())
}

pub(super) fn inspect(path: &Path) -> Result<(), CommandError> {
    let bytes = read_input(
        path,
        FILE_BYTES_CEILING,
        "file exceeds the 16 MiB offline inspection limit",
    )?;
    if let Some(kind) = FileKind::identify(&bytes) {
        let names = kind
            .read_names(&bytes)
            .map_err(|detail| with_path(path, &detail))?;
        return print_wb2_names(kind, &names);
    }
    if bytes.len() as u64 > TONE_BYTES_CEILING {
        return Err(with_path(path, LEGACY_SIZE_ERROR).into());
    }
    let preset = OfflinePreset::parse(bytes).map_err(|detail| with_path(path, &detail))?;
    let (family, name, container, device, version, models) = match &preset {
        OfflinePreset::Variax(preset) => {
            let bytes = preset.as_bytes();
            let tag = std::str::from_utf8(&bytes[8..12]).expect("validated FORM tag");
            (
                "Variax Workbench",
                preset.name(),
                tag,
                preset.device_id(),
                preset.device_version(),
                preset.models().len(),
            )
        }
        OfflinePreset::GuitarXt(tone) => (
            tone.target_label(),
            tone.name(),
            tone.container().tag(),
            tone.device_id(),
            tone.device_version(),
            tone.models().len(),
        ),
    };
    outputln!(
        "family\t{family}\nname\t{name:?}\nformat\tFORM/{container}\ndevice\t{device:08x}\nversion\t{version:08x}\nmodels\t{models}"
    )?;
    Ok(())
}

pub(super) fn rename(input: &Path, output: &Path, name: &str) -> Result<(), String> {
    let bytes = read_input(input, TONE_BYTES_CEILING, LEGACY_SIZE_ERROR)?;
    match OfflinePreset::parse(bytes).map_err(|detail| with_path(input, &detail))? {
        OfflinePreset::Variax(mut preset) => {
            preset.rename(name)?;
            save_new(output, preset.as_bytes())
        }
        OfflinePreset::GuitarXt(mut tone) => {
            if name != tone.name() {
                tone.rename(name).map_err(|error| error.detail())?;
            }
            tone.save_copy(output).map_err(|error| error.detail())
        }
    }
}

pub(super) fn print_wb2_names(kind: FileKind, names: &[String]) -> Result<(), CommandError> {
    let tag = kind.tag();
    let count = names.len();
    outputln!("family\tWorkbench HD\nformat\tFORM/{tag}\npresets\t{count}")?;
    for (index, name) in names.iter().enumerate() {
        let bank = index / PRESETS_PER_BANK + 1;
        let slot = index % PRESETS_PER_BANK + 1;
        outputln!("preset\t{bank}\t{slot}\t{name:?}")?;
    }
    Ok(())
}
