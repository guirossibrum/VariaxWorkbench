//! Desktop bindings for the shared ordered PODxt receiver.

pub(in crate::editor) use variax_workbench::podxt_ordered::{
    AfterExchange, ChannelGeneration, Companion, ReceiverClose, RetainedCompletion,
};

pub(in crate::editor) type Dispatch =
    variax_workbench::podxt_ordered::DispatchFor<super::PodxtSaveIngress>;
#[cfg(not(test))]
pub(super) type Receiver<'a> =
    variax_workbench::podxt_ordered::ReceiverFor<'a, super::PodxtSaveIngress>;

#[cfg(test)]
pub(in crate::editor) use variax_workbench::podxt_ordered::{
    run_fixture, run_fixture_with_companion, run_fixture_with_idle,
};

#[cfg(not(test))]
pub(super) use variax_workbench::podxt_ordered::verify_receiver;
