use variax_workbench::ui::chrome::DocumentStatus;

use super::*;
use diagnostics::{PodxtCommandInput, PodxtFileControl, PodxtGesture, PodxtInput, PodxtSelection};
use line6_devices::backup::LoadedPodxt;
use line6_devices::family::podxt::profile::SharcLayout;
use line6_devices::family::podxt::{BankKind, EditBuffer, Location, TonePayload};
use pod_preset::{
    ContainerKind, PodControl, PodModelChange, PodTone, PodxtSettingsBuffer, pod_parameter_table,
};
use variax_workbench::{
    document::{
        ask_save_message, ask_save_write_error, continue_after_failed_named_ask_save,
        matching_patch_path,
    },
    podxt_live_actions::direct::EQ_BANDS,
    ui::{assets, chrome, controls, knob::Knob, podxt_art, theme},
};

use variax_workbench::podxt_live_actions::linked_variax::Panel as VariaxPanel;

mod linked_variax;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Block {
    Gate,
    Wah,
    Stomp,
    #[default]
    Amp,
    Comp,
    Eq,
    Vol,
    Mod,
    Delay,
    Reverb,
}

impl Block {
    const MOVABLE: [Self; 4] = [Self::Vol, Self::Mod, Self::Delay, Self::Reverb];

    fn diagnostic(self) -> variax_workbench::session_log::PodxtStageBlock {
        use variax_workbench::session_log::PodxtStageBlock as Value;
        match self {
            Self::Gate => Value::Gate,
            Self::Wah => Value::Wah,
            Self::Stomp => Value::Stomp,
            Self::Amp => Value::Amp,
            Self::Comp => Value::Comp,
            Self::Eq => Value::Eq,
            Self::Vol => Value::Vol,
            Self::Mod => Value::Mod,
            Self::Delay => Value::Delay,
            Self::Reverb => Value::Reverb,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Gate => "Gate",
            Self::Wah => "Wah",
            Self::Stomp => "Stomp",
            Self::Amp => "Amp",
            Self::Comp => "Comp",
            Self::Eq => "EQ",
            Self::Vol => "Volume",
            Self::Mod => "Mod",
            Self::Delay => "Delay",
            Self::Reverb => "Reverb",
        }
    }

    fn group(self) -> &'static str {
        self.diagnostic().group()
    }

    fn enable(self) -> Option<&'static str> {
        Some(match self {
            Self::Gate => "GATE_ENABLE",
            Self::Wah => "WAH_ENABLE",
            Self::Stomp => "STOMP_ENABLE",
            Self::Amp => "AMP_ENABLE",
            Self::Comp => "COMP_ENABLE",
            Self::Eq => "EQ_ENABLE",
            Self::Vol => return None,
            Self::Mod => "MOD_ENABLE",
            Self::Delay => "DELAY_ENABLE",
            Self::Reverb => "REVERB_ENABLE",
        })
    }

    fn route(self) -> Option<&'static str> {
        match self {
            Self::Vol => Some("VOL_PEDAL_PREPOST"),
            Self::Mod => Some("MOD_PREPOST"),
            Self::Delay => Some("DELAY_PREPOST"),
            Self::Reverb => Some("REVERB_PREPOST"),
            _ => None,
        }
    }

    fn color(self) -> Color32 {
        match self {
            Self::Gate | Self::Eq => Color32::from_rgb(116, 193, 205),
            Self::Wah | Self::Comp => theme::MUTED,
            Self::Stomp => theme::OK,
            Self::Amp => theme::VARIAX,
            Self::Vol => theme::HD,
            Self::Mod => Color32::from_rgb(153, 161, 238),
            Self::Delay => Color32::from_rgb(234, 151, 187),
            Self::Reverb => Color32::from_rgb(217, 167, 121),
        }
    }

    fn skin(self, model: Option<u32>, tone: &PodTone) -> Option<&'static str> {
        use podxt_art::Block as ArtBlock;

        let (block, fixed_slots): (_, &[u32]) = match self {
            Self::Gate => (ArtBlock::Gate, &[0x0002_0000]),
            Self::Wah => (ArtBlock::Wah, &[]),
            Self::Stomp => (ArtBlock::Stomp, &[]),
            Self::Amp => (ArtBlock::Amp, &[]),
            Self::Comp => (ArtBlock::Compressor, &[0x0005_0000]),
            Self::Eq => (ArtBlock::Eq, &[pod_preset::PODXT_EQ_SLOT]),
            Self::Vol => (ArtBlock::Volume, &[0x0002_0001, 0x0005_0002]),
            Self::Mod => (ArtBlock::Mod, &[]),
            Self::Delay => (ArtBlock::Delay, &[]),
            Self::Reverb => (ArtBlock::Reverb, &[]),
        };
        let id = if fixed_slots.is_empty() {
            model
        } else {
            let mut models = tone
                .models()
                .iter()
                .filter(|model| fixed_slots.contains(&model.slot));
            let found = models.next()?;
            if models.next().is_some() {
                return None;
            }
            Some(found.model_id)
        };
        podxt_art::model_key(block, id)
    }

    #[cfg(test)]
    fn test_id(self) -> &'static str {
        match self {
            Self::Amp => "pod-block-amp",
            Self::Stomp => "pod-block-stomp",
            Self::Mod => "pod-block-mod",
            Self::Delay => "pod-block-delay",
            Self::Eq => "pod-block-eq",
            Self::Gate => "pod-block-gate",
            Self::Wah => "pod-block-wah",
            Self::Comp => "pod-block-comp",
            Self::Vol => "pod-block-volume",
            Self::Reverb => "pod-block-reverb",
        }
    }
}

const CURRENT_STAGE: usize = usize::MAX;

#[derive(Clone, Copy, Default)]
enum StageSource {
    #[default]
    File,
    BassCollection,
    Default,
    #[cfg(feature = "usb")]
    ManualEditBuffer,
    Backup(Option<Location>),
    DeviceCopy(Location),
    HistoricalCopy(Location),
}

#[derive(Clone, Copy)]
pub(super) enum StageSave {
    Explicit,
    Open,
    Close(usize),
    #[cfg(feature = "usb")]
    InitialRefresh,
}

pub(super) struct StageDocument {
    #[cfg(feature = "usb")]
    audition: bool,
    library: Library,
    bundle: Option<pod_preset::PodBundleLibrary>,
    source: StageSource,
    path: Option<PathBuf>,
    retagged: bool,
    bass_translation: bool,
    from_bass_collection: bool,
}

impl StageDocument {
    fn parse(
        bytes: Vec<u8>,
        source: StageSource,
        path: Option<PathBuf>,
    ) -> Result<Self, pod_preset::ToneError> {
        let bass_translation = PodTone::needs_bass_live_translation(&bytes);
        let (library, bundle, retagged) = pod_preset::parse_podxt_editor_draft(bytes)?;
        Ok(Self {
            #[cfg(feature = "usb")]
            audition: false,
            library,
            bundle,
            from_bass_collection: matches!(source, StageSource::BassCollection),
            source: if matches!(source, StageSource::BassCollection) {
                StageSource::File
            } else {
                source
            },
            path: if retagged { None } else { path },
            retagged,
            bass_translation,
        })
    }
}

pub(super) fn decode_tone(dump: &EditBuffer, kind: BankKind) -> Option<PodTone> {
    pod_preset::podxt_tone_from_dump(dump, kind).ok()
}

#[derive(Default)]
pub(super) struct Stage {
    block: Block,
    connection: Option<(tabs::Connection, detection::DeviceSupport)>,
    art: HashMap<&'static str, assets::UiImage>,
    tap: Option<(ToneControlScope, Instant)>,
    tempo_drag: Option<(ToneControlScope, f64)>,
    direct_tap: Option<Instant>,
    #[cfg(test)]
    pub(super) direct_tap_now: Option<Instant>,
    direct_tempo_text: Option<(ToneControlScope, String)>,
    eq_drag: Option<(ToneControlScope, usize)>,
    amp_di: bool,
    variax_panel: VariaxPanel,
    preferences: Option<PathBuf>,
    pub(super) backup: Option<LoadedPodxt>,
    source: StageSource,
    pub(super) path: Option<PathBuf>,
    pending_warning: Option<(StageDocument, Option<diagnostics::CommandLog>)>,
    hide_translation_warning: bool,
    collection_warning: bool,
    pending_document: Option<StageDocument>,
    pending_document_log: Option<diagnostics::CommandLog>,
    pending_filename: Option<(StageSave, diagnostics::CommandLog)>,
    #[cfg(feature = "usb")]
    pending_initial_refresh: bool,
    #[cfg(feature = "usb")]
    initial_refresh_decision: Option<variax_workbench::podxt_initial_refresh::InitialRefresh>,
    #[cfg(feature = "usb")]
    initial_refresh_attachment: Option<u64>,
    #[cfg(feature = "usb")]
    keep_file_after_initial_refresh: bool,
    pub(super) text_draft_log: Option<variax_workbench::session_log::Operation>,
    #[cfg(feature = "usb")]
    pub(super) view_current: bool,
    #[cfg(feature = "usb")]
    library_highlight: Option<Location>,
}

impl Stage {
    pub(super) fn observe(&mut self, device: Option<&tabs::DeviceTab>) {
        let connection = device.map(|tab| (tab.connection, tab.device.support.clone()));
        #[cfg(feature = "usb")]
        if connection != self.connection {
            self.library_highlight = None;
            self.direct_tap = None;
            self.direct_tempo_text = None;
        }
        self.connection = connection;
    }

    #[cfg(feature = "usb")]
    pub(super) fn reveal_playing_channel(&mut self) {
        self.library_highlight = None;
        self.view_current = true;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ToneControlScope {
    File {
        generation: u64,
        index: usize,
    },
    #[cfg(feature = "usb")]
    Playing(Option<u16>),
}

fn ordered_blocks(is_pre: impl Fn(Block) -> bool) -> Vec<Block> {
    let mut ordered = vec![Block::Gate, Block::Wah, Block::Stomp];
    ordered.extend(Block::MOVABLE.into_iter().filter(|&block| is_pre(block)));
    ordered.extend([Block::Amp, Block::Comp, Block::Eq]);
    ordered.extend(Block::MOVABLE.into_iter().filter(|&block| !is_pre(block)));
    ordered
}

fn get<'a>(rows: &'a [PodControl<'static>], key: &str) -> Option<&'a PodControl<'static>> {
    rows.iter().find(|row| row.parameter.key == key)
}

fn choice<'a>(row: &'a PodControl<'_>) -> Option<&'a str> {
    let bits = row.bits?;
    row.choices
        .iter()
        .find(|(value, _)| *value == bits)
        .map(|(_, text)| text.as_ref())
        .or_else(|| {
            row.parameter
                .catalog
                .as_ref()
                .and_then(|_| pod_parameter_table().model_name(bits))
        })
}

fn value(row: &PodControl<'_>) -> Option<f64> {
    row.bits.and_then(|bits| row.displayed(bits))
}

fn label_for_slot(kind: ContainerKind, preset: usize, collection: bool) -> String {
    match (kind, collection) {
        (ContainerKind::L6pa, false) if preset < 128 => {
            format!("{}{}", preset / 4 + 1, ['A', 'B', 'C', 'D'][preset % 4])
        }
        _ => (preset + 1).to_string(),
    }
}

impl PodxtEditor {
    pub(super) fn initialize_stage(&mut self, preferences: Option<PathBuf>) {
        self.stage.backup = preferences
            .as_deref()
            .and_then(pod_preset::latest_podxt_backup);
        self.stage.variax_panel = preferences
            .as_deref()
            .and_then(linked_variax::load_panel)
            .unwrap_or_default();
        self.stage.preferences = preferences;
        self.load_general_preferences();
    }

    pub(super) fn load_general_preferences(&mut self) {
        use variax_workbench::variax_preferences::{EditorFamily, load};
        if let Some(path) = &self.stage.preferences {
            match load(&EditorFamily::Podxt.settings_path(path)) {
                Ok(settings) => {
                    self.parameter_panel.packs = settings.podxt_installed_packs;
                    self.locker.files.apply_preferences(&settings);
                }
                Err(error) => self.pod_message = error,
            }
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn remember_known_packs(&mut self, packs: u8) {
        self.parameter_panel.packs = packs;
        if let Some(path) = &self.stage.preferences
            && let Err(error) =
                variax_workbench::variax_preferences::remember_podxt_packs(path, packs)
        {
            self.pod_message = error;
        }
    }

    pub(super) fn general_author(&self) -> String {
        use variax_workbench::variax_preferences::{EditorFamily, load};
        self.stage
            .preferences
            .as_deref()
            .and_then(|path| load(&EditorFamily::Podxt.settings_path(path)).ok())
            .map_or_else(String::new, |settings| settings.default_author)
    }

    fn open_fallback_tone(&mut self) {
        let from_backup = self.stage.backup.as_ref().and_then(|backup| {
            let last = backup
                .after
                .as_ref()
                .or(backup.before.as_ref())
                .or_else(|| backup.entries.first().map(|entry| &entry.tone))?;
            decode_tone(last, BankKind::Tones)
        });
        let (tone, source) = if let Some(tone) = from_backup {
            (tone, StageSource::Backup(None))
        } else {
            (
                PodTone::new_podxt_tone_with_author("Default Tone", &self.general_author())
                    .unwrap_or_else(|_| {
                        PodTone::new_podxt_tone("Default Tone").expect("valid PODxt default")
                    }),
                StageSource::Default,
            )
        };
        self.open_stage_copy(tone, source);
        self.pod_message.clear();
    }

    fn open_stage_copy(&mut self, tone: PodTone, source: StageSource) {
        self.request_stage_document(tone.into_bytes(), source, None);
    }

    pub(super) fn open_stage_startup_file(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        if let Ok(view) = pod_preset::BassPodCollection::parse(&bytes) {
            self.locker.files.show_bass(view);
            return Ok(());
        }
        if let Ok(view) = pod_preset::MixedPodCollection::parse(&bytes) {
            self.locker.files.show_mixed(view);
            return Ok(());
        }
        let document = StageDocument::parse(bytes, StageSource::File, Some(path))
            .map_err(|error| error.detail())?;
        self.adopt_stage_document(document);
        Ok(())
    }

    pub(in crate::editor) fn open_dialog(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        if self.busy() || self.stage_has_pending_document() {
            diagnostics::record(ctx, PodxtAction::OpenToneFile, Disposition::Blocked);
            return;
        }
        diagnostics::pick_logged(
            services,
            ctx,
            PodxtAction::OpenToneFile,
            PickRequest::OpenTone,
            |editor, path, _, log| match tabs::open_candidate(
                &path,
                pod_preset::BUNDLE_BYTES_CEILING,
            ) {
                Ok(bytes) => editor.request_stage_document_logged(
                    bytes,
                    StageSource::File,
                    Some(path),
                    Some(log.clone()),
                ),
                Err(error) => {
                    log.result(false);
                    editor.pod_message = error;
                }
            },
        );
    }

    #[cfg(test)]
    pub(super) fn open_stage_document(&mut self, bytes: Vec<u8>) {
        self.request_stage_document(bytes, StageSource::File, None);
    }

    pub(super) fn open_created_document(&mut self, bytes: Vec<u8>, log: diagnostics::CommandLog) {
        self.request_stage_document_logged(bytes, StageSource::File, None, Some(log));
    }

    pub(super) fn open_locker_document(
        &mut self,
        document: locker::Document,
        #[cfg(feature = "usb")] ctx: &egui::Context,
    ) {
        let (source, bytes, path, log) = match document {
            locker::Document::File(path, bytes, log) => (StageSource::File, bytes, Some(path), log),
            locker::Document::BassMember(bytes, log) => {
                (StageSource::BassCollection, bytes, None, log)
            }
            locker::Document::LibraryTone(tone, log) => {
                (StageSource::File, tone.into_bytes(), None, log)
            }
            locker::Document::Backup(slot, tone, log) => (
                StageSource::Backup(Some(slot)),
                tone.into_bytes(),
                None,
                log,
            ),
            #[cfg(feature = "usb")]
            locker::Document::Device(slot, tone, log) => {
                (StageSource::DeviceCopy(slot), tone.into_bytes(), None, log)
            }
            #[cfg(feature = "usb")]
            locker::Document::BundleAudition(payload, log) => {
                self.send_locker_bundle_audition(ctx, payload, log);
                return;
            }
            #[cfg(feature = "usb")]
            locker::Document::ApplySetup { tone, log, .. } => {
                self.apply_locker_setup(ctx, tone, log);
                return;
            }
        };
        #[cfg(feature = "usb")]
        if self.live.connected()
            && matches!(
                log.action,
                PodxtAction::AuditionLockerFile
                    | PodxtAction::PreviewLibraryTone
                    | PodxtAction::OpenLockerFile
            )
            && let Ok(setup) = PodTone::parse(bytes.clone())
            && setup.require_live_target().is_ok()
            && setup.container() != ContainerKind::L6pa
        {
            self.apply_locker_setup(ctx, setup, log.child(PodxtAction::ApplyLockerSetup));
            return;
        }
        self.request_stage_document_with_context(
            bytes,
            source,
            path,
            Some(log),
            #[cfg(feature = "usb")]
            Some(ctx),
        );
    }

    fn request_stage_document(
        &mut self,
        bytes: Vec<u8>,
        source: StageSource,
        path: Option<PathBuf>,
    ) {
        self.request_stage_document_logged(bytes, source, path, None);
    }

    fn request_stage_document_logged(
        &mut self,
        bytes: Vec<u8>,
        source: StageSource,
        path: Option<PathBuf>,
        log: Option<diagnostics::CommandLog>,
    ) {
        self.request_stage_document_with_context(
            bytes,
            source,
            path,
            log,
            #[cfg(feature = "usb")]
            None,
        );
    }

    fn request_stage_document_with_context(
        &mut self,
        bytes: Vec<u8>,
        source: StageSource,
        path: Option<PathBuf>,
        log: Option<diagnostics::CommandLog>,
        #[cfg(feature = "usb")] ctx: Option<&egui::Context>,
    ) {
        if path.is_some() && path == self.stage.path {
            if let Some(log) = log {
                log.finish(Disposition::NoOp);
            }
            return;
        }
        if let Ok(view) = pod_preset::BassPodCollection::parse(&bytes) {
            self.locker.files.show_bass(view);
            if let Some(log) = log {
                log.result(true);
            }
            return;
        }
        if log.as_ref().is_some_and(|entry| {
            matches!(
                entry.action,
                PodxtAction::OpenToneFile | PodxtAction::OpenLockerFile
            )
        }) && let Ok(view) = pod_preset::MixedPodCollection::parse(&bytes)
        {
            self.locker.files.show_mixed(view);
            if let Some(log) = log {
                log.result(true);
            }
            return;
        }
        let document = match StageDocument::parse(bytes, source, path) {
            Ok(document) => document,
            Err(error) => {
                if let Some(log) = log {
                    log.result(false);
                }
                self.pod_message = error.detail();
                return;
            }
        };
        #[cfg(feature = "usb")]
        let document = {
            let mut document = document;
            document.audition = ctx.is_some()
                && self.live.connected()
                && document.bundle.is_none()
                && document
                    .library
                    .tone(0)
                    .is_some_and(|tone| tone.require_live_target().is_ok())
                && log.as_ref().is_some_and(|log| {
                    matches!(
                        log.action,
                        PodxtAction::AuditionLockerFile
                            | PodxtAction::PreviewLibraryTone
                            | PodxtAction::OpenLockerFile
                    )
                });
            if document.audition
                && let Err(reason) = variax_workbench::podxt_edit_buffer::send_admission()
            {
                if let Some(log) = log {
                    log.child(PodxtAction::AuditionConnectedLockerTone)
                        .finish(Disposition::Blocked);
                    log.finish(Disposition::Blocked);
                }
                self.pod_message = reason.into();
                self.live.patch_error(reason.into());
                return;
            }
            document
        };
        if document.from_bass_collection
            && !self.optional_warning_hidden("collection_translation_warning")
        {
            if let Some(log) = &log {
                log.record(Disposition::Queued);
            }
            self.stage.collection_warning = true;
            self.stage.hide_translation_warning = false;
            self.stage.pending_warning = Some((document, log));
            return;
        }
        if document.bass_translation && !self.translation_warning_hidden() {
            self.stage.collection_warning = false;
            if let Some(log) = &log {
                log.record(Disposition::Queued);
            }
            self.stage.hide_translation_warning = false;
            self.stage.pending_warning = Some((document, log));
            return;
        }
        self.continue_translated_document(
            document,
            log,
            #[cfg(feature = "usb")]
            ctx,
        );
    }

    fn optional_warning_hidden(&self, key: &str) -> bool {
        self.stage.preferences.as_deref().is_some_and(|path| {
            variax_workbench::variax_preferences::optional_dialog_hidden(
                path,
                variax_workbench::variax_preferences::EditorFamily::Podxt,
                key,
            )
        })
    }
    fn translation_warning_hidden(&self) -> bool {
        self.optional_warning_hidden("translation_warning")
    }

    fn continue_translated_document(
        &mut self,
        document: StageDocument,
        log: Option<diagnostics::CommandLog>,
        #[cfg(feature = "usb")] ctx: Option<&egui::Context>,
    ) {
        if self.pod_dirty() || self.pod_has_staged_edit() {
            if let Some(previous) = self.stage.pending_document_log.take() {
                previous.finish(Disposition::Cancelled);
            }
            if let Some(log) = &log {
                log.record(Disposition::Queued);
            }
            self.stage.pending_document = Some(document);
            self.stage.pending_document_log = log;
        } else {
            if let Some(log) = &log {
                self.record_discarded_text(
                    &log.operation,
                    log.input.unwrap_or(PodxtCommandInput::Other),
                    true,
                );
            }
            self.commit_locker_document(
                document,
                log,
                #[cfg(feature = "usb")]
                ctx,
            );
        }
    }

    fn commit_locker_document(
        &mut self,
        document: StageDocument,
        log: Option<diagnostics::CommandLog>,
        #[cfg(feature = "usb")] ctx: Option<&egui::Context>,
    ) {
        #[cfg(feature = "usb")]
        if document.audition {
            let log = log.expect("logged Locker action");
            let result = document
                .library
                .tone(0)
                .ok_or_else(|| "No PODxt tone to audition.".to_string())
                .and_then(variax_workbench::podxt_edit_buffer::encode)
                .and_then(|payload| {
                    self.send_locker_document(
                        ctx.expect("Locker context"),
                        document,
                        payload,
                        log.clone(),
                    )
                });
            if let Err(error) = result {
                log.result(false);
                self.pod_message = error.clone();
                self.live.patch_error(error);
            }
            return;
        }
        let new_tone = log
            .as_ref()
            .is_some_and(|entry| entry.action == PodxtAction::NewTone);
        self.adopt_stage_document(document);
        if new_tone {
            self.stage.variax_panel = VariaxPanel::Electric;
        }
        if let Some(log) = log {
            log.result(true);
        }
    }

    pub(super) fn adopt_stage_document(&mut self, document: StageDocument) {
        self.pod_library = document.library;
        self.pod_bundle = document.bundle;
        self.pod_document_generation = self.pod_document_generation.wrapping_add(1);
        self.clear_pod_stages();
        self.parameter_panel.clear_history();
        self.parameter_panel
            .history
            .open_bundle(self.pod_bundle.as_ref());
        self.pod_bank = 0;
        self.pod_selected = (!self.pod_library.is_empty()).then_some(0);
        self.refresh_selected_pod_name();
        if matches!(
            document.source,
            StageSource::Default | StageSource::Backup(None)
        ) {
            #[cfg(feature = "usb")]
            {
                self.stage.view_current = false;
            }
        } else {
            self.show_file_stage();
        }
        self.stage.source = document.source;
        self.stage.path = document.path;
        self.locker
            .files
            .use_document_directory(self.stage.path.as_deref());
        self.pod_message = if document.retagged {
            "Imported compatible PODxt settings. Use Save As to create a PODxt Live file.".into()
        } else {
            self.stage
                .path
                .as_ref()
                .map_or_else(String::new, |path| format!("Opened {}", path.display()))
        };
    }

    fn record_document_choice(
        &self,
        ctx: &egui::Context,
        action: PodxtAction,
        input: PodxtCommandInput,
        disposition: Disposition,
    ) {
        let operation = self
            .stage
            .pending_document_log
            .as_ref()
            .map_or_else(|| diagnostics::operation(ctx), |log| log.operation.clone());
        operation.podxt_command(action, input, disposition);
    }

    pub(super) fn stage_has_pending_document(&self) -> bool {
        self.stage.pending_warning.is_some()
            || self.stage.pending_document.is_some()
            || self.stage.pending_filename.is_some()
            || {
                #[cfg(feature = "usb")]
                {
                    self.stage.pending_initial_refresh
                }
                #[cfg(not(feature = "usb"))]
                {
                    false
                }
            }
    }

    #[cfg(feature = "usb")]
    pub(super) fn initial_refresh_reveal(
        &mut self,
        program: Option<Location>,
        ctx: &egui::Context,
    ) {
        self.stage.keep_file_after_initial_refresh = false;
        self.stage.initial_refresh_attachment = Some(self.live.attachment_generation());
        let dirty = !self.stage_is_current()
            && matches!(self.stage.source, StageSource::File | StageSource::Default)
            && (self.pod_dirty() || self.pod_has_staged_edit());
        match variax_workbench::podxt_initial_refresh::InitialRefresh::after_program_release(
            program,
            dirty,
            Ok(()),
        ) {
            Ok(decision) => {
                self.stage.initial_refresh_decision = Some(decision);
                self.advance_initial_refresh(ctx);
            }
            Err(error) => {
                self.stage.initial_refresh_attachment = None;
                self.live.initial_refresh_failed(error);
            }
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn keep_file_after_initial_refresh(&mut self) -> bool {
        std::mem::take(&mut self.stage.keep_file_after_initial_refresh)
    }

    #[cfg(feature = "usb")]
    pub(super) fn discard_lost_initial_refresh(&mut self) {
        if self
            .stage
            .initial_refresh_attachment
            .is_some_and(|generation| generation != self.live.attachment_generation())
        {
            self.stage.initial_refresh_attachment = None;
            self.stage.initial_refresh_decision = None;
            self.stage.pending_initial_refresh = false;
            if matches!(
                self.stage.pending_filename,
                Some((StageSave::InitialRefresh, _))
            ) {
                self.stage.pending_filename = None;
            }
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn cancel_initial_refresh_decision(&mut self) {
        self.stage.initial_refresh_attachment = None;
        self.stage.initial_refresh_decision = None;
        self.stage.pending_initial_refresh = false;
        if matches!(
            self.stage.pending_filename,
            Some((StageSave::InitialRefresh, _))
        ) {
            self.stage.pending_filename = None;
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn advance_initial_refresh(&mut self, ctx: &egui::Context) {
        use variax_workbench::podxt_initial_refresh::Next;
        let Some(decision) = self.stage.initial_refresh_decision.as_mut() else {
            return;
        };
        match decision.next() {
            Next::AskSave => self.stage.pending_initial_refresh = true,
            Next::ReadEdited(_) => {
                let channel = decision.take_edited_read().expect("pending channel");
                self.stage.initial_refresh_decision = None;
                self.stage.initial_refresh_attachment = None;
                self.live.continue_initial_refresh(channel, ctx);
            }
            Next::SendOpenBuffer => {
                self.live.allow_initial_refresh_send();
                self.send_file_after_cancelled_refresh(ctx, None);
            }
            Next::Done => {
                self.stage.initial_refresh_decision = None;
                self.stage.initial_refresh_attachment = None;
                self.live.finish_initial_refresh_without_program();
            }
            Next::Save => {}
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn initial_refresh_sent(&mut self, result: Result<(), String>, ctx: &egui::Context) {
        let Some(decision) = self.stage.initial_refresh_decision.as_mut() else {
            return;
        };
        if let Err(error) = decision.sent(result) {
            self.stage.initial_refresh_decision = None;
            self.stage.initial_refresh_attachment = None;
            self.live.initial_refresh_failed(error);
        } else {
            self.advance_initial_refresh(ctx);
        }
    }

    fn named_file_tone(&self) -> Option<(&Path, &PodTone)> {
        let path = self.stage.path.as_deref()?;
        if self.pod_bundle.is_some() {
            return None;
        }
        self.pod_library
            .tone(self.pod_selected?)
            .map(|tone| (path, tone))
    }

    pub(in crate::editor) fn save_stage_command(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
        save_as: bool,
    ) {
        let action = if save_as {
            PodxtAction::SaveCopy
        } else {
            PodxtAction::SaveNamedTone
        };
        let log = diagnostics::CommandLog::for_file_command(ctx, services, action);
        if save_as {
            self.queue_pod_copy(
                ctx,
                services,
                self.pod_selected,
                true,
                Some(log),
                |_, _, _| {},
            );
        } else if self.stage_is_current() {
            log.finish(Disposition::Blocked);
        } else {
            self.choose_stage_save(services, log, StageSave::Explicit, ctx);
        }
    }

    pub(super) fn choose_stage_save(
        &mut self,
        services: &mut EditorServices<'_>,
        log: diagnostics::CommandLog,
        action: StageSave,
        ctx: &egui::Context,
    ) {
        let index = match action {
            StageSave::Close(index) => Some(index),
            _ => self.pod_selected,
        };
        if let (Some(path), Some(tone)) = (
            self.stage
                .path
                .as_deref()
                .filter(|_| self.pod_bundle.is_none()),
            index.and_then(|index| self.pod_library.tone(index)),
        ) {
            let extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("l6t");
            if matching_patch_path(path, tone.name(), extension).is_some() {
                self.stage.pending_filename = Some((action, log));
            } else {
                self.save_named_stage(services, log, action, false, ctx);
            }
        } else {
            let continuation_ctx = ctx.clone();
            let continuation_log = log.clone();
            self.queue_pod_copy(
                ctx,
                services,
                index,
                !matches!(action, StageSave::Close(_)),
                Some(log),
                move |editor, services, outcome| {
                    editor.finish_stage_save(
                        services,
                        &continuation_log,
                        action,
                        outcome,
                        false,
                        &continuation_ctx,
                    );
                },
            );
        }
    }

    fn save_named_stage(
        &mut self,
        services: &mut EditorServices<'_>,
        log: diagnostics::CommandLog,
        action: StageSave,
        match_name: bool,
        ctx: &egui::Context,
    ) {
        let index = match action {
            StageSave::Close(index) => Some(index),
            _ => self.pod_selected,
        };
        let (Some(path), Some(index)) = (&self.stage.path, index) else {
            log.finish(Disposition::Blocked);
            return;
        };
        let result =
            pod_preset::save_open_podxt_tone(&mut self.pod_library, index, path, match_name);
        let outcome = match result {
            Ok(path) => {
                self.pod_message = format!("Saved {}", path.display());
                self.stage.path = Some(path);
                Disposition::Applied
            }
            Err(error) => {
                self.pod_message = error.detail();
                Disposition::Failed
            }
        };
        log.record(outcome);
        self.finish_stage_save(services, &log, action, outcome, true, ctx);
    }

    fn finish_stage_save(
        &mut self,
        services: &mut EditorServices<'_>,
        log: &diagnostics::CommandLog,
        action: StageSave,
        outcome: Disposition,
        named: bool,
        ctx: &egui::Context,
    ) {
        let continue_transition = outcome == Disposition::Applied
            || (outcome == Disposition::Failed && named && continue_after_failed_named_ask_save());
        if outcome == Disposition::Failed && !matches!(action, StageSave::Explicit) {
            self.pod_message = ask_save_write_error(&self.pod_message);
        }
        match action {
            StageSave::Explicit => {}
            StageSave::Open if continue_transition => {
                self.finish_pending_open(ctx, log.action, log.input, outcome)
            }
            StageSave::Open => self.cancel_pending_open(log.input),
            #[cfg(feature = "usb")]
            StageSave::InitialRefresh => {
                self.stage.pending_initial_refresh = false;
                self.stage.keep_file_after_initial_refresh = !continue_transition;
                if let Some(decision) = &mut self.stage.initial_refresh_decision {
                    decision.saved(continue_transition).expect("save decision");
                }
                self.advance_initial_refresh(ctx);
            }
            StageSave::Close(_) => {
                services.close_save(outcome);
                if continue_transition {
                    services.finish_close_if(!self.pod_close_remaining(services));
                } else {
                    #[cfg(feature = "usb")]
                    if outcome == Disposition::Failed {
                        self.stage.view_current = false;
                    }
                    services.close = CloseResult::Cancelled;
                }
            }
        }
    }

    pub(super) fn has_close_filename_prompt(&self) -> bool {
        matches!(self.stage.pending_filename, Some((StageSave::Close(_), _)))
    }

    fn finish_pending_open(
        &mut self,
        _ctx: &egui::Context,
        action: PodxtAction,
        input: Option<PodxtCommandInput>,
        outcome: Disposition,
    ) {
        if let Some(document) = self.stage.pending_document.take() {
            let input = input.unwrap_or(PodxtCommandInput::Other);
            let pending_log = self.stage.pending_document_log.take();
            if let Some(log) = &pending_log {
                self.record_discarded_text(&log.operation, input, true);
            }
            if let Some(log) = &pending_log
                && outcome == Disposition::Applied
            {
                log.operation.podxt_command(action, input, outcome);
            }
            self.commit_locker_document(
                document,
                pending_log,
                #[cfg(feature = "usb")]
                Some(_ctx),
            );
        }
    }

    fn cancel_pending_open(&mut self, input: Option<PodxtCommandInput>) {
        self.stage.pending_document = None;
        if let Some(log) = self.stage.pending_document_log.take() {
            log.operation.podxt_command(
                PodxtAction::CancelOpen,
                input.unwrap_or(PodxtCommandInput::Other),
                Disposition::Cancelled,
            );
            log.finish(Disposition::Cancelled);
        }
    }

    #[cfg(feature = "usb")]
    fn cancel_initial_refresh(&mut self, ctx: &egui::Context, input: Option<PodxtCommandInput>) {
        self.stage.pending_initial_refresh = false;
        self.stage.keep_file_after_initial_refresh = true;
        let _ = input;
        if let Some(decision) = &mut self.stage.initial_refresh_decision {
            decision
                .choose(variax_workbench::podxt_initial_refresh::Choice::Cancel)
                .expect("pending decision");
        }
        self.advance_initial_refresh(ctx);
    }

    pub(super) fn stage_filename_controls(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
    ) {
        ui.label("Would you like to rename this file to match the Tone name?");
        ui.horizontal(|ui| {
            for (label, action, choice) in [
                ("Rename", PodxtAction::MatchToneFilename, Some(true)),
                ("Keep name", PodxtAction::KeepToneFilename, Some(false)),
                ("Cancel", PodxtAction::CancelToneFilename, None),
            ] {
                let button = ui.button(label);
                #[cfg(test)]
                services.prompt_buttons.insert(
                    match choice {
                        Some(true) => "rename",
                        Some(false) => "keep-name",
                        None => "cancel-name",
                    },
                    button.rect,
                );
                if let Some(input) = diagnostics::click_input(&button)
                    && let Some((context, log)) = self.stage.pending_filename.take()
                {
                    log.operation
                        .podxt_command(action, input.into(), Disposition::Accepted);
                    if let Some(match_name) = choice {
                        self.save_named_stage(services, log, context, match_name, ui.ctx());
                    } else {
                        log.finish(Disposition::Cancelled);
                        self.finish_stage_save(
                            services,
                            &log,
                            context,
                            Disposition::Cancelled,
                            true,
                            ui.ctx(),
                        );
                    }
                }
            }
        });
    }

    pub(super) fn stage_document_prompt(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        if self.stage.pending_warning.is_some() {
            egui::Window::new(if self.stage.collection_warning { "Warning" } else { "Translation Warning" })
                .collapsible(false).resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(if self.stage.collection_warning { "This tone needs translation. Changes affect the translated copy in memory, not the original collection." } else { "Warning:\nSome models in this tone are not supported by PODxt Live. They have been replaced with appropriate substitutes." });
                    let response = ui.checkbox(&mut self.stage.hide_translation_warning, "Don't show this again");
                    if let Some(input) = diagnostics::click_input(&response) {
                        diagnostics::operation(ctx).podxt_command(PodxtAction::ToggleTranslationWarning, input.into(), Disposition::Applied);
                    }
                    if let Some(input) = diagnostics::click_input(&ui.button("OK")) {
                        diagnostics::operation(ctx).podxt_command(PodxtAction::ConfirmTranslationWarning, input.into(), Disposition::Accepted);
                        if self.stage.hide_translation_warning
                            && let Some(path) = &self.stage.preferences
                            && let Err(error) = variax_workbench::variax_preferences::set_optional_dialog_hidden(path, variax_workbench::variax_preferences::EditorFamily::Podxt, if self.stage.collection_warning { "collection_translation_warning" } else { "translation_warning" }, true)
                        { self.pod_message = error; }
                        let (document, log) = self.stage.pending_warning.take().unwrap();
                        if self.stage.collection_warning && !self.translation_warning_hidden() {
                            self.stage.collection_warning = false;
                            self.stage.hide_translation_warning = false;
                            self.stage.pending_warning = Some((document, log));
                        } else {
                            self.stage.collection_warning = false;
                            self.continue_translated_document(document, log, #[cfg(feature = "usb")] Some(ctx));
                        }
                    }
                });
            return;
        }
        if self.stage.pending_filename.is_some() {
            egui::Window::new("Rename?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| self.stage_filename_controls(ui, services));
            return;
        }
        #[cfg(feature = "usb")]
        let initial_refresh = self.stage.pending_initial_refresh;
        #[cfg(not(feature = "usb"))]
        let initial_refresh = false;
        if self.stage.pending_document.is_none() && !initial_refresh {
            return;
        }
        let library = self.pod_bundle.as_ref().filter(|bundle| bundle.is_dirty());
        let title = if library.is_some() {
            "Are you sure?"
        } else {
            "Save Changes?"
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let filename = self
                    .named_file_tone()
                    .and_then(|(path, _)| path.file_name());
                if let Some(bundle) = self.pod_bundle.as_ref().filter(|bundle| bundle.is_dirty()) {
                    ui.label(variax_workbench::document::bundle_close_message(
                        bundle.is_collection(),
                    ));
                } else {
                    ui.label(ask_save_message(filename, "Tone"));
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(input) = diagnostics::click_input(&ui.button("Yes")) {
                        let action = if initial_refresh && self.named_file_tone().is_some() {
                            PodxtAction::SaveNamedBeforeInitialRefresh
                        } else if initial_refresh {
                            PodxtAction::SaveCopyBeforeInitialRefresh
                        } else if self.named_file_tone().is_some() {
                            PodxtAction::SaveNamedToneAndOpen
                        } else {
                            PodxtAction::SaveCopyAndOpen
                        };
                        let log =
                            diagnostics::CommandLog::begin(ctx, action).with_input(input.into());
                        #[cfg(feature = "usb")]
                        let action = if initial_refresh {
                            self.stage.pending_initial_refresh = false;
                            if let Some(decision) = &mut self.stage.initial_refresh_decision {
                                decision
                                    .choose(variax_workbench::podxt_initial_refresh::Choice::Save)
                                    .expect("pending decision");
                            }
                            StageSave::InitialRefresh
                        } else {
                            StageSave::Open
                        };
                        #[cfg(not(feature = "usb"))]
                        let action = StageSave::Open;
                        self.choose_stage_save(services, log, action, ctx);
                    }
                    if let Some(input) = diagnostics::click_input(&ui.button("No")) {
                        self.record_document_choice(
                            ctx,
                            if initial_refresh {
                                PodxtAction::DiscardBeforeInitialRefresh
                            } else {
                                PodxtAction::DiscardAndOpen
                            },
                            input.into(),
                            Disposition::Accepted,
                        );
                        #[cfg(feature = "usb")]
                        if initial_refresh {
                            self.stage.pending_initial_refresh = false;
                            if let Some(decision) = &mut self.stage.initial_refresh_decision {
                                decision
                                    .choose(
                                        variax_workbench::podxt_initial_refresh::Choice::Discard,
                                    )
                                    .expect("pending decision");
                            }
                            self.advance_initial_refresh(ctx);
                        } else {
                            self.finish_pending_open(
                                ctx,
                                PodxtAction::DiscardAndOpen,
                                Some(input.into()),
                                Disposition::Applied,
                            );
                        }
                        #[cfg(not(feature = "usb"))]
                        self.finish_pending_open(
                            ctx,
                            PodxtAction::DiscardAndOpen,
                            Some(input.into()),
                            Disposition::Applied,
                        );
                    }
                    if let Some(input) = diagnostics::click_input(&ui.button("Cancel")) {
                        #[cfg(feature = "usb")]
                        if initial_refresh {
                            self.record_document_choice(
                                ctx,
                                PodxtAction::CancelInitialRefresh,
                                input.into(),
                                Disposition::Accepted,
                            );
                            self.cancel_initial_refresh(ctx, Some(input.into()));
                        } else {
                            self.cancel_pending_open(Some(input.into()));
                        }
                        #[cfg(not(feature = "usb"))]
                        self.cancel_pending_open(Some(input.into()));
                    }
                });
            });
    }

    pub(super) fn show_stage(&mut self, ui: &mut egui::Ui, services: &mut EditorServices<'_>) {
        if self.pod_library.is_empty() && self.pod_bundle.is_none() {
            #[cfg(feature = "usb")]
            let view_current = self.stage.view_current;
            self.open_fallback_tone();
            #[cfg(feature = "usb")]
            {
                self.stage.view_current = view_current;
            }
        }
        #[cfg(test)]
        {
            self.pod_buttons.clear();
            self.pod_rows.clear();
        }
        ui.scope(|ui| {
            ui.set_style(theme::style());
            self.stage_toolbar(ui, services);
            let selected = self.pod_selected.and_then(|index| {
                self.pod_library
                    .tone(index)
                    .cloned()
                    .map(|tone| (index, tone, self.parameter_panel.packs))
            });
            #[cfg(feature = "usb")]
            let selected = if self.stage_is_current() {
                match self.live.stage_tone() {
                    Ok(Some((tone, packs))) => Some((CURRENT_STAGE, tone, packs)),
                    Ok(None) => {
                        self.stage_connection(ui, true);
                        if let Some(message) = self.live.pending_reply_message() {
                            ui.label(message);
                        }
                        if self.live.draft_counts() != (0, 0) {
                            self.stage_side_library(ui, true);
                        }
                        return;
                    }
                    Err(error) => {
                        self.stage_connection(ui, true);
                        ui.colored_label(theme::TEXT, error);
                        if self.live.draft_counts() != (0, 0) {
                            self.stage_side_library(ui, true);
                        }
                        return;
                    }
                }
            } else {
                selected
            };
            if let Some((index, tone, packs)) = selected {
                self.stage_header(ui, index, &tone);
                let rows = if index == CURRENT_STAGE {
                    tone.table_controls(packs)
                } else {
                    tone.editor_read_controls(packs)
                };
                self.stage_chain(ui, index, &tone, &rows);
                ui.add_space(theme::SPACE_8);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(185.0);
                        self.stage_side_library(ui, index == CURRENT_STAGE);
                    });
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        self.stage_tone_strip(ui, index, tone.sharc_layout(), &rows);
                        self.stage_editor(ui, index, &tone, &rows);
                        self.stage_settings(ui, index, &rows);
                    });
                });
            } else {
                if self.pod_bundle.is_some() {
                    self.stage_side_library(ui, false);
                }
                #[cfg(feature = "usb")]
                if self.pod_bundle.is_none() && self.live.draft_counts() != (0, 0) {
                    self.stage_side_library(ui, false);
                }
                chrome::section_panel(ui, "PODxt Live", |ui| {
                    controls::readout(ui, "Open a tone or create a new one.");
                });
            }
            if self.pod_revert_confirm {
                ui.label(self.pod_revert_scope());
                ui.horizontal(|ui| {
                    if let Some(log) = self
                        .pod_button_response(ui, "revert-pod-confirm", "Restore", true)
                        .podxt_command(PodxtAction::ConfirmFileRevert)
                    {
                        self.record_discarded_text(
                            &log.operation,
                            log.input.unwrap_or(PodxtCommandInput::Other),
                            true,
                        );
                        log.result(self.revert_pod_edits());
                    }
                    if self.pod_button(ui, "revert-pod-cancel", "Cancel") {
                        diagnostics::record(
                            ui.ctx(),
                            PodxtAction::CancelFileRevert,
                            Disposition::Cancelled,
                        );
                        self.pod_revert_confirm = false;
                    }
                });
            }
        });
    }

    fn stage_toolbar(&mut self, ui: &mut egui::Ui, services: &mut EditorServices<'_>) {
        #[cfg(feature = "usb")]
        let mut tuner_controls = None;
        #[cfg(feature = "usb")]
        if !services.picker.is_open() && !self.stage_has_pending_document() {
            self.live.tuner_shortcut(ui.ctx());
        }
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("File actions", |ui| {
                #[cfg(feature = "usb")]
                ui.add_enabled_ui(!self.live.menu_busy(), |ui| {
                    self.edit_buffer_menu(ui);
                    self.patch_transfer_commands(ui);
                });
                if ui
                    .button("Open file editor")
                    .podxt_clicked(PodxtAction::OpenFileEditor)
                {
                    self.show_file_stage();
                    ui.close();
                }
                if let Some(input) = diagnostics::click_input(&ui.button("Use library backup…")) {
                    let log =
                        diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::ImportLibraryBackup)
                            .with_input(input.into());
                    diagnostics::pick_with_log(
                        services,
                        ui.ctx(),
                        log,
                        PickRequest::Folder,
                        |editor, path, _, log| match pod_preset::load_complete_podxt_backup(&path) {
                            Ok(backup) => {
                                editor.stage.backup = Some(backup);
                                if let Some(preferences) = &editor.stage.preferences
                                    && let Err(error) =
                                        pod_preset::remember_podxt_backup(preferences, &path)
                                {
                                    log.result(false);
                                    editor.pod_message = error;
                                    return;
                                }
                                log.result(true);
                                if !editor.pod_dirty() {
                                    #[cfg(feature = "usb")]
                                    editor.live.enter_edit();
                                    editor.open_fallback_tone();
                                }
                            }
                            Err(error) => {
                                log.result(false);
                                editor.pod_message = error;
                            }
                        },
                    );
                    ui.close();
                }
                self.show_new_documents(ui, services);
                if let Some(log) = self
                    .pod_button_response(
                        ui,
                        "save-stage",
                        "Save",
                        self.pod_selected.is_some() && !self.stage_is_current(),
                    )
                    .podxt_command(PodxtAction::SaveNamedTone)
                {
                    self.choose_stage_save(services, log, StageSave::Explicit, ui.ctx());
                    ui.close();
                }
                let save_copy = ui
                    .add_enabled(
                        self.pod_selected.is_some(),
                        egui::Button::new("Save copy (disk)…"),
                    )
                    .on_hover_text(
                        "Write the selected file tone, bank, or collection to a new disk file.",
                    );
                #[cfg(test)]
                self.pod_buttons.insert("save-pod", save_copy.rect);
                if let Some(input) = diagnostics::click_input(&save_copy) {
                    self.queue_pod_copy(
                        ui.ctx(),
                        services,
                        self.pod_selected,
                        true,
                        Some(
                            diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::SaveCopy)
                                .with_input(input.into()),
                        ),
                        |_, _, _| {},
                    );
                    ui.close();
                }
                if self
                    .pod_button_response(
                        ui,
                        "revert-pod",
                        self.pod_revert_label(),
                        self.pod_can_revert(),
                    )
                    .podxt_clicked(PodxtAction::RevertFileEdits)
                {
                    self.pod_revert_confirm = true;
                    ui.close();
                }
            })
            .response
            .podxt_clicked(PodxtAction::FileActions);
            let file_actions = !self.stage_is_current();
            if file_actions {
                self.stage_clipboard(ui);
                let (action, help) = if self.parameter_panel.history.swap_buffer.is_some() {
                    (
                        PodxtAction::SwapToneSettings,
                        "Exchange this tone's settings with the local buffer.",
                    )
                } else {
                    (
                        PodxtAction::CaptureSwapBuffer,
                        "Capture this tone's settings for the next swap.",
                    )
                };
                if let Some(log) = self
                    .pod_button_response(
                        ui,
                        "swap-pod-settings",
                        "Swap Buffer",
                        self.pod_selected.is_some(),
                    )
                    .on_hover_text(help)
                    .podxt_command(action)
                {
                    log.finish(self.swap_tone_settings());
                }
            }
            if let Some(log) = self
                .pod_button_response(
                    ui,
                    "pod-undo",
                    "Undo",
                    file_actions
                        && self.file_history_available(variax_workbench::HistoryAction::Undo),
                )
                .podxt_command(PodxtAction::UndoFileEdit)
            {
                log.finish(self.table_history(false));
            }
            if let Some(log) = self
                .pod_button_response(
                    ui,
                    "pod-redo",
                    "Redo",
                    file_actions
                        && self.file_history_available(variax_workbench::HistoryAction::Redo),
                )
                .podxt_command(PodxtAction::RedoFileEdit)
            {
                log.finish(self.table_history(true));
            }
            let tone_locker = self.locker.toolbar(ui);
            #[cfg(not(feature = "usb"))]
            let _ = tone_locker;
            #[cfg(feature = "usb")]
            {
                self.live.toolbar(ui, &mut self.stage.view_current);
                tuner_controls = Some((self.live.tuner_command(ui), tone_locker));
            }
            #[cfg(feature = "usb")]
            if self.stage_is_current() {
                self.live.stage_status(ui);
            }
            controls::readout(ui, "No live audio");
        });
        #[cfg(feature = "usb")]
        if let Some((button, tone_locker)) = tuner_controls {
            self.live
                .show_tuner(ui.ctx(), button.as_ref(), &tone_locker);
        }
    }

    #[cfg(feature = "usb")]
    pub(super) fn adopt_edit_buffer(&mut self, tone: PodTone) -> Result<(), String> {
        let document = StageDocument::parse(tone.into_bytes(), StageSource::ManualEditBuffer, None)
            .map_err(|error| error.detail())?;
        self.adopt_stage_document(document);
        self.stage.library_highlight = None;
        Ok(())
    }

    fn stage_clipboard(&mut self, ui: &mut egui::Ui) {
        use PodxtSettingsBuffer::{Clipboard, Swap};
        ui.menu_button("Tone settings", |ui| {
            for (label, action, buffer, paste) in [
                (
                    "Copy All Settings",
                    PodxtAction::CopyCurrentSettings,
                    Clipboard,
                    false,
                ),
                (
                    "Paste All Settings",
                    PodxtAction::PasteCurrentSettings,
                    Clipboard,
                    true,
                ),
                (
                    "Copy to Swap Buffer",
                    PodxtAction::CaptureSwapBuffer,
                    Swap,
                    false,
                ),
                (
                    "Paste Swap Buffer",
                    PodxtAction::PasteSwapSettings,
                    Swap,
                    true,
                ),
            ] {
                let status = if paste
                    && matches!(buffer, Swap)
                    && self.parameter_panel.history.swap_buffer.is_none()
                {
                    MenuCommand::Unavailable(EMPTY_SWAP_BUFFER)
                } else {
                    MenuCommand::Available
                };
                if let Some(log) = status.show(ui, label).podxt_command(action) {
                    log.finish(self.apply_file_tone_settings(buffer, paste));
                    ui.close();
                }
            }
        })
        .response
        .podxt_clicked(PodxtAction::OpenToneSettings);
    }

    pub(super) fn show_file_stage(&mut self) {
        self.stage.source = StageSource::File;
        #[cfg(feature = "usb")]
        {
            self.stage.view_current = false;
            self.live.enter_edit();
        }
    }

    pub(super) fn stage_is_current(&self) -> bool {
        #[cfg(feature = "usb")]
        {
            self.stage.view_current && (self.live.connected() || self.live.has_staged_edits())
        }
        #[cfg(not(feature = "usb"))]
        false
    }

    fn stage_connection(&mut self, ui: &mut egui::Ui, current: bool) {
        #[cfg(feature = "usb")]
        if current
            && self.stage_uses_direct_edit(CURRENT_STAGE)
            && let Err(reason) = line6_devices::family::podxt::controls::direct_edit::admission()
        {
            ui.weak(reason);
        }
        let source = if current {
            #[cfg(feature = "usb")]
            if self.live.live_editing || self.stage_uses_direct_edit(CURRENT_STAGE) {
                None
            } else if self.live.connected() {
                Some("Edit · Send applies staged edits")
            } else {
                Some("Edit · staged tone offline")
            }
            #[cfg(not(feature = "usb"))]
            Some("Current tone")
        } else {
            Some(match self.stage.source {
                StageSource::File | StageSource::BassCollection => "File editor · nothing is sent",
                StageSource::Default => "Default tone · offline",
                #[cfg(feature = "usb")]
                StageSource::ManualEditBuffer => "Manual tone",
                StageSource::Backup(_) => "Library backup · offline",
                StageSource::DeviceCopy(_) => "Device library copy · file only",
                StageSource::HistoricalCopy(_) => "Previous PODxt library copy · file only",
            })
        };
        let show_connection = !matches!(
            &self.stage.connection,
            Some((
                tabs::Connection::Present,
                detection::DeviceSupport::Verified(_)
            ))
        );
        if show_connection || source.is_some() {
            ui.horizontal_wrapped(|ui| {
                match &self.stage.connection {
                    None => {
                        chrome::status_chip(ui, chrome::LinkState::NoDevice);
                    }
                    Some((tabs::Connection::Uncertain, _)) => {
                        chrome::status_chip(ui, chrome::LinkState::Uncertain);
                    }
                    Some((tabs::Connection::Disconnected, _)) => {
                        chrome::status_chip(ui, chrome::LinkState::Disconnected);
                    }
                    Some((tabs::Connection::Present, detection::DeviceSupport::Verified(_))) => {}
                    Some((tabs::Connection::Present, detection::DeviceSupport::UsbOnly)) => {
                        controls::readout(ui, "USB detected · identity unverified");
                    }
                    Some((tabs::Connection::Present, _)) => {
                        chrome::status_chip(ui, chrome::LinkState::IdentityPending);
                    }
                }
                if let Some(source) = source {
                    controls::readout(ui, source);
                }
            });
        }
    }

    fn stage_header(&mut self, ui: &mut egui::Ui, index: usize, tone: &PodTone) {
        self.stage_connection(ui, index == CURRENT_STAGE);
        if index == CURRENT_STAGE {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tone.name());
                #[cfg(feature = "usb")]
                {
                    use super::live_panel::PlayingDraftStatus;

                    let draft_status = self.live.playing_draft_status();
                    let differs_from_device_slot = match draft_status {
                        Some(PlayingDraftStatus::Playing | PlayingDraftStatus::Imported) => true,
                        Some(PlayingDraftStatus::Differs | PlayingDraftStatus::Unverified) => false,
                        None => self
                            .live
                            .playing_channel()
                            .is_some_and(|slot| self.live.channel_modified(slot)),
                    };
                    DocumentStatus {
                        unsaved: false,
                        differs_from_device_slot,
                    }
                    .show(ui);
                    let detail = match draft_status {
                        Some(PlayingDraftStatus::Imported) => {
                            Some("Device edit buffer · retained as draft")
                        }
                        Some(PlayingDraftStatus::Differs) => {
                            Some("Draft retained · playing tone differs")
                        }
                        Some(PlayingDraftStatus::Unverified) => {
                            Some("Draft retained · playing tone unverified")
                        }
                        Some(PlayingDraftStatus::Playing) | None => None,
                    };
                    if let Some(detail) = detail {
                        ui.label(detail);
                    }
                }
                if let Some(log) = ui
                    .button("Edit a file copy")
                    .podxt_command(PodxtAction::EditPlayingCopy)
                {
                    self.request_stage_document_logged(
                        tone.as_bytes().to_vec(),
                        StageSource::File,
                        None,
                        Some(log),
                    );
                }
            });
        } else {
            let kind = tone.container();
            let context = self
                .pod_selected
                .and_then(|index| {
                    let bundle = self.pod_bundle.as_ref()?;
                    let (bank, slot) = bundle.entry_location(index)?;
                    Some(format!(
                        "{} · {}",
                        bundle.bank_name(bank)?,
                        label_for_slot(kind, slot, bundle.membership_editable(bank))
                    ))
                })
                .unwrap_or_else(|| match self.stage.source {
                    StageSource::Backup(Some(slot))
                    | StageSource::DeviceCopy(slot)
                    | StageSource::HistoricalCopy(slot) => slot.slot_name(),
                    _ => "No channel · file only".into(),
                });
            ui.horizontal_wrapped(|ui| {
                ui.strong("Tone");
                let response =
                    ui.add(egui::TextEdit::singleline(&mut self.pod_name).desired_width(200.0));
                #[cfg(test)]
                self.pod_buttons.insert("stage-name", response.rect);
                if response.changed() {
                    let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::ApplyName)
                        .with_input(PodxtCommandInput::Keyboard);
                    log.record(Disposition::Accepted);
                    let outcome = self.apply_pod_name();
                    if outcome == Disposition::Failed {
                        self.stage
                            .text_draft_log
                            .get_or_insert_with(|| diagnostics::operation(ui.ctx()));
                    }
                    log.finish(outcome);
                }
                ui.vertical(|ui| {
                    ui.push_id(("metadata", index), |ui| {
                        let spacing = ui.spacing_mut();
                        spacing.interact_size.y = 24.0;
                        spacing.item_spacing.y = 4.0;
                        spacing.button_padding.y = 2.0;
                        spacing.text_edit_width = 208.0;
                        self.metadata_panel(ui, index);
                    });
                });
                controls::readout(ui, &context);
                DocumentStatus {
                    unsaved: self.pod_dirty(),
                    differs_from_device_slot: false,
                }
                .show(ui);
            });
        }
        ui.add_space(theme::SPACE_8);
    }

    fn stage_side_library(&mut self, ui: &mut egui::Ui, current: bool) {
        #[cfg(feature = "usb")]
        let playing_channel = if self.live.connected() {
            self.live.playing_channel()
        } else {
            None
        };
        #[cfg(feature = "usb")]
        let can_show_current = self.live.connected() && self.live.has_current();
        #[cfg(not(feature = "usb"))]
        let can_show_current = false;
        #[cfg(feature = "usb")]
        if can_show_current {
            if let Some(slot) = playing_channel {
                ui.strong(format!("Playing · {}", slot.slot_name()));
                if self.live.playing_unverified() {
                    ui.weak("Playing tone · resync required");
                }
            }
            if !current
                && ui
                    .button("Back to playing tone")
                    .podxt_clicked(PodxtAction::BackToPlayingTone)
            {
                self.stage.view_current = true;
                self.stage.reveal_playing_channel();
            }
        }
        #[cfg(feature = "usb")]
        {
            let previous = self.live.draft_items(true);
            if !previous.is_empty() {
                chrome::section_panel(ui, "Drafts from a previous PODxt connection", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(90.0)
                        .show(ui, |ui| {
                            for (slot, name) in previous {
                                ui.label(format!("{} !  {name}", slot.slot_name()));
                            }
                        });
                });
            }
        }
        if !current && self.pod_bundle.is_some() {
            self.stage_library(ui);
            return;
        }
        let bank = BankKind::Tones;
        #[cfg(feature = "usb")]
        let live_selection = self.live.live_editing && self.live.connected();
        #[cfg(not(feature = "usb"))]
        let live_selection = false;
        let mut rows = Vec::new();
        #[cfg(feature = "usb")]
        let on_device = self.live.connected() && self.live.has_library_bank(bank);
        #[cfg(not(feature = "usb"))]
        let on_device = false;

        #[cfg(feature = "usb")]
        let historical_addresses = self.live.has_historical_addresses();
        #[cfg(not(feature = "usb"))]
        let historical_addresses = false;

        #[cfg(feature = "usb")]
        let historical = !on_device
            && (historical_addresses || !self.live.connected() && self.stage.backup.is_none())
            && Location::all(&[bank]).any(|slot| self.live.historical_tone(slot).is_some());
        #[cfg(not(feature = "usb"))]
        let historical = false;

        for slot in Location::all(&[bank]) {
            #[cfg(feature = "usb")]
            let device = self.live.stored_tone(slot).filter(|_| on_device);
            #[cfg(not(feature = "usb"))]
            let device: Option<&EditBuffer> = None;
            let backup = self
                .stage
                .backup
                .as_ref()
                .filter(|_| !on_device && !historical_addresses)
                .and_then(|backup| {
                    backup
                        .entries
                        .iter()
                        .find(|entry| entry.location == slot)
                        .map(|entry| &entry.tone)
                });
            #[cfg(feature = "usb")]
            let previous = historical
                .then(|| self.live.historical_tone(slot))
                .flatten();
            #[cfg(not(feature = "usb"))]
            let previous = None;
            #[cfg(feature = "usb")]
            let draft = self.live.channel_draft(slot);
            #[cfg(not(feature = "usb"))]
            let draft: Option<&TonePayload> = None;
            #[cfg(feature = "usb")]
            let locker_draft = self.live.channel_locker_draft(slot);
            #[cfg(not(feature = "usb"))]
            let locker_draft: Option<&TonePayload> = None;
            let dump = device.or(backup).or(previous);
            if let Some(name) = draft
                .or(locker_draft)
                .map(TonePayload::name)
                .or_else(|| dump.map(EditBuffer::name))
                .or_else(|| live_selection.then(|| "Not loaded".into()))
            {
                rows.push((
                    slot,
                    dump.cloned(),
                    name,
                    draft.is_some(),
                    locker_draft.is_some(),
                ));
            }
        }
        if rows.is_empty() && self.stage.backup.is_none() && !can_show_current {
            self.stage_library(ui);
            return;
        }
        chrome::section_panel(ui, "Tone channels", |ui| {
            ui.set_min_width(153.0);
            ui.set_max_width(185.0);
            ui.weak(if on_device {
                "On PODxt Live"
            } else if historical_addresses {
                "Previous download"
            } else if self.stage.backup.is_some() {
                "Library backup"
            } else if historical {
                "Previous PODxt library · offline"
            } else {
                "PODxt tone channels not loaded"
            });
            #[cfg(feature = "usb")]
            if on_device && self.live.library_needs_verification() {
                ui.weak("Downloaded names may be out of date");
            }
            let mut selected = None;
            let mut file_copy = None;
            egui::ScrollArea::vertical().id_salt("saved-tones").max_height(330.0).show(ui, |ui| {
                for (slot, dump, name, draft, locker_draft) in &rows {
                    #[cfg(feature = "usb")]
                    let playing = current && playing_channel == Some(*slot);
                    #[cfg(not(feature = "usb"))]
                    let playing = false;
                    let browsing = matches!(
                        self.stage.source, StageSource::Backup(Some(ch)) | StageSource::DeviceCopy(ch) | StageSource::HistoricalCopy(ch) if ch == *slot
                    ) && !current;
                    #[cfg(feature = "usb")]
                    let unsynchronized = self.live.channel_modified(*slot);
                    #[cfg(not(feature = "usb"))]
                    let unsynchronized = false;
                    let unsaved = browsing && self.pod_selected.is_some_and(|index| self.pod_library.is_dirty(index));
                    let suffix = if *draft || *locker_draft || unsaved || unsynchronized { " !" } else { "" };
                    let hover = if *draft {
                        "Unsaved PODxt session edits. Select in Live to recall the edited tone."
                    } else if *locker_draft {
                        "Unsaved Tone Locker edits."
                    } else if unsaved {
                        "Unsaved file edits"
                    } else if historical_addresses && current {
                        "Select an address in Live to recall the saved POD tone."
                    } else if historical {
                        "Open a copy of the previous connection’s tone."
                    } else if on_device && current {
                        "Select a channel in Live to recall it, or right-click to open a file copy."
                    } else { "" };
                    let response = ui.add(
                        egui::Button::selectable(playing || browsing, format!("{}{suffix}  {name}", slot.slot_name())).truncate()
                    ).on_hover_text(hover);
                    #[cfg(feature = "usb")]
                    if playing && self.live.live_editing && self.stage.library_highlight != Some(*slot) {
                        response.scroll_to_me(Some(egui::Align::Center));
                        self.stage.library_highlight = Some(*slot);
                    }
                    if response.secondary_clicked() {
                        diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::OpenChannelMenu)
                            .with_input(diagnostics::PodxtCommandInput::Pointer)
                            .record(Disposition::Accepted);
                    }
                    response.context_menu(|ui| {
                        if let Some(dump) = dump
                            && let Some(log) = ui.button(variax_workbench::podxt_inspection::CHANNEL_COPY_ACTION).podxt_command(PodxtAction::OpenChannelCopy)
                        {
                            file_copy = Some((*slot, dump, log));
                            ui.close();
                        }
                    });
                    if let Some(input) = diagnostics::click_input(&response) {
                        selected = Some((*slot, dump.as_ref(), *draft, input));
                    }
                }
            });
            #[cfg(feature = "usb")]
            if let Some((slot, _, _, _)) = selected
                && live_selection
            {
                self.live.recall(slot, ui.ctx());
                self.stage.view_current = true;
                return;
            }
            let copy = file_copy.or_else(|| {
                let (slot, dump, _, input) = selected?;
                let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::ViewChannelCopy)
                    .with_input(input.into());
                if let Some(dump) = dump.filter(|_| !current || historical) {
                    log.record(Disposition::Accepted);
                    Some((slot, dump, log))
                } else {
                    log.record(Disposition::Blocked);
                    self.pod_message =
                        "Edit mode. Right-click a channel to open a file copy.".into();
                    None
                }
            });
            if let Some((slot, dump, log)) = copy {
                if let Some(tone) = decode_tone(dump, bank) {
                    let source = if on_device {
                        StageSource::DeviceCopy(slot)
                    } else if historical {
                        StageSource::HistoricalCopy(slot)
                    } else {
                        StageSource::Backup(Some(slot))
                    };
                    self.request_stage_document_logged(tone.into_bytes(), source, None, Some(log));
                } else {
                    log.result(false);
                }
            }
        });
    }

    fn stage_library(&mut self, ui: &mut egui::Ui) {
        chrome::section_panel(ui, "Library", |ui| {
            ui.set_min_width(153.0);
            ui.set_max_width(185.0);
            let names: Vec<_> = self.pod_bundle.as_ref().map_or_else(Vec::new, |bundle| {
                (0..bundle.bank_count())
                    .map(|bank| bundle.bank_name(bank).unwrap_or("Bank"))
                    .collect()
            });
            let mut bank = Some(self.pod_bank.min(names.len().saturating_sub(1)));
            if names.len() > 1 {
                let selection =
                    controls::Selector::new(ui.id().with("banks"), &mut bank, &names, "Bank")
                        .show(ui);
                if let Some(change) = selection.change
                    && let Some(bank) = bank.filter(|&bank| bank != self.pod_bank)
                {
                    let slot = self
                        .pod_selected_channel()
                        .unwrap_or(0)
                        .min(self.pod_channel_count(bank).saturating_sub(1));
                    self.log_discarded_text(ui.ctx(), change.input.into(), true);
                    diagnostics::selection(
                        ui.ctx(),
                        PodxtSelection::FileBank {
                            old: change.old.and_then(|index| u32::try_from(index).ok()),
                            new: u32::try_from(bank).ok(),
                        },
                        change.input,
                        true,
                    );
                    if self
                        .pod_bundle
                        .as_ref()
                        .and_then(|bundle| bundle.preset_count(bank))
                        == Some(0)
                    {
                        self.pod_selected = None;
                    } else {
                        self.show_pod_channel(bank, slot);
                    }
                    self.pod_bank = bank;
                }
            }
            if self
                .pod_bundle
                .as_ref()
                .is_some_and(|bundle| bundle.empty_bank_structure_editable())
            {
                if let Some(log) = ui
                    .button("Add empty bank")
                    .podxt_command(PodxtAction::AddEmptyBank)
                {
                    log.finish(self.apply_empty_bank_action(true));
                }
                let can_delete = self
                    .pod_bundle
                    .as_ref()
                    .and_then(|bundle| bundle.preset_count(self.pod_bank))
                    == Some(0);
                if let Some(log) = ui
                    .add_enabled(can_delete, egui::Button::new("Delete empty bank"))
                    .podxt_command(PodxtAction::DeleteEmptyBank)
                {
                    log.finish(self.apply_empty_bank_action(false));
                }
            }
            let rows: Vec<_> = (0..self.pod_library.len())
                .filter_map(|index| {
                    let tone = self.pod_library.tone(index)?;
                    let label = if let Some(bundle) = &self.pod_bundle {
                        let (bank, slot) = bundle.entry_location(index)?;
                        if bank != self.pod_bank {
                            return None;
                        }
                        format!(
                            "{}  {}",
                            label_for_slot(
                                tone.container(),
                                slot,
                                bundle.membership_editable(bank)
                            ),
                            tone.name()
                        )
                    } else {
                        tone.name().to_owned()
                    };
                    Some((
                        index,
                        if self.pod_library.is_dirty(index) {
                            format!("!  {label}")
                        } else {
                            label
                        },
                    ))
                })
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("stage-library")
                .max_height(302.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (index, label) in &rows {
                        let response = ui.add(
                            egui::Button::selectable(self.pod_selected == Some(*index), label)
                                .truncate(),
                        );
                        #[cfg(test)]
                        self.pod_rows.insert(*index, response.rect);
                        if let Some(input) = diagnostics::click_input(&response) {
                            let old = self
                                .pod_selected_channel()
                                .and_then(|index| u32::try_from(index).ok());
                            let changed = self.pod_selected != Some(*index);
                            self.log_discarded_text(ui.ctx(), input.into(), changed);
                            self.select_pod_index(*index);
                            let new = self
                                .pod_selected_channel()
                                .and_then(|index| u32::try_from(index).ok());
                            diagnostics::selection(
                                ui.ctx(),
                                PodxtSelection::FileTone { old, new },
                                input,
                                changed,
                            );
                        }
                    }
                });
            if let Some(index) = self.pod_selected
                && let Some(bundle) = &self.pod_bundle
                && let Some((bank, slot)) = bundle.entry_location(index)
            {
                let flexible = bundle.membership_editable(bank);
                if flexible || bundle.fixed_bank_reorder_editable(bank) {
                    let count = bundle.preset_count(bank).unwrap_or(0);
                    ui.menu_button("Manage entry", |ui| {
                        for (name, action, command, available) in [
                            (
                                "Duplicate",
                                PodMembershipAction::Duplicate,
                                PodxtAction::DuplicateEntry,
                                flexible,
                            ),
                            (
                                "Remove",
                                PodMembershipAction::Remove,
                                PodxtAction::RemoveEntry,
                                flexible,
                            ),
                            (
                                "Move up",
                                PodMembershipAction::MoveUp,
                                PodxtAction::MoveEntryUp,
                                slot > 0,
                            ),
                            (
                                "Move down",
                                PodMembershipAction::MoveDown,
                                PodxtAction::MoveEntryDown,
                                slot + 1 < count,
                            ),
                        ] {
                            if let Some(log) = ui
                                .add_enabled(available, egui::Button::new(name))
                                .podxt_command(command)
                            {
                                log.finish(self.apply_pod_membership_action(action, bank, slot));
                                ui.close();
                            }
                        }
                    })
                    .response
                    .podxt_clicked(PodxtAction::ManageEntry);
                }
            }
        });
    }

    fn stage_chain(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        tone: &PodTone,
        rows: &[PodControl<'static>],
    ) {
        let is_pre = |block: Block| {
            block
                .route()
                .and_then(|key| get(rows, key))
                .and_then(|row| row.bits)
                == Some(0)
        };
        let chain = ordered_blocks(is_pre);
        let tiles: Vec<_> = chain
            .into_iter()
            .map(|block| {
                let model = rows.iter().find(|row| {
                    row.parameter.block == block.group() && row.parameter.catalog.is_some()
                });
                let skin = block.skin(model.and_then(|row| row.bits), tone);
                if let Some(path) = skin {
                    self.stage
                        .art
                        .entry(path)
                        .or_insert_with(|| podxt_art::load(ui.ctx(), path));
                }
                (block, model.and_then(choice), skin)
            })
            .collect();
        let image_width = |skin: Option<&str>| {
            skin.and_then(|path| self.stage.art.get(path))
                .map_or(chrome::STOMP_SLOT.x, |image| {
                    chrome::chain_slot(image.pixels).x
                })
        };
        let available = ui.available_width();
        let gap = 5.0;
        let weights: Vec<_> = tiles
            .iter()
            .map(|&(_, _, skin)| {
                if image_width(skin) > chrome::STOMP_SLOT.x {
                    1.46
                } else {
                    1.0
                }
            })
            .collect();
        let fx_loop = get(rows, "FXLOOP_ENABLE");
        let loop_tiles = usize::from(fx_loop.is_some());
        let usable = available - gap * (tiles.len() + loop_tiles - 1) as f32;
        let unit = usable / (weights.iter().sum::<f32>() + loop_tiles as f32);
        let (area, _) = ui.allocate_exact_size(egui::vec2(available, 110.0), Sense::hover());
        let stage = self
            .stage
            .art
            .entry(podxt_art::FRAME_KEY)
            .or_insert_with(|| podxt_art::load(ui.ctx(), podxt_art::FRAME_KEY));
        ui.painter()
            .rect_filled(area.expand(2.0), theme::RADIUS_PANEL, theme::BG);
        if let Some(texture) = &stage.texture {
            ui.painter().image(
                texture.id(),
                area,
                Rect::from_min_max(egui::pos2(0.0, 0.12), egui::pos2(1.0, 0.35)),
                Color32::from_gray(105),
            );
        }
        let mut x = area.left();
        for ((block, model, skin), weight) in tiles.into_iter().zip(weights) {
            let width = unit * weight;
            let bounds =
                Rect::from_min_size(egui::pos2(x, area.top()), egui::vec2(width, area.height()));
            x += width + gap;
            let enable = block.enable().and_then(|key| get(rows, key));
            let on = enable
                .and_then(|row| row.bits)
                .is_some_and(|bits| bits != 0)
                || block == Block::Vol;
            let placement = if block.route().is_some() || block == Block::Eq {
                Some(if is_pre(block) { "Pre" } else { "Post" })
            } else {
                None
            };
            let tile = Tile {
                block,
                model,
                placement,
                selected: block == self.stage.block,
                on,
                image: skin.and_then(|path| self.stage.art.get(path)),
            };
            let route = block
                .route()
                .and_then(|key| get(rows, key))
                .filter(|row| row.bits.is_some());
            let can_edit = |row: Option<&PodControl<'_>>| {
                row.is_some_and(|row| self.stage_control_enabled(index, row))
            };
            let interaction = tile.show(ui, bounds, can_edit(enable), can_edit(route));
            #[cfg(test)]
            self.pod_buttons
                .insert(block.test_id(), interaction.select.rect);
            if let Some(input) = diagnostics::click_input(&interaction.select) {
                let old = self.stage.block;
                self.stage.block = block;
                diagnostics::selection(
                    ui.ctx(),
                    PodxtSelection::StageBlock {
                        old: Some(old.diagnostic()),
                        new: Some(block.diagnostic()),
                    },
                    input,
                    old != block,
                );
            }
            if let Some(input) = interaction.toggle
                && let Some(row) = enable
            {
                self.edit_stage_value_with_ui(
                    ui,
                    index,
                    row,
                    u32::from(!on),
                    PodxtGesture::Switch(input),
                );
            }
            if let Some(input) = interaction.reorder
                && let Some(row) = route
            {
                self.edit_stage_value_with_ui(
                    ui,
                    index,
                    row,
                    u32::from(is_pre(block)),
                    PodxtGesture::Choice(input),
                );
            }
        }
        // L6SharcToneEditor.UpdateBlockToggles places the Pro loop last.
        if let Some(row) = fx_loop {
            let bounds =
                Rect::from_min_size(egui::pos2(x, area.top()), egui::vec2(unit, area.height()));
            self.stage_fx_loop(ui, bounds, index, row);
        }
    }

    fn stage_fx_loop(
        &mut self,
        ui: &mut egui::Ui,
        bounds: Rect,
        index: usize,
        row: &PodControl<'_>,
    ) {
        let on = row.bits == Some(1);
        let art = self
            .stage
            .art
            .entry(podxt_art::PRO_FX_LOOP_KEY)
            .or_insert_with(|| podxt_art::load(ui.ctx(), podxt_art::PRO_FX_LOOP_KEY));
        let response = ui.put(bounds, egui::Button::new("FX Loop").selected(on));
        if let Some(texture) = &art.texture {
            let left = if on { 0.5 } else { 0.0 };
            let uv = Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + 0.5, 1.0));
            let icon = Rect::from_center_size(
                egui::pos2(bounds.center().x, bounds.top() + 27.0),
                egui::vec2(35.0, 38.0),
            );
            ui.painter().image(texture.id(), icon, uv, Color32::WHITE);
        }
        if let Some(input) = diagnostics::click_input(&response) {
            self.edit_stage_value_with_ui(
                ui,
                index,
                row,
                u32::from(!on),
                PodxtGesture::Switch(input),
            );
        }
    }

    fn stage_editor(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        tone: &PodTone,
        rows: &[PodControl<'static>],
    ) {
        let block = self.stage.block;
        let model = rows
            .iter()
            .find(|row| row.parameter.block == block.group() && row.parameter.catalog.is_some());
        let title = match block {
            Block::Eq => "EQ · four bands".to_owned(),
            Block::Amp => format!("Amp · {}", model.and_then(choice).unwrap_or("No amp model")),
            _ => block.name().to_owned(),
        };
        chrome::section_panel(ui, &title, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_space(theme::SPACE_8);
            match block {
                Block::Amp => self.stage_amp(ui, index, rows),
                Block::Eq => self.stage_eq(ui, index, tone, rows),
                _ => {
                    let selected: Vec<_> = rows
                        .iter()
                        .filter(|row| {
                            row.parameter.block == block.group()
                                && Some(row.parameter.key.as_str()) != block.enable()
                                && row.parameter.key != "DELAY_XOVER"
                        })
                        .collect();
                    if selected.is_empty() {
                        controls::readout(ui, "No controls stored for this block.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        for row in selected {
                            self.stage_control(ui, index, row);
                        }
                    });
                }
            }
        });
    }

    fn stage_amp(&mut self, ui: &mut egui::Ui, index: usize, rows: &[PodControl<'static>]) {
        let enabled = index == CURRENT_STAGE && !self.stage_uses_direct_edit(index)
            || get(rows, "AMP_ENABLE").and_then(|row| row.bits) != Some(0);
        let cabinet = get(rows, "CAB_MODEL").and_then(|row| row.bits);
        let has_mic = enabled && cabinet.is_some_and(|id| !matches!(id, 0x0102_0000 | 0x0103_0000));
        let bass_amp = get(rows, "DI_TO_MODEL").is_some();

        egui::Frame::new()
            .fill(theme::BAR)
            .stroke(egui::Stroke::new(1.0_f32, theme::LINE))
            .corner_radius(theme::RADIUS_CONTROL)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    for key in ["AMP_MODEL", "CAB_MODEL", "MIC_MODEL"] {
                        if let Some(row) = get(rows, key)
                            && (key != "MIC_MODEL" || has_mic)
                        {
                            self.stage_control(ui, index, row);
                            let preview = egui::vec2(48.0, 36.0);
                            if key == "CAB_MODEL"
                                && let Some(path) =
                                    podxt_art::model_key(podxt_art::Block::Cab, row.bits)
                                && ui.available_width() >= preview.x
                            {
                                let art = self
                                    .stage
                                    .art
                                    .entry(path)
                                    .or_insert_with(|| podxt_art::load(ui.ctx(), path));
                                if !art.missing {
                                    let (bounds, _) =
                                        ui.allocate_exact_size(preview, Sense::hover());
                                    assets::paint(ui, art, bounds);
                                }
                            }
                        }
                    }
                });
            });
        ui.add_space(theme::SPACE_12);
        if enabled && bass_amp {
            let label = if self.stage.amp_di {
                "Show amp controls"
            } else {
                "Show D.I. controls"
            };
            if chrome::toolbar_button(ui, label, true, "").podxt_clicked(PodxtAction::ToggleAmpDi) {
                self.stage.amp_di = !self.stage.amp_di;
            }
        }
        let keys: &[&str] = if !enabled {
            &["BYPASS_VOL"]
        } else if bass_amp && self.stage.amp_di {
            &["DI_TO_MODEL", "DI_DELAY", "DELAY_XOVER"]
        } else {
            &["DRIVE", "BASS", "MID", "TREBLE", "PRESENCE", "CHANVOL"]
        };
        ui.columns(keys.len(), |columns| {
            for (ui, key) in columns.iter_mut().zip(keys) {
                if let Some(row) = get(rows, key) {
                    self.stage_control(ui, index, row);
                }
            }
        });
        if enabled && let Some(row) = get(rows, "ROOM_LEVEL") {
            ui.collapsing("A.I.R. settings", |ui| self.stage_control(ui, index, row))
                .header_response
                .podxt_clicked(PodxtAction::ToggleAirSettings);
        }
    }

    fn stage_eq(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        tone: &PodTone,
        rows: &[PodControl<'static>],
    ) {
        let points = EQ_BANDS.map(|(frequency, gain)| {
            Some((value(get(rows, frequency)?)?, value(get(rows, gain)?)?))
        });
        let scope = self.tone_control_scope(index);
        let mut drag = self
            .stage
            .eq_drag
            .filter(|(previous, _)| *previous == scope)
            .map(|(_, band)| band);
        let graph_enabled = index != CURRENT_STAGE;
        #[cfg(feature = "usb")]
        let graph_enabled =
            graph_enabled || self.stage_uses_direct_edit(index) && self.live.can_edit_directly();
        if let Some((band, frequency, gain)) = eq_graph(ui, points, graph_enabled, &mut drag) {
            let (frequency_key, gain_key) = EQ_BANDS[band];
            if let (Some(frequency_row), Some(gain_row)) =
                (get(rows, frequency_key), get(rows, gain_key))
                && let (Some(frequency_bits), Some(gain_bits)) = (
                    eq_drag_bits(frequency_row, frequency),
                    eq_drag_bits(gain_row, gain),
                )
            {
                #[cfg(feature = "usb")]
                if index == CURRENT_STAGE {
                    let gesture = PodxtGesture::Dial(PodxtInput::Pointer);
                    self.edit_direct_parameters(
                        ui,
                        &[(frequency_row, frequency_bits), (gain_row, gain_bits)],
                        gesture,
                    );
                } else {
                    self.edit_file_eq_band(
                        ui,
                        index,
                        frequency_row,
                        frequency_bits,
                        gain_row,
                        gain_bits,
                    );
                }
                #[cfg(not(feature = "usb"))]
                self.edit_file_eq_band(
                    ui,
                    index,
                    frequency_row,
                    frequency_bits,
                    gain_row,
                    gain_bits,
                );
            }
        }
        self.stage.eq_drag = drag.map(|band| (scope, band));
        ui.add_space(theme::SPACE_8);
        ui.columns(4, |columns| {
            for (band, (ui, (frequency, gain))) in columns.iter_mut().zip(EQ_BANDS).enumerate() {
                ui.strong(format!("Band {}", band + 1));
                let layout = if ui.available_width() >= 156.0 {
                    egui::Layout::left_to_right(egui::Align::Min)
                } else {
                    egui::Layout::top_down(egui::Align::Min)
                };
                ui.with_layout(layout, |ui| {
                    for key in [frequency, gain] {
                        if let Some(row) = get(rows, key) {
                            self.stage_control(ui, index, row);
                        }
                    }
                });
            }
        });
        let reset_enabled = graph_enabled && tone.podxt_eq_reset_context().is_ok();
        let action = if index == CURRENT_STAGE {
            PodxtAction::ResetLiveEq
        } else {
            PodxtAction::ResetEq
        };
        if let Some(log) = chrome::toolbar_button(
            ui,
            "Reset EQ",
            reset_enabled,
            "EQ reset requires four editable bands.",
        )
        .podxt_command(action)
        {
            #[cfg(feature = "usb")]
            if index == CURRENT_STAGE {
                self.live.direct_edit(
                    variax_workbench::podxt_live_actions::direct::Intent::ResetEq,
                    !self.parameter_panel.keep_amp_settings,
                    false,
                    &log,
                );
                return;
            }
            let result = self.table_edit(index, |tone| {
                tone.reset_podxt_eq()?;
                Ok(PodModelChange::default())
            });
            log.result(result.is_ok());
            if let Err(error) = result {
                self.pod_message = error.detail();
            }
        }
    }

    fn edit_file_eq_band(
        &mut self,
        ui: &egui::Ui,
        index: usize,
        frequency: &PodControl<'_>,
        hz_bits: u32,
        gain: &PodControl<'_>,
        db_bits: u32,
    ) {
        self.begin_file_history_gesture(index);
        let result = self.table_edit(index, |tone| {
            tone.set_table_parameter(&frequency.parameter.key, hz_bits)?;
            tone.set_table_parameter(&gain.parameter.key, db_bits)?;
            Ok(PodModelChange::default())
        });
        let disposition = match result {
            Ok(()) => Disposition::Applied,
            Err(error) => {
                self.pod_message = error.detail();
                Disposition::Failed
            }
        };
        let gesture = PodxtGesture::Dial(PodxtInput::Pointer);
        diagnostics::file_value(ui.ctx(), frequency, hz_bits, gesture, disposition);
        diagnostics::file_value(ui.ctx(), gain, db_bits, gesture, disposition);
    }

    fn stage_uses_direct_edit(&self, index: usize) -> bool {
        #[cfg(feature = "usb")]
        if index == CURRENT_STAGE {
            return !self.live.advanced_editing();
        }
        let _ = index;
        false
    }

    #[cfg(feature = "usb")]
    fn edit_direct_parameters(
        &mut self,
        ui: &egui::Ui,
        controls: &[(&PodControl<'_>, u32)],
        gesture: PodxtGesture,
    ) {
        let action = if matches!(gesture, PodxtGesture::Tap(_)) {
            PodxtAction::TapTempo
        } else {
            PodxtAction::DirectEdit
        };
        let log = diagnostics::CommandLog::begin(ui.ctx(), action).with_input(match gesture {
            PodxtGesture::Tap(input)
            | PodxtGesture::Dial(input)
            | PodxtGesture::Switch(input)
            | PodxtGesture::Choice(input) => input.into(),
        });
        log.record(Disposition::Accepted);
        let changes: Vec<_> = controls
            .iter()
            .map(|(row, bits)| (row.parameter.key.clone(), *bits))
            .collect();
        let disposition = self.live.direct_edit(
            variax_workbench::podxt_live_actions::direct::Intent::Parameters(changes),
            !self.parameter_panel.keep_amp_settings,
            ui.ctx().dragged_id().is_some(),
            &log,
        );
        for (row, bits) in controls {
            diagnostics::direct_value(&log.operation, row, *bits, gesture, disposition);
        }
    }

    fn edit_stage_value_with_ui(
        &mut self,
        ui: &egui::Ui,
        index: usize,
        row: &PodControl<'_>,
        bits: u32,
        gesture: PodxtGesture,
    ) {
        if index == CURRENT_STAGE {
            #[cfg(feature = "usb")]
            if let Some(control) = linked_electric(row) {
                let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::EditLinkedVariax)
                    .with_input(match gesture {
                        PodxtGesture::Choice(input) | PodxtGesture::Dial(input) => input.into(),
                        _ => PodxtCommandInput::Other,
                    });
                log.record(Disposition::Accepted);
                let disposition = self.live.linked_variax_edit(
                    control,
                    bits,
                    ui.ctx().dragged_id().is_some(),
                    &log,
                );
                diagnostics::direct_value(&log.operation, row, bits, gesture, disposition);
                return;
            }
            #[cfg(feature = "usb")]
            if self.stage_uses_direct_edit(index) {
                self.edit_direct_parameters(ui, &[(row, bits)], gesture);
            } else if let Some(target) = row.live_target(bits) {
                self.live.queue_stage_target(target, ui.ctx(), gesture);
            }
            return;
        }
        if let Some(disposition) = self.edit_stage_value(index, row, bits) {
            diagnostics::file_value(ui.ctx(), row, bits, gesture, disposition);
        } else if matches!(gesture, PodxtGesture::Tap(_)) {
            diagnostics::record(ui.ctx(), PodxtAction::TapTempo, Disposition::Accepted);
        }
    }

    pub(super) fn edit_stage_value(
        &mut self,
        index: usize,
        row: &PodControl<'_>,
        bits: u32,
    ) -> Option<Disposition> {
        if row.bits == Some(bits) && !row.source_initialized {
            return None;
        }
        let key = row.parameter.key.as_str();
        let packs = self.parameter_panel.packs;
        let result = self.table_edit(index, |tone| {
            if row.parameter.catalog.is_some() {
                tone.select_editor_model(key, bits, packs)
            } else {
                tone.set_table_parameter(key, bits)?;
                Ok(PodModelChange {
                    affected: row.parameter.selector.into_iter().collect(),
                    ..Default::default()
                })
            }
        });
        Some(match result {
            Ok(()) => Disposition::Applied,
            Err(error) => {
                self.pod_message = error.detail();
                Disposition::Failed
            }
        })
    }

    fn stage_control_enabled(&self, index: usize, _row: &PodControl<'_>) -> bool {
        if index != CURRENT_STAGE {
            return true;
        }
        #[cfg(feature = "usb")]
        {
            if linked_electric(_row).is_some() {
                return self.live.can_edit_linked_variax();
            }
            if self.stage_uses_direct_edit(index) {
                _row.direct_parameter().is_some() && self.live.can_edit_directly()
            } else {
                _row.live_control().is_some_and(|control| {
                    self.live.can_change_control(control, &_row.parameter.block)
                })
            }
        }
        #[cfg(not(feature = "usb"))]
        false
    }

    fn streams_stage_drags(&self, _index: usize) -> bool {
        #[cfg(feature = "usb")]
        return _index == CURRENT_STAGE && self.live.live_editing;
        #[cfg(not(feature = "usb"))]
        false
    }

    fn stage_control(&mut self, ui: &mut egui::Ui, index: usize, row: &PodControl<'_>) {
        let selector = row.parameter.selector.expect("editable table control");
        let label = match row.parameter.key.as_str() {
            "AMP_MODEL" => "Amp model",
            "CAB_MODEL" => "Cab",
            "MIC_MODEL" => "Mic",
            "DRIVE" => "Drive",
            "BASS" => "Bass",
            "MID" => "Mid",
            "TREBLE" => "Treble",
            "PRESENCE" => "Presence",
            "CHANVOL" => "Volume",
            "VARIAX_FAMILY" => "Guitar family",
            "TWEAK_PARAM" => "Tweak",
            "EQ_FREQ1" | "EQ_FREQ2" | "EQ_FREQ3" | "EQ_FREQ4" => "Frequency",
            "EQ_GAIN1" | "EQ_GAIN2" | "EQ_GAIN3" | "EQ_GAIN4" => "Gain",
            _ => row.label(),
        };
        let unknown = self
            .parameter_panel
            .history
            .unknown
            .get(&index)
            .is_some_and(|rows| rows.contains(&selector));
        let enabled = self.stage_control_enabled(index, row);
        let edit = ui
            .push_id((index, selector), |ui| {
                ui.vertical(|ui| {
                    let bits = if !row.choices.is_empty() {
                        ui.label(label);
                        ui.add_enabled_ui(enabled, |ui| stage_selector(ui, row))
                            .inner
                            .map(|(bits, input)| (bits, PodxtGesture::Choice(input)))
                    } else if let (Some([min, max]), Some(format)) =
                        (row.display_range(), row.format)
                        && max > min
                    {
                        let draft = self
                            .parameter_panel
                            .slider
                            .filter(|&(tone, control, _)| tone == index && control == selector);
                        let steady = row
                            .bits
                            .or_else(|| row.neutral_bits())
                            .and_then(|bits| row.displayed(bits))
                            .unwrap_or(min);
                        let mut current = draft.map_or(steady, |(_, _, value)| value);
                        let suffix = format.unit.as_deref().unwrap_or("");
                        let output = Knob::percent(label, &mut current)
                            .range(min..=max)
                            .decimals(format.decimals.unwrap_or(0).max(0) as usize)
                            .suffix(suffix)
                            .enabled(enabled)
                            .show(ui);
                        #[cfg(test)]
                        if label == "Drive" {
                            self.pod_buttons.insert("stage-drive", output.response.rect);
                        }
                        #[cfg(test)]
                        if row.parameter.key == "VOL_PEDAL_MIN" {
                            self.pod_buttons
                                .insert("stage-volume-min", output.response.rect);
                        }
                        #[cfg(test)]
                        if row.parameter.key == "ROOM_LEVEL" {
                            self.pod_buttons
                                .insert("stage-room-level", output.response.rect);
                        }
                        #[cfg(test)]
                        if matches!(
                            row.parameter.key.as_str(),
                            "STOMP_PARAM2" | "MOD_PARAM2" | "DELAY_PARAM2" | "REVERB_MIX"
                        ) {
                            self.pod_buttons
                                .insert("stage-fx-percent", output.response.rect);
                        }
                        #[cfg(test)]
                        if row.parameter.key == "COMP_GAIN" || row.parameter.key == "COMP_THRESH" {
                            self.pod_buttons.insert(
                                if row.parameter.key == "COMP_GAIN" {
                                    "stage-comp-gain"
                                } else {
                                    "stage-comp-thresh"
                                },
                                output.response.rect,
                            );
                        }
                        #[cfg(test)]
                        if matches!(
                            row.parameter.key.as_str(),
                            "MOD_SPEED"
                                | "DELAY_TIME"
                                | "EQ_FREQ1"
                                | "EQ_GAIN1"
                                | "WAH_POSITION"
                                | "VOL_PEDAL_LEVEL"
                        ) {
                            self.pod_buttons.insert(
                                if row.parameter.key == "EQ_FREQ1" {
                                    "stage-domain-eq-freq"
                                } else if row.parameter.key == "EQ_GAIN1" {
                                    "stage-domain-eq-gain"
                                } else {
                                    "stage-domain-slice"
                                },
                                output.response.rect,
                            );
                        }
                        let streaming = self.streams_stage_drags(index);
                        if stage_drag_active(&output.response) {
                            self.parameter_panel.slider = Some((index, selector, current));
                        } else if output.response.drag_stopped() || output.changed {
                            self.parameter_panel.slider = None;
                        }
                        let direct_release =
                            self.stage_uses_direct_edit(index) && output.response.drag_stopped();
                        (!direct_release)
                            .then(|| {
                                stage_drag_value(
                                    &output.response,
                                    output.changed,
                                    streaming,
                                    current,
                                    row,
                                )
                            })
                            .flatten()
                            .map(|bits| {
                                // A non-drag change from Knob requires an Enter commit.
                                let input = if output.response.dragged() || !output.changed {
                                    PodxtInput::Pointer
                                } else {
                                    PodxtInput::Keyboard
                                };
                                (bits, PodxtGesture::Dial(input))
                            })
                    } else {
                        ui.label(label);
                        None
                    };
                    #[cfg(feature = "usb")]
                    if index == CURRENT_STAGE
                        && row.direct_parameter().is_none()
                        && linked_electric(row).is_none()
                    {
                        ui.small("File only");
                    }
                    if unknown {
                        ui.small("default unknown");
                    } else if row.source_initialized
                        || row.bits.is_none() && row.parameter.catalog.is_none()
                    {
                        ui.weak("Not stored");
                    }
                    bits
                })
                .inner
            })
            .inner;
        if let Some((bits, gesture)) = edit {
            self.edit_stage_value_with_ui(ui, index, row, bits, gesture);
        }
    }

    fn tone_control_scope(&self, index: usize) -> ToneControlScope {
        #[cfg(feature = "usb")]
        if index == CURRENT_STAGE {
            return ToneControlScope::Playing(self.live.playing_channel().map(Location::index));
        }
        ToneControlScope::File {
            generation: self.pod_document_generation,
            index,
        }
    }

    fn stage_tone_strip(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        layout: SharcLayout,
        rows: &[PodControl<'static>],
    ) {
        let scope = self.tone_control_scope(index);
        if self.stage.tap.is_some_and(|(prior, _)| prior != scope) {
            self.stage.tap = None;
        }
        egui::Frame::new()
            .fill(theme::PANEL)
            .corner_radius(theme::RADIUS_PANEL)
            .stroke(egui::Stroke::new(1.0_f32, theme::LINE))
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.push_id(scope, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(row) = get(rows, "TEMPO") {
                            self.stage_strip_tempo(ui, index, scope, row);
                        }
                        for (key, label, width) in [
                            ("PEDAL_ASSIGN", "Pedal assignment", 135.0),
                            ("TWEAK_PARAM", "Tweak", 138.0),
                        ] {
                            if let Some(row) = get(rows, key) {
                                self.stage_strip_choice(ui, index, row, label, width);
                            }
                        }
                        if layout == SharcLayout::Live {
                            self.stage_linked_variax(ui, index, rows);
                        }
                    });
                });
            });
    }

    fn stage_strip_tempo(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        scope: ToneControlScope,
        row: &PodControl<'_>,
    ) {
        if self.stage_uses_direct_edit(index) {
            self.stage_direct_tempo(ui, index, scope, row);
            return;
        }
        let enabled = self.stage_control_enabled(index, row);
        ui.vertical(|ui| {
            let label = ui.label("Tempo");
            ui.horizontal(|ui| {
                if let Some([min, max]) = row.display_range() {
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.x = 92.0;
                        let widget = ui.next_auto_id();
                        let dragging = ui.ctx().dragged_id().or_else(|| ui.ctx().drag_stopped_id())
                            == Some(widget);
                        let mut bpm = self
                            .stage
                            .tempo_drag
                            .take()
                            .filter(|&(prior_scope, _)| enabled && dragging && prior_scope == scope)
                            .map(|(_, value)| value)
                            .or_else(|| value(row))
                            .or_else(|| row.neutral_bits().and_then(|bits| row.displayed(bits)))
                            .unwrap_or(min);
                        let keyboard = tempo_keyboard_input(ui, widget);
                        let tempo = ui
                            .add_enabled(
                                enabled,
                                egui::DragValue::new(&mut bpm)
                                    .range(min..=max)
                                    .clamp_existing_to_range(false)
                                    .speed(0.1)
                                    .fixed_decimals(1)
                                    .custom_formatter(|bpm, _| {
                                        // Keep text focus alone from rounding an existing file value.
                                        let bpm = bpm as f32;
                                        if bpm.fract() == 0.0 {
                                            format!("{bpm:.1}")
                                        } else {
                                            bpm.to_string()
                                        }
                                    })
                                    .suffix(" BPM")
                                    .update_while_editing(false),
                            )
                            .labelled_by(label.id);
                        if stage_drag_active(&tempo) {
                            self.stage.tempo_drag = Some((scope, bpm));
                        }
                        if let Some(bits) = stage_drag_value(
                            &tempo,
                            tempo.changed(),
                            self.streams_stage_drags(index),
                            bpm,
                            row,
                        ) {
                            self.edit_stage_value_with_ui(
                                ui,
                                index,
                                row,
                                bits,
                                PodxtGesture::Dial(tempo_input(&tempo, keyboard)),
                            );
                        }
                    });
                }
                let tap =
                    chrome::toolbar_button(ui, "Tap", enabled, "").on_hover_text("Set tone tempo");
                if tap.clicked() {
                    let now = Instant::now();
                    let prior = self.stage.tap.replace((scope, now));
                    if let Some((_, prior)) = prior.filter(|(previous, _)| *previous == scope)
                        && let Some(bpm) = if index == CURRENT_STAGE {
                            let bpm = 60.0 / now.duration_since(prior).as_secs_f64();
                            (30.0..=240.0).contains(&bpm).then_some(bpm)
                        } else {
                            variax_workbench::podxt_live_actions::tapped_bpm(
                                now.duration_since(prior),
                            )
                        }
                        && let Some(bits) = row.bits_from_display(bpm)
                    {
                        let input = diagnostics::click_input(&tap).unwrap_or(PodxtInput::Other);
                        self.edit_stage_value_with_ui(
                            ui,
                            index,
                            row,
                            bits,
                            PodxtGesture::Tap(input),
                        );
                    } else {
                        diagnostics::record(ui.ctx(), PodxtAction::TapTempo, Disposition::Accepted);
                    }
                }
            });
        });
    }

    fn stage_direct_tempo(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        scope: ToneControlScope,
        row: &PodControl<'_>,
    ) {
        let enabled = self.stage_control_enabled(index, row);
        ui.vertical(|ui| {
            let label = ui.label("Tempo");
            ui.horizontal(|ui| {
                let edit = self.direct_tempo_input(ui, scope, label.id, enabled, row);
                if let Some(bits) = edit {
                    self.edit_stage_value_with_ui(
                        ui,
                        index,
                        row,
                        bits,
                        PodxtGesture::Dial(PodxtInput::Keyboard),
                    );
                }
                let tap =
                    chrome::toolbar_button(ui, "Tap", enabled, "").on_hover_text("Set tone tempo");
                if let Some(input) = direct_tap_input(&tap) {
                    let now = Instant::now();
                    #[cfg(test)]
                    let now = self.stage.direct_tap_now.unwrap_or(now);
                    if let Some(bpm) = self.stage.direct_tap.replace(now).and_then(|prior| {
                        variax_workbench::podxt_live_actions::tapped_bpm(now.duration_since(prior))
                    }) && let Some(bits) = row.bits_from_display(bpm)
                    {
                        self.edit_stage_value_with_ui(
                            ui,
                            index,
                            row,
                            bits,
                            PodxtGesture::Tap(input),
                        );
                    } else {
                        diagnostics::record(ui.ctx(), PodxtAction::TapTempo, Disposition::Accepted);
                    }
                }
            });
        });
    }

    fn direct_tempo_input(
        &mut self,
        ui: &mut egui::Ui,
        scope: ToneControlScope,
        label: egui::Id,
        enabled: bool,
        row: &PodControl<'_>,
    ) -> Option<u32> {
        let field = ui.make_persistent_id("direct-tempo");
        if let Some((_, mut text)) = self
            .stage
            .direct_tempo_text
            .take()
            .filter(|(previous, _)| enabled && *previous == scope)
        {
            let focused = ui.memory(|memory| memory.has_focus(field));
            let (enter, escape) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::Enter),
                    input.key_pressed(egui::Key::Escape),
                )
            });
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut text)
                        .id(field)
                        .desired_width(84.0)
                        .return_key(None),
                )
                .labelled_by(label);
            if focused
                && enter
                && let Ok(bpm) = text.trim().parse()
                && let Some(bits) = row.bits_from_display(bpm)
            {
                response.surrender_focus();
                return Some(bits);
            }
            if !response.lost_focus() && !(focused && escape) {
                self.stage.direct_tempo_text = Some((scope, text));
            }
        } else {
            let bpm = value(row).unwrap_or(120.0);
            if chrome::toolbar_button(ui, &format!("{bpm:.1} BPM"), enabled, "")
                .labelled_by(label)
                .double_clicked()
            {
                self.stage.direct_tempo_text = Some((scope, format!("{bpm:.1}")));
                ui.memory_mut(|memory| memory.request_focus(field));
            }
        }
        None
    }

    fn stage_strip_choice(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        row: &PodControl<'_>,
        name: &str,
        width: f32,
    ) {
        let enabled = self.stage_control_enabled(index, row) && !row.choices.is_empty();
        ui.vertical(|ui| {
            ui.set_max_width(width);
            ui.spacing_mut().button_padding.x = 8.0;
            let label = ui.label(name);
            let current = choice(row).unwrap_or("Select…");
            let combo = ui
                .add_enabled_ui(enabled, |ui| {
                    egui::ComboBox::from_id_salt(&row.parameter.key)
                        .selected_text(current)
                        .width(width)
                        .truncate()
                        .show_ui(ui, |ui| stage_choice_items(ui, row))
                })
                .inner;
            diagnostics::popup_open(&combo, PodxtAction::OpenStageChoices);
            let response = combo.response.labelled_by(label.id).on_hover_text(current);
            #[cfg(feature = "usb")]
            if index == CURRENT_STAGE
                && row.direct_parameter().is_none()
                && linked_electric(row).is_none()
            {
                response.on_disabled_hover_text("Available in a file copy");
            }
            #[cfg(not(feature = "usb"))]
            let _ = response;
            if let Some((bits, input)) = combo.inner.flatten() {
                self.edit_stage_value_with_ui(ui, index, row, bits, PodxtGesture::Choice(input));
            }
        });
    }

    fn stage_settings(&mut self, ui: &mut egui::Ui, index: usize, rows: &[PodControl<'static>]) {
        let panel = ui.collapsing("More tone settings", |ui| {
            ui.horizontal_wrapped(|ui| {
                if index != CURRENT_STAGE || self.stage_uses_direct_edit(index) {
                    let mut amp_defaults = !self.parameter_panel.keep_amp_settings;
                    let defaults = ui
                        .checkbox(&mut amp_defaults, "Load Amp Defaults")
                        .on_hover_text(
                            "Changes how a connected amp model is selected. File edits keep the stored controls.",
                        );
                    if defaults.changed() {
                        self.parameter_panel.keep_amp_settings = !amp_defaults;
                        diagnostics::file_option(
                            &defaults,
                            PodxtFileControl::LoadAmpDefaults,
                            amp_defaults,
                        );
                    }
                }
                if index != CURRENT_STAGE {
                    ui.menu_button("Model packs", |ui| {
                        for (mask, name, control) in
                            variax_workbench::shell_inspection::PODXT_MODEL_PACKS
                        {
                            let mut set = self.parameter_panel.packs & mask != 0;
                            let response = ui.checkbox(&mut set, name);
                            if response.changed() {
                                self.parameter_panel.packs ^= mask;
                                diagnostics::file_option(&response, control, set);
                            }
                        }
                    })
                    .response
                    .podxt_clicked(PodxtAction::OpenModelPacks);
                }
            });
            let family = get(rows, "VARIAX_FAMILY").and_then(|row| row.bits);
            ui.horizontal_wrapped(|ui| {
                for row in rows.iter().filter(|row| {
                    matches!(
                        row.parameter.block.as_str(),
                        "system" | "tempo" | "Variax link"
                    ) && !matches!(
                        row.parameter.key.as_str(),
                        "TEMPO" | "PEDAL_ASSIGN" | "TWEAK_PARAM" | "VARIAX_FAMILY"
                            | "DI_TO_MODEL" | "DI_DELAY" | "BYPASS_VOL" | "FXLOOP_ENABLE"
                    ) && !(row.parameter.variax_family.is_some()
                        && row.parameter.key.ends_with("_MODEL"))
                        && row
                            .parameter
                            .variax_family
                            .is_none_or(|value| Some(value) == family)
                }) {
                    self.stage_control(ui, index, row);
                }
            });
        });
        panel
            .header_response
            .podxt_clicked(PodxtAction::ToggleMoreToneSettings);
    }
}

fn stage_drag_active(response: &egui::Response) -> bool {
    response.dragged() || response.drag_started()
}

fn direct_tap_input(response: &egui::Response) -> Option<PodxtInput> {
    if !response.enabled() {
        return None;
    }
    let (pointer, keyboard) = response.ctx.input(|input| {
        (
            input.pointer.button_pressed(egui::PointerButton::Primary),
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Space,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            }),
        )
    });
    if pointer && response.contains_pointer() {
        response.request_focus();
        Some(PodxtInput::Pointer)
    } else if keyboard && response.has_focus() {
        Some(PodxtInput::Keyboard)
    } else {
        None
    }
}

fn tempo_keyboard_input(ui: &egui::Ui, id: egui::Id) -> (bool, bool) {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return (false, false);
    }
    ui.input(|input| {
        let pressed = |wanted| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. }
                    if *key == wanted && modifiers.matches_logically(egui::Modifiers::NONE))
            })
        };
        (
            pressed(egui::Key::Enter),
            pressed(egui::Key::ArrowUp) || pressed(egui::Key::ArrowDown),
        )
    })
}

fn tempo_input(response: &egui::Response, (enter, step): (bool, bool)) -> PodxtInput {
    if stage_drag_active(response) || response.drag_stopped() {
        return PodxtInput::Pointer;
    }
    // DragValue can commit on focus loss alone. Only attribute a typed
    // commit to the keyboard when the focused widget saw its commit key
    // and the pointer did not also give it a reason to surrender focus.
    let commit_key = if response.lost_focus() { enter } else { step };
    if commit_key && !tempo_pointer_blur(response) {
        PodxtInput::Keyboard
    } else {
        PodxtInput::Other
    }
}

fn tempo_pointer_blur(response: &egui::Response) -> bool {
    match response
        .ctx
        .options(|options| options.input_options.surrender_focus_on)
    {
        egui::SurrenderFocusOn::Presses => {
            !response.contains_pointer() && response.ctx.input(|input| input.pointer.any_pressed())
        }
        egui::SurrenderFocusOn::Clicks => response.clicked_elsewhere(),
        egui::SurrenderFocusOn::Never => false,
    }
}

fn stage_drag_value(
    response: &egui::Response,
    changed: bool,
    streaming: bool,
    value: f64,
    row: &PodControl<'_>,
) -> Option<u32> {
    let submit = if stage_drag_active(response) {
        streaming && changed
    } else {
        response.drag_stopped() || changed
    };
    if !submit {
        return None;
    }
    // Live rows include the latest queued or in-flight value. Avoid sending
    // the same quantized value again when the pointer moves or is released.
    row.bits_from_display(value)
        .filter(|bits| !streaming || row.bits != Some(*bits))
}

#[cfg(feature = "usb")]
fn linked_electric(
    row: &PodControl<'_>,
) -> Option<line6_devices::family::podxt::linked_variax::ElectricControl> {
    line6_devices::family::podxt::linked_variax::ElectricControl::new(&row.parameter.key)
}

fn stage_selector(ui: &mut egui::Ui, row: &PodControl<'_>) -> Option<(u32, PodxtInput)> {
    let popup = egui::ComboBox::from_id_salt(ui.id().with(("choice", &row.parameter.key)))
        .selected_text(egui::RichText::new(choice(row).unwrap_or("Select…")).size(theme::BODY))
        .width(180.0)
        .show_ui(ui, |ui| stage_choice_items(ui, row));
    diagnostics::popup_open(&popup, PodxtAction::OpenStageChoices);
    popup.inner.flatten()
}

fn stage_choice_items(ui: &mut egui::Ui, row: &PodControl<'_>) -> Option<(u32, PodxtInput)> {
    let mut selected = row.bits;
    let mut input = PodxtInput::Other;
    for (bits, text) in &row.choices {
        let item = ui.selectable_value(&mut selected, Some(*bits), text.as_ref());
        if item.changed() {
            input = diagnostics::click_input(&item).unwrap_or(PodxtInput::Other);
        }
    }
    selected
        .filter(|&bits| Some(bits) != row.bits)
        .map(|bits| (bits, input))
}

struct Tile<'a> {
    block: Block,
    model: Option<&'a str>,
    placement: Option<&'a str>,
    selected: bool,
    on: bool,
    image: Option<&'a assets::UiImage>,
}

struct TileResponse {
    select: egui::Response,
    toggle: Option<PodxtInput>,
    reorder: Option<PodxtInput>,
}

impl Tile<'_> {
    fn show(&self, ui: &mut egui::Ui, rect: Rect, can_toggle: bool, movable: bool) -> TileResponse {
        let id = ui.make_persistent_id(("signal-chain", self.block.name()));
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                self.selected,
                self.block.name(),
            )
        });
        let lamp = rect.left_top() + egui::vec2(11.0, 15.0);
        let lamp_clicked = if can_toggle {
            let switch = ui
                .interact(
                    Rect::from_center_size(lamp, egui::vec2(22.0, 30.0)),
                    id.with("bypass"),
                    Sense::click(),
                )
                .on_hover_text(if self.on {
                    "Bypass block"
                } else {
                    "Enable block"
                });
            switch.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    true,
                    self.on,
                    format!("{} enabled", self.block.name()),
                )
            });
            diagnostics::click_input(&switch)
        } else {
            None
        };
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let accent = self.block.color();
        let fill = if self.selected || response.hovered() {
            theme::RAISED
        } else {
            theme::PANEL
        };
        let outline = if self.selected || response.has_focus() {
            theme::AMBER
        } else {
            theme::LINE
        };
        painter.rect(
            rect,
            theme::RADIUS_PANEL,
            fill,
            egui::Stroke::new(if self.selected { 2.0_f32 } else { 1.0_f32 }, outline),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [
                rect.left_top() + egui::vec2(7.0, 3.0),
                rect.right_top() + egui::vec2(-7.0, 3.0),
            ],
            egui::Stroke::new(2.0_f32, accent),
        );
        controls::paint_led(&painter, lamp, self.on, true);
        painter.text(
            lamp + egui::vec2(11.0, 0.0),
            egui::Align2::LEFT_CENTER,
            self.block.name(),
            egui::FontId::proportional(theme::COMPACT),
            theme::TEXT,
        );
        let artwork = Rect::from_min_max(
            rect.left_top() + egui::vec2(5.0, 29.0),
            rect.right_bottom() - egui::vec2(5.0, 24.0),
        );
        if let Some(art) = self.image.filter(|image| !image.missing) {
            assets::paint_tinted(
                ui,
                art,
                artwork,
                if self.on {
                    Color32::WHITE
                } else {
                    Color32::from_gray(145)
                },
            );
        } else {
            glyph(
                &painter,
                artwork,
                self.block,
                if self.on {
                    accent
                } else {
                    accent.gamma_multiply(0.57)
                },
            );
        }
        let route_width = if self.placement.is_some() { 31.0 } else { 0.0 };
        let caption_area = Rect::from_min_max(
            rect.left_bottom() + egui::vec2(5.0, -23.0),
            rect.right_bottom() - egui::vec2(5.0 + route_width, 4.0),
        );
        if let Some(model) = self.model {
            let mut job = egui::text::LayoutJob::single_section(
                model.to_owned(),
                egui::TextFormat {
                    font_id: egui::FontId::proportional(theme::KNOB_LABEL),
                    color: theme::MUTED,
                    ..Default::default()
                },
            );
            job.wrap.max_width = caption_area.width();
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let galley = painter.layout_job(job);
            let start = caption_area.center() - galley.size() / 2.0;
            painter.galley(start, galley, theme::MUTED);
        }
        let mut reorder = None;
        if let Some(placement) = self.placement {
            let badge = Rect::from_min_max(
                rect.right_bottom() - egui::vec2(35.0, 24.0),
                rect.right_bottom() - egui::vec2(4.0, 4.0),
            );
            if movable {
                let label = if placement == "Pre" {
                    "Move after the amp"
                } else {
                    "Move before the amp"
                };
                let route = ui
                    .interact(badge, id.with("placement"), Sense::click())
                    .on_hover_text(label);
                route.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                painter.rect_filled(
                    badge,
                    theme::RADIUS_CONTROL,
                    if route.hovered() || route.has_focus() {
                        theme::LINE
                    } else {
                        theme::BAR
                    },
                );
                reorder = diagnostics::click_input(&route);
            }
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                placement,
                egui::FontId::proportional(theme::KNOB_LABEL),
                if movable { accent } else { theme::MUTED },
            );
        }
        TileResponse {
            select: response.on_hover_text(self.model.unwrap_or(self.block.name())),
            toggle: lamp_clicked,
            reorder,
        }
    }
}

fn glyph(painter: &egui::Painter, bounds: Rect, block: Block, color: Color32) {
    let center = bounds.center();
    let size = egui::vec2(bounds.width().min(56.0), 27.0);
    let plate = Rect::from_center_size(center, size);
    let stroke = egui::Stroke::new(1.5_f32, color);
    painter.rect_stroke(
        plate,
        theme::RADIUS_CONTROL,
        stroke,
        egui::StrokeKind::Inside,
    );
    match block {
        Block::Gate => {
            painter.add(egui::Shape::line(
                vec![
                    center + egui::vec2(-16.0, 5.0),
                    center + egui::vec2(-16.0, -6.0),
                    center + egui::vec2(-6.0, -6.0),
                    center + egui::vec2(6.0, 5.0),
                    center + egui::vec2(16.0, 5.0),
                ],
                stroke,
            ));
        }
        Block::Eq => {
            for (x, height) in [(-15.0, 8.0), (-5.0, 13.0), (5.0, 10.0), (15.0, 16.0)] {
                painter.line_segment(
                    [
                        center + egui::vec2(x, 8.0),
                        center + egui::vec2(x, 8.0 - height),
                    ],
                    stroke,
                );
            }
        }
        Block::Comp => {
            for x in [-9.0, 9.0] {
                painter.circle_stroke(center + egui::vec2(x, 0.0), 6.0, stroke);
            }
        }
        Block::Amp => {
            for y in [-5.0, 0.0, 5.0] {
                painter.hline(center.x - 16.0..=center.x + 5.0, center.y + y, stroke);
            }
            painter.circle_filled(center + egui::vec2(12.0, 0.0), 2.5, color);
        }
        _ => {
            painter.line_segment(
                [
                    center + egui::vec2(-12.0, 5.0),
                    center + egui::vec2(12.0, -5.0),
                ],
                stroke,
            );
        }
    }
}

fn eq_drag_bits(row: &PodControl<'_>, value: f64) -> Option<u32> {
    let [min, max] = row.display_range()?;
    row.bits_from_display(value.clamp(min, max))
}

fn eq_graph(
    ui: &mut egui::Ui,
    bands: [Option<(f64, f64)>; 4],
    enabled: bool,
    drag: &mut Option<usize>,
) -> Option<(usize, f64, f64)> {
    let sense = if enabled {
        Sense::drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 110.0), sense);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_CONTROL, theme::BAR);
    let plot = rect.shrink2(egui::vec2(18.0, 14.0));
    let span = (18_000.0_f64 / 30.0).ln();
    let hz = |freq: f64| plot.left() + ((freq / 30.0).ln() / span) as f32 * plot.width();
    let db = |gain: f64| plot.center().y - (gain as f32 / 40.0) * plot.height();
    painter.hline(
        plot.x_range(),
        plot.center().y,
        egui::Stroke::new(1.0_f32, theme::HD),
    );
    for (frequency, caption) in [(100.0, "100 Hz"), (1000.0, "1 kHz"), (10000.0, "10 kHz")] {
        let x = hz(frequency);
        painter.vline(x, plot.y_range(), egui::Stroke::new(1.0_f32, theme::LINE));
        painter.text(
            egui::pos2(x + 3.0, plot.bottom()),
            egui::Align2::LEFT_BOTTOM,
            caption,
            egui::FontId::proportional(theme::KNOB_LABEL),
            theme::MUTED,
        );
    }
    let positions = bands.map(|band| band.map(|(f, g)| egui::pos2(hz(f), db(g))));
    let mut points: Vec<_> = positions.into_iter().flatten().collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points.clone(),
            egui::Stroke::new(1.5_f32, theme::AMBER),
        ));
    }
    for point in points {
        painter.circle_filled(point, 4.0, theme::AMBER);
    }
    if !enabled || response.drag_stopped() {
        *drag = None;
    }
    if response.drag_started()
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        *drag = positions
            .iter()
            .enumerate()
            .filter_map(|(band, point)| Some((band, point.as_ref()?.distance_sq(origin))))
            .filter(|(_, distance)| *distance < 25.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(band, _)| band);
    }
    if response.dragged()
        && let Some(band) = *drag
        && let Some(pointer) = response.interact_pointer_pos()
        && response.drag_delta() != egui::Vec2::ZERO
    {
        let x = f64::from((pointer.x - plot.left()) / plot.width());
        let y = f64::from((plot.center().y - pointer.y) / plot.height());
        return Some((band, 30.0 * (x * span).exp(), 40.0 * y));
    }
    None
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod compact_tone_controls_tests;
