//! Send a family-specific edit on the editor's already admitted session.
use crate::hardware_gates::{Gate, run_if_unlocked};
use line6_devices::session::{Link, Session};

pub(crate) trait WorkingBufferEdit {
    type Output;

    fn send<L: Link>(self, session: &mut Session<L>) -> Result<Self::Output, String>;
}

pub(crate) fn audition<L: Link, E: WorkingBufferEdit>(
    session: &mut Session<L>,
    edit: E,
) -> Result<E::Output, String> {
    run_if_unlocked(Gate::EditBufferWrite, || edit.send(session))
}
