use line6_devices::{
    family::workbench_hd::{self, worker::DownloadWorker},
    gate::{GatePolicy, Operation},
    session::{Link, Path, RouteClass},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

pub struct FakePolicy;
impl GatePolicy for FakePolicy {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::WorkbenchHdIdentity | Operation::WorkbenchHdLibraryRead
        )
    }
}

pub struct FakeLink {
    incoming: VecDeque<Vec<u8>>,
    time: Duration,
    pub reads: Arc<AtomicUsize>,
    pub hold: Arc<AtomicBool>,
    hold_at: Option<usize>,
}

impl Link for FakeLink {
    fn path(&self) -> Path {
        workbench_hd::PATH
    }
    fn route_class(&self) -> RouteClass {
        RouteClass::PodHdVdi
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let reply = match bytes {
            [0xf0, 0x7e, 0x7f, 6, 1, 0xf7] => vec![
                0xf0, 0x7e, 0x7f, 6, 2, 0, 1, 0x0c, 7, 0, 5, 0, b'0', b'2', b'2', b'3', 0xf7,
            ],
            [0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7] => return Ok(()),
            [0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7] => vec![0xf0, 0, 1, 0x0c, 7, 5, 1, 0xf7],
            [0xf0, 0, 1, 0x0c, 7, 5, 0x21, ..] => {
                let count = self.reads.fetch_add(1, Ordering::SeqCst) + 1;
                if self.hold.load(Ordering::SeqCst) || self.hold_at == Some(count) {
                    self.hold.store(true, Ordering::SeqCst);
                    return Ok(());
                }
                let mut reply = vec![0; 963];
                reply[..20].copy_from_slice(&bytes[..20]);
                reply[962] = 0xf7;
                reply
            }
            _ => return Err("Unexpected synthetic request.".into()),
        };
        self.incoming.extend(reply.chunks(16).map(<[u8]>::to_vec));
        Ok(())
    }
    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.hold.load(Ordering::SeqCst) && self.incoming.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.time += wait.min(Duration::from_millis(4));
        Ok(self.incoming.pop_front())
    }
    fn elapsed(&self) -> Duration {
        self.time
    }
    fn pause(&mut self, duration: Duration) {
        self.time += duration;
    }
}

pub fn worker_after(
    hold_at: Option<usize>,
    fail_release: bool,
) -> (DownloadWorker, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let reads = Arc::new(AtomicUsize::new(0));
    let releases = Arc::new(AtomicUsize::new(0));
    let worker = worker_with_state(
        Arc::clone(&reads),
        Arc::clone(&releases),
        hold_at,
        fail_release,
    );
    (worker, reads, releases)
}

pub fn worker_with_state(
    reads: Arc<AtomicUsize>,
    releases: Arc<AtomicUsize>,
    hold_at: Option<usize>,
    fail_release: bool,
) -> DownloadWorker {
    let link = FakeLink {
        incoming: VecDeque::new(),
        time: Duration::ZERO,
        reads: Arc::clone(&reads),
        hold: Arc::new(AtomicBool::new(false)),
        hold_at,
    };
    let release_count = Arc::clone(&releases);
    DownloadWorker::start(link, FakePolicy, 0x0223_0000, move |_| {
        release_count.fetch_add(1, Ordering::SeqCst);
        if fail_release {
            Err("synthetic release failed".into())
        } else {
            Ok(())
        }
    })
}
