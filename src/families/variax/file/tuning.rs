//! Offline Variax tuning edits and atomically published tuning presets.
use crate::{
    document::save_new,
    edit::{self, TUNING},
    preset::PresetFile,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

pub const PITCH: u32 = 0x200000;
pub const DETUNE: u32 = 0x200006;
pub const MIX: u32 = 0x20000c;

pub const TUNINGS: [(&str, [i32; 6]); 8] = [
    ("Standard", [0; 6]),
    ("Half step down", [-1; 6]),
    ("Whole step down", [-2; 6]),
    ("Drop D", [-2, 0, 0, 0, 0, 0]),
    ("Double Drop D", [-2, 0, 0, 0, 0, -2]),
    ("DADGAD", [-2, 0, 0, -1, -2, -2]),
    ("Open D", [-2, 0, 0, -1, 0, -2]),
    ("Open G", [-2, -2, 0, 0, 0, -2]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Tuning {
    pub shifts: [i32; 6],
    pub twelve_string: Option<TwelveString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct TwelveString {
    pub mix_bits: [u32; 6],
    pub detune_bits: [u32; 6],
}

impl Tuning {
    pub fn capture(preset: &PresetFile) -> Result<Self, String> {
        if !preset.is_legacy_electric() {
            return Err("Saved tunings require a legacy electric Variax model.".into());
        }
        preset.edit_availability(TUNING, None)?;
        let shifts = tuning_values(preset, PITCH)?.map(|bits| bits as i32);
        let twelve_string = if has_twelve_strings(preset) {
            Some(TwelveString {
                mix_bits: tuning_values(preset, MIX)?,
                detune_bits: tuning_values(preset, DETUNE)?,
            })
        } else {
            None
        };
        Ok(Self {
            shifts,
            twelve_string,
        })
    }

    pub fn apply(self, preset: &mut PresetFile) -> Result<(), String> {
        set_shifts(preset, self.shifts, false)?;
        if let Some(twelve) = self.twelve_string
            && has_twelve_strings(preset)
        {
            set_tuning_values(preset, MIX, 1, twelve.mix_bits)?;
            set_tuning_values(preset, DETUNE, 1, twelve.detune_bits)?;
        }
        preset.set_enabled(TUNING, true)
    }
}

fn has_twelve_strings(preset: &PresetFile) -> bool {
    preset
        .model(edit::BODY)
        .is_some_and(|body| edit::is_twelve_string(body.id))
}

fn tuning_values(preset: &PresetFile, first: u32) -> Result<[u32; 6], String> {
    let mut values = [0; 6];
    for (id, bits) in (first..first + 6).zip(&mut values) {
        let parameter = preset
            .parameter(TUNING, id)
            .ok_or("The current model is missing a tuning parameter.")?;
        edit::domain(TUNING, id)
            .expect("tuning parameter has an edit domain")
            .validate(parameter.value_type, parameter.bits)?;
        *bits = parameter.bits;
    }
    Ok(values)
}

pub fn set_tuning_values(
    preset: &mut PresetFile,
    first: u32,
    kind: u32,
    values: [u32; 6],
) -> Result<(), String> {
    for (id, bits) in (first..first + 6).zip(values) {
        preset.set_parameter(TUNING, id, kind, bits)?;
    }
    Ok(())
}

pub type Presets = BTreeMap<String, Tuning>;

#[derive(Default)]
pub struct TuningLibrary {
    pub revision: u64,
    pub presets: Presets,
}

impl TuningLibrary {
    pub fn open(directory: &Path) -> Result<Self, String> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.to_string()),
        };
        let mut revision = 0;
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name();
            if let Some(number) = name
                .to_str()
                .and_then(|name| name.strip_suffix(".json"))
                .and_then(|name| name.parse::<u64>().ok())
                .filter(|number| name == revision_filename(*number).as_str())
            {
                revision = revision.max(number);
            }
        }
        if revision == 0 {
            return Ok(Self::default());
        }
        let path = directory.join(revision_filename(revision));
        if !fs::symlink_metadata(&path)
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err(format!("{} must be a regular file.", path.display()));
        }
        let file = fs::File::open(&path).map_err(|error| error.to_string())?;
        let presets = serde_json::from_reader(io::BufReader::new(file))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self { revision, presets })
    }

    pub fn change_saved(
        &mut self,
        directory: &Path,
        name: &str,
        tuning: Option<Tuning>,
    ) -> Result<(), String> {
        let mut presets = self.presets.clone();
        if let Some(tuning) = tuning {
            presets.insert(name.into(), tuning);
        } else {
            presets
                .remove(name)
                .ok_or("No saved tuning with that name.")?;
        }
        self.publish(directory, presets)
    }

    pub fn publish(&mut self, directory: &Path, presets: Presets) -> Result<(), String> {
        let revision = self
            .revision
            .checked_add(1)
            .ok_or("Tuning library is full.")?;
        fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let path = directory.join(revision_filename(revision));
        let bytes = serde_json::to_vec_pretty(&presets).map_err(|error| error.to_string())?;
        // A complete new snapshot makes replace and delete atomic too. A stale
        // editor tries the same next path and cannot clobber the newer snapshot.
        save_new(&path, &bytes)?;
        *self = Self { revision, presets };
        Ok(())
    }
}

fn revision_filename(revision: u64) -> String {
    format!("{revision}.json")
}

pub fn validate_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("Enter a tuning name without control characters.".into());
    }
    if TUNINGS.iter().any(|(builtin, _)| *builtin == name) {
        return Err("That name belongs to a built-in tuning. Choose another name.".into());
    }
    Ok(name)
}

pub fn set_shifts(preset: &mut PresetFile, shifts: [i32; 6], enable: bool) -> Result<(), String> {
    set_tuning_values(preset, PITCH, 0, shifts.map(|shift| shift as u32))?;
    if enable {
        preset.set_enabled(TUNING, true)?;
    }
    Ok(())
}

/// Read the raw stored shifts so transposition can clamp even an imported
/// out-of-range offset, just as the editor does.
pub fn stored_shifts(preset: &PresetFile) -> [Option<i32>; 6] {
    std::array::from_fn(|string| {
        preset
            .parameter(TUNING, PITCH + string as u32)
            .filter(|parameter| parameter.value_type == 0)
            .map(|parameter| parameter.bits as i32)
    })
}

pub fn transpose_shifts(shifts: [i32; 6], step: i32) -> [i32; 6] {
    shifts.map(|shift| shift.saturating_add(step).clamp(-12, 12))
}

pub const STRINGS: [(&str, i32); 6] = [
    ("Low E", 4),
    ("A", 9),
    ("D", 2),
    ("G", 7),
    ("B", 11),
    ("High E", 4),
];
const NOTES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub fn tuning_note(string: usize, offset: i32) -> Option<&'static str> {
    let (_, pitch_class) = *STRINGS.get(string)?;
    (-12..=12)
        .contains(&offset)
        .then(|| NOTES[(pitch_class + offset).rem_euclid(12) as usize])
}
