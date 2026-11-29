//! Variax library operations shared by the desktop editor and CLI.

use crate::preset::PresetFile;
use line6_devices::family::variax::{Preset, procedures::Image};

const WRITE_TO_DEVICE_LOCKED: bool = true;
const SYNC_TO_DEVICE_LOCKED: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    WriteSelected,
    Sync,
    ReadUnmodified,
}

impl Action {
    pub fn command(self) -> super::diagnostics::Command {
        use super::diagnostics::Command;
        match self {
            Self::WriteSelected => Command::WriteToDevice,
            Self::Sync => Command::Sync,
            Self::ReadUnmodified => Command::ReadUnmodified,
        }
    }

    pub fn refusal(self) -> Option<&'static str> {
        (!self.permitted())
            .then_some("This Variax store path is closed pending its first owner test.")
    }

    pub fn permitted(self) -> bool {
        match self {
            Self::WriteSelected => !WRITE_TO_DEVICE_LOCKED,
            Self::Sync => !SYNC_TO_DEVICE_LOCKED,
            Self::ReadUnmodified => true,
        }
    }

    pub fn writes(self) -> bool {
        self != Self::ReadUnmodified
    }
}

type ModelUpdate = (usize, usize, PresetFile);

pub struct Target {
    pub position: Preset,
    pub model: PresetFile,
}

#[derive(Default)]
pub struct Report {
    pub verified: Vec<ModelUpdate>,
    pub images: Vec<(Preset, Box<Image>)>,
    pub error: Option<String>,
    pub store_unknown: bool,
}

#[cfg(any(test, all(feature = "usb", target_os = "linux")))]
mod procedure;

#[cfg(any(test, all(feature = "usb", target_os = "linux")))]
pub use procedure::{
    StoreImages, decode_model, prepare_candidates, prepare_stores, read_restore_images, sync_on,
};
