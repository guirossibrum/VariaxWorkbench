use super::*;
use crate::{
    gate::Operation,
    session::{Path, RouteClass},
};
use std::{collections::VecDeque, sync::atomic::AtomicUsize, time::Duration};

struct Policy;
impl GatePolicy for Policy {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::WorkbenchHdIdentity | Operation::WorkbenchHdLibraryRead
        )
    }
}

struct Fake {
    inbox: VecDeque<Vec<u8>>,
    elapsed: Duration,
    writes: Arc<AtomicUsize>,
    wait_after: Option<usize>,
    wait_gate: Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>,
}

impl Link for Fake {
    fn path(&self) -> Path {
        workbench_hd::PATH
    }
    fn route_class(&self) -> RouteClass {
        RouteClass::PodHdVdi
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let count = self.writes.fetch_add(1, Ordering::SeqCst) + 1;
        let reply = match bytes {
            [0xf0, 0x7e, 0x7f, 6, 1, 0xf7] => vec![
                0xf0, 0x7e, 0x7f, 6, 2, 0, 1, 0x0c, 7, 0, 5, 0, b'0', b'2', b'2', b'3', 0xf7,
            ],
            [0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7] => return Ok(()),
            [0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7] => vec![0xf0, 0, 1, 0x0c, 7, 5, 6, 0xf7],
            [0xf0, 0, 1, 0x0c, 7, 5, 0x21, ..] if self.wait_after != Some(count) => {
                let mut reply = vec![0; 963];
                reply[..20].copy_from_slice(&bytes[..20]);
                reply[962] = 0xf7;
                reply
            }
            [0xf0, 0, 1, 0x0c, 7, 5, 0x21, ..] => return Ok(()),
            _ => return Err("unexpected fake request".into()),
        };
        self.inbox.extend(reply.chunks(16).map(<[u8]>::to_vec));
        Ok(())
    }
    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.wait_after == Some(self.writes.load(Ordering::SeqCst))
            && self.inbox.is_empty()
            && let Some((entered, resume)) = self.wait_gate.take()
        {
            entered.send(()).unwrap();
            resume.recv().unwrap();
        }
        self.elapsed += wait.min(Duration::from_millis(4));
        Ok(self.inbox.pop_front())
    }
    fn elapsed(&self) -> Duration {
        self.elapsed
    }
    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}

fn fake(writes: Arc<AtomicUsize>, wait_after: Option<usize>) -> Fake {
    Fake {
        inbox: VecDeque::new(),
        elapsed: Duration::ZERO,
        writes,
        wait_after,
        wait_gate: None,
    }
}

#[test]
fn owned_worker_delivers_progress_and_typed_slots_after_release() {
    let writes = Arc::new(AtomicUsize::new(0));
    let releases = Arc::new(AtomicUsize::new(0));
    let release_count = Arc::clone(&releases);
    let worker = DownloadWorker::start(
        fake(Arc::clone(&writes), None),
        Policy,
        0x0223_0000,
        move |_| {
            release_count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        },
    );
    let mut progress = Vec::new();
    loop {
        match worker
            .receiver
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
        {
            Message::Progress { completed, total } => {
                assert_eq!(total, 60);
                progress.push(completed);
            }
            Message::Finished(result) => {
                let slots = result.unwrap();
                assert_eq!(slots.len(), 60);
                assert_eq!((slots[59].bank, slots[59].slot), (11, 4));
                assert_eq!(slots[0].bytes, vec![0; 3276]);
                assert_eq!(releases.load(Ordering::SeqCst), 1);
                break;
            }
            Message::CancelRequested => panic!("unexpected cancellation"),
        }
    }
    assert_eq!(progress, (1..=60).collect::<Vec<_>>());
    assert_eq!(writes.load(Ordering::SeqCst), 243);
    worker.join().unwrap();
}

#[test]
fn cancellation_during_wait_finishes_unverified_after_release() {
    let writes = Arc::new(AtomicUsize::new(0));
    let released = Arc::new(AtomicUsize::new(0));
    let release_count = Arc::clone(&released);
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (resume_tx, resume_rx) = std::sync::mpsc::channel();
    let mut link = fake(Arc::clone(&writes), Some(4));
    link.wait_gate = Some((entered_tx, resume_rx));
    let worker = DownloadWorker::start(link, Policy, 0x0223_0000, move |_| {
        release_count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(worker.cancel(), Message::CancelRequested);
    resume_tx.send(()).unwrap();
    assert_eq!(
        worker
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap(),
        Message::CancelRequested
    );
    let Message::Finished(result) = worker
        .receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
    else {
        panic!("expected final result")
    };
    assert!(result.unwrap_err().contains("unverified"));
    assert_eq!(released.load(Ordering::SeqCst), 1);
    worker.join().unwrap();
}

#[test]
fn release_failure_prevents_publication() {
    let worker = DownloadWorker::start(
        fake(Arc::new(AtomicUsize::new(0)), None),
        Policy,
        0x0223_0000,
        |_| Err("fake release".into()),
    );
    loop {
        if let Message::Finished(result) = worker
            .receiver
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
        {
            assert!(result.unwrap_err().contains("Checked release failed"));
            break;
        }
    }
    worker.join().unwrap();
}

#[test]
fn synthetic_chunk_and_legacy_nibble_payloads_decode_to_the_same_bytes() {
    let mut chunk = vec![0; 963];
    chunk[6] = 0x21;
    chunk[26..34].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 0b1000001]);
    let mut legacy = vec![0; 0x19a1];
    legacy[6] = 0x44;
    let expected = [0x81, 2, 3, 4, 5, 6, 0x87];
    for (pair, byte) in legacy[8..].as_chunks_mut::<2>().0.iter_mut().zip(expected) {
        pair[0] = byte & 15;
        pair[1] = byte >> 4;
    }
    let chunks = vec![chunk; 4];
    let mut chunk_slots = Vec::with_capacity(60);
    chunk_slots.push(chunks);
    chunk_slots.extend((1..60).map(|_| vec![legacy.clone()]));
    let parsed = parse_slots(chunk_slots).unwrap();
    assert_eq!(&parsed[0].bytes[..7], &expected);
    assert_eq!(&parsed[1].bytes[..7], &expected);
    legacy[8] = 16;
    assert!(
        parse_slots(vec![vec![legacy]; 60])
            .unwrap_err()
            .contains("invalid")
    );
}
