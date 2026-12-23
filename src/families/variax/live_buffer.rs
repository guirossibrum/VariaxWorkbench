//! Shared Variax editor working-buffer preparation and send.
use crate::{
    edit::{TUNING, WIRING},
    hardware_gates::{Gate, VARIAX_LIVE_EDIT_SEND_LOCKED, is_locked},
    host::{HostEngine, HostOptions, HostParameters, ModelLibrary},
    preset::PresetFile,
    session_log::{Disposition, EditorAction, Operation as Trace},
    shared::audition::{WorkingBufferEdit, audition},
};
use line6_devices::{
    family::variax::{
        procedures::{self, Image},
        write::{self, Edit, Program},
    },
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, io::Read, path::Path};

pub const LIVE_PREFERENCES_REQUIRED: &str = "Variax live sends require a local app data directory.";
pub const LIVE_MATH_REQUIRED: &str =
    "Rendered Variax edits require pinned-glibc-corpus-v1 or host-std-v1.";

pub const LIVE_EDIT_LOCK_REASON: &str = "Variax live editing is disabled in this build.";

pub fn live_edit_admission() -> Result<(), &'static str> {
    if VARIAX_LIVE_EDIT_SEND_LOCKED {
        Err(LIVE_EDIT_LOCK_REASON)
    } else {
        Ok(())
    }
}

// Switch path: Replay a Variax draft when the physical selector moves
// Workbench's PCFilterThread settles the last selector event before the
// editor handles AskSave and replays the unsynchronized working copy.
pub const FOLLOW_DRAFT_REPLAY_LOCKED: bool = false;
pub const FOLLOW_DRAFT_REPLAY_LOCK_REASON: &str = "Follow draft replay is disabled in this build.";

pub const FOLLOW_SLOT_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);
pub const FOLLOW_DRAFT_SETTLE: std::time::Duration = std::time::Duration::from_secs(1);

// Switch path: Variax Librarian file audition
// L6Editor.SetCurrentPatch can resend the prior buffer on a cancelled file load.
pub const LIBRARIAN_AUDITION_LOCKED: bool = false;
pub const LIBRARIAN_AUDITION_LOCK_REASON: &str = "Librarian audition is disabled in this build.";

pub fn librarian_audition_admission() -> Result<(), &'static str> {
    if LIBRARIAN_AUDITION_LOCKED {
        Err(LIBRARIAN_AUDITION_LOCK_REASON)
    } else {
        Ok(())
    }
}

pub enum LibrarianRestoreState<T> {
    Pending,
    Interrupted { retained: Option<T> },
}

/// AskSave may decline before the destination is sent. After an audition
/// attempts a send, only the pre-audition snapshot can be restored.
pub fn librarian_restore_target<T>(
    state: LibrarianRestoreState<T>,
    current: Option<T>,
    eligible: impl FnOnce(&T) -> bool,
) -> Option<T> {
    match state {
        LibrarianRestoreState::Pending => current,
        LibrarianRestoreState::Interrupted { retained } => retained,
    }
    .filter(eligible)
}

// Switch path: Variax Send Edit Buffer
// #460: L6VariaxPatchManager.SendDeviceEditBuffer sends one full program.
pub const MANUAL_EDIT_BUFFER_SEND_LOCKED: bool = false;
// Switch path: Variax Get Edit Buffer playback
// #460: L6Editor.SetCurrentPatch sends the adopted or retained model after AskSave.
pub const GET_EDIT_BUFFER_PLAYBACK_LOCKED: bool = false;
pub const GET_PLAYBACK_LOCK_REASON: &str = "Get Edit Buffer playback is disabled in this build.";
pub const MANUAL_SEND_LOCK_REASON: &str = "Send Edit Buffer is disabled in this build.";

#[derive(Clone)]
pub struct Previous {
    pub image: Box<Image>,
    pub tuning_transition: bool,
}

impl Previous {
    pub fn new(image: Box<Image>, before: &PresetFile, after: &PresetFile) -> Self {
        let tuning_enabled = |preset: &PresetFile| preset.model(TUNING).map(|model| model.enabled);
        Self {
            image,
            tuning_transition: tuning_enabled(before) != tuning_enabled(after),
        }
    }
}

pub fn tone_only_change(before: &PresetFile, after: &PresetFile) -> Option<f32> {
    let old = before.parameter(WIRING, 0x200004)?;
    let new = after.parameter(WIRING, 0x200004)?;
    if old.bits == new.bits || old.value_type != 1 || new.value_type != 1 {
        return None;
    }
    let mut comparable = before.clone();
    comparable
        .set_parameter(WIRING, 0x200004, 1, new.bits)
        .ok()?;
    (comparable.as_bytes() == after.as_bytes()).then(|| f32::from_bits(new.bits))
}

pub fn send_tone<L: Link>(
    session: &mut Session<L>,
    position: f32,
    stopping: impl FnMut() -> bool,
) -> Result<(), String> {
    send_edit(session, Edit::Tone(position), stopping, Connection::Scoped)
}

/// Send the tone control while the editor's relay and MIDI session are active.
pub fn send_tone_connected<L: Link>(
    session: &mut Session<L>,
    position: f32,
    stopping: impl FnMut() -> bool,
) -> Result<(), String> {
    send_edit(session, Edit::Tone(position), stopping, Connection::Held)
}

enum Connection {
    Scoped,
    Held,
}

fn send_edit<L: Link>(
    session: &mut Session<L>,
    edit: Edit<'_>,
    stopping: impl FnMut() -> bool,
    connection: Connection,
) -> Result<(), String> {
    audition(
        session,
        EditorSend {
            edit,
            stopping,
            connection,
        },
    )
}

struct EditorSend<'a, F> {
    edit: Edit<'a>,
    stopping: F,
    connection: Connection,
}

impl<F: FnMut() -> bool> WorkingBufferEdit for EditorSend<'_, F> {
    type Output = ();

    fn send<L: Link>(self, session: &mut Session<L>) -> Result<(), String> {
        match self.connection {
            Connection::Scoped => write::edit_editor(session, self.edit, self.stopping),
            Connection::Held => write::edit_editor_connected(session, self.edit, self.stopping),
        }
    }
}

pub struct BufferWrite;

impl GatePolicy for BufferWrite {
    fn allows(&self, operation: Operation) -> bool {
        let gate = match operation {
            Operation::VariaxIdentity => Gate::IdentityRequest,
            Operation::VariaxRead => Gate::CurrentSettingsRead,
            Operation::VariaxEditBufferWrite => Gate::EditBufferWrite,
            _ => return false,
        };
        !is_locked(gate)
    }
}

pub struct PreparedSend {
    name: String,
    image: Image,
    transition: Option<Image>,
}

pub fn prepare_send(
    preferences: Option<&Path>,
    model: &PresetFile,
    previous: Option<&Previous>,
) -> Result<PreparedSend, String> {
    if !model.is_legacy_electric() {
        return Err("Select a legacy electric Variax model first.".into());
    }
    prepare_rendered(&editor_rendering(preferences)?, model, previous)
}

pub fn prepare_recalled_send(
    preferences: Option<&Path>,
    model: &PresetFile,
    recalled: &PresetFile,
) -> Result<(PreparedSend, Previous), String> {
    let source = editor_rendering(preferences)?;
    let image = render(recalled, &source.models, false)?;
    let previous = Previous::new(Box::new(image), recalled, model);
    let prepared = prepare_rendered(&source, model, Some(&previous))?;
    Ok((prepared, previous))
}

pub(crate) fn editor_math_profile_allowed() -> bool {
    matches!(
        crate::math::PROFILE,
        "pinned-glibc-corpus-v1" | "host-std-v1"
    )
}

fn editor_rendering(preferences: Option<&Path>) -> Result<Rendering, String> {
    let preferences = preferences.ok_or(LIVE_PREFERENCES_REQUIRED)?;
    if !editor_math_profile_allowed() {
        return Err(LIVE_MATH_REQUIRED.into());
    }
    Rendering::load(preferences)
}

pub(crate) fn prepare_rendered(
    source: &Rendering,
    model: &PresetFile,
    previous: Option<&Previous>,
) -> Result<PreparedSend, String> {
    let prepare = |muted| {
        let image = render(model, &source.models, muted)?;
        source.verify(&image)?;
        Program::new(model.name(), &image)?;
        Ok::<_, String>(image)
    };
    Ok(PreparedSend {
        name: model.name().into(),
        image: prepare(false)?,
        transition: previous
            .filter(|previous| previous.tuning_transition)
            .map(|_| prepare(true))
            .transpose()?,
    })
}

impl PreparedSend {
    #[cfg(any(
        test,
        all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        )
    ))]
    pub(crate) fn retained(model: &PresetFile, mut image: Image) -> Result<Self, String> {
        // A 0x3b difference leaves the old checksum in the device buffer.
        // A full 0x43 upload requires the checksum for the retained contents.
        procedures::set_firmware_checksum(&mut image);
        Program::new(model.name(), &image)?;
        Ok(Self {
            name: model.name().into(),
            image,
            transition: None,
        })
    }

    pub(crate) fn program(&self) -> Result<Program<'_>, String> {
        Program::new(&self.name, &self.image)
    }

    pub fn send_on<L: Link>(
        &self,
        session: &mut Session<L>,
        previous: Option<&Previous>,
        trace: &Trace,
        stopping: impl Fn() -> bool,
    ) -> Result<Image, String> {
        self.send(session, previous, Some(trace), stopping, Connection::Scoped)
    }

    pub fn send_connected<L: Link>(
        &self,
        session: &mut Session<L>,
        previous: Option<&Previous>,
        trace: Option<&Trace>,
        stopping: impl Fn() -> bool,
    ) -> Result<Image, String> {
        self.send(session, previous, trace, stopping, Connection::Held)
    }

    fn send<L: Link>(
        &self,
        session: &mut Session<L>,
        previous: Option<&Previous>,
        trace: Option<&Trace>,
        stopping: impl Fn() -> bool,
        connection: Connection,
    ) -> Result<Image, String> {
        send_using(
            &self.name,
            &self.image,
            self.transition.as_ref(),
            previous,
            |edit| {
                if let Some(trace) = trace {
                    trace.variax_editor(
                        EditorAction::RenderedSend {
                            math_profile: crate::math::PROFILE,
                        },
                        Disposition::Accepted,
                    );
                }
                send_edit(session, edit, stopping, connection)
            },
        )
    }
}

#[cfg(all(test, feature = "usb"))]
pub(crate) fn send_on<L: Link>(
    session: &mut Session<L>,
    name: &str,
    image: &Image,
    transition: Option<&Image>,
    previous: Option<&Previous>,
    stopping: impl Fn() -> bool,
) -> Result<Image, String> {
    send_using(name, image, transition, previous, |edit| {
        send_edit(session, edit, stopping, Connection::Scoped)
    })
}

fn send_using(
    name: &str,
    image: &Image,
    transition: Option<&Image>,
    previous: Option<&Previous>,
    send: impl FnOnce(Edit<'_>) -> Result<(), String>,
) -> Result<Image, String> {
    let checksum = procedures::PROGRAM_BYTES - 3;
    if transition.is_none()
        && let Some(previous) = previous
        && previous.image[..checksum] == image[..checksum]
    {
        return Ok(*previous.image);
    }
    let next = Program::new(name, image)?;
    let muted = transition
        .map(|bytes| Program::new(name, bytes))
        .transpose()?;
    let baseline = previous.map(|previous| Program::difference_baseline(&previous.image));
    let edit = match (baseline.as_ref(), muted.as_ref()) {
        (Some(previous), Some(transition)) => Edit::AlternateTuning {
            previous,
            transition,
            full: &next,
        },
        (Some(previous), None) => Edit::Difference {
            previous,
            next: &next,
        },
        (None, None) => Edit::Full(&next),
        _ => return Err("The alternate-tuning transition is incomplete.".into()),
    };
    send(edit)?;
    let mut sent = *image;
    if let Some(previous) = previous.filter(|_| muted.is_none()) {
        sent[checksum..].copy_from_slice(&previous.image[checksum..]);
    }
    Ok(sent)
}

pub fn render(preset: &PresetFile, models: &ModelLibrary, muted: bool) -> Result<Image, String> {
    let parameters = HostParameters::from_preset(preset)?;
    let settings = parameters.map(HostOptions {
        muted,
        ..Default::default()
    })?;
    let generated = HostEngine::new(models).generate(&settings)?;
    Ok(parameters.finish(preset.name(), &settings, generated.packed()))
}

pub struct Rendering {
    pub models: Cow<'static, ModelLibrary>,
    reference: Option<String>,
}

impl Rendering {
    pub fn load(preferences: &Path) -> Result<Self, String> {
        let directory = preferences.with_file_name("variax-live-reference");
        match std::fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                models: Cow::Borrowed(ModelLibrary::built_in()?),
                reference: None,
            }),
            Err(error) => Err(format!("{}: {error}", directory.display())),
            Ok(_) => Ok(Self {
                models: Cow::Owned(ModelLibrary::load_manifest(&directory.join("models.tsv"))?),
                reference: Some(open_reference(&directory.join("workbench.sha256"))?),
            }),
        }
    }

    pub fn verify(&self, image: &Image) -> Result<(), String> {
        let Some(reference) = &self.reference else {
            return Ok(());
        };
        let digest = format!("{:x}", Sha256::digest(image));
        if reference
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .any(|expected| expected.eq_ignore_ascii_case(&digest))
        {
            Ok(())
        } else {
            Err("The rendered Variax program has no matching Mac Workbench reference.".into())
        }
    }
}

fn open_reference(path: &Path) -> Result<String, String> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let facts = crate::path_facts(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !facts.regular_file || facts.len > LIMIT {
        return Err("Expected a bounded Workbench program reference file.".into());
    }
    let mut text = String::new();
    crate::open_regular_file(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_string(&mut text))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if text.len() as u64 > LIMIT {
        return Err("The Workbench program reference file is too large.".into());
    }
    Ok(text)
}

#[cfg(test)]
#[test]
fn bundled_default_and_strict_local_reference() {
    let tmp = tempfile::tempdir().unwrap();
    let preferences = tmp.path().join("preferences.toml");
    let source = Rendering::load(&preferences).unwrap();
    assert_eq!(source.models.bodies.len(), 28);
    source
        .verify(&[0; line6_devices::family::variax::procedures::PROGRAM_BYTES])
        .unwrap();

    let directory = tmp.path().join("variax-live-reference");
    std::fs::create_dir(&directory).unwrap();
    assert!(Rendering::load(&preferences).is_err());
    std::fs::write(directory.join("models.tsv"), "").unwrap();
    std::fs::write(directory.join("workbench.sha256"), "invalid").unwrap();
    let source = Rendering::load(&preferences).unwrap();
    assert!(source.models.bodies.is_empty());
    assert!(
        source
            .verify(&[0; line6_devices::family::variax::procedures::PROGRAM_BYTES])
            .is_err()
    );
}

#[cfg(test)]
#[test]
fn librarian_restore_qualifies_the_target_without_falling_back_after_audition() {
    use LibrarianRestoreState::{Interrupted, Pending};

    let cases = [
        (Pending, Some("current"), Some("current")),
        (Pending, None, None),
        (Pending, Some("ineligible"), None),
        (
            Interrupted {
                retained: Some("retained"),
            },
            Some("current"),
            Some("retained"),
        ),
        (Interrupted { retained: None }, Some("current"), None),
        (
            Interrupted {
                retained: Some("ineligible"),
            },
            Some("current"),
            None,
        ),
    ];
    for (state, current, expected) in cases {
        assert_eq!(
            librarian_restore_target(state, current, |target| *target != "ineligible"),
            expected
        );
    }
}
