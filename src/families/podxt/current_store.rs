//! Shared preparation for storing the playing PODxt Live tone.
use line6_devices::family::podxt::{
    EditBuffer, Location, PreparedStore, StoreSource, TonePayload, prepare_tone_store,
};
use std::path::Path;

pub fn prepare(
    directory: Option<&Path>,
    channel: Location,
    tone: Option<&EditBuffer>,
) -> Result<PreparedStore, String> {
    let tone = tone.ok_or("Refresh the current tone before storing.")?;
    let candidate = TonePayload::from_dump(tone)?;
    match directory {
        Some(directory) => {
            prepare_tone_store(directory, channel, StoreSource::Replacement(candidate))
        }
        None => Ok(PreparedStore::replacement(channel, candidate)),
    }
}
