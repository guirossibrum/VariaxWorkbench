use super::*;

type Requests = Vec<(PodxtRequest, Vec<u8>)>;

const ROW_A: &str = "2A  Saved 2A";
const ROW_B: &str = "2B  Saved 2B";

#[test]
fn save_trace_distinguishes_completed_outstanding_and_no_notice_at_selection() {
    for state in ["completed", "outstanding", "none"] {
        let ctx = egui::Context::default();
        let (_, target) = recall_pair();
        let saved = valid_dump("private saved tone");
        let (mut app, _, steps, _) = recall_fixture_with_observer(&ctx, &saved, &saved, true);
        let log = EditorLog::attach(&ctx, &mut app);
        let listener = Arc::clone(&app.podxt().live.recall_observer.as_ref().unwrap().listener);
        let mut pending = None;
        if state == "completed" {
            listener.observe(target);
        } else if state == "outstanding" {
            let (arrived, started) = std::sync::mpsc::channel();
            let (release, wait) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                listener.observe_with_test_hook(target, || {
                    arrived.send(()).unwrap();
                    wait.recv_timeout(Duration::from_secs(5)).unwrap();
                });
            });
            started.recv_timeout(Duration::from_secs(5)).unwrap();
            pending = Some((release, worker));
        }
        expect_action(&steps, Some(target), fast_requests(target), || Ok(()));
        click_text(&ctx, &mut app, ROW_B);
        finish_action(&ctx, &mut app, &steps);
        if let Some((release, worker)) = pending {
            release.send(()).unwrap();
            worker.join().unwrap();
        }
        let rows = log.read(&["private saved tone", "Saved 2B"]);
        let selection = position(&rows, |row| row["category"] == "podxt_save_selection");
        let baseline = position(&rows, |row| row["category"] == "podxt_recall_baseline");
        let observer = rows[selection]["observer_operation"].clone();
        assert!(observer.is_u64());
        assert_eq!(rows[selection]["coverage"], "active");
        assert_eq!(rows[selection]["operation"], rows[baseline]["operation"]);
        assert_eq!(rows[selection]["target"], target.index());
        assert!(selection < baseline);
        let notices: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row["category"] == "podxt_save_notification")
            .collect();
        if state == "none" {
            assert!(notices.is_empty());
        } else {
            assert_eq!(notices.len(), 2);
            let (arrived, arrival) = notices[0];
            let (completed, completion) = notices[1];
            assert_eq!(arrival["phase"], "arrived");
            assert_eq!(completion["phase"], "completed");
            assert_eq!(arrival["boundary"], "observer_bookkeeping");
            assert_eq!(completion["boundary"], "observer_bookkeeping");
            assert_eq!(arrival["operation"], completion["operation"]);
            assert_eq!(arrival["parent_operation"], observer);
            assert_eq!(completion["parent_operation"], observer);
            assert_eq!(arrival["slot_index"], target.index());
            assert_eq!(arrival["severity"], "TRACE");
            assert!(arrived < selection);
            assert_eq!(completed < selection, state == "completed");
            if state == "outstanding" {
                assert!(selection < completed);
            }
        }
    }
}

#[test]
fn partial_save_frame_at_selection_is_only_logged_when_complete() {
    let ctx = egui::Context::default();
    let (_, target) = recall_pair();
    let saved = valid_dump("private saved tone");
    let (mut app, _, steps, _) = recall_fixture_with_observer(&ctx, &saved, &saved, true);
    let log = EditorLog::attach(&ctx, &mut app);
    let listener = Arc::clone(&app.podxt().live.recall_observer.as_ref().unwrap().listener);
    let mut assembler = line6_devices::midi::Assembler::default();
    assembler
        .feed_observed(&[0xf0, 0, 1, 0x0c, 3, 0x24, 1], Some(&*listener))
        .unwrap();
    expect_action(&steps, Some(target), fast_requests(target), || Ok(()));
    click_text(&ctx, &mut app, ROW_B);
    finish_action(&ctx, &mut app, &steps);
    assembler
        .feed_observed(&[target.index() as u8, 0xf7], Some(&*listener))
        .unwrap();
    let rows = log.read(&["private saved tone", "Saved 2B"]);
    let selection = position(&rows, |row| row["category"] == "podxt_save_selection");
    let arrival = position(&rows, |row| {
        row["category"] == "podxt_save_notification" && row["phase"] == "arrived"
    });
    let completion = position(&rows, |row| {
        row["category"] == "podxt_save_notification" && row["phase"] == "completed"
    });
    assert!(selection < arrival && arrival < completion);
    assert_eq!(
        rows[selection]["observer_operation"],
        rows[arrival]["parent_operation"]
    );
}

pub(super) fn fast_requests(target: Location) -> Requests {
    vec![(PodxtRequest::Program(target), vec![])]
}

#[test]
fn same_playing_channel_is_a_logged_no_op_including_a_playing_draft() {
    for dirty in [false, true] {
        let ctx = egui::Context::default();
        let (a, _) = recall_pair();
        let saved = valid_dump("Saved 2A");
        let (mut app, _, steps, _) = recall_fixture(&ctx, &saved, &saved);
        if dirty {
            let panel = &mut app.podxt_mut().live;
            let before = podxt::EditorBuffer {
                channel: a,
                tone: saved.clone(),
                packs: Packs(0),
            };
            let mut edited = before.clone();
            edited.tone.raw[39 + usize::from(Control::Drive.cc())] ^= 0x3f;
            panel
                .editor
                .publish_test_edit(panel.device.as_ref().unwrap(), before, edited.clone());
            panel.update_playing(edited);
        }
        let before = app.podxt().live.snapshot.tone.clone();
        let log = EditorLog::attach(&ctx, &mut app);
        let row = if dirty { "2A !  Saved 2A" } else { ROW_A };
        click_text(&ctx, &mut app, row);
        render_stage(&ctx, &mut app, vec![]);
        assert!(steps.lock().unwrap().is_empty());
        assert!(!app.podxt().live.editor.busy());
        assert_eq!(app.podxt().live.playing_channel(), Some(a));
        assert_eq!(app.podxt().live.snapshot.tone, before);
        let rows = log.read(&["Saved 2A"]);
        let operation = operation_for(&rows, a);
        assert!(operation.iter().any(|row| row["disposition"] == "no_op"));
        assert!(!operation.iter().any(program_sent));
    }
}

#[test]
fn unverified_same_channel_still_sends_the_selection() {
    let ctx = egui::Context::default();
    let (a, _) = recall_pair();
    let saved = valid_dump("Saved 2A");
    let (mut app, _, steps, _) = recall_fixture(&ctx, &saved, &saved);
    app.podxt_mut().live.editor.invalidate_follow_selection();
    expect_action(&steps, Some(a), fast_requests(a), || Ok(()));
    click_text(&ctx, &mut app, ROW_A);
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(a));
}

#[test]
fn queued_repeat_is_checked_after_the_preceding_selection() {
    let ctx = egui::Context::default();
    let (_, b) = recall_pair();
    let saved = valid_dump("Saved 2A");
    let (mut app, _, steps, _) = recall_fixture(&ctx, &saved, &saved);
    let (started, ready) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    expect_action(&steps, Some(b), fast_requests(b), move || {
        started.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        Ok(())
    });
    click_text(&ctx, &mut app, ROW_B);
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    click_text(&ctx, &mut app, ROW_B);
    assert_eq!(app.podxt().live.recall_queue.len(), 1);
    release.send(()).unwrap();
    finish_action(&ctx, &mut app, &steps);
    render_stage(&ctx, &mut app, vec![]);
    assert!(app.podxt().live.recall_queue.is_empty());
    assert_eq!(app.podxt().live.playing_channel(), Some(b));
}

#[test]
fn clean_sidebar_round_trip_sends_one_program_per_click() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let (mut app, _, steps, saved_b) = recall_fixture_with_observer(&ctx, &saved_a, &saved_a, true);
    let bank = app.podxt().live.snapshot.library.clone();

    for (source, target, before, after, row) in [
        (a, b, &saved_a, &saved_b, ROW_B),
        (b, a, &saved_b, &saved_a, ROW_A),
    ] {
        let (validated, ready) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        // ScriptedAction checks every actual request byte and the exact count.
        expect_action(&steps, Some(target), fast_requests(target), move || {
            validated.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        });
        click_text(&ctx, &mut app, row);
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let frame = render_stage(&ctx, &mut app, vec![]);
        assert!(visible_text(&frame, &format!("Playing · {}", source.label())).is_some());
        assert!(visible_text(&frame, "Cancel selection").is_none());
        assert!(visible_text(&frame, "Store to POD…").is_none());
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(before));
        release.send(()).unwrap();
        finish_action(&ctx, &mut app, &steps);
        rendered(&ctx, &mut app, &[&format!("Playing · {}", target.label())]);
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(after));
    }
    assert_eq!(app.podxt().live.snapshot.library, bank);
    assert!(app.podxt().live.channel_draft(a).is_none());
    assert!(app.podxt().live.channel_draft(b).is_none());
}

#[test]
fn save_notice_or_coverage_gap_still_selects_the_local_copy() {
    let (a, b) = recall_pair();
    for gap in [None, Some(false), Some(true)] {
        let ctx = egui::Context::default();
        let saved_a = valid_dump("Saved 2A");
        let (mut app, _, steps, local_b) =
            recall_fixture_with_observer(&ctx, &saved_a, &saved_a, true);
        let listener = &app.podxt().live.recall_observer.as_ref().unwrap().listener;
        match gap {
            None => listener.observe(b),
            Some(false) => listener.gap(),
            Some(true) => follow::quiet_poll_then_release(listener),
        }

        expect_action(&steps, Some(b), fast_requests(b), || Ok(()));
        click_text(&ctx, &mut app, ROW_B);
        finish_action(&ctx, &mut app, &steps);
        assert_eq!(app.podxt().live.playing_channel(), Some(b));
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&local_b));
        assert!(app.podxt().live.channel_draft(a).is_none());
    }
}

#[test]
fn missing_local_copy_is_read_after_program_and_used_on_the_next_click() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let saved_b = valid_dump("First copy of 2B");
    let mut reply = vec![0xc0, b.index() as u8];
    reply.extend_from_slice(&saved_b.raw);
    expect_action(
        &steps,
        Some(b),
        vec![
            (PodxtRequest::Program(b), vec![]),
            (PodxtRequest::Stored(b), reply),
        ],
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2B  Not loaded");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
    assert_eq!(app.podxt().live.stored_tone(b), Some(&saved_b));

    expect_action(
        &steps,
        Some(a),
        vec![
            (PodxtRequest::Program(a), vec![]),
            (PodxtRequest::Stored(a), saved_a.raw),
        ],
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2A  Not loaded");
    finish_action(&ctx, &mut app, &steps);
    expect_action(&steps, Some(b), fast_requests(b), || Ok(()));
    click_text(&ctx, &mut app, "2B  First copy of 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
}

#[test]
fn failed_checked_release_keeps_the_old_highlight_without_retrying() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let (mut app, _, steps, _) = recall_fixture(&ctx, &saved_a, &saved_a);
    expect_action(&steps, Some(b), fast_requests(b), || {
        Err("USB release failed.".into())
    });
    click_text(&ctx, &mut app, ROW_B);
    finish_action(&ctx, &mut app, &steps);
    let panel = &app.podxt().live;
    assert_eq!(panel.playing_channel(), Some(a));
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&saved_a));
    assert!(panel.editor.needs_refresh());
    rendered(
        &ctx,
        &mut app,
        &["Playing · 2A", "USB release failed", "Read playing tone"],
    );
}

#[test]
fn rapid_sidebar_clicks_each_send_one_program_in_click_order() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let (mut app, _, steps, saved_b) = recall_fixture_with_observer(&ctx, &saved_a, &saved_a, true);
    let log = EditorLog::attach(&ctx, &mut app);
    let (validated, ready) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    expect_action(&steps, Some(b), fast_requests(b), move || {
        validated.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        Ok(())
    });
    expect_action(&steps, Some(a), fast_requests(a), || Ok(()));
    expect_action(&steps, Some(b), fast_requests(b), || Ok(()));
    click_text(&ctx, &mut app, ROW_B);
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    click_text(&ctx, &mut app, ROW_A);
    click_text(&ctx, &mut app, ROW_B);
    assert_eq!(app.podxt().live.playing_channel(), Some(a));
    assert_eq!(app.podxt().live.recall_queue.len(), 2);
    release.send(()).unwrap();
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
    let rows = log.read(&["Saved 2A", "Saved 2B"]);
    assert_eq!(rows.iter().filter(|row| program_sent(row)).count(), 3);
}
