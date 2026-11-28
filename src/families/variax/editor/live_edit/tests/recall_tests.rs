use super::*;
use crate::editor::Workbench;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use std::time::SystemTime;
use variax_workbench::bundle::BundleFile;

use super::super::super::{
    LibraryOrigin, procedure_device::tests::RecallWireDevice, refresh::tests::verified_tab,
};

#[derive(Clone, Copy)]
enum Evidence {
    Continuous,
    HistoricalLibrary,
    HandoffGap,
    ChangedStartingBuffer,
}

#[test]
fn pointer_and_keyboard_recall_saved_models_with_the_same_checked_wire_sequence() {
    for input in [WidgetInput::Pointer, WidgetInput::Keyboard] {
        assert_selection(input, Evidence::Continuous, None);
    }
}

#[test]
fn saved_selection_falls_back_locally_when_attachment_slot_or_continuity_is_unproven() {
    for (evidence, reason) in [
        (Evidence::HistoricalLibrary, "stale_proof"),
        (Evidence::HandoffGap, "listener_gap"),
        (Evidence::ChangedStartingBuffer, "stale_proof"),
    ] {
        assert_selection(WidgetInput::Pointer, evidence, Some(reason));
    }
}

fn assert_selection(input: WidgetInput, evidence: Evidence, fallback: Option<&str>) {
    let (ctx, mut app) = app();
    let capture = diagnostics::TestCapture::open();
    let _scope = capture.activate();
    let start = fake_image("Starting position");
    let target = fake_image("Destination");
    let changed = fake_image("Different active program");
    let wire = match evidence {
        // Custom 1 slots run in reverse program order. Position 3 is program 2.
        Evidence::Continuous => RecallWireDevice::new(Some(&start), Some((&target, 2)), false),
        Evidence::HistoricalLibrary => RecallWireDevice::new(None, None, false),
        Evidence::HandoffGap => RecallWireDevice::new(None, None, true),
        Evidence::ChangedStartingBuffer => RecallWireDevice::new(Some(&changed), None, false),
    };
    let wire = Arc::new(wire);
    let tab = verified_tab();
    let editor = app.variax_mut();
    editor.observe_device(Some(&tab));
    editor
        .adopt_startup_library(
            BundleFile::new_default_bundle().unwrap(),
            LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, tab.device.key),
        )
        .unwrap();
    let document = editor.document.as_ref().unwrap();
    let models: Vec<_> = [1, 2]
        .into_iter()
        .map(|slot| {
            (
                0,
                slot,
                document.banks().unwrap()[0].presets()[slot].clone(),
            )
        })
        .collect();
    editor.live_edit.remember_stored_images(
        [(1, start), (2, target)]
            .into_iter()
            .map(|(slot, image)| (Preset::new(0, slot).unwrap(), Box::new(image)))
            .collect(),
        &models,
    );
    editor.change(|preset| preset.rename("Keep local edits").map(|_| ()));
    let before = editor.document.as_ref().unwrap().as_bytes().to_vec();
    editor.live_edit.device = Some(wire.clone());
    editor.live_edit.fake_unlocked = true;
    editor.live_edit.enabled = true;
    editor.follow.listen_for_test_slot::<1>(&ctx);
    editor.observe_follow(&ctx);
    editor.advance_follow(&ctx);
    editor.advance_edit_buffer(Instant::now() + DEBOUNCE);
    assert_eq!(editor.document.as_ref().unwrap().selection(), Some((0, 1)));
    assert!(!editor.live_edit.busy());
    assert!(editor.live_edit.queued.is_none());
    if matches!(evidence, Evidence::HistoricalLibrary) {
        editor.library_origin = Some(LibraryOrigin::Download(SystemTime::UNIX_EPOCH));
    }

    let frame = |app: &mut Workbench, events| {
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
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let destination = app.variax().bank_slots[&2];
    match input {
        WidgetInput::Pointer => {
            let pos = destination.center();
            for pressed in [true, false] {
                frame(
                    &mut app,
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
        WidgetInput::Keyboard => {
            let tap = |app: &mut Workbench, key| {
                for pressed in [true, false] {
                    frame(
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
            };
            for _ in 0..80 {
                if ctx
                    .memory(|memory| memory.focused())
                    .and_then(|id| ctx.read_response(id))
                    .is_some_and(|response| response.rect == destination)
                {
                    break;
                }
                tap(&mut app, Key::Tab);
            }
            tap(&mut app, Key::Enter);
        }
        WidgetInput::Other => unreachable!(),
    }
    let editor = app.variax_mut();
    complete(editor, Instant::now());
    editor.advance_follow(&ctx);
    let document = editor.document.as_ref().unwrap();
    assert_eq!(document.selection(), Some((0, 2)));
    assert_eq!(document.as_bytes(), before);
    assert!(document.slot_is_dirty(0, 0));
    assert!(editor.error.is_none(), "{:?}", editor.error);
    assert!(editor.live_edit.enabled());
    wire.assert_complete(usize::from(!matches!(
        evidence,
        Evidence::HistoricalLibrary
    )));

    let (_, rows) = capture.finish();
    let selection = rows
        .iter()
        .find(|row| row["action"]["id"] == "selection")
        .expect("normal editor selection event");
    assert_eq!(
        selection["action"]["input"],
        serde_json::to_value(input).unwrap()
    );
    assert_eq!(selection["disposition"], "applied");
    let operation = &selection["operation"];
    let sent: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["observation"]["stage"] == "Send" && row["observation"]["outcome"] == "Sent"
        })
        .collect();
    assert!(sent.iter().all(|row| &row["operation"] == operation));
    match evidence {
        // 35 spans and four bridge/session requests per image plus one program change.
        Evidence::Continuous => assert_eq!(sent.len(), 79),
        Evidence::ChangedStartingBuffer => assert_eq!(sent.len(), 39),
        _ => assert!(sent.is_empty()),
    }
    if let Some(reason) = fallback {
        assert!(editor.status.starts_with("Selected locally."));
        assert!(rows.iter().any(|row| &row["operation"] == operation
            && row["action"]["id"] == "saved_recall_local"
            && row["action"]["reason"] == reason
            && row["disposition"] == "blocked"));
    } else {
        assert_eq!(editor.status, "Saved guitar model recalled and verified.");
        assert_eq!(
            sent.iter()
                .filter(|row| row["observation"]["request"] == "VariaxPresetSwitch")
                .count(),
            1,
        );
        assert!(rows.iter().any(|row| &row["operation"] == operation
            && row["action"]["command"] == "recall_device_model"
            && row["disposition"] == "applied"));
    }
}
