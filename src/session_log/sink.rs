use super::{DEFAULT_LEVEL, Endpoint, Event, OperationId, Record, Severity, unix_ms};
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use serde::Serialize;

mod files;
use files::{
    LOG_PREFIX, LOG_SUFFIX, SESSION_ID_LEN, parent_folder, part_path, prune, publish_copy,
};
pub use files::{SelectedLogStatus, export_selected, inspect_selected, session_files};

const QUEUE_CAPACITY: usize = 1024;
const ROUTINE_CAPACITY: usize = QUEUE_CAPACITY * 3 / 4;
const DROP_REPORT_INTERVAL: usize = 128;
const PUBLIC_FILE_LIMIT: usize = 4 * 1024 * 1024;
const OWNER_FILE_LIMIT: usize = 16 * 1024 * 1024;
const FILE_LIMIT: usize = file_limit(DEFAULT_LEVEL, cfg!(test));

const fn file_limit(level: Severity, test_build: bool) -> usize {
    if test_build || matches!(level, Severity::Trace) {
        OWNER_FILE_LIMIT
    } else {
        PUBLIC_FILE_LIMIT
    }
}
const FAILURE_RESERVE: usize = 64 * 1024;
// Leave room for the bounded size-limit record even when only errors fill the log.
const SIZE_LIMIT_RESERVE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinkState {
    Starting,
    Recording,
    SizeLimit,
    Unavailable,
    Closed,
}

#[derive(Clone, Debug)]
pub struct LogStatus {
    pub level: Severity,
    pub folder: Option<PathBuf>,
    pub path: Option<PathBuf>,
    pub state: SinkState,
}

enum Message {
    Record(Record),
    Export(PathBuf, SyncSender<io::Result<()>>),
    Shutdown,
}

pub type Export = Receiver<io::Result<()>>;

enum QueueSender {
    Bounded(SyncSender<Message>),
    Unbounded(mpsc::Sender<Message>),
    #[cfg(test)]
    Lossless(mpsc::Sender<Message>),
}

impl QueueSender {
    fn send(&self, message: Message) -> Result<(), io::ErrorKind> {
        match self {
            Self::Bounded(sender) => sender.send(message),
            Self::Unbounded(sender) => sender.send(message),
            #[cfg(test)]
            Self::Lossless(sender) => sender.send(message),
        }
        .map_err(|_| io::ErrorKind::NotConnected)
    }

    fn try_send(&self, message: Message) -> Result<(), io::ErrorKind> {
        match self {
            Self::Bounded(sender) => sender.try_send(message).map_err(|error| match error {
                TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                TrySendError::Disconnected(_) => io::ErrorKind::NotConnected,
            }),
            Self::Unbounded(_) => self.send(message),
            #[cfg(test)]
            Self::Lossless(_) => self.send(message),
        }
    }

    fn counts_as_routine(&self, severity: Severity) -> bool {
        matches!(self, Self::Bounded(_)) && severity < Severity::Info
    }
}

struct Inner {
    level: Severity,
    status: Mutex<LogStatus>,
    sender: QueueSender,
    routine_pending: AtomicUsize,
    dropped: [AtomicU64; 6],
    accepting: AtomicBool,
}

#[derive(Clone, Copy, Serialize)]
pub(super) struct DroppedBySeverity {
    trace: u64,
    debug: u64,
    info: u64,
    warn: u64,
    error: u64,
    critical: u64,
}

impl Inner {
    fn take_drops(&self) -> Option<Event> {
        let counts = self
            .dropped
            .each_ref()
            .map(|count| count.swap(0, Ordering::Relaxed));
        let [trace, debug, info, warn, error, critical] = counts;
        let dropped = counts.into_iter().fold(0u64, u64::saturating_add);
        (dropped > 0).then_some(Event::QueueOverflow {
            dropped,
            dropped_by_severity: DroppedBySeverity {
                trace,
                debug,
                info,
                warn,
                error,
                critical,
            },
        })
    }
}

#[derive(Clone)]
pub struct SessionLog(Arc<Inner>);

/// Dropping the guard waits for the writer to finish and release its file lock.
#[must_use = "the guard keeps the log worker running for this session"]
pub struct SessionGuard {
    log: SessionLog,
    worker: Option<JoinHandle<()>>,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.log.0.accepting.store(false, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = self.log.0.sender.send(Message::Shutdown);
            let _ = worker.join();
        }
    }
}

static CURRENT: OnceLock<SessionLog> = OnceLock::new();

pub fn current() -> Option<&'static SessionLog> {
    CURRENT.get()
}

pub fn status() -> Option<LogStatus> {
    current().map(SessionLog::status)
}

/// Queue export of the Workbench session to a user-selected path.
pub fn export_current(destination: PathBuf) -> io::Result<Export> {
    current()
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected))?
        .export_current(destination)
}

/// Resolve the shared platform-local data directory for the session logs.
pub fn default_data_root() -> Option<PathBuf> {
    let root = platform_data_root(|key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    });
    #[cfg(debug_assertions)]
    if let Some(root) = &root {
        crate::test_path_guard::check(root);
    }
    root
}

fn platform_data_root(absolute: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if let Some(override_path) = absolute("VARIAX_WORKBENCH_DATA_DIR") {
        return Some(override_path);
    }
    #[cfg(target_os = "windows")]
    return absolute("LOCALAPPDATA").map(|path| path.join("VariaxWorkbench"));
    #[cfg(target_os = "macos")]
    return absolute("HOME").map(|path| path.join("Library/Application Support/VariaxWorkbench"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    return absolute("XDG_DATA_HOME")
        .map(|path| path.join("variax-workbench"))
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share/variax-workbench")));
}

/// Resolve an explicit data directory the same way for Workbench and the CLI.
pub fn data_root(explicit: Option<&Path>) -> Option<PathBuf> {
    match explicit {
        Some(path) => std::path::absolute(path).ok(),
        None => default_data_root(),
    }
}

pub fn legacy_log_folder(root: &Path) -> PathBuf {
    root.join("logs")
}

/// Starts logging for a single application process. File creation is asynchronous.
pub fn start(folder: Option<PathBuf>) -> Option<SessionGuard> {
    if current().is_some() {
        return None;
    }
    let (log, guard) = SessionLog::open(folder, DEFAULT_LEVEL);
    CURRENT.set(log).ok()?;
    Some(guard)
}

impl SessionLog {
    /// Construct an independent sink in an explicitly supplied log folder.
    /// The desktop uses [start] to select and publish its process-wide sink.
    pub fn open(folder: Option<PathBuf>, level: Severity) -> (Self, SessionGuard) {
        let (log, receiver) = Self::channel(folder.clone(), level);
        Self::start_writer(log, folder, receiver)
    }

    /// Capture every record admitted by the severity filter for assertions.
    /// Fixtures that exercise production queue or file limits use the bounded sink.
    #[cfg(test)]
    pub fn open_lossless_for_test(
        folder: Option<PathBuf>,
        level: Severity,
    ) -> (Self, SessionGuard) {
        let (sender, receiver) = mpsc::channel();
        let log = Self::with_sender(folder.clone(), level, QueueSender::Lossless(sender));
        Self::start_writer(log, folder, receiver)
    }

    fn start_writer(
        log: Self,
        folder: Option<PathBuf>,
        receiver: Receiver<Message>,
    ) -> (Self, SessionGuard) {
        #[cfg(test)]
        if let Some(folder) = &folder {
            crate::test_path_guard::check_unit_log(folder);
        }
        let mut guard = SessionGuard {
            log: log.clone(),
            worker: None,
        };
        if let Some(folder) = folder {
            let worker_log = log.clone();
            guard.worker = thread::Builder::new()
                .name("workbench-session-log".into())
                .spawn(move || worker_log.run(&folder, receiver))
                .ok();
        }
        if guard.worker.is_none() {
            log.set_unavailable();
        }
        (log, guard)
    }

    /// Run a scripted producer against the real bounded queue before its
    /// writer starts. The producer can saturate the queue deterministically.
    #[cfg(test)]
    pub(crate) fn capture_with_paused_writer(folder: &Path, produce: impl FnOnce(&Self)) {
        crate::test_path_guard::check_unit_log(folder);
        let (log, receiver) = Self::bounded_channel(Some(folder.into()), Severity::Trace);
        produce(&log);
        thread::scope(|scope| {
            let writer = scope.spawn(|| log.run(folder, receiver));
            log.0.sender.send(Message::Shutdown).unwrap();
            writer.join().unwrap();
        });
    }

    fn channel(folder: Option<PathBuf>, level: Severity) -> (Self, Receiver<Message>) {
        if level == Severity::Trace {
            let (sender, receiver) = mpsc::channel();
            return (
                Self::with_sender(folder, level, QueueSender::Unbounded(sender)),
                receiver,
            );
        }
        Self::bounded_channel(folder, level)
    }

    fn bounded_channel(folder: Option<PathBuf>, level: Severity) -> (Self, Receiver<Message>) {
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let log = Self::with_sender(folder, level, QueueSender::Bounded(sender));
        (log, receiver)
    }

    fn with_sender(folder: Option<PathBuf>, level: Severity, sender: QueueSender) -> Self {
        Self(Arc::new(Inner {
            level,
            status: Mutex::new(LogStatus {
                level,
                folder,
                path: None,
                state: SinkState::Starting,
            }),
            sender,
            routine_pending: AtomicUsize::new(0),
            dropped: Default::default(),
            accepting: AtomicBool::new(true),
        }))
    }

    pub fn status(&self) -> LogStatus {
        self.0.status.lock().unwrap().clone()
    }

    pub(super) fn same_session(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn accepting(&self) -> bool {
        self.0.accepting.load(Ordering::Relaxed)
    }

    /// Queue a point-in-time copy to a user-chosen destination. The worker
    /// serializes it after earlier events. Existing files are preserved.
    /// The UI can poll the returned receiver with `try_recv`.
    pub fn export_current(&self, destination: PathBuf) -> io::Result<Export> {
        let (reply, response) = mpsc::sync_channel(1);
        self.0
            .sender
            .try_send(Message::Export(destination, reply))
            .map_err(io::Error::from)?;
        Ok(response)
    }

    pub fn gui_startup_failed(&self) {
        self.record_gui_startup_failure(Endpoint::Workbench);
    }

    pub fn record_gui_startup_failure(&self, endpoint: Endpoint) {
        self.record(
            Severity::Critical,
            endpoint,
            None,
            None,
            Event::GuiStartupFailed,
        );
    }

    pub(super) fn record(
        &self,
        severity: Severity,
        endpoint: Endpoint,
        operation: Option<OperationId>,
        parent_operation: Option<OperationId>,
        event: Event,
    ) -> bool {
        self.enqueue(
            severity,
            endpoint,
            operation,
            parent_operation,
            event,
            false,
        )
    }

    /// A linked recovery is useful in an ERROR-only log when its error was admitted.
    pub(super) fn record_linked_recovery(
        &self,
        endpoint: Endpoint,
        operation: Option<OperationId>,
        parent_operation: Option<OperationId>,
        event: Event,
    ) {
        self.enqueue(
            Severity::Info,
            endpoint,
            operation,
            parent_operation,
            event,
            true,
        );
    }

    fn enqueue(
        &self,
        severity: Severity,
        endpoint: Endpoint,
        operation: Option<OperationId>,
        parent_operation: Option<OperationId>,
        event: Event,
        include_below_threshold: bool,
    ) -> bool {
        if (severity < self.0.level && !include_below_threshold) || !self.accepting() {
            return false;
        }
        let routine = self.0.sender.counts_as_routine(severity);
        let dropped = &self.0.dropped[severity as usize];
        if routine
            && self
                .0
                .routine_pending
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |pending| {
                    (pending < ROUTINE_CAPACITY).then_some(pending + 1)
                })
                .is_err()
        {
            dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let record = Record {
            unix_ms: unix_ms(),
            severity,
            endpoint,
            operation,
            parent_operation,
            event,
        };
        match self.0.sender.try_send(Message::Record(record)) {
            Ok(()) => true,
            Err(error) => {
                if routine {
                    self.0.routine_pending.fetch_sub(1, Ordering::Relaxed);
                }
                if error == io::ErrorKind::WouldBlock {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
                false
            }
        }
    }

    fn set_unavailable(&self) {
        self.0.accepting.store(false, Ordering::Relaxed);
        self.0.status.lock().unwrap().state = SinkState::Unavailable;
    }

    fn run(&self, folder: &Path, receiver: Receiver<Message>) {
        let Ok(writer) = Writer::create(folder) else {
            self.set_unavailable();
            return;
        };
        self.run_writer(folder, receiver, writer);
    }

    fn run_writer(&self, folder: &Path, receiver: Receiver<Message>, mut writer: Writer) {
        {
            let mut status = self.0.status.lock().unwrap();
            status.path = Some(writer.path.clone());
            status.state = SinkState::Recording;
        }
        #[cfg(test)]
        {
            writer.lossless = matches!(self.0.sender, QueueSender::Lossless(_));
        }
        prune(folder, &writer.path);
        if self
            .write_milestone(&mut writer, Event::SessionStarted)
            .is_err()
        {
            self.set_unavailable();
            return;
        }
        let mut since_report = 0;
        while let Ok(message) = receiver.recv() {
            let report = match &message {
                Message::Record(record) => {
                    if self.0.sender.counts_as_routine(record.severity) {
                        self.0.routine_pending.fetch_sub(1, Ordering::Relaxed);
                    }
                    since_report += 1;
                    since_report == DROP_REPORT_INTERVAL
                }
                Message::Export(..) | Message::Shutdown => true,
            };
            if report {
                since_report = 0;
                if let Some(event) = self.0.take_drops()
                    && writer.write(system_record(Severity::Error, event)).is_err()
                {
                    self.set_unavailable();
                    return;
                }
            }
            match message {
                Message::Record(record) => {
                    if writer.write(record).is_err() {
                        self.set_unavailable();
                        return;
                    }
                }
                Message::Export(destination, reply) => {
                    let _ = reply.send(writer.export(&destination));
                }
                Message::Shutdown => {
                    let first = writer.path.clone();
                    let result = self.write_milestone(&mut writer, Event::SessionFinished);
                    if result.and(writer.finish()).is_err() {
                        self.set_unavailable();
                    } else {
                        prune(folder, &first);
                        self.0.status.lock().unwrap().state = SinkState::Closed;
                    }
                    return;
                }
            }
        }
    }

    fn write_milestone(&self, writer: &mut Writer, event: Event) -> io::Result<()> {
        if self.0.level <= Severity::Info {
            writer.write(system_record(Severity::Info, event))?;
        }
        Ok(())
    }
}

fn system_record(severity: Severity, event: Event) -> Record {
    Record {
        unix_ms: unix_ms(),
        severity,
        endpoint: Endpoint::Workbench,
        operation: None,
        parent_operation: None,
        event,
    }
}

struct Writer {
    // Keep the first part locked for the lifetime of the whole session.
    first: File,
    path: PathBuf,
    part: Option<File>,
    part_number: u64,
    session_id: String,
    buffer: Vec<u8>,
    bytes: usize,
    limit: usize,
    #[cfg(test)]
    lossless: bool,
}

impl Writer {
    fn create(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let prefix = format!(".{LOG_PREFIX}{:020}-", unix_ms());
        let file = tempfile::Builder::new()
            .prefix(&prefix)
            .suffix(LOG_SUFFIX)
            .rand_bytes(SESSION_ID_LEN)
            .tempfile_in(folder)?;
        let name = file
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
        let session_id = name
            .strip_prefix(&prefix)
            .and_then(|name| name.strip_suffix(LOG_SUFFIX))
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?
            .to_owned();
        let path = folder.join(&name[1..]);
        file.as_file().try_lock()?;
        let first = file.persist_noclobber(&path).map_err(|error| error.error)?;
        Ok(Self {
            first,
            path,
            part: None,
            part_number: 1,
            session_id,
            buffer: Vec::with_capacity(512),
            bytes: 0,
            limit: FILE_LIMIT,
            #[cfg(test)]
            lossless: false,
        })
    }

    fn write(&mut self, record: Record) -> io::Result<()> {
        self.encode(record)?;
        #[cfg(test)]
        if self.lossless {
            return self.append();
        }

        let reserve = if record.severity >= Severity::Warn {
            SIZE_LIMIT_RESERVE
        } else {
            FAILURE_RESERVE
        };
        let limit = self.limit - reserve;
        if self.bytes + self.buffer.len() > limit {
            let pending = std::mem::take(&mut self.buffer);
            let dropped = pending.len() > self.limit;
            self.encode(system_record(
                Severity::Error,
                Event::SizeLimit {
                    dropped_records: u64::from(dropped),
                    dropped_bytes: if dropped { pending.len() as u64 } else { 0 },
                    next_part: self.part_number.saturating_add(1),
                },
            ))?;
            if self.buffer.len() > self.limit - self.bytes {
                return Err(io::Error::other(
                    "session size marker exceeds the part limit",
                ));
            }
            self.append()?;
            self.rotate()?;
            self.buffer = pending;
        }
        // All current events fit in an empty part. Keep recording if a future
        // event exceeds that budget, with the size marker recording the loss.
        if self.buffer.len() <= limit {
            self.append()?;
        }
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        let next = self
            .part_number
            .checked_add(1)
            .ok_or_else(|| io::Error::other("session log part number overflow"))?;
        let part = tempfile::NamedTempFile::new_in(parent_folder(&self.path))?
            .persist_noclobber(part_path(&self.path, next))
            .map_err(|error| error.error)?;
        self.part = Some(part);
        self.part_number = next;
        self.bytes = 0;
        Ok(())
    }

    fn encode(&mut self, record: Record) -> io::Result<()> {
        #[derive(Serialize)]
        struct Entry<'a> {
            schema: u8,
            session_id: &'a str,
            platform: &'static str,
            version: &'static str,
            build: &'static str,
            revision: &'static str,
            #[serde(flatten)]
            record: Record,
        }
        let build = crate::BUILD_NUMBER;
        let revision = env!("VARIAX_LOG_REVISION");
        self.buffer.clear();
        serde_json::to_writer(
            &mut self.buffer,
            &Entry {
                schema: 1,
                session_id: &self.session_id,
                platform: std::env::consts::OS,
                version: env!("CARGO_PKG_VERSION"),
                build: if !build.is_empty()
                    && build.len() <= 16
                    && build.bytes().all(|byte| byte.is_ascii_digit())
                {
                    build
                } else {
                    "dev"
                },
                revision,
                record,
            },
        )?;
        self.buffer.push(b'\n');
        Ok(())
    }

    fn append(&mut self) -> io::Result<()> {
        let file = self.part.as_mut().unwrap_or(&mut self.first);
        if let Err(error) = file.write_all(&self.buffer) {
            let _ = file.set_len(self.bytes as u64);
            return Err(error);
        }
        self.bytes += self.buffer.len();
        Ok(())
    }

    fn finish(self) -> io::Result<()> {
        // Explicit unlock also releases the lock if a forked child still has
        // a duplicate of the first part's descriptor.
        self.first.unlock()
    }

    fn export(&mut self, destination: &Path) -> io::Result<()> {
        publish_copy(destination, |copy| {
            copy_open_part(&mut self.first, copy)?;
            if let Some(part) = self.part.as_mut() {
                for number in 2..self.part_number {
                    io::copy(
                        &mut crate::open_regular_file(&part_path(&self.path, number))?,
                        copy,
                    )?;
                }
                copy_open_part(part, copy)?;
            }
            Ok(())
        })
    }
}

fn copy_open_part(source: &mut File, destination: &mut File) -> io::Result<()> {
    source.rewind()?;
    let copied = io::copy(source, destination);
    source.seek(SeekFrom::End(0))?;
    copied?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn writer_releases_lock_even_with_a_duplicate_descriptor() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = small_writer(directory.path());
        let path = writer.path.clone();
        // A fork before exec can retain a reference to the writer's open
        // file description. A duplicate reproduces that lifetime without a race.
        let duplicate = writer.first.try_clone().unwrap();
        assert_eq!(inspect_selected(&path).unwrap(), SelectedLogStatus::InUse);

        for _ in 0..48 {
            writer
                .write(system_record(Severity::Info, Event::SessionStarted))
                .unwrap();
        }
        let continuation = part_path(&path, 2);
        assert_eq!(
            inspect_selected(&continuation).unwrap(),
            SelectedLogStatus::InUse
        );
        writer
            .write(system_record(Severity::Info, Event::SessionFinished))
            .unwrap();
        writer.finish().unwrap();
        assert_eq!(
            inspect_selected(&continuation).unwrap(),
            SelectedLogStatus::Snapshot {
                finished: true,
                size_limit: true,
            }
        );
        drop(duplicate);
    }

    #[test]
    fn trace_and_debug_flood_preserves_ordered_connection_records_and_reports_drops() {
        use crate::session_log::{ConnectionOutcome, ConnectionRoute, ConnectionStage, Operation};

        let dir = tempfile::tempdir().unwrap();
        let (log, receiver) = SessionLog::bounded_channel(Some(dir.path().into()), Severity::Trace);
        let op = Operation::with_log(&log, Endpoint::Variax);
        let route = ConnectionRoute::LinuxVariaxViaPodxtUsb;
        for _ in 0..ROUTINE_CAPACITY + 70 {
            log.record(
                Severity::Trace,
                Endpoint::Workbench,
                None,
                None,
                Event::SessionStarted,
            );
        }
        for _ in 0..32 {
            op.connection(route, ConnectionStage::Scan, ConnectionOutcome::Started);
        }
        use line6_devices::family::variax::diagnostic::{
            Observation as VariaxFacts, Operation as Phase,
        };
        use line6_devices::session::{Observation, Outcome, RequestKind, RouteClass, Stage};
        let report = |stage, outcome, request_kind| {
            op.transport(Observation {
                stage,
                request: None,
                outcome,
                duration: None,
                route: RouteClass::LinuxVariaxViaPodxtUsb,
                request_kind,
                send_size: None,
                received_bytes: None,
                reply_kind: None,
                sequence: None,
            })
        };
        report(Stage::Send, Outcome::Sent, Some(RequestKind::Identity));
        for operation in [Phase::Preflight, Phase::PresetReturn, Phase::LibrarySweep] {
            report(
                Stage::Variax(VariaxFacts {
                    operation,
                    retry: false,
                    reply: None,
                    reason: None,
                    ordinal: None,
                    preset: None,
                    counts: None,
                }),
                Outcome::Succeeded,
                None,
            );
        }
        report(Stage::Release, Outcome::Succeeded, None);
        op.connection(
            route,
            ConnectionStage::Sweep,
            ConnectionOutcome::FreshLibrary,
        );
        op.checked_release(true, std::time::Duration::ZERO);
        op.connection(route, ConnectionStage::Follow, ConnectionOutcome::Resumed);
        op.finished(false);
        log.gui_startup_failed();
        log.0.sender.try_send(Message::Shutdown).unwrap();
        log.run(dir.path(), receiver);

        let records: Vec<serde_json::Value> = fs::read_to_string(log.status().path.unwrap())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let important: Vec<_> = records
            .iter()
            .filter(|row| row["operation"].is_u64() || row["category"] == "gui_startup_failed")
            .map(|row| {
                (
                    row["severity"].as_str().unwrap(),
                    row["category"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            important,
            [
                ("INFO", "transport"),
                ("INFO", "transport"),
                ("INFO", "transport"),
                ("INFO", "transport"),
                ("INFO", "transport"),
                ("INFO", "connection"),
                ("INFO", "checked_release"),
                ("INFO", "connection"),
                ("ERROR", "operation_finished"),
                ("CRITICAL", "gui_startup_failed"),
            ]
        );
        let observations: Vec<_> = records
            .iter()
            .filter_map(|row| row.get("observation"))
            .map(|facts| {
                facts["variax"]["operation"]
                    .as_str()
                    .unwrap_or_else(|| facts["stage"].as_str().unwrap())
            })
            .collect();
        assert_eq!(
            observations,
            [
                "Send",
                "Preflight",
                "PresetReturn",
                "LibrarySweep",
                "Release"
            ]
        );
        let drops: Vec<_> = records
            .iter()
            .filter(|row| row["category"] == "queue_overflow")
            .collect();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0]["dropped"], 102);
        assert_eq!(
            drops[0]["dropped_by_severity"],
            serde_json::json!({
                "trace": 70, "debug": 32, "info": 0, "warn": 0, "error": 0, "critical": 0
            })
        );
    }

    #[test]
    fn error_level_reports_queue_overflow_with_severity_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (log, receiver) = SessionLog::channel(Some(dir.path().into()), Severity::Error);
        let op = crate::session_log::Operation::with_log(&log, Endpoint::Workbench);
        for _ in 0..QUEUE_CAPACITY {
            op.finished(false);
        }
        op.finished(false);
        log.gui_startup_failed();
        op.finished(true);

        thread::scope(|scope| {
            scope.spawn(|| log.run(dir.path(), receiver));
            log.0.sender.send(Message::Shutdown).unwrap();
        });

        let contents = fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = contents
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), QUEUE_CAPACITY + 1);
        assert!(rows.iter().all(|row| row["severity"] == "ERROR"));
        let drops = rows
            .iter()
            .find(|row| row["category"] == "queue_overflow")
            .unwrap();
        assert_eq!(drops["dropped"], 2);
        assert_eq!(
            drops["dropped_by_severity"],
            serde_json::json!({
                "trace": 0, "debug": 0, "info": 0, "warn": 0, "error": 1, "critical": 1
            })
        );
    }

    #[test]
    fn lossless_capture_keeps_all_routine_records_past_the_production_limits() {
        let directory = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
        let pairs = 49_152;
        for _ in 0..pairs {
            for severity in [Severity::Trace, Severity::Debug] {
                log.record(
                    severity,
                    Endpoint::Workbench,
                    None,
                    None,
                    Event::SessionStarted,
                );
            }
        }
        drop(guard);

        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(text.len() > FILE_LIMIT);
        assert_eq!(text.matches(r#""severity":"TRACE""#).count(), pairs);
        assert_eq!(text.matches(r#""severity":"DEBUG""#).count(), pairs);
        assert!(!text.contains(r#""category":"queue_overflow""#));
        assert!(!text.contains(r#""category":"size_limit""#));
    }

    #[test]
    fn trace_production_queue_keeps_a_burst_before_the_writer_starts() {
        let directory = tempfile::tempdir().unwrap();
        let (log, receiver) = SessionLog::channel(Some(directory.path().into()), Severity::Trace);
        assert!(matches!(log.0.sender, QueueSender::Unbounded(_)));
        let count = QUEUE_CAPACITY * 8;
        for _ in 0..count {
            for severity in [Severity::Trace, Severity::Warn] {
                log.record(
                    severity,
                    Endpoint::Workbench,
                    None,
                    None,
                    Event::SessionStarted,
                );
            }
        }
        log.0.sender.send(Message::Shutdown).unwrap();
        log.run(directory.path(), receiver);
        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert_eq!(text.matches("\"severity\":\"TRACE\"").count(), count);
        assert_eq!(text.matches("\"severity\":\"WARN\"").count(), count);
        assert!(!text.contains("\"category\":\"queue_overflow\""));
        assert_eq!(log.status().state, SinkState::Closed);
    }

    fn small_writer(folder: &Path) -> Writer {
        let mut writer = Writer::create(folder).unwrap();
        writer.limit = FAILURE_RESERVE + 4096;
        writer
    }

    fn parts(writer: &Writer) -> Vec<PathBuf> {
        std::iter::once(writer.path.clone())
            .chain((2..=writer.part_number).map(|number| part_path(&writer.path, number)))
            .collect()
    }

    fn rows(path: &Path) -> Vec<serde_json::Value> {
        fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn file_limits_follow_public_owner_and_test_builds() {
        assert_eq!(file_limit(Severity::Error, false), PUBLIC_FILE_LIMIT);
        assert_eq!(file_limit(Severity::Trace, false), OWNER_FILE_LIMIT);
        assert_eq!(file_limit(Severity::Error, true), OWNER_FILE_LIMIT);
    }

    #[test]
    fn file_bound_reserves_space_for_severe_events_in_each_part() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = small_writer(directory.path());
        let info = system_record(Severity::Info, Event::SessionStarted);
        writer.encode(info).unwrap();
        let info_len = writer.buffer.len();
        for part in 1..=2 {
            assert_eq!(writer.part_number, part);
            while writer.bytes + info_len <= writer.limit - FAILURE_RESERVE {
                writer.write(info).unwrap();
            }
            for level in [Severity::Warn, Severity::Error, Severity::Critical] {
                writer
                    .write(system_record(level, Event::GuiStartupFailed))
                    .unwrap();
                assert_eq!(writer.part_number, part);
            }
            assert!(writer.bytes > writer.limit - FAILURE_RESERVE);
            writer.write(info).unwrap();
        }

        let parts = parts(&writer);
        assert_eq!(parts.len(), 3);
        for path in &parts[..2] {
            let records = rows(path);
            let tail = &records[records.len() - 4..];
            assert_eq!(tail[0]["severity"], "WARN");
            assert_eq!(tail[1]["severity"], "ERROR");
            assert_eq!(tail[2]["severity"], "CRITICAL");
            assert_eq!(tail[3]["category"], "size_limit");
            assert_eq!(tail[3]["severity"], "ERROR");
            assert!(fs::metadata(path).unwrap().len() <= writer.limit as u64);
        }
        assert_eq!(rows(&parts[2]).len(), 1);
        assert_eq!(rows(&parts[2])[0]["severity"], "INFO");
    }

    #[test]
    fn file_filled_with_errors_rotates_and_still_records_the_size_limit() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = small_writer(directory.path());
        let event = system_record(Severity::Error, Event::GuiStartupFailed);
        for _ in 0..1000 {
            writer.write(event).unwrap();
        }
        let parts = parts(&writer);
        assert!(parts.len() > 2);
        let mut total = 0;
        for (index, path) in parts.iter().enumerate() {
            let bytes = fs::read(path).unwrap();
            assert!(bytes.len() <= writer.limit);
            assert_eq!(bytes.last(), Some(&b'\n'));
            let records = rows(path);
            assert!(
                records
                    .iter()
                    .all(|row| row["session_id"] == writer.session_id)
            );
            let closed_part = index + 1 < parts.len();
            let markers = records.iter().filter(|row| row["category"] == "size_limit");
            assert_eq!(markers.count(), usize::from(closed_part));
            if closed_part {
                assert_eq!(records.last().unwrap()["category"], "size_limit");
                assert_eq!(records.last().unwrap()["severity"], "ERROR");
                assert_eq!(records.last().unwrap()["dropped_records"], 0);
                assert_eq!(records.last().unwrap()["dropped_bytes"], 0);
                assert_eq!(records.last().unwrap()["next_part"], index as u64 + 2);
            }
            total += records.len() - usize::from(closed_part);
        }
        assert_eq!(total, 1000);
    }

    #[test]
    fn active_and_closed_exports_copy_all_parts_in_order() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("logs");
        let mut writer = small_writer(&folder);
        for _ in 0..100 {
            writer
                .write(system_record(Severity::Info, Event::SessionStarted))
                .unwrap();
        }
        let parts = parts(&writer);
        assert!(parts.len() > 2);
        assert_eq!(session_files(&folder).unwrap(), vec![writer.path.clone()]);
        let continuation = &parts[1];
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for part in &parts {
                assert_eq!(fs::metadata(part).unwrap().permissions().mode() & 0o077, 0);
            }
        }
        assert_eq!(
            inspect_selected(continuation).unwrap(),
            SelectedLogStatus::InUse
        );
        #[cfg(unix)]
        let alias = {
            let alias = directory.path().join("continuation-alias.jsonl");
            std::os::unix::fs::symlink(continuation, &alias).unwrap();
            assert_eq!(inspect_selected(&alias).unwrap(), SelectedLogStatus::InUse);
            alias
        };
        let live = directory.path().join("live.jsonl");
        assert_eq!(
            export_selected(continuation, &live).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!live.exists());
        let read_parts = || {
            parts
                .iter()
                .flat_map(|part| fs::read(part).unwrap())
                .collect::<Vec<_>>()
        };
        writer.export(&live).unwrap();
        assert_eq!(fs::read(&live).unwrap(), read_parts());
        assert_eq!(
            writer.export(&live).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );

        writer
            .write(system_record(Severity::Info, Event::SessionFinished))
            .unwrap();
        let parts = self::parts(&writer);
        writer.finish().unwrap();
        let expected: Vec<u8> = parts
            .iter()
            .flat_map(|part| fs::read(part).unwrap())
            .collect();
        let closed = directory.path().join("closed.jsonl");
        export_selected(continuation, &closed).unwrap();
        assert_eq!(fs::read(&closed).unwrap(), expected);
        #[cfg(unix)]
        {
            let aliased_export = directory.path().join("aliased.jsonl");
            export_selected(&alias, &aliased_export).unwrap();
            assert_eq!(fs::read(aliased_export).unwrap(), expected);
        }
        for source in [&parts[0], continuation, &closed] {
            assert_eq!(
                inspect_selected(source).unwrap(),
                SelectedLogStatus::Snapshot {
                    finished: true,
                    size_limit: true,
                }
            );
        }

        let invalid_copy = directory.path().join("invalid.jsonl");
        fs::write(continuation, b"broken JSONL").unwrap();
        assert_eq!(
            export_selected(&parts[0], &invalid_copy)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert!(!invalid_copy.exists());
        assert_eq!(fs::read(&closed).unwrap(), expected);
    }

    #[test]
    fn queued_export_and_shutdown_keep_recording_through_rotation() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("logs");
        let writer = small_writer(&folder);
        let first = writer.path.clone();
        let (log, receiver) = SessionLog::channel(Some(folder.clone()), Severity::Trace);
        let worker_log = log.clone();
        let guard = SessionGuard {
            log: log.clone(),
            worker: Some(thread::spawn(move || {
                worker_log.run_writer(&folder, receiver, writer)
            })),
        };
        for _ in 0..50 {
            log.record(
                Severity::Info,
                Endpoint::Workbench,
                None,
                None,
                Event::GuiStartupFailed,
            );
        }
        let live = directory.path().join("live.jsonl");
        log.export_current(live.clone())
            .unwrap()
            .recv()
            .unwrap()
            .unwrap();
        let status = log.status();
        assert_eq!(status.state, SinkState::Recording);
        assert_eq!(status.path.as_deref(), Some(first.as_path()));
        assert!(part_path(&first, 2).exists());
        let records = rows(&live);
        assert_eq!(
            records
                .iter()
                .filter(|row| row["category"] == "gui_startup_failed")
                .count(),
            50
        );
        assert!(records.iter().any(|row| row["category"] == "size_limit"));
        assert_eq!(records.last().unwrap()["category"], "gui_startup_failed");

        drop(guard);
        assert_eq!(log.status().state, SinkState::Closed);
        assert_eq!(
            inspect_selected(&first).unwrap(),
            SelectedLogStatus::Snapshot {
                finished: true,
                size_limit: true
            },
        );
    }

    fn empty_session(folder: &Path, stamp: u64) -> [PathBuf; 3] {
        let first = folder.join(format!("{LOG_PREFIX}{stamp:020}-abcdef{LOG_SUFFIX}"));
        let parts = [first.clone(), part_path(&first, 2), part_path(&first, 3)];
        for path in &parts {
            File::create(path).unwrap();
        }
        parts
    }

    #[test]
    fn third_session_prunes_only_the_oldest_complete_group() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path();
        let oldest = empty_session(folder, 1);
        let previous = empty_session(folder, 2);
        let foreign = folder.join("notes.jsonl");
        fs::write(&foreign, "keep").unwrap();
        let (log, guard) = SessionLog::open(Some(folder.into()), Severity::Error);
        drop(guard);
        let current = log.status().path.unwrap();
        assert!(oldest.iter().all(|path| !path.exists()));
        assert!(previous.iter().all(|path| path.exists()));
        assert!(current.exists());
        assert_eq!(fs::read_to_string(foreign).unwrap(), "keep");
    }

    #[test]
    fn retention_preserves_an_active_session_and_prunes_whole_sessions() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path();
        let active_parts = empty_session(folder, 1);
        let active = File::options()
            .read(true)
            .write(true)
            .open(&active_parts[0])
            .unwrap();
        active.lock().unwrap();
        let retired = (2..=16)
            .map(|stamp| empty_session(folder, stamp))
            .collect::<Vec<_>>();
        let other = folder.join("backup.jsonl");
        fs::write(&other, "retained").unwrap();
        let (log, guard) = SessionLog::open(Some(folder.into()), Severity::Error);
        drop(guard);

        let anchors = session_files(folder).unwrap();
        assert_eq!(anchors.len(), 2);
        assert!(anchors.contains(&log.status().path.unwrap()));
        assert!(active_parts.iter().all(|part| part.exists()));
        assert_eq!(fs::read_to_string(other).unwrap(), "retained");
        for session in &retired {
            for part in session {
                assert!(!part.exists(), "{part:?}");
            }
        }
        active.unlock().unwrap();
        drop(SessionLog::open(Some(folder.into()), Severity::Error).1);
        assert!(active_parts.iter().all(|part| !part.exists()));
    }

    #[test]
    fn concurrent_writers_keep_their_rotated_parts_isolated_and_locked() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path();
        for stamp in 1..=10 {
            empty_session(folder, stamp);
        }
        let barrier = std::sync::Barrier::new(2);
        let mut writers = thread::scope(|scope| {
            let run = || {
                barrier.wait();
                let mut writer = small_writer(folder);
                for _ in 0..90 {
                    writer
                        .write(system_record(Severity::Info, Event::SessionStarted))
                        .unwrap();
                }
                prune(folder, &writer.path);
                writer
            };
            let first = scope.spawn(run);
            [run(), first.join().unwrap()]
        });
        assert_eq!(session_files(folder).unwrap().len(), 2);
        for writer in &mut writers {
            let parts = parts(writer);
            assert!(parts.len() > 2);
            assert_eq!(
                inspect_selected(&parts[1]).unwrap(),
                SelectedLogStatus::InUse
            );
            writer
                .write(system_record(Severity::Info, Event::SessionFinished))
                .unwrap();
        }
        let anchors = writers.map(|writer| {
            let first = writer.path.clone();
            writer.finish().unwrap();
            first
        });
        assert_ne!(anchors[0], anchors[1]);
        for (index, anchor) in anchors.iter().enumerate() {
            let output = folder.join(format!("copy-{index}.jsonl"));
            export_selected(anchor, &output).unwrap();
            let records = rows(&output);
            let id = &records[0]["session_id"];
            assert!(records.iter().all(|row| row["session_id"] == *id));
            assert_eq!(
                records
                    .iter()
                    .filter(|row| row["category"] == "session_started")
                    .count(),
                90
            );
            assert_eq!(records.last().unwrap()["category"], "session_finished");
        }
    }
}
