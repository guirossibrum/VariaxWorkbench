//! Shared policies and display limits for editor and CLI device readers.

use crate::hardware_gates::{self, Gate};
use line6_devices::{
    family::podxt::ReadCommand,
    gate::{GatePolicy, Operation},
};

pub const FOLLOW_CONTROLLER_SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

pub const TUNER_IN_TUNE_CENTS: i16 = 2;
pub const TUNER_METER_LIMIT_CENTS: i16 = 50;

pub const PODXT_PENDING_REPLY: &str = "A PODxt reply may still be pending or the link did not close cleanly. Reconnect the PODxt Live before using device actions.";

pub struct VariaxFollowPolicy;

impl GatePolicy for VariaxFollowPolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::VariaxIdentity => !hardware_gates::is_locked(Gate::IdentityRequest),
            Operation::VariaxRead => !hardware_gates::is_locked(Gate::CurrentSettingsRead),
            _ => false,
        }
    }
}

pub struct PodxtEditorReadPolicy(pub ReadCommand);

impl GatePolicy for PodxtEditorReadPolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::PodxtIdentity => !hardware_gates::is_locked(Gate::CurrentSettingsRead),
            Operation::PodxtRead => {
                matches!(
                    self.0,
                    ReadCommand::Current
                        | ReadCommand::Follow
                        | ReadCommand::Refresh { initial: true }
                        | ReadCommand::RefreshEdited { .. }
                ) && !hardware_gates::is_locked(Gate::CurrentSettingsRead)
            }
            Operation::PodxtPackQuery => {
                matches!(
                    self.0,
                    ReadCommand::Packs | ReadCommand::Refresh { .. } | ReadCommand::RefreshProgram
                ) && !hardware_gates::is_locked(Gate::CurrentSettingsRead)
            }
            Operation::PodxtGlobalRead => {
                matches!(
                    self.0,
                    ReadCommand::Globals
                        | ReadCommand::Tuner
                        | ReadCommand::Refresh { initial: true }
                        | ReadCommand::RefreshProgram
                        | ReadCommand::RefreshEdited { .. }
                ) && !hardware_gates::is_locked(Gate::CurrentSettingsRead)
            }
            Operation::PodxtTunerMode => {
                self.0 == ReadCommand::Tuner
                    && !hardware_gates::is_locked(Gate::CurrentSettingsRead)
            }
            Operation::PodxtLibraryRead => {
                matches!(
                    self.0,
                    ReadCommand::Library
                        | ReadCommand::ToneBank
                        | ReadCommand::Follow
                        | ReadCommand::Refresh { .. }
                        | ReadCommand::RefreshProgram
                ) && !hardware_gates::is_locked(Gate::FullBackupRead)
            }
            _ => false,
        }
    }
}
