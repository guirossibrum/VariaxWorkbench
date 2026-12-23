//! Desktop bindings for the shared ordered PODxt receiver.

pub(in crate::editor) use variax_workbench::podxt_ordered::AfterExchange;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(in crate::editor) use variax_workbench::podxt_ordered::{
    ChannelGeneration, Companion, ReceiverClose, RetainedCompletion,
};

pub(in crate::editor) type Dispatch =
    variax_workbench::podxt_ordered::DispatchFor<super::PodxtSaveIngress>;
#[cfg(not(test))]
pub(super) type Receiver<'a> =
    variax_workbench::podxt_ordered::ReceiverFor<'a, super::PodxtSaveIngress>;

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(in crate::editor) use variax_workbench::podxt_ordered::{
    run_fixture, run_fixture_with_companion, run_fixture_with_idle,
};

#[cfg(not(test))]
pub(super) use variax_workbench::podxt_ordered::verify_receiver;
