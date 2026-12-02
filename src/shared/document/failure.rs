//! Thread-local filesystem fault injection for the save path.
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Create,
    Write,
    Sync,
    Cancel,
    Publish,
}

pub(crate) const STAGES: [Stage; 5] = [
    Stage::Create,
    Stage::Write,
    Stage::Sync,
    Stage::Cancel,
    Stage::Publish,
];

thread_local! {
    static FAILURE: Cell<Option<Stage>> = const { Cell::new(None) };
}

pub(crate) fn fail_at<T>(stage: Stage, save: impl FnOnce() -> T) -> T {
    struct Reset(Option<Stage>);
    impl Drop for Reset {
        fn drop(&mut self) {
            FAILURE.set(self.0);
        }
    }
    let _reset = Reset(FAILURE.replace(Some(stage)));
    save()
}

pub(super) fn check(stage: Stage) -> Result<(), String> {
    if FAILURE.get() == Some(stage) {
        Err(format!("Injected save failure at {stage:?}"))
    } else {
        Ok(())
    }
}
