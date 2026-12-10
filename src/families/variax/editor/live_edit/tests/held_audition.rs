use super::*;
use crate::editor::variax_panel::{
    BODY, LibraryOrigin, WIRING,
    diagnostics::TestCapture,
    procedure_device::EditorDevice,
    refresh::tests::{verified_rig, verified_rig_with_registry_id, verified_tab_for},
};
use line6_devices::{
    device_lock::DeviceLock,
    family::variax::{RELEASE_LIBRARY_BRIDGE, VariaxRequest},
    midi::{Assembler, Event},
    session::Request as _,
};
use sha2::{Digest, Sha256};
use std::thread;
use variax_workbench::{
    bundle::BundleFile, library_preferences::LibraryPreferences, variax_preferences::settings_path,
};

const WAIT: Duration = Duration::from_secs(5);

fn isolated_runtime(test: &str) -> Option<std::path::PathBuf> {
    const CHILD: &str = "VARIAX_TEST_HELD_AUDITION_RUNTIME";
    let Some(runtime) = std::env::var_os(CHILD) else {
        let runtime = tempfile::tempdir().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{test}")])
            .env(CHILD, runtime.path())
            .env("XDG_RUNTIME_DIR", runtime.path())
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        return None;
    };
    assert_eq!(Some(runtime.clone()), std::env::var_os("XDG_RUNTIME_DIR"));
    Some(runtime.into())
}

#[test]
fn pickup_position_confirmation_auditions_one_grouped_edit_on_the_held_route() {
    use crate::editor::{
        tests::{click_prompt, prompt_frame},
        variax_panel::PICKUP2,
    };
    use variax_workbench::{
        host::ModelLibrary, variax_live_buffer::render, variax_pickups::standard_positions,
    };

    let Some(runtime) = isolated_runtime(
        "pickup_position_confirmation_auditions_one_grouped_edit_on_the_held_route",
    ) else {
        return;
    };
    let (ctx, mut app) = app();
    ctx.style_mut(|style| style.animation_time = 0.0);
    let mut detection = verified_rig();
    let tab = verified_tab_for(&mut detection);
    let parent = &tab.device.key.attachment;
    let companion = detection.variax_companion_for_test(parent);
    let attachment = Attachment::verified(&tab).unwrap();
    let editor = app.variax_mut();
    editor.observe_device(Some(&tab));
    editor.follow.use_held_fixture(true);
    editor.live_edit.device = Some(Arc::new(EditorDevice::new(Some(
        &runtime.join("editor-preferences.txt"),
    ))));
    let mut bundle = BundleFile::new_default_bundle().unwrap();
    let mut original = bundle.banks()[0].presets()[0].clone();
    let body = 0x0310_0003;
    original.select_model(BODY, body).unwrap();
    original.set_enabled(PICKUP2, true).unwrap();
    original
        .set_parameter(PICKUP2, 0x200000, 1, 3.0_f32.to_bits())
        .unwrap();
    original
        .set_parameter(PICKUP2, 0x200001, 1, 30.0_f32.to_bits())
        .unwrap();
    bundle.replace(0, 0, &original).unwrap();
    editor
        .adopt_startup_library(
            bundle,
            LibraryOrigin::AttachedDownload(
                std::time::SystemTime::UNIX_EPOCH,
                tab.device.key.clone(),
            ),
        )
        .unwrap();
    assert!(editor.has_current_guitar_library());

    let capture = TestCapture::open();
    let trace = capture.activate();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let rig = DeviceLock::acquire().unwrap();
            companion
                .serve(parent, &rig, &|| stop.load(Ordering::Acquire))
                .unwrap();
        });
        let finish = scopeguard(&stop, &companion);
        let deadline = Instant::now() + WAIT;
        while !companion.owns(parent) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        app.variax_mut().advance_follow(&ctx);
        while !app
            .variax()
            .follow
            .held(&attachment)
            .is_some_and(|held| held.ready())
        {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }

        let choices = standard_positions(body, None).unwrap();
        let models = ModelLibrary::built_in().unwrap();
        let mut previous = original.clone();
        for (label, opcode) in [("Bridge", 0x43), ("Neck", 0x3b)] {
            let start = companion.fixture_writes().len();
            app.variax_mut().open_pickup_positions(PICKUP2);
            if label == "Bridge" {
                click_prompt(&ctx, &mut app, "pickup-position-choices");
                click_prompt(&ctx, &mut app, label);
                complete(app.variax_mut());
                assert_eq!(companion.fixture_writes().len(), start);
                click_prompt(&ctx, &mut app, "confirm-pickup-position");
            } else {
                prompt_frame(&ctx, &mut app, vec![]);
                prompt_frame(&ctx, &mut app, vec![]);
                let ok = app.pending_buttons["confirm-pickup-position"];
                for _ in 0..4 {
                    if ctx
                        .memory(|memory| memory.focused())
                        .and_then(|id| ctx.read_response(id))
                        .is_some_and(|response| response.rect == ok)
                    {
                        break;
                    }
                    press_dialog_key(&ctx, &mut app, egui::Key::Tab);
                }
                assert_eq!(
                    ctx.memory(|memory| memory.focused())
                        .and_then(|id| ctx.read_response(id))
                        .map(|response| response.rect),
                    Some(ok),
                );
                press_dialog_key(&ctx, &mut app, egui::Key::Enter);
            }
            let editor = app.variax_mut();
            complete(editor);
            assert!(editor.error.is_none(), "{:?}", editor.error);
            let mut expected = previous.clone();
            choices
                .iter()
                .find(|choice| choice.label == label)
                .unwrap()
                .apply(&mut expected, PICKUP2)
                .unwrap();
            for field in [0x200000, 0x200001] {
                assert_ne!(
                    previous.parameter(PICKUP2, field),
                    expected.parameter(PICKUP2, field)
                );
            }
            let document = editor.document.as_ref().unwrap();
            assert!(document.preset().as_bytes() == expected.as_bytes());
            let mut history = document.clone();
            history.undo();
            assert!(history.preset().as_bytes() == previous.as_bytes());
            assert_eq!(history.can_undo(), label == "Neck");
            let (sent, image) = editor
                .live_edit
                .sent
                .as_ref()
                .expect("one admitted pickup audition");
            assert!(sent.preset.as_bytes() == expected.as_bytes());
            let mut rendered = render(&expected, models, false).unwrap();
            if opcode == 0x3b {
                // Differences retain the baseline's three-byte checksum word.
                let baseline = render(&previous, models, false).unwrap();
                let checksum = rendered.len() - 3;
                rendered[checksum..].copy_from_slice(&baseline[checksum..]);
            }
            assert!(image.as_ref() == &rendered);
            let mut assembler = Assembler::default();
            let events: Vec<_> = companion.fixture_writes()[start..]
                .iter()
                .flat_map(|packet| assembler.feed(packet).unwrap())
                .collect();
            assert!(matches!(events.as_slice(), [Event::Sysex(bytes)] if bytes[6] == opcode));
            previous = expected;
        }

        // Neck is already applied and is the dialog's default for Pickup 2.
        let start = companion.fixture_writes().len();
        for dismissal in [
            "confirm-pickup-position",
            "cancel-pickup-position",
            "escape",
        ] {
            app.variax_mut().open_pickup_positions(PICKUP2);
            if dismissal != "confirm-pickup-position" {
                click_prompt(&ctx, &mut app, "pickup-position-choices");
                click_prompt(&ctx, &mut app, "Bridge");
            }
            if dismissal == "escape" {
                press_dialog_key(&ctx, &mut app, egui::Key::Escape);
            } else {
                click_prompt(&ctx, &mut app, dismissal);
            }
            let editor = app.variax_mut();
            complete(editor);
            assert!(editor.pickup_position_dialog.is_none());
            assert_eq!(companion.fixture_writes().len(), start);
            let mut history = editor.document.as_ref().unwrap().clone();
            assert!(history.preset().as_bytes() == previous.as_bytes());
            history.undo();
            history.undo();
            assert!(history.preset().as_bytes() == original.as_bytes());
            assert!(!history.can_undo());
        }

        let editor = app.variax_mut();
        editor.follow.stop();
        let deadline = Instant::now() + WAIT;
        while editor.follow.busy() {
            editor.observe_follow(&ctx);
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        drop(finish);
        worker.join().unwrap();
    });
    drop(trace);
    let (_, rows) = capture.finish();
    let confirmations: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["action"]["dialog"] == "pickup_positions" && row["disposition"] == "applied"
        })
        .collect();
    assert_eq!(confirmations.len(), 2);
    let rendered: Vec<_> = rows
        .iter()
        .filter(|row| row["action"]["id"] == "rendered_send")
        .collect();
    assert_eq!(rendered.len(), 2);
    for ((confirm, send), input) in confirmations
        .into_iter()
        .zip(rendered)
        .zip(["pointer", "keyboard"])
    {
        assert_eq!(confirm["action"]["input"], input);
        assert_eq!(confirm["operation"], send["operation"]);
    }
}

fn press_dialog_key(ctx: &egui::Context, app: &mut crate::editor::Workbench, key: egui::Key) {
    for pressed in [true, false] {
        crate::editor::tests::prompt_frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
}

#[test]
fn default_live_gestures_borrow_the_companion_with_or_without_follow() {
    let Some(runtime) =
        isolated_runtime("default_live_gestures_borrow_the_companion_with_or_without_follow")
    else {
        return;
    };
    let admitted_profile = matches!(
        variax_workbench::math::PROFILE,
        "pinned-glibc-corpus-v1" | "host-std-v1"
    );
    let preferences = runtime.join("editor-preferences.txt");
    assert!(!settings_path(&preferences).exists());
    assert!(!runtime.join("variax-live-reference").exists());
    assert!(
        LibraryPreferences::new(&preferences)
            .latest_variax_library()
            .is_none()
    );
    let capture = TestCapture::open();
    let _trace = capture.activate();

    // Exercise both Follow settings from first connect, and each setting
    // again after toggling it on an already held connection.
    for follow_at_open in [true, false] {
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        let mut detection = verified_rig();
        let tab = verified_tab_for(&mut detection);
        let parent = &tab.device.key.attachment;
        let companion = detection.variax_companion_for_test(parent);
        editor.observe_device(Some(&tab));
        editor.follow.use_held_fixture(follow_at_open);
        editor.live_edit.device = Some(Arc::new(EditorDevice::new(Some(&preferences))));
        let mut bundle = BundleFile::new_default_bundle().unwrap();
        let mut preset = bundle.banks()[0].presets()[0].clone();
        preset.set_parameter(WIRING, 0x200005, 0, 1).unwrap();
        let selection_preset = preset.clone();
        preset.set_enabled(TUNING, true).unwrap();
        // The live-shift fixtures use slots 0–2. Keep the original tuning
        // flag on slots 3 and 4 so #453's selection transcript stays exact.
        for slot in 0..5 {
            let slot_preset = if slot < 3 { &preset } else { &selection_preset };
            bundle.replace(0, slot, slot_preset).unwrap();
        }
        editor
            .adopt_startup_library(
                bundle,
                LibraryOrigin::AttachedDownload(
                    std::time::SystemTime::UNIX_EPOCH,
                    tab.device.key.clone(),
                ),
            )
            .unwrap();
        let attachment = Attachment::verified(&tab).unwrap();
        if follow_at_open {
            tone(editor, 0.3);
            assert_eq!(
                editor.error.as_deref(),
                Some(super::super::super::held::RECONNECTING)
            );
            assert_eq!(editor.status, "Guitar edit kept locally.");
        }
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let rig = DeviceLock::acquire().unwrap();
                companion
                    .serve(parent, &rig, &|| stop.load(Ordering::Acquire))
                    .unwrap();
            });
            let finish = scopeguard(&stop, &companion);
            let deadline = Instant::now() + WAIT;
            while !companion.owns(parent) {
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
            editor.advance_follow(&ctx);
            while !editor
                .follow
                .held(&attachment)
                .is_some_and(|held| held.ready())
            {
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
            let setup = companion.fixture_writes();
            let mut relay_on = RELEASE_LIBRARY_BRIDGE;
            relay_on[6] = 1;
            assert_eq!(
                setup,
                [
                    line6_devices::identity::REQUEST.to_vec(),
                    relay_on.to_vec(),
                    VariaxRequest::SessionOn.bytes(),
                ]
            );

            for (visit, following) in [follow_at_open, !follow_at_open].into_iter().enumerate() {
                editor.follow.use_held_fixture(following);
                assert_eq!(editor.follow.active(), following);
                let start = companion.fixture_writes().len();
                let initial = editor.document.as_ref().unwrap().selection().unwrap();
                for edit in [change_model, change_shift, enable_tuning] {
                    edit(editor);
                    assert_eq!(
                        editor.error.as_deref(),
                        (!admitted_profile)
                            .then_some(variax_workbench::variax_live_buffer::LIVE_MATH_REQUIRED)
                    );
                }
                tone(editor, 0.5);
                assert!(editor.error.is_none(), "{:?}", editor.error);
                let destination = (initial.0, (initial.1 + 1) % 5);
                let preset = Preset::new(destination.0 as u8, destination.1 as u8).unwrap();
                let trace = diagnostics::begin();
                assert!(editor.live_select_explicit(destination, WidgetInput::Pointer, trace));
                assert_eq!(editor.document.as_ref().unwrap().selection(), Some(initial));
                complete(editor);
                assert!(editor.error.is_none(), "{:?}", editor.error);
                assert_eq!(
                    editor.document.as_ref().unwrap().selection(),
                    Some(destination)
                );
                assert!(editor.live_edit.recalled.is_some());
                change_shift(editor);
                assert_eq!(
                    editor.error.as_deref(),
                    (!admitted_profile)
                        .then_some(variax_workbench::variax_live_buffer::LIVE_MATH_REQUIRED)
                );
                let writes = companion.fixture_writes();
                let mut assembler = Assembler::default();
                let events: Vec<_> = writes[start..]
                    .iter()
                    .flat_map(|packet| assembler.feed(packet).unwrap())
                    .collect();
                let (program, rest) = events.split_at(if admitted_profile { 4 } else { 0 });
                if admitted_profile {
                    // The first visit starts without a rendered baseline. The
                    // previous visit recalls and edits the slot used on the second.
                    let model_opcode = if visit == 0 { 0x43 } else { 0x3b };
                    let opcodes: Vec<_> = program
                        .iter()
                        .map(|event| match event {
                            Event::Sysex(bytes) => bytes.get(6).copied(),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(
                        opcodes,
                        [Some(model_opcode), Some(0x3b), Some(0x3b), Some(0x43)]
                    );
                }
                let (short, recalled_edit) = rest.split_at(2);
                assert_eq!(
                    short,
                    [
                        Event::Short(vec![0xb0, 79, 63]),
                        Event::Short(vec![0xc0, preset.program_number()]),
                    ]
                );
                if admitted_profile {
                    assert!(matches!(recalled_edit, [Event::Sysex(shift)] if shift[6] == 0x3b));
                } else {
                    assert!(recalled_edit.is_empty());
                }
            }

            if admitted_profile {
                let before = editor
                    .document
                    .as_ref()
                    .unwrap()
                    .preset()
                    .as_bytes()
                    .to_vec();
                let start = companion.fixture_writes().len();
                for action in [
                    HistoryAction::Undo,
                    HistoryAction::Redo,
                    HistoryAction::RevertToOriginal,
                ] {
                    editor.history_action(action, &diagnostics::begin());
                    complete(editor);
                    assert!(editor.error.is_none(), "{:?}", editor.error);
                    let actual = editor.document.as_ref().unwrap().preset().as_bytes();
                    match action {
                        HistoryAction::Undo => assert_ne!(actual, before),
                        HistoryAction::Redo => assert_eq!(actual, before),
                        HistoryAction::RevertToOriginal => assert_eq!(actual, preset.as_bytes()),
                    }
                }
                let mut assembler = Assembler::default();
                let events: Vec<_> = companion.fixture_writes()[start..]
                    .iter()
                    .flat_map(|packet| assembler.feed(packet).unwrap())
                    .collect();
                assert_eq!(events.len(), 3);
                assert!(
                    events
                        .iter()
                        .all(|event| matches!(event, Event::Sysex(bytes) if bytes[6] == 0x3b))
                );
            }

            if admitted_profile {
                assert_selection_transcript(editor, &companion);
            }

            editor.follow.stop();
            let deadline = Instant::now() + WAIT;
            while editor.follow.busy() {
                editor.observe_follow(&ctx);
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
            assert!(companion.fixture_writes().ends_with(&[
                VariaxRequest::SessionOff.bytes(),
                RELEASE_LIBRARY_BRIDGE.to_vec(),
            ]));
            drop(finish);
            worker.join().unwrap();
        });
    }
    assert!(
        LibraryPreferences::new(&preferences)
            .latest_variax_library()
            .is_none()
    );
    let (_, rows) = capture.finish();
    let count = |event| {
        rows.iter()
            .filter(|row| row["action"]["event"] == event)
            .count()
    };
    assert_eq!(count("backup_required"), 0);
    let expected_program_sends = if admitted_profile { 26 } else { 0 };
    assert_eq!(
        count("coefficient_profile"),
        if admitted_profile { 0 } else { 16 }
    );
    assert_eq!(
        count("submitted"),
        8 + expected_program_sends + if admitted_profile { 2 } else { 0 }
    );
    assert_eq!(
        count("executing"),
        8 + expected_program_sends + if admitted_profile { 2 } else { 0 }
    );
    let rendered: Vec<_> = rows
        .iter()
        .filter(|row| row["action"]["id"] == "rendered_send")
        .collect();
    assert_eq!(rendered.len(), expected_program_sends);
    for row in rendered {
        assert_eq!(
            row["action"]["math_profile"],
            variax_workbench::math::PROFILE
        );
        assert!(rows.iter().any(|wire| {
            wire["operation"] == row["operation"]
                && wire["category"] == "transport"
                && wire["observation"]["stage"] == "Send"
        }));
    }
    assert_eq!(count("holder_busy"), 0);
    assert_eq!(count("no_holder"), 1);
    assert!(!rows.iter().any(|row| row["reason"] == "route_busy"));
    for outcome in ["verified", "yielded"] {
        assert_eq!(
            rows.iter()
                .filter(|row| {
                    row["stage"] == "variax_editor_session" && row["outcome"] == outcome
                })
                .count(),
            2
        );
    }
}

#[test]
fn variax_standalone_follow_prompts_for_both_destination_sync_states() {
    use crate::editor::tests::click_prompt;
    use crate::editor::variax_panel::GuitarPending;
    use variax_workbench::variax_live_buffer::prepare_send;

    let Some(runtime) =
        isolated_runtime("variax_standalone_follow_prompts_for_both_destination_sync_states")
    else {
        return;
    };
    let preferences = runtime.join("editor-preferences.txt");
    let capture = TestCapture::open();
    let _trace = capture.activate();
    for registry_id in [None, Some(469)] {
        let (ctx, mut app) = app();
        ctx.style_mut(|style| style.animation_time = 0.0);
        let mut detection = verified_rig_with_registry_id(registry_id);
        let tab = verified_tab_for(&mut detection);
        let parent = &tab.device.key.attachment;
        let companion = detection.variax_companion_for_test(parent);
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let rig = DeviceLock::acquire().unwrap();
                companion
                    .serve(parent, &rig, &|| stop.load(Ordering::Acquire))
                    .unwrap();
            });
            let finish = scopeguard(&stop, &companion);
            let deadline = Instant::now() + WAIT;
            while !companion.owns(parent) {
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
            let tab = verified_tab_for(&mut detection);
            let attachment = Attachment::verified(&tab).unwrap();
            let editor = app.variax_mut();
            editor.observe_device(Some(&tab));
            editor.follow.use_held_fixture(true);
            editor.live_edit.device = Some(Arc::new(EditorDevice::new(Some(&preferences))));
            editor
                .adopt_startup_library(
                    BundleFile::new_default_bundle().unwrap(),
                    LibraryOrigin::AttachedDownload(
                        std::time::SystemTime::UNIX_EPOCH,
                        tab.device.key.clone(),
                    ),
                )
                .unwrap();
            editor.advance_follow(&ctx);
            while !editor
                .follow
                .held(&attachment)
                .is_some_and(|held| held.ready())
            {
                editor.observe_follow(&ctx);
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }

            let position = (4, 2);
            for unsent in [false, true] {
                for choice in ["cancel", "discard"] {
                    let editor = app.variax_mut();
                    let library = editor.document.as_mut().unwrap();
                    library.select(0, 0).unwrap();
                    assert_eq!(library.slot_is_unsent(position.0, position.1), unsent);
                    let destination =
                        library.banks().unwrap()[position.0].presets()[position.1].clone();
                    let source = runtime.join("retained.vwm");
                    let draft = EditorDocument::from_preset(
                        PresetFile::default_legacy_model().unwrap(),
                        source.clone(),
                    );
                    editor.adopt_opened_document_with_library(draft, Some(&source), true);
                    editor
                        .document
                        .as_mut()
                        .unwrap()
                        .apply(|preset| preset.rename("Retained model"))
                        .unwrap();
                    let expected = if choice == "cancel" {
                        Some(editor.document.as_ref().unwrap().preset().clone())
                    } else {
                        unsent.then_some(destination)
                    };

                    let start = companion.fixture_writes().len();
                    editor.follow.test_program(
                        Preset::new(4, 2).unwrap(),
                        Instant::now() - Duration::from_secs(2),
                    );
                    editor.advance_follow(&ctx);
                    assert_eq!(editor.pending, Some(GuitarPending::Follow(position)));
                    assert_eq!(companion.fixture_writes().len(), start);
                    click_prompt(&ctx, &mut app, choice);
                    let editor = app.variax_mut();
                    complete(editor);
                    let current = editor.document.as_ref().unwrap();
                    if choice == "cancel" {
                        assert!(current.is_dirty());
                        assert_eq!(current.preset().name(), "Retained model");
                        assert_eq!(current.selection(), None);
                        assert_eq!(
                            editor.parked_follow_library().unwrap().selection(),
                            Some((0, 0))
                        );
                        editor.restore_parked_library();
                    } else {
                        assert_eq!(current.selection(), Some(position));
                    }

                    let mut assembler = Assembler::default();
                    let writes = companion.fixture_writes();
                    let events: Vec<_> = writes[start..]
                        .iter()
                        .flat_map(|packet| assembler.feed(packet).unwrap())
                        .collect();
                    if let Some(expected) = expected {
                        let send = prepare_send(Some(&preferences), &expected, None).unwrap();
                        let program = send.program().unwrap();
                        let mut frame = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x43, 4, 4, 4, 0, 0, 0];
                        for word in program.bytes().as_chunks::<3>().0 {
                            for byte in word.iter().rev() {
                                frame.extend([byte & 0xf, byte >> 4]);
                            }
                        }
                        frame.push(0xf7);
                        assert_eq!(events, [Event::Sysex(frame)]);
                    } else {
                        assert!(events.is_empty(), "{events:?}");
                    }
                }
                if !unsent {
                    app.variax_mut()
                        .document
                        .as_mut()
                        .unwrap()
                        .apply(|preset| preset.rename("Destination draft"))
                        .unwrap();
                }
            }

            let editor = app.variax_mut();
            let start = companion.fixture_writes().len();
            editor.follow.stop();
            while editor.follow.busy() {
                editor.observe_follow(&ctx);
                assert!(Instant::now() < deadline, "Follow did not release");
                thread::yield_now();
            }
            assert_eq!(
                &companion.fixture_writes()[start..],
                &[
                    VariaxRequest::SessionOff.bytes(),
                    RELEASE_LIBRARY_BRIDGE.to_vec(),
                ]
            );
            drop(finish);
            worker.join().unwrap();
        });
    }
    let (_, rows) = capture.finish();
    assert_eq!(
        rows.iter()
            .filter(|row| row["stage"] == "release" && row["outcome"] == "verified")
            .count(),
        2
    );
}

#[test]
fn mac_follow_retries_then_the_tab_edits_and_selects_on_the_held_route() {
    use line6_devices::session::RouteClass;

    let Some(runtime) =
        isolated_runtime("mac_follow_retries_then_the_tab_edits_and_selects_on_the_held_route")
    else {
        return;
    };
    let capture = TestCapture::open();
    let _trace = capture.activate();
    let (ctx, mut app) = app();
    let editor = app.variax_mut();
    let mut detection = verified_rig_with_registry_id(Some(511));
    let tab = verified_tab_for(&mut detection);
    let parent = &tab.device.key.attachment;
    let companion = detection.variax_companion_for_test(parent);
    companion.fixture_drop_next_follow_reply();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let rig = DeviceLock::acquire().unwrap();
            companion
                .serve(parent, &rig, &|| stop.load(Ordering::Acquire))
                .unwrap();
        });
        let finish = scopeguard(&stop, &companion);
        let deadline = Instant::now() + WAIT;
        while !companion.owns(parent) {
            assert!(
                Instant::now() < deadline,
                "fake Mac companion did not start"
            );
            thread::yield_now();
        }
        // A Mac tab receives the companion only after its checked listener
        // owns the relay. Publish the verified tab again at that boundary.
        let tab = verified_tab_for(&mut detection);
        assert_eq!(&tab.device.key.attachment, parent);
        assert!(tab.device.variax_companion.is_some());
        editor.observe_device(Some(&tab));
        editor.follow.use_held_fixture(true);
        editor.live_edit.device = Some(Arc::new(EditorDevice::new(Some(
            &runtime.join("editor-preferences.txt"),
        ))));
        let mut bundle = BundleFile::new_default_bundle().unwrap();
        let mut preset = bundle.banks()[0].presets()[0].clone();
        preset.set_parameter(WIRING, 0x200005, 0, 1).unwrap();
        for slot in 0..=1 {
            bundle.replace(0, slot, &preset).unwrap();
        }
        editor
            .adopt_startup_library(
                bundle,
                LibraryOrigin::AttachedDownload(
                    std::time::SystemTime::UNIX_EPOCH,
                    tab.device.key.clone(),
                ),
            )
            .unwrap();
        let attachment = Attachment::verified(&tab).unwrap();
        assert_eq!(attachment.route_class(), RouteClass::MacVariaxViaPodxtUsb);
        tone(editor, 0.3);
        assert_eq!(editor.status, "Guitar edit kept locally.");
        assert!(companion.fixture_writes().is_empty());
        editor.advance_follow(&ctx);
        while !editor
            .follow
            .held(&attachment)
            .is_some_and(|held| held.ready())
        {
            editor.observe_follow(&ctx);
            assert!(
                Instant::now() < deadline,
                "Mac Follow did not verify; writes: {:?}",
                companion.fixture_writes()
            );
            thread::yield_now();
        }
        assert!(editor.follow.active());

        tone(editor, 0.5);
        assert!(editor.error.is_none(), "{:?}", editor.error);
        let initial = editor.document.as_ref().unwrap().selection();
        assert_eq!(
            editor.select_library_position(
                initial,
                Some((0, 1)),
                Some(WidgetInput::Pointer),
                "",
                true,
                &diagnostics::begin()
            ),
            Disposition::Queued,
        );
        assert_eq!(editor.document.as_ref().unwrap().selection(), initial);
        complete(editor);
        assert_eq!(editor.status, "Guitar preset selected.");
        assert_eq!(editor.document.as_ref().unwrap().selection(), Some((0, 1)));
        assert!(editor.error.is_none(), "{:?}", editor.error);

        let identity = line6_devices::identity::REQUEST.to_vec();
        let mut relay_on = RELEASE_LIBRARY_BRIDGE;
        relay_on[6] = 1;
        assert_eq!(
            companion.fixture_writes(),
            [
                identity.clone(),
                identity,
                relay_on.to_vec(),
                VariaxRequest::SessionOn.bytes(),
                vec![0xb0, 79, 63],
                vec![0xc0, Preset::new(0, 1).unwrap().program_number()],
            ]
        );
        assert!(
            editor
                .follow
                .held(&attachment)
                .is_some_and(|held| held.ready())
        );

        editor.follow.stop();
        while editor.follow.busy() {
            editor.observe_follow(&ctx);
            assert!(Instant::now() < deadline, "Mac Follow did not stop");
            thread::yield_now();
        }
        assert!(companion.fixture_writes().ends_with(&[
            VariaxRequest::SessionOff.bytes(),
            RELEASE_LIBRARY_BRIDGE.to_vec(),
        ]));
        drop(finish);
        worker.join().unwrap();
    });

    let (_, rows) = capture.finish();
    let events: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "connection" && row["route"] == "mac_variax_via_podxt_usb")
        .collect();
    let verified = events
        .iter()
        .position(|row| row["stage"] == "follow" && row["outcome"] == "verified")
        .unwrap();
    let (release, _) = events
        .iter()
        .enumerate()
        .find(|(_, row)| row["stage"] == "release" && row["outcome"] == "started")
        .unwrap();
    assert!(
        verified < release,
        "Follow released the route before verifying"
    );
}

fn assert_selection_transcript(
    editor: &mut VariaxEditor,
    companion: &crate::editor::detection::variax_companion::Dispatch,
) {
    let clean = (0, 3);
    let dirty = (0, 4);
    let document = editor.document.as_mut().unwrap();
    document.select(dirty.0, dirty.1).unwrap();
    document
        .apply(|preset| preset.rename("Wire draft"))
        .unwrap();
    document.select(clean.0, clean.1).unwrap();
    let start = companion.fixture_writes().len();

    assert!(editor.live_select_explicit(dirty, WidgetInput::Pointer, diagnostics::begin()));
    complete(editor);
    assert_eq!(editor.document.as_ref().unwrap().selection(), Some(dirty));

    assert!(editor.live_select_explicit(clean, WidgetInput::Pointer, diagnostics::begin()));
    complete(editor);
    assert_eq!(editor.document.as_ref().unwrap().selection(), Some(clean));

    editor.follow_physical_selection(dirty).unwrap();
    complete(editor);
    assert_eq!(editor.document.as_ref().unwrap().selection(), Some(dirty));
    editor.follow_physical_selection(clean).unwrap();
    assert_eq!(editor.document.as_ref().unwrap().selection(), Some(clean));

    let writes = companion.fixture_writes();
    let mut assembler = Assembler::default();
    let events: Vec<_> = writes[start..]
        .iter()
        .flat_map(|packet| assembler.feed(packet).unwrap())
        .collect();
    let [
        Event::Sysex(selected),
        Event::Short(pc),
        Event::Sysex(replayed),
    ] = events.as_slice()
    else {
        panic!("expected edit-buffer, PC, edit-buffer, got {events:?}");
    };
    assert_eq!(pc, &[0xc0, Preset::new(0, 3).unwrap().program_number()]);
    assert_eq!(selected[6], 0x43);
    assert_eq!(replayed, selected);
    if variax_workbench::math::PROFILE == "pinned-glibc-corpus-v1" {
        // Full synthetic frame recorded before the selection policy refactor.
        assert_eq!(
            format!("{:x}", Sha256::digest(selected)),
            "ad5416c82b8eef5e613c2b0e32bfe34a0581ce607b4e8ce00ae55c2b6522e785"
        );
    }
}

fn scopeguard<'a>(
    stop: &'a AtomicBool,
    companion: &'a crate::editor::detection::variax_companion::Dispatch,
) -> impl Drop + 'a {
    struct Stop<'a>(
        &'a AtomicBool,
        &'a crate::editor::detection::variax_companion::Dispatch,
    );
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
            self.1.stop();
        }
    }
    Stop(stop, companion)
}

fn change_model(editor: &mut VariaxEditor) {
    let old = editor.model_id(BODY).unwrap();
    let new = if old == 0x0310_0003 {
        0x0310_0004
    } else {
        0x0310_0003
    };
    let outcome = editor.apply_change(|preset| preset.select_model(BODY, new));
    assert_eq!(outcome, Disposition::Applied, "{:?}", editor.error);
    editor.record_edit(
        EditorAction::Model {
            slot: BODY,
            old,
            new,
            input: WidgetInput::Pointer,
        },
        outcome,
    );
    complete(editor);
}

fn change_shift(editor: &mut VariaxEditor) {
    let id = variax_workbench::variax_tuning::PITCH;
    let old = editor.integer(TUNING, id);
    let new = old.unwrap() - 1;
    let outcome = editor.apply_change(|preset| preset.set_parameter(TUNING, id, 0, new as u32));
    assert_eq!(outcome, Disposition::Applied, "{:?}", editor.error);
    editor.record_edit(
        EditorAction::TuningShift {
            string: 0,
            old,
            new,
            release: true,
        },
        outcome,
    );
    complete(editor);
}

fn enable_tuning(editor: &mut VariaxEditor) {
    let old = editor
        .document
        .as_ref()
        .unwrap()
        .preset()
        .model(TUNING)
        .unwrap()
        .enabled;
    let outcome = editor.apply_change(|preset| preset.set_enabled(TUNING, !old));
    assert_eq!(outcome, Disposition::Applied, "{:?}", editor.error);
    editor.record_edit(
        EditorAction::ModelEnabled {
            slot: TUNING,
            old,
            new: !old,
            input: WidgetInput::Pointer,
        },
        outcome,
    );
    complete(editor);
}

fn tone(editor: &mut VariaxEditor, new: f32) {
    let id = 0x200004;
    let old = editor.float(WIRING, id);
    let outcome = editor.apply_change(|preset| preset.set_parameter(WIRING, id, 1, new.to_bits()));
    assert_eq!(outcome, Disposition::Applied, "{:?}", editor.error);
    editor.record_edit(
        EditorAction::ParameterNumber {
            slot: WIRING,
            parameter: id,
            old,
            new,
            gesture: diagnostics::NumericGesture::Slider,
            input: WidgetInput::Pointer,
        },
        outcome,
    );
    complete(editor);
}

#[test]
fn ordinary_open_auditions_on_the_held_route_before_adoption() {
    use crate::editor::{FakeDialogs, Workbench, tests::click_prompt};

    let Some(runtime) =
        isolated_runtime("ordinary_open_auditions_on_the_held_route_before_adoption")
    else {
        return;
    };
    if !matches!(
        variax_workbench::math::PROFILE,
        "pinned-glibc-corpus-v1" | "host-std-v1"
    ) {
        return;
    }
    let preferences = runtime.join("editor-preferences.txt");
    let (ctx, mut app) = app();
    let tab_id = app.test_editor_id::<VariaxEditor>();
    let mut detection = verified_rig();
    let tab = verified_tab_for(&mut detection);
    let parent = &tab.device.key.attachment;
    let companion = detection.variax_companion_for_test(parent);
    let attachment = Attachment::verified(&tab).unwrap();
    let bundle = BundleFile::new_default_bundle().unwrap();
    let mut incoming = bundle.banks()[0].presets()[0].clone();
    incoming.rename("First audition").unwrap();
    let first = runtime.join("first.vwm");
    std::fs::write(&first, incoming.as_bytes()).unwrap();
    let second = runtime.join("second.vwm");
    incoming.rename("Second audition").unwrap();
    std::fs::write(&second, incoming.as_bytes()).unwrap();
    let first_bytes = std::fs::read(&first).unwrap();
    let second_bytes = std::fs::read(&second).unwrap();
    let editor = app.variax_mut();
    editor.observe_device(Some(&tab));
    editor.follow.use_held_fixture(false);
    editor.live_edit.device = Some(Arc::new(EditorDevice::new(Some(&preferences))));
    editor
        .adopt_startup_library(
            bundle,
            LibraryOrigin::AttachedDownload(
                std::time::SystemTime::UNIX_EPOCH,
                tab.device.key.clone(),
            ),
        )
        .unwrap();
    let prior = editor.document.as_ref().unwrap().selection();
    let old = editor.document.as_ref().unwrap().as_bytes().to_vec();

    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let rig = DeviceLock::acquire().unwrap();
            companion
                .serve(parent, &rig, &|| stop.load(Ordering::Acquire))
                .unwrap();
        });
        let finish = scopeguard(&stop, &companion);
        let deadline = Instant::now() + WAIT;
        while !companion.owns(parent) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        app.variax_mut().advance_follow(&ctx);
        while !app
            .variax()
            .follow
            .held(&attachment)
            .is_some_and(|held| held.ready())
        {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        let open = |app: &mut Workbench, result| {
            app.dialogs = Box::new(FakeDialogs {
                open: [result].into(),
                ..Default::default()
            });
            let modifiers = egui::Modifiers {
                command: true,
                ctrl: !ctx.os().is_mac(),
                mac_cmd: ctx.os().is_mac(),
                ..Default::default()
            };
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1120., 760.),
                    )),
                    modifiers,
                    events: vec![
                        egui::Event::Key {
                            key: egui::Key::O,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        },
                        egui::Event::Key {
                            key: egui::Key::O,
                            physical_key: None,
                            pressed: false,
                            repeat: false,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| app.test_shell_shortcuts(ctx),
            );
            app.poll_picker(&ctx);
        };
        let check_upload = |start, preset: &PresetFile| {
            let mut assembler = Assembler::default();
            let events: Vec<_> = companion.fixture_writes()[start..]
                .iter()
                .flat_map(|packet| assembler.feed(packet).unwrap())
                .collect();
            let [Event::Sysex(bytes)] = events.as_slice() else {
                panic!(
                    "expected one working-buffer message, got {} events",
                    events.len()
                );
            };
            assert_eq!(bytes[6], 0x43);
            let rendering =
                variax_workbench::variax_live_buffer::Rendering::load(&preferences).unwrap();
            let expected =
                variax_workbench::variax_live_buffer::render(preset, &rendering.models, false)
                    .unwrap();
            let (words, tail) = bytes[13..bytes.len() - 1].as_chunks::<6>();
            assert!(tail.is_empty());
            let packed: Vec<_> = words
                .iter()
                .flat_map(|word| {
                    word.as_chunks::<2>()
                        .0
                        .iter()
                        .rev()
                        .map(|pair| pair[0] | pair[1] << 4)
                })
                .collect();
            assert_eq!(packed, expected);
        };
        let start = companion.fixture_writes().len();
        open(&mut app, None);
        assert_eq!(companion.fixture_writes().len(), start);
        open(&mut app, Some(first.clone()));
        assert!(app.variax().live_edit.busy());
        assert_eq!(app.variax().document.as_ref().unwrap().as_bytes(), old);
        complete(app.variax_mut());
        check_upload(start, EditorDocument::open(&first).unwrap().preset());
        assert_eq!(app.test_editor_id::<VariaxEditor>(), tab_id);
        assert_eq!(app.variax().document.as_ref().unwrap().source, first);
        let parked = &app.variax().parked_library.as_ref().unwrap().document;
        assert_eq!(parked.selection(), prior);
        assert_eq!(parked.as_bytes(), old);

        app.variax_mut()
            .change(|preset| preset.rename("Retain this draft"));
        let draft = app.variax().document.as_ref().unwrap().as_bytes().to_vec();
        let start = companion.fixture_writes().len();
        open(&mut app, Some(second.clone()));
        click_prompt(&ctx, &mut app, "cancel");
        complete(app.variax_mut());
        check_upload(start, app.variax().document.as_ref().unwrap().preset());
        assert_eq!(app.variax().document.as_ref().unwrap().as_bytes(), draft);
        assert!(app.variax().document.as_ref().unwrap().can_undo());

        let start = companion.fixture_writes().len();
        open(&mut app, Some(second.clone()));
        std::fs::write(&first, &second_bytes).unwrap();
        click_prompt(&ctx, &mut app, "save");
        click_prompt(&ctx, &mut app, "keep-name");
        assert_eq!(companion.fixture_writes().len(), start);
        assert_eq!(app.variax().document.as_ref().unwrap().as_bytes(), draft);
        assert!(app.variax().dirty());
        assert!(app.variax().error.is_some());
        std::fs::write(&first, &first_bytes).unwrap();

        // A missing local render reference fails the held audition before any
        // upload and leaves the old document and its history selected.
        std::fs::create_dir(runtime.join("variax-live-reference")).unwrap();
        open(&mut app, Some(second.clone()));
        click_prompt(&ctx, &mut app, "discard");
        complete(app.variax_mut());
        assert_eq!(companion.fixture_writes().len(), start);
        assert_eq!(app.variax().document.as_ref().unwrap().as_bytes(), draft);
        assert!(app.variax().document.as_ref().unwrap().can_undo());
        assert_eq!(std::fs::read(first).unwrap(), first_bytes);
        assert_eq!(std::fs::read(second).unwrap(), second_bytes);

        drop(finish);
        worker.join().unwrap();
    });
}

#[cfg(all(feature = "usb", target_os = "linux"))]
#[test]
fn ordered_receiver_observes_save_while_real_held_tone_edit_is_in_flight() {
    use crate::editor::detection::{PodxtSaveIngress, ordered};
    use line6_devices::{
        device_lock::FollowDeviceLock,
        family::podxt::{FollowNotice, Location},
        session::{Link, Path},
    };
    use std::sync::mpsc;

    let Some(_runtime) =
        isolated_runtime("ordered_receiver_observes_save_while_real_held_tone_edit_is_in_flight")
    else {
        return;
    };
    struct PodWire {
        input: mpsc::Receiver<Vec<u8>>,
        reply: Option<Vec<u8>>,
        writes: Arc<std::sync::atomic::AtomicUsize>,
        slot: Location,
        elapsed: Duration,
    }
    impl Link for PodWire {
        fn path(&self) -> Path {
            Path::PodxtMidi
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            use line6_devices::session::Request;
            assert_eq!(
                bytes,
                line6_devices::family::podxt::PodxtRequest::Stored(self.slot).bytes()
            );
            self.writes.fetch_add(1, Ordering::AcqRel);
            self.reply = Some(crate::editor::podxt_panel::live_panel::fixture_saved_tone_bytes());
            Ok(())
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if let Some(reply) = self.reply.take() {
                return Ok(Some(reply));
            }
            self.elapsed += wait;
            match self.input.recv_timeout(wait) {
                Ok(packet) => Ok(Some(packet)),
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
                Err(mpsc::RecvTimeoutError::Disconnected) => Ok(None),
            }
        }
        fn check_receive_continuity(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn elapsed(&self) -> Duration {
            self.elapsed
        }
        fn pause(&mut self, duration: Duration) {
            self.elapsed += duration;
        }
    }
    let (ctx, mut app) = app();
    let mut detection = verified_rig();
    let tab = verified_tab_for(&mut detection);
    let parent = tab.device.key.attachment.clone();
    let companion = detection.variax_companion_for_test(&parent);
    let mut attachment = Attachment::verified(&tab).unwrap();
    app.variax_mut().observe_device(Some(&tab));
    app.variax_mut().follow.use_held_fixture(true);
    let ingress = Arc::new(PodxtSaveIngress::default());
    ingress.set_follow_repaint(Some(&ctx));
    let stop = AtomicBool::new(false);
    let pending = AtomicBool::new(false);
    let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let slot = Location::tone_from_label("2B").unwrap();
    let (incoming, input) = mpsc::channel();
    let (started, entered) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    companion.fixture_pause_edit(started, resume);
    let lease = FollowDeviceLock::acquire_passive().unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            ordered::run_fixture_with_companion(
                &parent,
                &ingress,
                &pending,
                PodWire {
                    input,
                    reply: None,
                    writes: Arc::clone(&writes),
                    slot,
                    elapsed: Duration::ZERO,
                },
                || stop.load(Ordering::Acquire),
                |_| Ok(()),
                ordered::Companion {
                    serve: |cancelled: &dyn Fn() -> bool| {
                        companion.serve(&parent, lease.rig(), cancelled)
                    },
                    stop: || companion.stop(),
                    presence: |notice| companion.observe_presence(notice),
                },
            )
            .unwrap();
        });
        let guard = scopeguard(&stop, &companion);
        let deadline = Instant::now() + WAIT;
        while !companion.owns(&parent) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        app.variax_mut().advance_follow(&ctx);
        loop {
            if let Some(held) = app
                .variax()
                .follow
                .held(&attachment)
                .filter(|held| held.ready())
            {
                attachment.held = Some(held);
                break;
            }
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        let (done, finished) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let edit = scope.spawn(move || {
            let result = EditorDevice::new(None).tone(&attachment, 0.5, &cancel);
            done.send(result).unwrap();
        });
        entered.recv_timeout(WAIT).unwrap();
        let baseline = ingress.revision();
        incoming
            .send(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, slot.index() as u8, 0xf7])
            .unwrap();
        while !ingress.saved_since(baseline) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        assert!(
            finished.try_recv().is_err(),
            "edit must still be blocked when the save is decoded"
        );
        let notice =
            loop {
                if let Some(notice) = ingress.take_follow().into_iter().find(
                    |(_, notice)| matches!(notice, FollowNotice::Save(found) if *found == slot),
                ) {
                    break notice;
                }
                assert!(Instant::now() < deadline);
                thread::yield_now();
            };
        release.send(()).unwrap();
        finished.recv_timeout(WAIT).unwrap().unwrap();
        edit.join().unwrap();
        crate::editor::podxt_panel::live_panel::fixture_assert_delayed_save_read(
            &ctx,
            Arc::clone(&ingress),
            &parent,
            notice,
        );
        assert_eq!(writes.load(Ordering::Acquire), 1);
        assert!(companion.fixture_writes().contains(&vec![0xb0, 79, 63]));
        stop.store(true, Ordering::Release);
        worker.join().unwrap();
        drop(guard);
    });
}
