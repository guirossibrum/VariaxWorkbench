//! Closed value and provenance domains for PODxt editor commands.

use line6_devices::family::podxt::{BankKind, Location};
use serde::{Serialize, Serializer};

use super::{PodxtAction, PodxtInput, WidgetInput};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PodxtCommandInput {
    Pointer,
    Keyboard,
    Native,
    Cli,
    Other,
}

impl From<WidgetInput> for PodxtCommandInput {
    fn from(input: WidgetInput) -> Self {
        match input {
            WidgetInput::Pointer => Self::Pointer,
            WidgetInput::Keyboard => Self::Keyboard,
            WidgetInput::Other => Self::Other,
        }
    }
}

impl From<PodxtInput> for PodxtCommandInput {
    fn from(input: PodxtInput) -> Self {
        match input {
            PodxtInput::Pointer => Self::Pointer,
            PodxtInput::Keyboard => Self::Keyboard,
            PodxtInput::Other => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PodxtStageBlock {
    Gate,
    Wah,
    Stomp,
    Amp,
    Comp,
    Eq,
    Vol,
    Mod,
    Delay,
    Reverb,
}

impl PodxtStageBlock {
    pub const ALL: [Self; 10] = [
        Self::Gate,
        Self::Wah,
        Self::Stomp,
        Self::Amp,
        Self::Comp,
        Self::Eq,
        Self::Vol,
        Self::Mod,
        Self::Delay,
        Self::Reverb,
    ];

    pub const fn group(self) -> &'static str {
        match self {
            Self::Gate => "gate",
            Self::Wah => "wah",
            Self::Stomp => "stomp",
            Self::Amp => "amp",
            Self::Comp => "compressor",
            Self::Eq => "eq",
            Self::Vol => "volume pedal",
            Self::Mod => "mod",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "id", rename_all = "snake_case")]
pub enum PodxtSelection {
    StageBlock {
        old: Option<PodxtStageBlock>,
        new: Option<PodxtStageBlock>,
    },
    StoreBank {
        #[serde(serialize_with = "optional_bank")]
        old: Option<BankKind>,
        #[serde(serialize_with = "optional_bank")]
        new: Option<BankKind>,
    },
    StoreSlot {
        #[serde(serialize_with = "optional_slot")]
        old: Option<Location>,
        #[serde(serialize_with = "optional_slot")]
        new: Option<Location>,
    },
    DeviceSlot {
        #[serde(serialize_with = "optional_slot")]
        old: Option<Location>,
        #[serde(serialize_with = "optional_slot")]
        new: Option<Location>,
    },
    BackupSlot {
        #[serde(serialize_with = "optional_slot")]
        old: Option<Location>,
        #[serde(serialize_with = "optional_slot")]
        new: Option<Location>,
    },
    /// Zero-based row ordinals within the current list.
    FileBank {
        old: Option<u32>,
        new: Option<u32>,
    },
    FileTone {
        old: Option<u32>,
        new: Option<u32>,
    },
    LockerFile {
        old: Option<u32>,
        new: Option<u32>,
    },
}

impl PodxtSelection {
    pub(super) const fn action(self) -> PodxtAction {
        match self {
            Self::StageBlock { .. } => PodxtAction::SelectStageBlock,
            Self::StoreBank { .. } => PodxtAction::SelectStoreBank,
            Self::StoreSlot { .. } => PodxtAction::SelectStoreSlot,
            Self::DeviceSlot { .. } => PodxtAction::SelectDeviceSlot,
            Self::BackupSlot { .. } => PodxtAction::SelectBackupSlot,
            Self::FileBank { .. } => PodxtAction::SelectFileBank,
            Self::FileTone { .. } => PodxtAction::SelectFileTone,
            Self::LockerFile { .. } => PodxtAction::SelectLockerFile,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PodxtDropDirection {
    DeviceToFiles,
    FileToDevice,
    DeviceToDevice,
    FileToFiles,
    FileOutside,
    DeviceOutside,
}

impl PodxtDropDirection {
    pub(super) const fn action(self) -> PodxtAction {
        match self {
            Self::DeviceToFiles => PodxtAction::SaveDroppedDeviceCopy,
            Self::FileToDevice | Self::DeviceToDevice => PodxtAction::StageDroppedLockerTone,
            Self::FileToFiles | Self::FileOutside | Self::DeviceOutside => {
                PodxtAction::DropLockerTone
            }
        }
    }
}

#[derive(Serialize)]
#[serde(remote = "BankKind", rename_all = "snake_case")]
pub(super) enum BankName {
    Tones,
    AmpSetups,
    FxSetups,
}

#[derive(Serialize)]
struct Bank(#[serde(with = "BankName")] BankKind);

fn optional_bank<S: Serializer>(bank: &Option<BankKind>, serializer: S) -> Result<S::Ok, S::Error> {
    bank.map(Bank).serialize(serializer)
}

#[derive(Serialize)]
struct Slot {
    bank: Bank,
    index: u16,
}

fn optional_slot<S: Serializer>(slot: &Option<Location>, serializer: S) -> Result<S::Ok, S::Error> {
    slot.map(|slot| Slot {
        bank: Bank(slot.kind()),
        index: slot.index(),
    })
    .serialize(serializer)
}
