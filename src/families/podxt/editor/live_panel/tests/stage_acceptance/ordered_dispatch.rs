use super::*;
use std::sync::mpsc;

const WAIT: Duration = Duration::from_secs(5);

struct Wire<'a> {
    owned: FakeLink<'a>,
    passive_ready: Option<mpsc::Sender<()>>,
    save_tail: Option<Vec<u8>>,
}

impl Link for Wire<'_> {
    fn path(&self) -> line6_devices::session::Path {
        self.owned.path()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.owned.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if wait == Duration::from_millis(20) {
            if let Some(ready) = self.passive_ready.take() {
                ready.send(()).unwrap();
                return Ok(Some(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1]));
            }
            // Give the actual UI worker time to submit. The passive reader
            // has the start of a save while its tail is still in flight.
            std::thread::sleep(Duration::from_millis(1));
        } else if let Some(tail) = self.save_tail.take() {
            assert_eq!(self.owned.writes.get(), 0, "the identity drain comes first");
            return Ok(Some(tail));
        }
        self.owned.read(wait)
    }

    fn elapsed(&self) -> Duration {
        self.owned.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        self.owned.pause(duration);
    }
}

fn recall_script(
    source: Location,
    playing: &EditBuffer,
    target: Location,
    saved: &EditBuffer,
) -> Vec<(PodxtRequest, Vec<u8>)> {
    let mut script = recall_source(source, playing);
    script.push((PodxtRequest::Stored(source), playing.raw.clone()));
    recall_destination(&mut script, source, playing, target, saved, saved);
    script
}

#[test]
fn sidebar_recall_uses_the_passive_receiver_and_variax_waits_for_checked_close() {
    shared_sidebar_recall(true);
}

#[test]
fn sidebar_recall_rejects_a_shared_receiver_with_uncertain_close() {
    shared_sidebar_recall(false);
}

fn shared_sidebar_recall(clean_close: bool) {
    let ctx = egui::Context::default();
    let (source, target) = recall_pair();
    let playing = valid_dump("Saved 2A");
    let (mut app, _, steps, saved) = recall_fixture(&ctx, &playing, &playing);
    let panel = &app.podxt().live;
    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    let pending = Arc::clone(&panel.editor.reply_pending);
    let rig = Arc::new(Mutex::new(()));
    let active_intent = Arc::new(AtomicBool::new(false));
    let checked_close = Arc::new(AtomicBool::new(false));
    let mut script = recall_script(source, &playing, target, &saved);
    // The ordinary channel-settle drain receives a second save before the
    // checked playing-tone readback.
    let (_, settle) = script
        .iter_mut()
        .find(|(request, _)| *request == PodxtRequest::Program(target))
        .unwrap();
    *settle = vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, target.index() as u8, 0xf7];
    let (passive, ready) = mpsc::channel();
    let (closing, read_back) = mpsc::channel();
    let (finish, finish_allowed) = mpsc::channel();
    let pod = {
        let ingress = Arc::clone(&ingress);
        let rig = Arc::clone(&rig);
        let active_intent = Arc::clone(&active_intent);
        let checked_close = Arc::clone(&checked_close);
        std::thread::spawn(move || {
            let _rig = rig.lock().unwrap();
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            let expected = script.len();
            detection::ordered::run_fixture(
                &endpoint.attachment,
                &ingress,
                &pending,
                Wire {
                    owned: FakeLink {
                        held: &held,
                        script: script.into(),
                        reply: None,
                        time: &time,
                        writes: &writes,
                    },
                    passive_ready: Some(passive),
                    save_tail: Some(vec![source.index() as u8, 0xf7]),
                },
                || active_intent.load(Ordering::Acquire),
                |wire| {
                    assert_eq!(writes.get(), expected);
                    assert!(wire.save_tail.is_none());
                    closing.send(()).unwrap();
                    finish_allowed.recv_timeout(WAIT).unwrap();
                    drop(wire);
                    checked_close.store(clean_close, Ordering::Release);
                    if clean_close {
                        Ok(())
                    } else {
                        Err("Fake checked MIDI close failed.".into())
                    }
                },
            );
        })
    };

    ready.recv_timeout(WAIT).unwrap();
    let baseline = ingress.revision();
    click_text(&ctx, &mut app, "2B  Saved 2B");
    read_back.recv_timeout(WAIT).unwrap();
    // Both saves arrived on this descriptor, including the passive fragment.
    // Release invalidates the continuous window before returning the result.
    assert_eq!(ingress.revision(), baseline + 3);
    assert!(ingress.saved_since(baseline));
    assert_eq!(app.podxt().live.playing_channel(), Some(source));
    assert!(app.podxt().live.editor.busy());

    let (requested, request_seen) = mpsc::channel();
    let (acquired, acquisition) = mpsc::channel();
    let variax = std::thread::spawn(move || {
        active_intent.store(true, Ordering::Release);
        requested.send(()).unwrap();
        let _rig = rig.lock().unwrap();
        acquired
            .send(checked_close.load(Ordering::Acquire))
            .unwrap();
    });
    request_seen.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        acquisition.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    finish.send(()).unwrap();
    assert_eq!(acquisition.recv_timeout(WAIT).unwrap(), clean_close);
    pod.join().unwrap();
    variax.join().unwrap();
    finish_action(&ctx, &mut app, &steps);
    if clean_close {
        assert_eq!(app.podxt().live.playing_channel(), Some(target));
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved));
    } else {
        let panel = &app.podxt().live;
        assert_eq!(panel.playing_channel(), Some(source));
        assert_eq!(panel.snapshot.tone.as_ref(), Some(&playing));
        assert!(panel.editor.reply_pending.load(Ordering::Acquire));
    }
}

#[test]
fn sidebar_recall_falls_back_to_owned_link_after_passive_yield() {
    let ctx = egui::Context::default();
    let (source, target) = recall_pair();
    let playing = valid_dump("Saved 2A");
    let (mut app, _, steps, saved) = recall_fixture(&ctx, &playing, &playing);
    let panel = &app.podxt().live;
    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    let pending = Arc::clone(&panel.editor.reply_pending);
    let yield_now = Arc::new(AtomicBool::new(false));
    let (passive, ready) = mpsc::channel();
    let (released, release) = mpsc::channel();
    let pod = {
        let yield_now = Arc::clone(&yield_now);
        let ingress = Arc::clone(&ingress);
        std::thread::spawn(move || {
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            detection::ordered::run_fixture(
                &endpoint.attachment,
                &ingress,
                &pending,
                Wire {
                    owned: FakeLink {
                        held: &held,
                        script: VecDeque::new(),
                        reply: None,
                        time: &time,
                        writes: &writes,
                    },
                    passive_ready: Some(passive),
                    save_tail: None,
                },
                || yield_now.load(Ordering::Acquire),
                |wire| {
                    drop(wire);
                    assert_eq!(writes.get(), 0);
                    released.send(()).unwrap();
                    Ok(())
                },
            );
        })
    };
    ready.recv_timeout(WAIT).unwrap();
    let baseline = ingress.revision();
    yield_now.store(true, Ordering::Release);
    release.recv_timeout(WAIT).unwrap();
    pod.join().unwrap();
    assert_eq!(ingress.revision(), baseline + 1);
    assert!(!ingress.saved_since(baseline));

    expect_action(
        &steps,
        Some(target),
        recall_script(source, &playing, target, &saved),
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(target));
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved));
}
