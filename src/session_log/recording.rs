use serde::Serialize;

use crate::pod_audio::RecordRoute;
use crate::recording::{ClockSelection, InputSelection};

use super::{Control, Disposition, Operation, UiAction};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "id", rename_all = "snake_case")]
pub enum RecordingAction {
    SelectRoute { route: RecordRoute },
    SelectClock { clock: ClockSelection },
    SelectInput { input: InputSelection },
    InspectPodxt,
    CheckExternal,
    LoadWav,
    Start,
    Feed,
    Stop,
    Cancel,
    Save { format: RecordingFormat, quit: bool },
    Close,
    QuitKeep,
    QuitDiscard,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingFormat {
    Wav,
    Aiff,
}

impl Operation {
    pub fn recording(&self, action: RecordingAction, disposition: Disposition) {
        self.ui(
            Control::Recording,
            UiAction::Recording { action },
            disposition,
        );
    }
}
