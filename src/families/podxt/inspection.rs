//! Shared PODxt diagnostic and confirmation views.

use line6_devices::family::podxt::{
    self, Control, EditBuffer, Global, LiveControl, PreparedStore, ReadCommand, Setting,
};

pub fn diagnostic_reads() -> impl Iterator<Item = (ReadCommand, &'static str)> {
    [
        ReadCommand::Current,
        ReadCommand::Library,
        ReadCommand::Packs,
        ReadCommand::Globals,
    ]
    .into_iter()
    .map(|command| (command, diagnostic_read_title(command)))
}

pub const fn diagnostic_read_title(command: ReadCommand) -> &'static str {
    match command {
        ReadCommand::Current => "Read current tone (diagnostic snapshot)",
        ReadCommand::Library => "Read library",
        ReadCommand::Refresh { .. }
        | ReadCommand::RefreshProgram
        | ReadCommand::RefreshEdited { .. } => "Refresh",
        ReadCommand::Packs => "Read installed packs",
        ReadCommand::Globals => "Read globals",
        ReadCommand::ToneBank => "Read tone channels",
        ReadCommand::Tuner => "Start tuner",
        ReadCommand::Follow => "Follow the POD",
    }
}

pub const CHANNEL_COPY_ACTION: &str = "Open as file copy";

pub fn global_line(field: Global, value: Option<u16>) -> String {
    format!(
        "{} · {}",
        field.name(),
        value.map_or("No reply".into(), |raw| podxt::signed(raw).to_string())
    )
}

pub fn tone_summary(tone: &EditBuffer) -> String {
    format!(
        "{} · {} · {} · Drive {:.0}% · {:.1} BPM",
        tone.amp().name,
        tone.cab().name,
        tone.reverb().name,
        tone.knob(13) * 100.0,
        tone.tempo_bpm(),
    )
}

pub fn tone_control_lines(tone: &EditBuffer) -> impl Iterator<Item = String> + '_ {
    Control::ALL
        .into_iter()
        .map(LiveControl::Basic)
        .chain(Setting::ALL.into_iter().map(LiveControl::Additional))
        .map(move |control| {
            format!(
                "{} · {}",
                control.name(),
                control.describe(control.read(tone))
            )
        })
}

pub fn store_confirmation_lines(prepared: &PreparedStore) -> Vec<String> {
    let mut lines = Vec::new();
    if prepared.has_baseline() {
        lines.push(format!("Verified backup · {}", prepared.original_name()));
    }
    lines.extend([
        format!("Candidate · {}", prepared.candidate_name()),
        format!(
            "Type {} to confirm the destination.",
            prepared.confirmation()
        ),
    ]);
    lines
}

pub fn comparison_text(source: &str, comparison: &podxt::RecallComparison) -> String {
    use std::fmt::Write as _;

    let mut text = source.to_owned();
    if comparison.name_changed {
        text.push_str("\nTone name differs.");
    }
    for &difference in &comparison.controls {
        let label = difference.name().unwrap_or("Unidentified control");
        let category = if difference.volatile() {
            " · volatile live state"
        } else {
            ""
        };
        let _ = write!(
            text,
            "\n{label}, CC {}{category} · playing {}, saved {}",
            difference.cc, difference.playing, difference.saved,
        );
    }
    if !comparison.opaque_offsets.is_empty() {
        let offsets = comparison
            .opaque_offsets
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>();
        let _ = write!(
            text,
            "\nOpaque dump offsets (zero-based) {}",
            offsets.join(", ")
        );
    }
    text
}
