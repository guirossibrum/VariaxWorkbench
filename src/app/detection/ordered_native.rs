//! The checked Linux parent lease owns both the ordered ALSA reader and the
//! scoped interface-1 worker. Neither route reacquires the rig.
use super::{
    ordered::{Companion, Receiver},
    variax_companion::Dispatch,
};
use line6_devices::{device_lock::FollowDeviceLock, transport::rawmidi::ScopedRawMidiLink};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn run(
    receiver: Receiver<'_>,
    rig: &FollowDeviceLock<'_>,
    link: ScopedRawMidiLink<'_>,
    cancel: &AtomicBool,
    revalidate: impl Fn() -> Result<(), String>,
    companion: &Dispatch,
    yield_requested: impl Fn() -> bool,
) -> Result<(), String> {
    let parent = receiver.attachment;
    companion.set_presence_gate(receiver.dispatch.presence_gate());
    let result = receiver.run_scoped(
        link,
        || cancel.load(Ordering::Acquire),
        yield_requested,
        revalidate,
        |link| link.finish().map_err(|error| error.to_string()),
        Companion {
            serve: |cancelled: &dyn Fn() -> bool| companion.serve(parent, rig.rig(), cancelled),
            stop: || companion.stop(),
            presence: |notice| companion.observe_presence(notice),
        },
    );
    companion.checked_parent_release(parent, &result);
    if result.is_err() {
        rig.cleanup_failed();
    }
    result
}
