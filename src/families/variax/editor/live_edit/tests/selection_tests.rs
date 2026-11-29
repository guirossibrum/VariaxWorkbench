use super::*;
use crate::editor::Workbench;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use line6_devices::{
    family::variax,
    session::{Link, Path, Quiet, Session},
};
use std::time::SystemTime;
use variax_workbench::{bundle::BundleFile, hardware_gates::VariaxPresetSelectPolicy};

use super::super::super::{LibraryOrigin, refresh::tests::verified_tab};

struct Wire {
    attempts: mpsc::Sender<Vec<u8>>,
    results: Mutex<mpsc::Receiver<Result<(), String>>>,
}

impl Link for &Wire {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.attempts.send(bytes.to_vec()).unwrap();
        self.results
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(3))
            .expect("test released send")
    }

    fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        panic!("preset selection must not read")
    }

    fn elapsed(&self) -> Duration {
        Duration::ZERO
    }

    fn pause(&mut self, _: Duration) {
        panic!("preset selection must not wait")
    }
}

impl EditBufferDevice for Wire {
    fn program(
        &self,
        _: &Attachment,
        preset: Preset,
        _: &Arc<AtomicBool>,
    ) -> Result<ProgramSend, String> {
        let mut log = Quiet;
        let mut session = Session::new(self, &VariaxPresetSelectPolicy, &mut log);
        let send = variax::select_preset(&mut session, preset);
        Ok(ProgramSend {
            send,
            release: Ok(()),
        })
    }

    fn send(
        &self,
        _: &Attachment,
        _: &PresetFile,
        _: Option<&EditBaseline>,
        _: &Arc<AtomicBool>,
    ) -> Result<Image, String> {
        panic!("clean preset must not upload an edit buffer")
    }

    fn tone(&self, _: &Attachment, _: f32, _: &Arc<AtomicBool>) -> Result<(), String> {
        panic!("clean preset must not send tone")
    }

    fn get(&self, _: &Attachment, _: &Arc<AtomicBool>) -> Result<PresetFile, String> {
        panic!("clean preset must not fetch an edit buffer")
    }
}

fn attached_library(editor: &mut VariaxEditor) {
    let tab = verified_tab();
    editor.observe_device(Some(&tab));
    editor
        .adopt_startup_library(
            BundleFile::new_default_bundle().unwrap(),
            LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, tab.device.key),
        )
        .unwrap();
    assert!(editor.has_current_guitar_library());
}

fn selected(app: &Workbench) -> (usize, usize) {
    app.variax().document.as_ref().unwrap().selection().unwrap()
}

fn frame(ctx: &egui::Context, app: &mut Workbench, events: Vec<Event>) {
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1120., 760.))),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.guitar_workspace(ui));
        },
    );
}

fn click(ctx: &egui::Context, app: &mut Workbench, slot: usize) {
    let pos = app.variax().bank_slots[&slot].center();
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

fn key(ctx: &egui::Context, app: &mut Workbench, key: Key) {
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
    }
}

fn install_wire(
    editor: &mut VariaxEditor,
) -> (mpsc::Receiver<Vec<u8>>, mpsc::Sender<Result<(), String>>) {
    let (attempts, received) = mpsc::channel();
    let (release, results) = mpsc::channel();
    editor.live_edit.device = Some(Arc::new(Wire {
        attempts,
        results: Mutex::new(results),
    }));
    (received, release)
}

#[test]
fn pointer_clicks_send_one_pc_each_in_fifo_order_and_apply_only_after_success() {
    let (ctx, mut app) = app();
    let capture = diagnostics::TestCapture::open();
    let _scope = capture.activate();
    attached_library(app.variax_mut());
    let (received, release) = install_wire(app.variax_mut());
    app.variax_mut().live_edit.fake_program_unlocked = true;
    let original = selected(&app);
    let bytes = app.variax().document.as_ref().unwrap().as_bytes().to_vec();
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);

    for slot in [2, 3, original.1] {
        click(&ctx, &mut app, slot);
        assert_eq!(selected(&app), original);
        assert!(!app.variax().live_edit.shows_operation_progress());
    }
    for (slot, success) in [(2, true), (3, false), (original.1, true)] {
        let target = Preset::new(0, u8::try_from(slot).unwrap()).unwrap();
        assert_eq!(
            received.recv_timeout(Duration::from_secs(2)).unwrap(),
            [0xc0, target.program_number()]
        );
        assert!(received.try_recv().is_err());
        let before = selected(&app);
        release
            .send(if success {
                Ok(())
            } else {
                Err("Injected send failure".into())
            })
            .unwrap();
        complete(app.variax_mut());
        assert_eq!(selected(&app), if success { (0, slot) } else { before });
        if !success {
            assert_eq!(app.variax().error.as_deref(), Some("Injected send failure"));
            assert!(app.variax().status.contains("kept its current preset"));
        }
        app.variax_mut().advance_edit_buffer();
    }
    assert!(received.try_recv().is_err());
    assert!(!app.variax().live_edit.selecting());
    assert_eq!(app.variax().document.as_ref().unwrap().as_bytes(), bytes);
    assert!(!app.variax().live_edit.enabled());

    let (_, rows) = capture.finish();
    let sends: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            row["observation"]["stage"] == "Send" && row["observation"]["outcome"] != "Started"
        })
        .collect();
    assert_eq!(sends.len(), 3);
    for ((send_index, row), success) in sends.into_iter().zip([true, false, true]) {
        assert_eq!(row["observation"]["request"], "VariaxPresetSwitch");
        assert_eq!(
            row["observation"]["outcome"],
            if success { "Sent" } else { "Failed" }
        );
        assert!(rows[send_index + 1..].iter().any(|selection| {
            selection["action"]["id"] == "selection"
                && selection["operation"] == row["operation"]
                && selection["action"]["input"] == "pointer"
                && selection["disposition"] == if success { "applied" } else { "failed" }
        }));
    }
}

#[test]
fn keyboard_activation_of_the_highlighted_preset_sends_one_pc() {
    let (ctx, mut app) = app();
    attached_library(app.variax_mut());
    let (received, release) = install_wire(app.variax_mut());
    app.variax_mut().live_edit.fake_program_unlocked = true;
    let original = selected(&app);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    let destination = app.variax().bank_slots[&original.1];
    for _ in 0..80 {
        if ctx
            .memory(|memory| memory.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| response.rect == destination)
        {
            break;
        }
        key(&ctx, &mut app, Key::Tab);
    }
    key(&ctx, &mut app, Key::Enter);
    let preset = Preset::new(0, u8::try_from(original.1).unwrap()).unwrap();
    assert_eq!(
        received.recv_timeout(Duration::from_secs(2)).unwrap(),
        [0xc0, preset.program_number()]
    );
    release.send(Ok(())).unwrap();
    complete(app.variax_mut());
    assert_eq!(selected(&app), original);
    assert!(received.try_recv().is_err());
}

#[test]
fn closed_switch_and_unsynchronized_or_historical_presets_send_no_pc() {
    let (ctx, mut app) = app();
    attached_library(app.variax_mut());
    let (received, _) = install_wire(app.variax_mut());
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 2);
    assert!(!app.variax().live_edit.busy());
    assert_eq!(selected(&app), (0, 2));

    let editor = app.variax_mut();
    editor.live_edit.fake_program_unlocked = true;
    editor.change(|preset| preset.rename("Unsynchronized"));
    assert!(editor.document.as_ref().unwrap().slot_is_unsent(0, 2));
    click(&ctx, &mut app, 2);
    assert!(!app.variax().live_edit.busy());

    app.variax_mut().library_origin = Some(LibraryOrigin::Download(SystemTime::UNIX_EPOCH));
    click(&ctx, &mut app, 3);
    assert_eq!(selected(&app), (0, 3));
    assert!(!app.variax().live_edit.busy());
    assert!(received.try_recv().is_err());
}

#[test]
fn unsynchronized_click_uploads_only_when_live_editing_is_enabled_and_permitted() {
    let (_, mut app) = app();
    let editor = app.variax_mut();
    attached_library(editor);
    let device = connect(editor, None);
    editor.live_edit.fake_program_unlocked = true;
    editor.live_edit.enabled = true;
    editor.change(|preset| preset.rename("Unsynchronized"));
    let position = editor.document.as_ref().unwrap().selection().unwrap();
    assert!(!editor.live_select_explicit(position, WidgetInput::Pointer, diagnostics::begin()));
    assert!(device.calls.lock().unwrap().is_empty());
    editor.live_edit.fake_unlocked = true;
    assert!(editor.live_select_explicit(position, WidgetInput::Pointer, diagnostics::begin()));
    complete(editor);
    assert_eq!(
        *device.calls.lock().unwrap(),
        [Call::Full("Unsynchronized".into())]
    );
}
