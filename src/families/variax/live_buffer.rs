//! Shared Variax editor working-buffer preparation and verified send.
use crate::{
    edit::TUNING,
    hardware_gates::{Gate, is_locked},
    host::{HostEngine, HostOptions, HostParameters, ModelLibrary},
    preset::PresetFile,
    variax_library::{CompletedVariaxBackup, LibraryPreferences},
};
use line6_devices::{
    family::variax::{
        procedures::{self, BufferEdit, Image},
        write::Program,
    },
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, io::Read, path::Path, time::Duration};

pub const DEBOUNCE: Duration = Duration::from_millis(120);
pub const LIVE_EDIT_LOCK_REASON: &str = "Live editing awaits its first owner test.";

pub const MANUAL_EDIT_BUFFER_SEND_LOCKED: bool = true;
pub const MANUAL_SEND_LOCK_REASON: &str = "Send Edit Buffer awaits its first owner test.";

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
    let preferences = preferences.ok_or("Variax live sends require a local app data directory.")?;
    require_backup(preferences)?;
    let source = rendering(preferences)?;
    prepare_rendered(&source, model, previous)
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
    pub fn send_on<L: Link>(
        &self,
        session: &mut Session<L>,
        previous: Option<&Previous>,
        stopping: impl Fn() -> bool,
    ) -> Result<Image, String> {
        send_on(
            session,
            &self.name,
            &self.image,
            self.transition.as_ref(),
            previous,
            stopping,
        )
    }
}

pub(crate) fn send_on<L: Link>(
    session: &mut Session<L>,
    name: &str,
    image: &Image,
    transition: Option<&Image>,
    previous: Option<&Previous>,
    stopping: impl Fn() -> bool,
) -> Result<Image, String> {
    let next = Program::new(name, image)?;
    let muted = transition
        .map(|bytes| Program::new(name, bytes))
        .transpose()?;
    if let Some(previous) = previous {
        // Other rig users may have changed the buffer between lock holders.
        let actual = procedures::read_buffer(session, &stopping, |_| Ok(()))?;
        procedures::compare_image(&actual, &previous.image, "Prior edit-buffer verification")?;
    }
    let edit = match (previous, muted.as_ref()) {
        (Some(previous), Some(transition)) if previous.tuning_transition => {
            BufferEdit::AlternateTuning {
                previous: &previous.image,
                transition,
                full: &next,
            }
        }
        (Some(previous), None) if !previous.tuning_transition => BufferEdit::Difference {
            previous: &previous.image,
            next: &next,
        },
        (None, None) => BufferEdit::Full(&next),
        _ => return Err("The alternate-tuning transition is incomplete.".into()),
    };
    procedures::send_buffer_verified(
        session,
        edit,
        "Editor working-buffer verification",
        stopping,
        || Ok(|_| Ok(())),
    )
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

pub fn require_backup(preferences: &Path) -> Result<CompletedVariaxBackup, String> {
    LibraryPreferences::new(preferences)
        .latest_variax_library()
        .ok_or("Variax writes require a verified library backup.".into())
}

pub fn rendering(preferences: &Path) -> Result<Rendering, String> {
    if crate::math::PROFILE != "host-std-v1" {
        return Err("Variax writes require the verified host-std-v1 math profile.".into());
    }
    Rendering::load(preferences)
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
