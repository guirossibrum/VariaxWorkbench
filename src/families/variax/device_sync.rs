//! Variax library operations shared by the desktop editor and CLI.

use crate::preset::PresetFile;
use line6_devices::family::variax::Preset;

// Switch path: Variax Write to Device
// #450 opens the ACK-only preset stores. #470 makes library backups optional.
const WRITE_TO_DEVICE_LOCKED: bool = false;
// Switch path: Variax Sync to Device
// #450 opens the ACK-only preset stores. #470 makes library backups optional.
const SYNC_TO_DEVICE_LOCKED: bool = false;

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
        (!self.permitted()).then_some("This Variax store path is disabled in this build.")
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

pub use line6_devices::family::variax::bank_name_store_refusal;

#[derive(Clone)]
pub struct BankTarget {
    pub bank: u8,
    pub name: String,
}

pub struct Batch<'a> {
    pub models: &'a [Target],
    pub banks: &'a [BankTarget],
    pub stores: Option<&'a [line6_devices::family::variax::procedures::Image]>,
}

type ModelUpdate = (usize, usize, PresetFile);

#[derive(Clone)]
pub struct Target {
    pub position: Preset,
    pub model: PresetFile,
}

#[derive(Default)]
pub struct Report {
    pub verified: Vec<ModelUpdate>,
    pub bank_names: Vec<(usize, String)>,
    pub sent_banks: Vec<u8>,
    pub bank_store_unknown: bool,
    pub error: Option<String>,
    pub store_unknown: bool,
}

pub fn model_from_metadata(
    metadata: line6_devices::family::variax::PresetMetadata,
) -> Result<PresetFile, String> {
    let metadata = crate::PresetMetadata::from_bytes(metadata.raw)?;
    PresetFile::from_metadata(&metadata, 0x0007_0004, 0x0310_0000)
}

#[cfg(any(
    test,
    all(feature = "usb", any(target_os = "linux", target_os = "macos"))
))]
mod procedure;

#[cfg(any(
    test,
    all(feature = "usb", any(target_os = "linux", target_os = "macos"))
))]
pub use procedure::{
    TaskPlayback, decode_model, prepare_candidates, prepare_editor_stores, prepare_stores,
    read_restore_images, sync_connected, sync_on, sync_with_playback,
};

/// Execute the synthetic 500/700 read through the same typed read action.
/// Test-support builds cannot open native device transports.
#[cfg(feature = "test-support")]
pub fn read_electric_fake<L: line6_devices::session::Link>(
    action: Action,
    session: line6_devices::session::Session<'_, L>,
    identity: &line6_devices::identity::Identity,
    preset: Preset,
    source: line6_devices::family::variax::electric_read::Source,
    release: impl FnOnce(L) -> Result<(), String>,
) -> Result<line6_devices::family::variax::electric_read::ReadResult, String> {
    if action != Action::ReadUnmodified {
        let closed = release(session.link);
        return match closed {
            Ok(()) => Err("This action does not read an electric Variax.".into()),
            Err(error) => Err(format!("Action refused; checked release failed: {error}")),
        };
    }
    line6_devices::family::variax::electric_read::read(session, identity, preset, source, release)
}

#[cfg(all(test, feature = "test-support"))]
mod electric_read_tests {
    use super::*;
    use line6_devices::{
        family::variax::electric_read::Source,
        gate::AllClosed,
        identity::Identity,
        session::{Link, Path, Quiet, Session},
    };
    use std::{cell::Cell, time::Duration};

    struct NoTraffic;

    impl Link for NoTraffic {
        fn path(&self) -> Path {
            Path::VariaxViaPodxt
        }

        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("refused action must not send")
        }

        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            panic!("refused action must not receive")
        }

        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn pause(&mut self, _: Duration) {}
    }

    #[test]
    fn typed_read_seam_refuses_write_and_reports_release_failure() {
        let identity = Identity {
            manufacturer: [0, 1, 12],
            family: 7,
            member: 0,
            version: [0; 4],
        };
        let released = Cell::new(false);
        let mut log = Quiet;
        let session = Session::new(NoTraffic, &AllClosed, &mut log);
        let result = read_electric_fake(
            Action::Sync,
            session,
            &identity,
            Preset::new(1, 0).unwrap(),
            Source::Editable,
            |_| {
                released.set(true);
                Err("simulated close failure".into())
            },
        );
        assert!(result.unwrap_err().contains("checked release failed"));
        assert!(released.get());
    }
}
