use super::*;
use egui::{Event, Key, Modifiers};
use pod_preset::{PodMetadata, UnknownPodDefaults};

const VIEWPORTS: [[f32; 2]; 3] = [[1301.0, 974.0], [1120.0, 760.0], [960.0, 680.0]];

struct StageGui {
    ctx: egui::Context,
    app: Workbench,
    screen: Rect,
    output: egui::FullOutput,
}

impl StageGui {
    fn new(size: [f32; 2], tones: Vec<PodTone>) -> Self {
        let bundle =
            pod_preset::pod_bundle_from_tones(false, &[("Stage controls", tones)]).unwrap();
        Self::from_bytes(size, bundle.as_bytes().to_vec())
    }

    fn from_bytes(size: [f32; 2], bytes: Vec<u8>) -> Self {
        let ctx = egui::Context::default();
        let mut app = Workbench::new(
            &ctx,
            EditorDefaults {
                artwork: PathBuf::new(),
                preferences: None,
                startup_panel: None,
            },
        );
        app.theme_polled = Instant::now();
        app.detection = None;
        app.new_tab(&super::super::FAMILY);
        let editor = app.podxt_mut();
        editor.table_view_in_test = true;
        editor.open_stage_document(bytes);
        let mut gui = Self {
            ctx,
            app,
            screen: Rect::from_min_size(Pos2::ZERO, size.into()),
            output: egui::FullOutput::default(),
        };
        gui.frame(vec![]);
        gui.frame(vec![]);
        gui
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.output = self.ctx.run(
            egui::RawInput {
                screen_rect: Some(self.screen),
                events,
                ..Default::default()
            },
            |ctx| self.app.render(ctx),
        );
    }

    fn label(&self, text: &str) -> Option<Rect> {
        label_rect(&self.output, text)
    }

    fn key(&mut self, key: Key) {
        let mut release = key_event(key);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        self.frame(vec![key_event(key), release]);
    }

    fn click(&mut self, label: &str) {
        self.frame(vec![]);
        let pos = self
            .label(label)
            .unwrap_or_else(|| panic!("missing visible label {label:?}"))
            .center();
        self.frame(vec![Event::PointerMoved(pos), pointer(pos, true)]);
        self.frame(vec![pointer(pos, false)]);
        self.frame(vec![]);
    }

    fn scroll_to_header(&mut self) {
        self.frame(vec![
            Event::PointerMoved(egui::pos2(self.screen.right() - 35.0, 380.0)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 1000.0),
                modifiers: Modifiers::NONE,
            },
        ]);
        for _ in 0..14 {
            self.frame(vec![]);
        }
    }

    fn focus(&mut self, label: &str) {
        for _ in 0..80 {
            self.frame(vec![]);
            if let Some(pos) = self.label(label).map(|label| label.center())
                && let Some(id) = self.ctx.memory(|memory| memory.focused())
                && self.ctx.read_response(id).is_some_and(|response| {
                    response.rect.contains(pos)
                        && response.sense.senses_click()
                        && Some(response.layer_id) == self.ctx.layer_id_at(pos)
                })
            {
                return;
            }
            self.key(Key::Tab);
        }
        panic!("could not reach {label:?} by Tab");
    }

    fn tone(&self, index: usize) -> &PodTone {
        self.app.podxt().pod_library.tone(index).unwrap()
    }

    fn bits(&self, index: usize, key: &str) -> Option<u32> {
        get(&self.tone(index).table_controls(0), key).unwrap().bits
    }
}

fn key_event(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn label_rect(output: &egui::FullOutput, text: &str) -> Option<Rect> {
    fn visit(shape: &egui::Shape, clip: Rect, text: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                let bounds = shape.galley.rect.translate(shape.pos.to_vec2());
                clip.contains_rect(bounds).then_some(bounds)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| visit(shape, clip, text)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|shape| visit(&shape.shape, shape.clip_rect, text))
}

fn linked_tone(name: &str) -> PodTone {
    let mut tone = PodTone::new_podxt_tone(name).unwrap();
    tone.set_table_parameter("VARIAX_FAMILY", 0).unwrap();
    tone.set_table_parameter("VARIAX_FAMILY_0_MODEL", 0)
        .unwrap();
    tone
}

#[test]
fn compact_tone_controls_are_visible_and_keyboard_reachable_at_three_sizes() {
    for size in VIEWPORTS {
        let mut gui = StageGui::new(size, vec![linked_tone("Compact tone")]);
        let title = gui.label("Compact tone").unwrap();
        let metadata = gui.label("Tone metadata").expect("file header metadata");
        let controls = ["Tempo", "Pedal assignment", "Tweak", "Variax family"].map(|label| {
            gui.label(label)
                .unwrap_or_else(|| panic!("{size:?}: {label}"))
        });
        assert!((title.center().y - metadata.center().y).abs() <= theme::TARGET);
        assert!(metadata.left() >= title.right());
        assert!(
            controls
                .iter()
                .all(|label| (label.top() - controls[0].top()).abs() <= 1.0)
        );
        let footer = egui::containers::panel::PanelState::load(&gui.ctx, egui::Id::new("status"))
            .unwrap()
            .rect;
        let tap = gui.label("Tap").unwrap();
        let linked = gui.label("(no Variax)").unwrap();
        for rect in controls.into_iter().chain([title, metadata, tap, linked]) {
            assert!(gui.screen.contains_rect(rect), "{size:?}: {rect:?}");
            assert!(
                rect.bottom() <= footer.top(),
                "{size:?}: {rect:?} and {footer:?}"
            );
        }
        assert!(title.bottom() <= controls[0].top(), "{size:?}");
        assert!(tap.right() <= controls[1].left(), "{size:?}");
        assert!(
            !linked.intersects(controls[3]),
            "{size:?}: {linked:?} and {:?}",
            controls[3]
        );
        assert!(gui.label("Load Amp Defaults").is_none());
        assert!(gui.label("Model packs").is_none());
        assert!(gui.label("Song").is_none());

        gui.focus("Tap");
        gui.key(Key::Enter);
        assert!(
            gui.app.podxt().stage.tap.is_some(),
            "{size:?}: {:?}",
            gui.output.platform_output.events
        );
        assert!(!gui.app.podxt().pod_dirty());
        gui.focus("1-Wah  2-Vol");
        gui.key(Key::Enter);
        gui.frame(vec![]);
        assert!(gui.label("1-Tweak  2-Vol").is_some(), "{size:?}");
        gui.key(Key::Escape);
        gui.focus("Tone metadata");
        gui.key(Key::Enter);
        for _ in 0..16 {
            gui.frame(vec![]);
        }
        assert!(gui.label("Song").is_some(), "{size:?}");
        gui.focus("Tone metadata");
        gui.key(Key::Enter);
        for _ in 0..16 {
            gui.frame(vec![]);
        }
        assert!(gui.label("Tap").is_some(), "{size:?}");
    }
}

#[test]
fn guitar_xt_stage_uses_the_selected_file_targets_panel_visibility() {
    use line6_devices::family::podxt::profile::SharcProduct;

    let mut bytes = linked_tone("Guitar XT layout").into_bytes();
    let target = bytes.windows(4).position(|bytes| bytes == b"PINF").unwrap() + 12;
    let mut gui = StageGui::from_bytes(VIEWPORTS[0], bytes.clone());
    gui.click("(no Variax)");
    gui.click("Variax 300/500/700");
    assert!(gui.label("Variax family").is_some());
    assert!(gui.label("Model").is_some());
    assert!(gui.label("Tone").is_some());

    // Reopen a synthetic single tone each time. Non-Live targets must hide
    // the panel even with stored link fields and a remembered Live panel.
    for (product, linked) in [
        (SharcProduct::Podxt, false),
        (SharcProduct::PodxtPro, false),
        (SharcProduct::PodxtLive, true),
    ] {
        bytes[target..target + 4].copy_from_slice(&product.file_id().to_be_bytes());
        gui.app.podxt_mut().open_stage_document(bytes.clone());
        gui.frame(vec![]);
        gui.frame(vec![]);
        for label in ["Tap", "Pedal assignment", "Tweak"] {
            assert!(gui.label(label).is_some(), "{product:?}: {label}");
        }
        for label in ["Variax family", "Variax 300/500/700", "Model"] {
            assert_eq!(gui.label(label).is_some(), linked, "{product:?}: {label}");
        }
        assert_eq!(
            gui.label("FX Loop").is_some(),
            product == SharcProduct::PodxtPro
        );
        if product != SharcProduct::PodxtLive {
            assert_eq!(&gui.tone(0).as_bytes()[8..bytes.len()], &bytes[8..]);
        }
        assert_eq!(
            gui.tone(0).creator_metadata().unwrap(),
            (Some("Line 6 Edit".into()), Some("3.06.00".into()))
        );
        assert!(!gui.app.podxt().pod_dirty());
    }
}

#[test]
fn pro_fx_loop_toggles_in_the_chain_and_supports_undo() {
    use line6_devices::family::podxt::profile::SharcProduct;

    let mut bytes = linked_tone("Pro FX Loop").into_bytes();
    let target = bytes.windows(4).position(|bytes| bytes == b"PINF").unwrap() + 12;
    bytes[target..target + 4].copy_from_slice(&SharcProduct::PodxtPro.file_id().to_be_bytes());
    for size in VIEWPORTS {
        let mut gui = StageGui::from_bytes(size, bytes.clone());
        let loop_button = gui
            .label("FX Loop")
            .expect("Pro FX Loop in the signal chain");
        let reverb = gui.label("Reverb").unwrap();
        assert!(loop_button.left() > reverb.left(), "{size:?}");
        assert!(gui.screen.contains_rect(loop_button));
        assert!(
            gui.app.podxt().stage.art[podxt_art::PRO_FX_LOOP_KEY]
                .texture
                .is_some()
        );
        gui.click("FX Loop");
        assert_eq!(gui.bits(0, "FXLOOP_ENABLE"), Some(1));
        gui.click("FX Loop");
        assert_eq!(gui.bits(0, "FXLOOP_ENABLE"), Some(0));
        gui.app.podxt_mut().table_history(false);
        assert_eq!(gui.bits(0, "FXLOOP_ENABLE"), Some(1));
    }
}

#[test]
fn new_tone_opens_legacy_variax_panel_without_controlling_a_model() {
    let mut gui = StageGui::new(VIEWPORTS[0], vec![linked_tone("Previous")]);
    assert_eq!(gui.app.podxt().stage.variax_panel, VariaxPanel::None);
    let tone = PodTone::new_podxt_tone("Default Tone").unwrap();
    let log = diagnostics::CommandLog::begin(&gui.ctx, PodxtAction::NewTone);
    gui.app
        .podxt_mut()
        .open_created_document(tone.into_bytes(), log);
    gui.frame(vec![]);
    gui.frame(vec![]);
    assert_eq!(gui.app.podxt().stage.variax_panel, VariaxPanel::Electric);
    assert!(gui.label("Variax 300/500/700").is_some());
    assert!(gui.label("Model").is_some());
    assert!(gui.label("(Don't Control)").is_some());
    let payload = gui.tone(0).to_podxt_payload().unwrap();
    assert_eq!((payload[32 + 101], payload[32 + 120]), (0, 0));
}

#[test]
fn linked_picker_exposes_the_original_panels_without_editing_the_tone() {
    for (panel, names) in [
        (VariaxPanel::Electric, &["Model", "Tone"][..]),
        (VariaxPanel::Acoustic, &["Model", "Mic Pos", "Comp"][..]),
        (VariaxPanel::Bass, &["Model", "Blend", "Bass", "Treble"][..]),
    ] {
        let mut gui = StageGui::new(VIEWPORTS[0], vec![linked_tone("Linked controls")]);
        let original = gui.tone(0).as_bytes().to_vec();
        assert_eq!(gui.app.podxt().stage.variax_panel, VariaxPanel::None);
        gui.click("(no Variax)");
        for available in VariaxPanel::ALL {
            assert!(
                gui.label(available.label()).is_some(),
                "missing {}",
                available.label()
            );
        }
        gui.click(panel.label());
        assert_eq!(gui.app.podxt().stage.variax_panel, panel);
        for name in names {
            assert!(gui.label(name).is_some(), "{}: {name}", panel.label());
        }
        assert_eq!(gui.tone(0).as_bytes(), original);
        assert!(!gui.app.podxt().pod_dirty());
    }
}

#[test]
fn file_strip_edits_and_metadata_stay_with_selected_tone_and_undo() {
    for size in VIEWPORTS {
        let mut first = linked_tone("First");
        first.set_metadata(PodMetadata::Song, "First song").unwrap();
        let mut second = linked_tone("Second");
        second
            .set_metadata(PodMetadata::Song, "Second song")
            .unwrap();
        let mut gui = StageGui::new(size, vec![first.clone(), second.clone()]);

        let tempo = gui.label("120.0 BPM").unwrap();
        gui.click("120.0 BPM");
        gui.frame(vec![Event::Text("143.5".into())]);
        gui.key(Key::Enter);
        let bpm = gui.bits(0, "TEMPO").map(f32::from_bits);
        assert_eq!(bpm, Some(143.5), "tempo control {tempo:?}");
        gui.click("1-Wah  2-Vol");
        assert!(
            gui.label("1-Tweak  2-Vol").is_some(),
            "pedal menu did not open"
        );
        gui.click("1-Tweak  2-Vol");
        assert_eq!(gui.bits(0, "PEDAL_ASSIGN"), Some(1));

        gui.click("(no Variax)");
        gui.click("Variax 300/500/700");
        let rows = gui.tone(0).table_controls(0);
        for (key, name) in [("TWEAK_PARAM", "Tweak"), ("VARIAX_FAMILY_0_MODEL", "Model")] {
            let row = get(&rows, key).unwrap();
            let old = choice(row).unwrap();
            let (bits, new) = row
                .choices
                .iter()
                .find(|(bits, _)| Some(*bits) != row.bits)
                .unwrap();
            assert!(gui.label(name).is_some());
            gui.click(old);
            gui.click(new);
            assert_eq!(gui.bits(0, key), Some(*bits));
        }
        gui.scroll_to_header();
        gui.click("Variax 300/500/700");
        gui.click("Variax Acoustic");
        assert_eq!(gui.bits(0, "VARIAX_FAMILY"), Some(0));
        assert_eq!(gui.app.podxt().stage.variax_panel, VariaxPanel::Acoustic);
        assert_eq!(gui.tone(1).as_bytes(), second.as_bytes());

        gui.scroll_to_header();
        gui.focus("Tone metadata");
        gui.key(Key::Enter);
        for _ in 0..16 {
            gui.frame(vec![]);
        }
        assert!(
            gui.label("Song").is_some(),
            "{size:?}: metadata form did not open"
        );
        gui.click("First song");
        gui.frame(vec![
            Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("Edited song".into()),
        ]);
        assert_eq!(
            gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
            Some("Edited song")
        );

        gui.app.podxt_mut().select_pod_index(1);
        gui.scroll_to_header();
        assert!(gui.label("Second").is_some());
        assert!(gui.label("120.0 BPM").is_some());
        assert!(gui.label("1-Wah  2-Vol").is_some());
        assert_eq!(gui.tone(1).as_bytes(), second.as_bytes());
        gui.app.podxt_mut().table_history(false);
        assert_eq!(gui.tone(1).as_bytes(), second.as_bytes());

        gui.app.podxt_mut().select_pod_index(0);
        gui.app.podxt_mut().table_history(false);
        assert_eq!(
            gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
            Some("First song")
        );
        assert_eq!(gui.bits(0, "TEMPO").map(f32::from_bits), Some(143.5));
    }
}

#[test]
fn metadata_edit_survives_tone_switch_and_has_undo_history() {
    let mut first = linked_tone("First");
    first.set_metadata(PodMetadata::Song, "First song").unwrap();
    let second = linked_tone("Second");
    let mut gui = StageGui::new(VIEWPORTS[0], vec![first.clone(), second.clone()]);
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = variax_workbench::session_log::SessionLog::open_lossless_for_test(
        Some(dir.path().into()),
        variax_workbench::session_log::Severity::Trace,
    );
    diagnostics::use_log(&gui.ctx, log.clone());
    let source = dir.path().join("source.l6c");
    let original = gui
        .app
        .podxt()
        .pod_bundle
        .as_ref()
        .unwrap()
        .as_bytes()
        .to_vec();
    std::fs::write(&source, &original).unwrap();
    gui.app.podxt_mut().stage.path = Some(source.clone());
    gui.click("Tone metadata");
    for _ in 0..16 {
        gui.frame(vec![]);
    }
    gui.click("First song");
    gui.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("Edited song".into()),
    ]);
    assert_eq!(
        gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
        Some("Edited song")
    );
    assert!(gui.app.podxt().pod_dirty());
    assert_eq!(std::fs::read(&source).unwrap(), original);
    gui.frame(vec![Event::Text(" more".into())]);
    assert_eq!(
        gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
        Some("Edited song more")
    );
    gui.frame(vec![Event::Text("\0".into())]);
    assert_eq!(
        gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
        Some("Edited song more")
    );
    let row = gui.app.podxt().pod_rows[&1].center();
    gui.frame(vec![Event::PointerMoved(row), pointer(row, true)]);
    gui.frame(vec![pointer(row, false)]);
    let row = gui.app.podxt().pod_rows[&0].center();
    gui.frame(vec![Event::PointerMoved(row), pointer(row, true)]);
    gui.frame(vec![pointer(row, false)]);
    assert_eq!(
        gui.tone(0).metadata(PodMetadata::Song).unwrap().as_deref(),
        Some("Edited song more")
    );
    assert_eq!(gui.tone(1).as_bytes(), second.as_bytes());
    assert_eq!(std::fs::read(&source).unwrap(), original);
    gui.app.request_close(&gui.ctx);
    assert!(gui.app.test_pending().is_some());
    assert!(!gui.app.permit_close);
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(
        gui.app.podxt_mut().table_history(false),
        Disposition::Applied
    );
    assert_eq!(
        gui.app.podxt_mut().table_history(false),
        Disposition::Applied
    );
    assert_eq!(gui.tone(0).as_bytes(), first.as_bytes());
    drop(guard);
    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!output.contains("Edited song"));
    let rows: Vec<serde_json::Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &serde_json::Value| row["podxt_action"] == "apply_metadata")
        .collect();
    assert!(rows.iter().any(|row| row["disposition"] == "applied"));
    assert!(rows.iter().any(|row| row["disposition"] == "failed"));
}

#[test]
fn tap_does_not_reuse_a_different_tone_or_document_interval() {
    let a = linked_tone("First");
    let b = linked_tone("Second");
    let mut gui = StageGui::new(VIEWPORTS[2], vec![a.clone(), b]);
    let editor = gui.app.podxt_mut();
    editor.stage.tap = Some((
        editor.tone_control_scope(0),
        Instant::now() - std::time::Duration::from_millis(750),
    ));
    editor.select_pod_index(1);
    gui.frame(vec![]);
    gui.click("Tap");
    assert_eq!(gui.bits(1, "TEMPO").map(f32::from_bits), Some(120.0));

    let editor = gui.app.podxt_mut();
    editor.stage.tap = Some((
        editor.tone_control_scope(0),
        Instant::now() - std::time::Duration::from_millis(750),
    ));
    editor.open_stage_document(a.into_bytes());
    gui.frame(vec![]);
    gui.click("Tap");
    assert_eq!(gui.bits(0, "TEMPO").map(f32::from_bits), Some(120.0));

    let editor = gui.app.podxt_mut();
    editor.stage.tap = Some((
        editor.tone_control_scope(0),
        Instant::now() - std::time::Duration::from_millis(750),
    ));
    gui.click("Tap");
    let bpm = gui.bits(0, "TEMPO").map(f32::from_bits).unwrap();
    assert!((30.0..=80.0).contains(&bpm), "{bpm}");
    gui.app.podxt_mut().table_history(false);
    assert_eq!(gui.bits(0, "TEMPO").map(f32::from_bits), Some(120.0));
}

#[cfg(feature = "usb")]
#[test]
fn unavailable_playing_tone_shows_values_without_allowing_file_or_live_edits() {
    let playing = linked_tone("Playing tone");
    let rows = playing.table_controls(0);
    for size in VIEWPORTS {
        let mut editor = PodxtEditor::new();
        editor.table_view_in_test = true;
        editor.stage.variax_panel = VariaxPanel::Electric;
        editor.open_stage_document(linked_tone("File copy").into_bytes());
        let original = editor.pod_library.tone(0).unwrap().as_bytes().to_vec();
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut render = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        editor.stage_header(ui, CURRENT_STAGE, &playing);
                        editor.stage_tone_strip(ui, CURRENT_STAGE, playing.sharc_layout(), &rows);
                    });
                },
            )
        };
        let output = render(vec![]);
        assert!(label_rect(&output, "Playing tone").is_some());
        assert!(label_rect(&output, "Tone metadata").is_none());
        assert!(label_rect(&output, "Apply name").is_none());
        for label in ["Tap", "120.0 BPM", "1-Wah  2-Vol", "Variax 300/500/700"] {
            let pos = label_rect(&output, label)
                .unwrap_or_else(|| panic!("{label}"))
                .center();
            render(vec![Event::PointerMoved(pos), pointer(pos, true)]);
            render(vec![pointer(pos, false)]);
        }
        assert!(editor.stage.tap.is_none());
        assert!(!editor.live.has_staged_edits());
        assert_eq!(editor.pod_library.tone(0).unwrap().as_bytes(), original);
        assert!(
            get(&rows, "VARIAX_FAMILY")
                .unwrap()
                .live_control()
                .is_none()
        );
        assert!(
            linked_variax::linked_model_row(&rows, VariaxPanel::Electric.fields())
                .unwrap()
                .live_control()
                .is_none()
        );
    }
}

#[test]
fn more_tone_settings_keeps_file_pack_choices_and_amp_defaults_together() {
    let mut gui = StageGui::new(VIEWPORTS[0], vec![linked_tone("Sets")]);
    let bytes = gui.tone(0).as_bytes().to_vec();
    gui.focus("More tone settings");
    gui.key(Key::Enter);
    for _ in 0..16 {
        gui.frame(vec![]);
    }
    assert!(gui.label("Load Amp Defaults").is_some());
    gui.click("Model packs");
    gui.click("FX Junkie");
    assert_eq!(gui.app.podxt().parameter_panel.packs, 4);
    assert_eq!(gui.tone(0).as_bytes(), bytes);
}

#[test]
fn tabbing_past_tempo_preserves_existing_file_precision() {
    let mut tone = linked_tone("Tempo precision");
    let exact = 123.456_f32.to_bits();
    tone.set_table_parameter("TEMPO", exact).unwrap();
    let mut gui = StageGui::new(VIEWPORTS[2], vec![tone.clone()]);
    gui.focus("Tap");
    assert_eq!(gui.bits(0, "TEMPO"), Some(exact));
    assert_eq!(gui.tone(0).as_bytes(), tone.as_bytes());
}

#[test]
fn drive_drag_emits_values_before_release_only_for_live_streaming() {
    let tone = PodTone::new_podxt_tone("Drive drag").unwrap();
    let rows = tone.table_controls(0);
    let drive = rows
        .iter()
        .find(|row| row.parameter.key == "DRIVE")
        .unwrap();
    let [min, max] = drive.display_range().unwrap();

    for streaming in [false, true] {
        let ctx = egui::Context::default();
        let mut value = (min + max) / 2.0;
        let mut frame = |events| {
            let mut result = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let output = Knob::percent("Drive", &mut value).range(min..=max).show(ui);
                        let bits = stage_drag_value(
                            &output.response,
                            output.changed,
                            streaming,
                            value,
                            drive,
                        );
                        result = Some((
                            output.response.rect.center(),
                            output.response.dragged(),
                            bits,
                        ));
                    });
                },
            );
            result.unwrap()
        };

        let (start, _, _) = frame(vec![]);
        frame(vec![Event::PointerMoved(start), pointer(start, true)]);
        let first = start - egui::vec2(0.0, 18.0);
        let second = start - egui::vec2(0.0, 36.0);
        let (_, first_held, first_bits) = frame(vec![Event::PointerMoved(first)]);
        let (_, second_held, second_bits) = frame(vec![Event::PointerMoved(second)]);
        assert!(first_held && second_held);
        if streaming {
            assert!(first_bits.is_some());
            assert!(second_bits.is_some());
            assert_ne!(first_bits, second_bits);
        } else {
            assert_eq!((first_bits, second_bits), (None, None));
            assert!(frame(vec![pointer(second, false)]).2.is_some());
        }
    }
}

#[test]
fn podxt_artwork_is_painted_in_the_stage_and_beside_the_cab_selector() {
    let mut tone = PodTone::new_podxt_tone("Artwork").unwrap();
    for (key, id) in [
        ("AMP_MODEL", 0x0002_0014),
        ("CAB_MODEL", 0x0102_0007),
        ("STOMP_MODEL", 0x020a_000e),
        ("WAH_MODEL", 0x0206_0003),
        ("MOD_MODEL", 0x0203_0005),
        ("DELAY_MODEL", 0x0202_0007),
        ("REVERB_MODEL", 0x0204_0010),
    ] {
        tone.set_table_model(key, id, 4, false, &UnknownPodDefaults)
            .unwrap();
    }
    tone.set_table_parameter("STOMP_ENABLE", 0).unwrap();
    let original = tone.as_bytes().to_vec();
    let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
    let editor = gui.app.podxt();
    let stage = &editor.stage;

    let meshes: Vec<_> = gui
        .output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.as_ref()),
            _ => None,
        })
        .collect();
    let mesh_for = |key| {
        let id = stage.art[key].texture.as_ref().unwrap().id();
        meshes
            .iter()
            .copied()
            .find(|mesh| mesh.texture_id == id)
            .unwrap_or_else(|| panic!("{key} did not paint"))
    };
    for (block, key) in [
        (Block::Amp, "pod-farm/amp-blackface-lux.png"),
        (Block::Comp, "pod-farm/compressor.png"),
        (Block::Eq, "pod-farm/eq.png"),
        (Block::Gate, "pod-farm/gate.png"),
        (Block::Stomp, "pod-farm/stomp-bender.png"),
        (Block::Vol, "pod-farm/volume.png"),
        (Block::Wah, "pod-farm/wah-fassel.png"),
        (Block::Mod, "pod-farm/mod-analog-chorus.png"),
        (Block::Delay, "pod-farm/delay-digital-delay.png"),
        (Block::Reverb, "pod-farm/reverb-rack.png"),
    ] {
        let tile = editor.pod_buttons[block.test_id()];
        assert!(tile.contains_rect(mesh_for(key).calc_bounds()), "{key}");
    }
    let frame = mesh_for(podxt_art::FRAME_KEY);
    assert!(
        frame
            .calc_bounds()
            .contains_rect(editor.pod_buttons[Block::Vol.test_id()])
    );
    for (key, tint) in [
        ("pod-farm/volume.png", Color32::WHITE),
        ("pod-farm/stomp-bender.png", Color32::from_gray(145)),
    ] {
        assert!(
            mesh_for(key)
                .vertices
                .iter()
                .all(|vertex| vertex.color == tint)
        );
    }
    let cab = mesh_for("pod-farm/cab-1x12-blackface.png");
    let selector = gui.label("1x12 Blackface").unwrap();
    assert!(cab.calc_bounds().left() > selector.right());
    assert!(cab.calc_bounds().y_range().intersects(selector.y_range()));
    assert_eq!(gui.tone(0).as_bytes(), original);

    let cab_id = cab.texture_id;
    gui.click("1x12 Blackface");
    gui.click("No Cab");
    assert_eq!(gui.bits(0, "CAB_MODEL"), Some(0x0102_0000));
    assert!(gui.label("No Cab").is_some());
    assert!(
        !gui.output.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == cab_id)
        )
    );
}

#[test]
fn podxt_artwork_keeps_glyphs_for_missing_slots_and_unmapped_imports() {
    let tone = PodTone::new_podxt_tone("Unmapped import").unwrap();
    let mut bytes = tone.into_bytes();
    // Leave the model in the file but move it outside the stage's Gate slot.
    for (id, slot, replacement) in [
        (0x020b_0000_u32, 0x0002_0000_u32, 0x0005_00ff_u32),
        (0x0206_0000, 0x0002_0002, 0x0206_000a),
    ] {
        let minf = [id.to_be_bytes(), slot.to_be_bytes()].concat();
        let start = bytes
            .windows(minf.len())
            .position(|word| word == minf)
            .unwrap();
        let offset = if id == 0x020b_0000 { 4 } else { 0 };
        bytes[start + offset..start + offset + 4].copy_from_slice(&replacement.to_be_bytes());
    }
    let tone = PodTone::parse(bytes.clone()).unwrap();
    let gui = StageGui::new(VIEWPORTS[2], vec![tone]);
    let editor = gui.app.podxt();
    for block in [Block::Gate, Block::Wah] {
        let tile = editor.pod_buttons[block.test_id()];
        let center = tile.center() + egui::vec2(0.0, 2.5);
        assert!(
            gui.output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                if (rect.rect.center() - center).length() < 0.01
                    && rect.rect.height() == 27.0
                    && rect.stroke.width == 1.5)
            }),
            "{block:?} glyph did not paint"
        );
    }
    assert_eq!(gui.bits(0, "WAH_MODEL"), Some(0x0206_000a));
    assert!(!editor.stage.art.contains_key("pod-farm/gate.png"));
    assert!(!editor.stage.art.contains_key("pod-farm/vetta-wah.png"));
    assert_eq!(gui.tone(0).as_bytes(), bytes);
}

#[test]
fn file_widgets_log_committed_values_and_skip_cancelled_edits() {
    use serde_json::{Value, json};
    use variax_workbench::session_log::{SessionLog, Severity};

    let mut tone = linked_tone("Private tone sentinel");
    tone.set_table_parameter("AMP_ENABLE", 1).unwrap();
    tone.set_metadata(PodMetadata::Song, "Private song sentinel")
        .unwrap();
    let initial_drive = get(&tone.table_controls(0), "DRIVE").unwrap().bits.unwrap();
    let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&gui.ctx, log.clone());

    let start = gui.app.podxt().pod_buttons["stage-drive"].center();
    let finish = start - egui::vec2(0.0, 24.0);
    gui.frame(vec![Event::PointerMoved(start), pointer(start, true)]);
    gui.frame(vec![Event::PointerMoved(finish)]);
    assert_eq!(gui.bits(0, "DRIVE"), Some(initial_drive));
    gui.frame(vec![pointer(finish, false)]);
    let changed_drive = gui.bits(0, "DRIVE").unwrap();
    assert_ne!(changed_drive, initial_drive);

    gui.click("Undo");
    assert_eq!(gui.bits(0, "DRIVE"), Some(initial_drive));
    gui.click("120.0 BPM");
    gui.frame(vec![Event::Text("149.5".into())]);
    gui.key(Key::Enter);
    assert_eq!(gui.bits(0, "TEMPO"), Some(149.5_f32.to_bits()));

    gui.click("149.5 BPM");
    gui.frame(vec![Event::Text("177.1".into())]);
    gui.key(Key::Escape);
    assert_eq!(gui.bits(0, "TEMPO"), Some(149.5_f32.to_bits()));
    gui.click("1-Wah  2-Vol");
    gui.key(Key::Escape);
    assert_eq!(gui.bits(0, "PEDAL_ASSIGN"), Some(0));

    let rows = gui.tone(0).table_controls(0);
    let linked = linked_variax::linked_model_row(&rows, VariaxPanel::Electric.fields()).unwrap();
    let old = choice(linked).unwrap();
    let (model, new) = linked.choices.iter().find(|(id, _)| *id != 0).unwrap();
    gui.click("(no Variax)");
    gui.click("Variax 300/500/700");
    gui.click(old);
    gui.click(new);
    assert_eq!(gui.bits(0, "VARIAX_FAMILY_0_MODEL"), Some(*model));

    let amp = gui.app.podxt().pod_buttons["pod-block-amp"].left_top() + egui::vec2(11.0, 15.0);
    let old_amp = gui.bits(0, "AMP_ENABLE").unwrap() != 0;
    gui.frame(vec![Event::PointerMoved(amp), pointer(amp, true)]);
    gui.frame(vec![pointer(amp, false)]);
    assert_eq!(gui.bits(0, "AMP_ENABLE"), Some(u32::from(!old_amp)));
    for _ in 0..3 {
        gui.frame(vec![]);
    }

    drop(guard);
    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    for private in ["Private tone sentinel", "Private song sentinel", new] {
        assert!(!output.contains(private));
    }
    let rows: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(!rows.iter().any(|row| matches!(
        row["category"].as_str(),
        Some("transport" | "checked_release")
    )));
    let edits: Vec<_> = rows
        .iter()
        .filter(|row| row["action"]["kind"] == "podxt_edit")
        .collect();
    assert_eq!(edits.len(), 4, "{edits:#?}");
    for edit in &edits {
        assert_eq!(edit["disposition"], "applied");
        assert_eq!(edit["action"]["scope"], "file");
    }
    assert_eq!(edits[0]["podxt_control"]["id"], "drive");
    assert_eq!(
        edits[0]["action"]["gesture"],
        json!({"widget": "dial", "input": "pointer"})
    );
    for (side, bits) in [("old", initial_drive), ("new", changed_drive)] {
        let value = &edits[0]["action"][side];
        assert_eq!(value["encoding"], "float32");
        assert_eq!((value["value"].as_f64().unwrap() as f32).to_bits(), bits);
    }
    assert_eq!(edits[1]["podxt_control"]["low_cc"], 90);
    assert_eq!(
        edits[1]["action"]["gesture"],
        json!({"widget": "dial", "input": "keyboard"})
    );
    assert_eq!(edits[1]["action"]["old"]["value"], 120.0);
    assert_eq!(edits[1]["action"]["new"]["value"], 149.5);
    assert_eq!(edits[2]["podxt_file_control"], "variax_family0_model");
    assert_eq!(
        edits[2]["action"]["gesture"],
        json!({"widget": "choice", "input": "pointer"})
    );
    assert_eq!(edits[2]["action"]["old"]["value"], 0);
    assert_eq!(edits[2]["action"]["new"]["value"], *model);
    assert_eq!(edits[3]["podxt_control"]["cc"], 111);
    assert_eq!(
        edits[3]["action"]["gesture"],
        json!({"widget": "switch", "input": "pointer"})
    );
    assert_eq!(
        edits[3]["action"]["old"],
        json!({"encoding": "switch", "value": old_amp})
    );
    assert_eq!(
        edits[3]["action"]["new"],
        json!({"encoding": "switch", "value": !old_amp})
    );
}

#[test]
fn mixed_input_widget_provenance_uses_the_acting_widget() {
    use serde_json::{Value, json};
    use variax_workbench::session_log::{SessionLog, Severity};

    let mut tone = linked_tone("Provenance");
    tone.set_table_parameter("AMP_ENABLE", 1).unwrap();
    tone.set_table_model("CAB_MODEL", 0x0102_0007, 0, false, &UnknownPodDefaults)
        .unwrap();
    let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&gui.ctx, log.clone());

    gui.click("1x12 Blackface");
    let cab = gui.label("No Cab").unwrap().center();
    gui.frame(vec![Event::PointerMoved(cab), pointer(cab, true)]);
    gui.frame(vec![pointer(cab, false), key_event(Key::A)]);
    assert_eq!(gui.bits(0, "CAB_MODEL"), Some(0x0102_0000));

    let drive = gui.app.podxt().pod_buttons["stage-drive"].center();
    gui.frame(vec![Event::PointerMoved(drive), pointer(drive, true)]);
    gui.frame(vec![pointer(drive, false)]);
    gui.key(Key::Enter);
    gui.frame(vec![Event::Text("70".into())]);
    let unrelated_pointer = |pressed| Event::PointerButton {
        pos: egui::pos2(1.0, 1.0),
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    gui.frame(vec![key_event(Key::Enter), unrelated_pointer(true)]);
    assert_eq!(gui.bits(0, "DRIVE"), Some(0.7_f32.to_bits()));
    gui.frame(vec![unrelated_pointer(false)]);

    gui.click("120.0 BPM");
    gui.frame(vec![Event::Text("149.5".into())]);
    // DragValue also commits on focus loss. The outside click can end
    // editing in the same frame as Enter, and its response reports only
    // the value change and focus loss.
    let outside = egui::pos2(1220.0, 300.0);
    gui.frame(vec![Event::PointerMoved(outside), pointer(outside, true)]);
    gui.frame(vec![pointer(outside, false), key_event(Key::Enter)]);
    assert_eq!(gui.bits(0, "TEMPO"), Some(149.5_f32.to_bits()));

    drop(guard);
    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    let edits: Vec<_> = output
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["action"]["kind"] == "podxt_edit")
        .map(|row| {
            json!([
                row["podxt_control"]["id"],
                row["action"]["gesture"]["input"]
            ])
        })
        .collect();
    assert_eq!(
        edits,
        [
            json!(["cab-model", "pointer"]),
            json!(["drive", "keyboard"]),
            json!(["tempo", "other"]),
        ]
    );
}

#[test]
fn name_edits_apply_while_typing_and_survive_selection() {
    use serde_json::Value;
    use variax_workbench::session_log::{SessionLog, Severity};

    let first = linked_tone("First");
    let second = linked_tone("Second");
    let mut gui = StageGui::new(VIEWPORTS[0], vec![first.clone(), second.clone()]);
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&gui.ctx, log.clone());
    let source = dir.path().join("source.l6c");
    let original = gui
        .app
        .podxt()
        .pod_bundle
        .as_ref()
        .unwrap()
        .as_bytes()
        .to_vec();
    std::fs::write(&source, &original).unwrap();
    gui.app.podxt_mut().stage.path = Some(source.clone());

    let name = gui.app.podxt().pod_buttons["stage-name"].center();
    gui.frame(vec![Event::PointerMoved(name), pointer(name, true)]);
    gui.frame(vec![pointer(name, false)]);
    gui.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("Private".into()),
    ]);
    assert_eq!(gui.tone(0).name(), "Private");
    gui.frame(vec![Event::Text(" name".into())]);
    assert_eq!(gui.tone(0).name(), "Private name");
    gui.frame(vec![Event::Text("\0".into())]);
    assert_eq!(gui.tone(0).name(), "Private name");
    assert!(gui.app.podxt().pod_dirty());
    assert_eq!(std::fs::read(&source).unwrap(), original);

    let row = gui.app.podxt().pod_rows[&1].center();
    gui.frame(vec![Event::PointerMoved(row), pointer(row, true)]);
    gui.frame(vec![pointer(row, false)]);
    let row = gui.app.podxt().pod_rows[&0].center();
    gui.frame(vec![Event::PointerMoved(row), pointer(row, true)]);
    gui.frame(vec![pointer(row, false)]);
    assert_eq!(gui.tone(0).name(), "Private name");
    assert_eq!(gui.tone(1).as_bytes(), second.as_bytes());
    gui.app.request_close(&gui.ctx);
    assert!(gui.app.test_pending().is_some());
    assert!(!gui.app.permit_close);
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(
        gui.app.podxt_mut().table_history(false),
        Disposition::Applied
    );
    assert_eq!(
        gui.app.podxt_mut().table_history(false),
        Disposition::Applied
    );
    assert_eq!(gui.tone(0).as_bytes(), first.as_bytes());
    drop(guard);

    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!output.contains("Private name"));
    let rows: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|row: &Value| row["podxt_action"] == "apply_name")
        .collect();
    assert!(rows.iter().any(|row| row["disposition"] == "applied"));
    assert!(rows.iter().any(|row| row["disposition"] == "failed"));
    assert!(rows.iter().all(|row| row["action"]["input"] == "keyboard"));
}

#[test]
fn volume_minimum_gui_clips_typed_percentages_to_original_endpoints() {
    for (input, expected) in [("125", 1.0_f32), ("-25", 0.0_f32)] {
        let mut tone = PodTone::new_podxt_tone("Volume minimum").unwrap();
        tone.set_table_parameter("VOL_PEDAL_MIN", 0.5_f32.to_bits())
            .unwrap();
        let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
        gui.app.podxt_mut().stage.block = Block::Vol;
        gui.frame(vec![]);
        let dial = gui.app.podxt().pod_buttons["stage-volume-min"].center();
        gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
        gui.frame(vec![pointer(dial, false)]);
        gui.key(Key::Enter);
        gui.frame(vec![Event::Text(input.into())]);
        gui.key(Key::Enter);
        assert_eq!(gui.bits(0, "VOL_PEDAL_MIN"), Some(expected.to_bits()));
    }
}

#[test]
fn amp_drive_gui_clips_typed_percentages_to_original_endpoints() {
    for (input, expected) in [("125", 1.0_f32), ("-25", 0.0_f32)] {
        let mut tone = PodTone::new_podxt_tone("Amp percent").unwrap();
        tone.set_table_parameter("AMP_ENABLE", 1).unwrap();
        tone.set_table_parameter("DRIVE", 0.5_f32.to_bits())
            .unwrap();
        let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
        let dial = gui.app.podxt().pod_buttons["stage-drive"].center();
        gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
        gui.frame(vec![pointer(dial, false)]);
        gui.key(Key::Enter);
        gui.frame(vec![Event::Text(input.into())]);
        gui.key(Key::Enter);
        assert_eq!(gui.bits(0, "DRIVE"), Some(expected.to_bits()));
    }
}

#[test]
fn room_level_gui_clips_typed_percentages_to_original_endpoints() {
    for (input, expected) in [("125", 1.0_f32), ("-25", 0.0_f32)] {
        let mut tone = PodTone::new_podxt_tone("Room percent").unwrap();
        tone.set_table_parameter("AMP_ENABLE", 1).unwrap();
        tone.set_table_parameter("ROOM_LEVEL", 0.5_f32.to_bits())
            .unwrap();
        let mut gui = StageGui::new([1600.0, 1500.0], vec![tone]);
        gui.ctx.style_mut(|style| style.animation_time = 0.0);
        gui.click("A.I.R. settings");
        for _ in 0..3 {
            gui.frame(vec![]);
        }
        let dial = gui.app.podxt().pod_buttons["stage-room-level"].center();
        gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
        gui.frame(vec![pointer(dial, false)]);
        gui.frame(vec![Event::Text(input.into())]);
        gui.key(Key::Enter);
        assert_eq!(gui.bits(0, "ROOM_LEVEL"), Some(expected.to_bits()));
    }
}

#[test]
fn room_level_gui_keeps_source_nan_and_clips_infinities() {
    for (input, expected) in [
        ("NaN", f32::NAN.to_bits()),
        ("Infinity", 1.0_f32.to_bits()),
        ("-Infinity", 0.0_f32.to_bits()),
    ] {
        let mut tone = PodTone::new_podxt_tone("Room percent").unwrap();
        tone.set_table_parameter("AMP_ENABLE", 1).unwrap();
        tone.set_table_parameter("ROOM_LEVEL", 0.5_f32.to_bits())
            .unwrap();
        let mut gui = StageGui::new([1600.0, 1500.0], vec![tone]);
        gui.ctx.style_mut(|style| style.animation_time = 0.0);
        gui.click("A.I.R. settings");
        for _ in 0..3 {
            gui.frame(vec![]);
        }
        let dial = gui.app.podxt().pod_buttons["stage-room-level"].center();
        gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
        gui.frame(vec![pointer(dial, false)]);
        gui.frame(vec![Event::Text(input.into())]);
        gui.key(Key::Enter);
        assert_eq!(gui.bits(0, "ROOM_LEVEL"), Some(expected), "{input}");
    }
}

#[test]
fn effect_percent_gui_clips_typed_values_to_original_endpoints() {
    for (block, key, enabled) in [
        (Block::Stomp, "STOMP_PARAM2", "STOMP_ENABLE"),
        (Block::Mod, "MOD_PARAM2", "MOD_ENABLE"),
        (Block::Delay, "DELAY_PARAM2", "DELAY_ENABLE"),
        (Block::Reverb, "REVERB_MIX", "REVERB_ENABLE"),
    ] {
        for (input, expected) in [("125", 1.0_f32), ("-25", 0.0_f32)] {
            let mut tone = PodTone::new_podxt_tone("Effect percent").unwrap();
            tone.set_table_parameter(enabled, 1).unwrap();
            tone.set_table_parameter(key, 0.5_f32.to_bits()).unwrap();
            let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
            gui.app.podxt_mut().stage.block = block;
            gui.frame(vec![]);
            let dial = gui.app.podxt().pod_buttons["stage-fx-percent"].center();
            gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
            gui.frame(vec![pointer(dial, false)]);
            gui.key(Key::Enter);
            gui.frame(vec![Event::Text(input.into())]);
            gui.key(Key::Enter);
            assert_eq!(gui.bits(0, key), Some(expected.to_bits()), "{key} {input}");
        }
    }
}

#[test]
fn compressor_db_gui_clips_to_original_ranges() {
    for (key, button, input, expected) in [
        ("COMP_GAIN", "stage-comp-gain", "20", 1.0_f32),
        ("COMP_GAIN", "stage-comp-gain", "-5", 0.0),
        ("COMP_THRESH", "stage-comp-thresh", "5", 1.0),
        ("COMP_THRESH", "stage-comp-thresh", "-80", 0.0),
    ] {
        let mut tone = PodTone::new_podxt_tone("Compressor dB").unwrap();
        tone.set_table_parameter("COMP_ENABLE", 1).unwrap();
        tone.set_table_parameter(key, 0.5_f32.to_bits()).unwrap();
        let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
        gui.app.podxt_mut().stage.block = Block::Comp;
        gui.frame(vec![]);
        let dial = gui.app.podxt().pod_buttons[button].center();
        gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
        gui.frame(vec![pointer(dial, false)]);
        gui.key(Key::Enter);
        gui.frame(vec![Event::Text(input.into())]);
        gui.key(Key::Enter);
        assert_eq!(gui.bits(0, key), Some(expected.to_bits()), "{key} {input}");
    }
}

#[test]
fn remaining_numeric_domains_gui_clip_to_source_ranges() {
    for (block, key, enabled) in [
        (Block::Mod, "MOD_SPEED", "MOD_ENABLE"),
        (Block::Delay, "DELAY_TIME", "DELAY_ENABLE"),
        (Block::Eq, "EQ_FREQ1", "EQ_ENABLE"),
        (Block::Eq, "EQ_GAIN1", "EQ_ENABLE"),
        (Block::Wah, "WAH_POSITION", "WAH_ENABLE"),
        (Block::Vol, "VOL_PEDAL_LEVEL", "VOL_PEDAL_ENABLE"),
    ] {
        for (input, expected) in [("-1000", 0.0_f32), ("100000", 1.0_f32)] {
            let mut tone = PodTone::new_podxt_tone("Domain ranges").unwrap();
            if enabled != "VOL_PEDAL_ENABLE" {
                tone.set_table_parameter(enabled, 1).unwrap();
            }
            tone.set_table_parameter(key, 0.5_f32.to_bits()).unwrap();
            let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
            gui.app.podxt_mut().stage.block = block;
            gui.frame(vec![]);
            let button = match key {
                "EQ_FREQ1" => "stage-domain-eq-freq",
                "EQ_GAIN1" => "stage-domain-eq-gain",
                _ => "stage-domain-slice",
            };
            let dial = gui.app.podxt().pod_buttons[button].center();
            gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
            gui.frame(vec![pointer(dial, false)]);
            gui.key(Key::Enter);
            gui.frame(vec![Event::Text(input.into())]);
            gui.key(Key::Enter);
            assert_eq!(gui.bits(0, key), Some(expected.to_bits()), "{key} {input}");
        }
    }
}

#[test]
fn gui_edit_creates_missing_model_and_parameter_with_source_sentinel() {
    let mut bytes = PodTone::new_podxt_tone("Empty patch").unwrap().into_bytes();
    let patch = bytes.windows(4).position(|part| part == b"PATC").unwrap();
    let length = u32::from_be_bytes(bytes[patch - 4..patch].try_into().unwrap()) as usize;
    let removed = length - 4;
    bytes.drain(patch + 4..patch + length);
    bytes[patch - 4..patch].copy_from_slice(&4_u32.to_be_bytes());
    let root = u32::from_be_bytes(bytes[4..8].try_into().unwrap());
    bytes[4..8].copy_from_slice(&(root - removed as u32).to_be_bytes());
    let tone = PodTone::parse(bytes).unwrap();
    let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
    gui.app.podxt_mut().stage.block = Block::Amp;
    gui.frame(vec![]);
    assert_eq!(gui.bits(0, "DRIVE"), None);
    let dial = gui.app.podxt().pod_buttons["stage-drive"].center();
    gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
    gui.frame(vec![pointer(dial, false)]);
    gui.key(Key::Enter);
    gui.frame(vec![Event::Text("50".into())]);
    gui.key(Key::Enter);
    assert_eq!(gui.bits(0, "DRIVE"), Some(0.5_f32.to_bits()));
    assert_eq!(gui.bits(0, "AMP_MODEL"), Some(u32::MAX));
}

#[test]
fn offline_editor_displays_source_zero_without_writing_the_open_tone() {
    let mut bytes = PodTone::new_podxt_tone("Empty patch").unwrap().into_bytes();
    let patch = bytes.windows(4).position(|part| part == b"PATC").unwrap();
    let length = u32::from_be_bytes(bytes[patch - 4..patch].try_into().unwrap()) as usize;
    let removed = length - 4;
    bytes.drain(patch + 4..patch + length);
    bytes[patch - 4..patch].copy_from_slice(&4_u32.to_be_bytes());
    let root = u32::from_be_bytes(bytes[4..8].try_into().unwrap());
    bytes[4..8].copy_from_slice(&(root - removed as u32).to_be_bytes());
    let mut tone = PodTone::parse(bytes).unwrap();
    tone.set_table_parameter("BASS", 0.5_f32.to_bits()).unwrap();
    let original = tone.as_bytes().to_vec();
    let mut gui = StageGui::new(VIEWPORTS[0], vec![tone]);
    gui.app.podxt_mut().stage.block = Block::Amp;
    gui.frame(vec![]);
    assert!(gui.label("Not stored").is_some());
    assert_eq!(gui.bits(0, "DRIVE"), None);
    assert_eq!(gui.tone(0).as_bytes(), original);
    let dial = gui.app.podxt().pod_buttons["stage-drive"].center();
    gui.frame(vec![Event::PointerMoved(dial), pointer(dial, true)]);
    gui.frame(vec![pointer(dial, false)]);
    gui.key(Key::Enter);
    gui.frame(vec![Event::Text("50".into())]);
    gui.key(Key::Enter);
    assert_eq!(gui.bits(0, "DRIVE"), Some(0.5_f32.to_bits()));
}

#[test]
fn opening_a_single_tone_initializes_drive_without_marking_it_dirty() {
    let mut bytes = PodTone::new_podxt_tone("Empty patch").unwrap().into_bytes();
    let patch = bytes.windows(4).position(|part| part == b"PATC").unwrap();
    let length = u32::from_be_bytes(bytes[patch - 4..patch].try_into().unwrap()) as usize;
    let removed = length - 4;
    bytes.drain(patch + 4..patch + length);
    bytes[patch - 4..patch].copy_from_slice(&4_u32.to_be_bytes());
    let root = u32::from_be_bytes(bytes[4..8].try_into().unwrap());
    bytes[4..8].copy_from_slice(&(root - removed as u32).to_be_bytes());
    let mut gui = StageGui::from_bytes(VIEWPORTS[0], bytes.clone());
    gui.app.podxt_mut().stage.block = Block::Amp;
    gui.frame(vec![]);
    for key in ["DRIVE", "BASS", "MID", "TREBLE", "PRESENCE", "CHANVOL"] {
        let control = gui.tone(0).editor_control(key, 0).unwrap();
        assert_eq!(control.bits, Some(0), "{key}");
        assert!(!control.source_initialized, "{key} was not initialized");
    }
    for slot in 0x0002_0003..=0x0002_0006 {
        assert!(
            gui.tone(0).models().iter().any(|model| model.slot == slot),
            "missing effect {slot:x}"
        );
    }
    assert!(!gui.app.podxt().pod_library.is_dirty(0));
    assert_ne!(gui.tone(0).as_bytes(), bytes);
}
