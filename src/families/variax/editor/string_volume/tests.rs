use super::*;
use std::{path::PathBuf, time::Instant};

fn fake_worker(can_store: bool) -> (Worker, Receiver<[f32; 6]>) {
    let (sent, received) = mpsc::channel();
    let worker = Worker::spawn(can_store, move |io| {
        run_dialog(
            &io,
            [0.5; 6],
            &mut |values| {
                sent.send(values).unwrap();
                Ok(())
            },
            &|| false,
        )
    })
    .unwrap();
    (worker, received)
}

fn ready(worker: &mut Worker) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while worker.values.is_none() {
        assert!(worker.poll().is_none());
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn closed_ok_leaves_cancel_available() {
    assert!(editing_approved());
    let (mut worker, received) = fake_worker(false);
    ready(&mut worker);
    worker.finish(Exit::Store);
    assert!(worker.commands.is_some());
    worker.finish(Exit::Cancel);
    assert_eq!(
        worker.thread.take().unwrap().join().unwrap(),
        Ok(Exit::Cancel)
    );
    assert!(received.try_recv().is_err());
}

#[test]
fn slider_gestures_reach_the_worker_in_order_before_single_ok() {
    use variax_workbench::session_log::{Endpoint, Operation, SessionLog, Severity};

    let (mut worker, traffic) = fake_worker(true);
    ready(&mut worker);
    let root = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().join("data")), Severity::Trace);
    let trace = Operation::with_log(&log, Endpoint::Variax);
    let ctx = egui::Context::default();
    let mut app = crate::editor::Workbench::with_context(&ctx, None, PathBuf::new(), None);
    let setup = &mut app.variax_mut().string_volume;
    setup.trace = Some(trace.clone());
    setup.worker = Some(worker);
    let frame = |app: &mut crate::editor::Workbench, events| {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.variax_mut().string_volume_dialog(ctx),
        );
        app.variax()
            .string_volume
            .worker
            .as_ref()
            .unwrap()
            .values
            .unwrap()
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let slider = app.variax().string_volume.string_level_slider.unwrap();
    let pos = |fraction| egui::pos2(slider.center().x, egui::lerp(slider.y_range(), fraction));
    let pointer = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let start = pos(0.2);
    let end = pos(0.8);
    let mut values = vec![
        [0.5; 6],
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        ),
        frame(&mut app, vec![egui::Event::PointerMoved(pos(0.4))]),
        frame(&mut app, vec![egui::Event::PointerMoved(end)]),
        frame(&mut app, vec![pointer(end, false)]),
        frame(&mut app, vec![]),
    ];
    values.dedup();
    assert!(values.len() >= 3, "slider values: {values:?}");
    let mut worker = app.variax_mut().string_volume.worker.take().unwrap();
    worker.finish(Exit::Store);
    worker.finish(Exit::Store);
    worker.finish(Exit::Cancel);
    assert_eq!(
        worker.thread.take().unwrap().join().unwrap(),
        Ok(Exit::Store)
    );
    assert_eq!(&traffic.try_iter().collect::<Vec<_>>(), &values[1..]);

    drop(guard);
    let json = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!json.contains(root.path().to_str().unwrap()));
    let rows: Vec<_> = json
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect();
    let slider_rows: Vec<_> = rows
        .iter()
        .filter(|row| row["action"]["id"] == "string_level")
        .collect();
    assert_eq!(slider_rows.len(), values.len() - 1);
    for (row, pair) in slider_rows.into_iter().zip(values.windows(2)) {
        assert_eq!(
            row["parent_operation"],
            serde_json::to_value(trace.id()).unwrap()
        );
        assert_eq!(row["action"]["string"], 0);
        assert_eq!(row["action"]["old"], f64::from(pair[0][0]));
        assert_eq!(row["action"]["new"], f64::from(pair[1][0]));
        assert_eq!(row["action"]["input"], "pointer");
        assert_eq!(row["disposition"], "queued");
        let preview_rows: Vec<_> = rows
            .iter()
            .filter(|other| {
                other["operation"] == row["operation"] && other["action"]["id"] == "string_preview"
            })
            .map(|other| other["disposition"].as_str().unwrap())
            .collect();
        assert_eq!(preview_rows, ["accepted", "applied"]);
    }
}

#[test]
fn disconnect_releases_a_waiting_dialog_as_cancel() {
    let (mut worker, received) = fake_worker(true);
    ready(&mut worker);
    worker.disconnect();
    assert_eq!(
        worker.thread.take().unwrap().join().unwrap(),
        Ok(Exit::Cancel)
    );
    assert!(received.try_recv().is_err());
}

#[test]
fn dialog_renders_the_shipped_controls_with_piezo_hidden() {
    fn collect_text(shape: &egui::Shape, labels: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => labels.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, labels);
                }
            }
            _ => {}
        }
    }

    let (mut worker, _) = fake_worker(false);
    ready(&mut worker);
    let ctx = egui::Context::default();
    let mut app = crate::editor::Workbench::with_context(&ctx, None, PathBuf::new(), None);
    app.variax_mut().string_volume.worker = Some(worker);
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.variax_mut().string_volume_dialog(ctx);
        });
    }
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.variax_mut().string_volume_dialog(ctx);
    });
    let mut labels = Vec::new();
    for clipped in &output.shapes {
        collect_text(&clipped.shape, &mut labels);
    }
    let labels: Vec<_> = labels.iter().map(String::as_str).collect();
    let actionable: Vec<_> = labels
        .into_iter()
        .filter(|label| {
            matches!(*label, "E" | "A" | "D" | "G" | "B" | "OK" | "Cancel")
                || label.to_lowercase().contains("piezo")
        })
        .collect();
    assert_eq!(actionable, ["E", "A", "D", "G", "B", "E", "Cancel", "OK"]);
}

#[test]
fn parent_cancellation_releases_an_idle_dialog() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let child_cancelled = Arc::clone(&cancelled);
    let (mut worker, _) = fake_worker_with_cancel(child_cancelled);
    cancelled.store(true, Ordering::Release);
    assert_eq!(
        worker.thread.take().unwrap().join().unwrap(),
        Ok(Exit::Cancel)
    );
}

fn fake_worker_with_cancel(cancelled: Arc<AtomicBool>) -> (Worker, Receiver<[f32; 6]>) {
    let (sent, received) = mpsc::channel();
    let worker = Worker::spawn(false, move |io| {
        run_dialog(
            &io,
            [0.5; 6],
            &mut |values| {
                sent.send(values).unwrap();
                Ok(())
            },
            &|| cancelled.load(Ordering::Acquire),
        )
    })
    .unwrap();
    (worker, received)
}
