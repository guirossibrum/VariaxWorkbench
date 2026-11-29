//! Structured diagnostics for the offline HD Edit editor.

use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "id", rename_all = "snake_case")]
pub enum Hd500xIntent {
    File {
        command: Hd500xFileCommand,
        phase: Hd500xFilePhase,
    },
    ExtractPreset {
        setlist: u8,
        preset: u8,
    },
    Edit {
        edit: Hd500xEdit,
        surface: Hd500xSurface,
        #[serde(flatten)]
        field: Hd500xField,
        old: Option<Hd500xValue>,
        new: Option<Hd500xValue>,
    },
    KeepEditing,
    DiscardUnsaved,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xFileCommand {
    Open,
    SaveCopy,
    SaveAndClose,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xFilePhase {
    Requested,
    Picker,
    Completed,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xEdit {
    Select,
    Adjust,
    ToggleMenu,
    Stage,
    Apply,
    Discard,
    KeepEditing,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xSurface {
    Editor,
    CloseDialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "field", rename_all = "snake_case")]
pub enum Hd500xField {
    LibraryEntry,
    EffectEnabled {
        slot: u8,
    },
    EffectSlot,
    SetlistIndex,
    PresetIndex,
    ReverbDefaultsPanel,
    DefaultModel {
        group: Hd500xDefaultGroup,
        slot: u8,
    },
    Type1Selector {
        slot: u8,
    },
    MappedSelector {
        slot: u8,
    },
    NumericSelector {
        slot: u8,
    },
    Parameter {
        slot: u8,
        parameter: Hd500xParameter,
    },
    Choice {
        slot: u8,
        model: u32,
        key: u32,
        choices: Hd500xChoices,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xDefaultGroup {
    Fixed,
    Distortion,
    Dynamics,
    Reverb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "catalog_index", rename_all = "snake_case")]
pub enum Hd500xParameter {
    Type1(u8),
    Mapped(u16),
    Numeric(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hd500xChoices {
    Type8,
    Type9,
    Type10,
    Type11,
    Type12,
    Type13,
    Type19,
}

/// Bounded widget values and identifiers from the admitted HD Edit catalogs.
/// Unknown file values are represented as absent, without their encoded bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Hd500xValue {
    Toggle(bool),
    Index(u32),
    Choice(u8),
    Percent(u8),
    Integer(i32),
    Model(u32),
}
