use super::{DEFAULT_LEVEL, Endpoint, Event, OperationId, Record, Severity, unix_ms};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};

const QUEUE_CAPACITY: usize = 1024;
const ROUTINE_CAPACITY: usize = QUEUE_CAPACITY * 3 / 4;
const DROP_REPORT_INTERVAL: usize = 128;
const FILE_LIMIT: usize = 4 * 1024 * 1024;
const FAILURE_RESERVE: usize = 64 * 1024;
// Leave room for the bounded size-limit record even when only errors fill the log.
const SIZE_LIMIT_RESERVE: usize = 512;
const RETAINED_SESSIONS: usize = 8;
const LOG_PREFIX: &str = "workbench-session-";
const LOG_SUFFIX: &str = ".jsonl";
const SESSION_ID_LEN: usize = 24;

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
    #[cfg(test)]
    Lossless(mpsc::Sender<Message>),
}

impl QueueSender {
    fn send(&self, message: Message) -> Result<(), io::ErrorKind> {
        match self {
            Self::Bounded(sender) => sender.send(message),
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
            #[cfg(test)]
            Self::Lossless(_) => self.send(message),
        }
    }

    fn counts_as_routine(&self, severity: Severity) -> bool {
        #[cfg(test)]
        if matches!(self, Self::Lossless(_)) {
            return false;
        }
        severity < Severity::Info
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
    platform_data_root(|key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    })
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

pub fn log_folder(root: &Path) -> PathBuf {
    root.join("logs")
}

/// Starts logging for a single application process. File creation is asynchronous.
pub fn start(data_root: Option<PathBuf>) -> Option<SessionGuard> {
    if current().is_some() {
        return None;
    }
    let folder = data_root.as_deref().map(log_folder);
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
        let (log, receiver) = Self::channel(Some(folder.into()), Severity::Trace);
        produce(&log);
        thread::scope(|scope| {
            let writer = scope.spawn(|| log.run(folder, receiver));
            log.0.sender.send(Message::Shutdown).unwrap();
            writer.join().unwrap();
        });
    }

    fn channel(folder: Option<PathBuf>, level: Severity) -> (Self, Receiver<Message>) {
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
        self.record(
            Severity::Critical,
            Endpoint::Workbench,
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
    ) {
        if severity < self.0.level || !self.accepting() {
            return;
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
            return;
        }
        let record = Record {
            unix_ms: unix_ms(),
            severity,
            endpoint,
            operation,
            parent_operation,
            event,
        };
        if let Err(error) = self.0.sender.try_send(Message::Record(record)) {
            if routine {
                self.0.routine_pending.fetch_sub(1, Ordering::Relaxed);
            }
            if error == io::ErrorKind::WouldBlock {
                dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn set_unavailable(&self) {
        self.0.accepting.store(false, Ordering::Relaxed);
        self.0.status.lock().unwrap().state = SinkState::Unavailable;
    }

    fn run(&self, folder: &Path, receiver: Receiver<Message>) {
        let Ok(mut writer) = Writer::create(folder) else {
            self.set_unavailable();
            return;
        };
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
                    if writer.limited {
                        self.0.status.lock().unwrap().state = SinkState::SizeLimit;
                    }
                }
                Message::Export(destination, reply) => {
                    let _ = reply.send(writer.export(&destination));
                }
                Message::Shutdown => {
                    let result = self
                        .write_milestone(&mut writer, Event::SessionFinished)
                        .and_then(|()| {
                            prune(folder, &writer.path);
                            writer.finish()
                        });
                    if result.is_err() {
                        self.set_unavailable();
                    } else {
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
    file: File,
    path: PathBuf,
    session_id: String,
    buffer: Vec<u8>,
    bytes: usize,
    limited: bool,
    #[cfg(test)]
    lossless: bool,
}

impl Writer {
    fn create(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let prefix = format!("{LOG_PREFIX}{:020}-", unix_ms());
        let file = tempfile::Builder::new()
            .prefix(&prefix)
            .suffix(LOG_SUFFIX)
            .rand_bytes(SESSION_ID_LEN)
            .tempfile_in(folder)?;
        let session_id = file
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(&prefix))
            .and_then(|name| name.strip_suffix(LOG_SUFFIX))
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?
            .to_owned();
        file.as_file().try_lock()?;
        let (file, path) = file.keep().map_err(|error| error.error)?;
        Ok(Self {
            file,
            path,
            session_id,
            buffer: Vec::with_capacity(512),
            bytes: 0,
            limited: false,
            #[cfg(test)]
            lossless: false,
        })
    }

    fn write(&mut self, record: Record) -> io::Result<()> {
        #[cfg(test)]
        if self.lossless {
            self.encode(record)?;
            return self.append();
        }
        if self.limited && record.severity < Severity::Warn {
            return Ok(());
        }
        self.encode(record)?;
        let limit = if record.severity >= Severity::Warn {
            FILE_LIMIT - if self.limited { 0 } else { SIZE_LIMIT_RESERVE }
        } else {
            FILE_LIMIT - FAILURE_RESERVE
        };
        if self.bytes + self.buffer.len() <= limit {
            self.append()?;
        } else if !self.limited {
            self.limited = true;
            self.encode(system_record(Severity::Error, Event::SizeLimit))?;
            if self.bytes + self.buffer.len() <= FILE_LIMIT {
                self.append()?;
            }
        }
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
        if let Err(error) = self.file.write_all(&self.buffer) {
            let _ = self.file.set_len(self.bytes as u64);
            return Err(error);
        }
        self.bytes += self.buffer.len();
        Ok(())
    }

    fn finish(self) -> io::Result<()> {
        // Records are written directly to the file. Unlock explicitly because a
        // child between fork and exec can still hold an inherited descriptor.
        self.file.unlock()
    }

    fn export(&mut self, destination: &Path) -> io::Result<()> {
        publish_copy(destination, |copy| {
            self.file.seek(SeekFrom::Start(0))?;
            let copied = io::copy(&mut (&mut self.file).take(self.bytes as u64), copy);
            self.file.seek(SeekFrom::Start(self.bytes as u64))?;
            copied?;
            Ok(())
        })
    }
}

fn publish_copy(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut copy = tempfile::NamedTempFile::new_in(parent)?;
    write(copy.as_file_mut())?;
    copy.as_file().sync_all()?;
    copy.persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

fn session_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_prefix(LOG_PREFIX))
        .and_then(|name| name.strip_suffix(LOG_SUFFIX))
        .and_then(|name| name.split_once('-'))
        .is_some_and(|(stamp, id)| {
            stamp.len() == 20
                && stamp.bytes().all(|byte| byte.is_ascii_digit())
                && matches!(id.len(), 6 | SESSION_ID_LEN)
                && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// List retained Workbench session files by name, oldest first.
pub fn session_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut sessions = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        if session_name(&entry.file_name()) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            sessions.push(entry.path());
        }
    }
    sessions.sort_unstable();
    Ok(sessions)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedLogStatus {
    InUse,
    Snapshot { finished: bool, size_limit: bool },
}

/// Inspect an explicitly selected file. A writer's lock indicates that the
/// desktop owns the current log, so only the desktop can obtain its snapshot.
pub fn inspect_selected(path: &Path) -> io::Result<SelectedLogStatus> {
    match read_snapshot(path) {
        Ok((status, _)) => Ok(status),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(SelectedLogStatus::InUse),
        Err(error) => Err(error),
    }
}

/// Copy a previously written session log without changing the original.
pub fn export_selected(source: &Path, destination: &Path) -> io::Result<()> {
    let (_, bytes) = read_snapshot(source)?;
    publish_copy(destination, |copy| copy.write_all(&bytes))
}

fn read_snapshot(path: &Path) -> io::Result<(SelectedLogStatus, Vec<u8>)> {
    if !crate::path_facts(path)?.regular_file {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "session log must be a regular file",
        ));
    }
    let file = crate::open_regular_file(path)?;
    file.try_lock_shared().map_err(io::Error::from)?;

    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid Workbench session log");
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > FILE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "session log exceeds the 4 MiB limit",
        ));
    }

    let mut finished = false;
    let mut size_limit = false;
    if bytes.is_empty() {
        // A public session can legitimately have no records at its ERROR level.
        if !path.file_name().is_some_and(session_name) {
            return Err(invalid());
        }
    } else {
        #[derive(Deserialize)]
        struct Entry<'a> {
            schema: u8,
            session_id: &'a str,
            category: &'a str,
        }

        let records = bytes.strip_suffix(b"\n").ok_or_else(invalid)?;
        let mut session_id = None;
        for line in records.split(|byte| *byte == b'\n') {
            let entry: Entry<'_> = serde_json::from_slice(line).map_err(|_| invalid())?;
            if entry.schema != 1
                || entry.session_id.is_empty()
                || *session_id.get_or_insert(entry.session_id) != entry.session_id
            {
                return Err(invalid());
            }
            finished = entry.category == "session_finished";
            size_limit |= entry.category == "size_limit";
        }
    }
    Ok((
        SelectedLogStatus::Snapshot {
            finished,
            size_limit,
        },
        bytes,
    ))
}

fn prune(folder: &Path, current: &Path) {
    let Ok(sessions) = session_files(folder) else {
        return;
    };
    let mut excess = sessions.len().saturating_sub(RETAINED_SESSIONS);
    // Active writers keep their own files locked. If more than eight
    // sessions are running, the cap is re-applied as active sessions close.
    for old in sessions {
        if excess == 0 {
            break;
        }
        if old != current
            && let Ok(file) = File::options().read(true).write(true).open(&old)
            && file.try_lock().is_ok()
            && fs::remove_file(&old).is_ok()
        {
            excess -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn writer_releases_lock_even_with_a_duplicate_descriptor() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = Writer::create(directory.path()).unwrap();
        let path = writer.path.clone();
        // A fork before exec can retain a reference to the writer's open
        // file description. A duplicate reproduces that lifetime without a race.
        let duplicate = writer.file.try_clone().unwrap();
        assert_eq!(inspect_selected(&path).unwrap(), SelectedLogStatus::InUse);

        writer
            .write(system_record(Severity::Info, Event::SessionFinished))
            .unwrap();
        writer.finish().unwrap();
        assert_eq!(
            inspect_selected(&path).unwrap(),
            SelectedLogStatus::Snapshot {
                finished: true,
                size_limit: false,
            }
        );
        drop(duplicate);
    }

    #[test]
    fn trace_and_debug_flood_preserves_ordered_connection_records_and_reports_drops() {
        use crate::session_log::{ConnectionOutcome, ConnectionRoute, ConnectionStage, Operation};

        let dir = tempfile::tempdir().unwrap();
        let (log, receiver) = SessionLog::channel(Some(dir.path().into()), Severity::Trace);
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
        let pairs = 16_384;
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
    fn file_bound_reserves_space_for_severe_events() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = Writer::create(directory.path()).unwrap();
        let info = system_record(Severity::Info, Event::SessionStarted);
        for _ in 0..50_000 {
            writer.write(info).unwrap();
        }
        assert!(writer.limited);
        let high = system_record(Severity::Critical, Event::GuiStartupFailed);
        writer.write(high).unwrap();
        let first_contents = fs::read_to_string(&writer.path).unwrap();
        assert_eq!(
            first_contents
                .matches("\"category\":\"size_limit\"")
                .count(),
            1
        );
        assert!(first_contents.ends_with("\"category\":\"gui_startup_failed\"}\n"));
        for _ in 0..1000 {
            writer.write(high).unwrap();
        }
        let bytes = fs::read(&writer.path).unwrap();
        assert!(bytes.len() <= FILE_LIMIT);
        assert_eq!(bytes.last(), Some(&b'\n'));
    }

    #[test]
    fn file_filled_with_errors_still_records_the_size_limit() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = Writer::create(directory.path()).unwrap();
        let error = system_record(Severity::Error, Event::SessionStarted);
        for _ in 0..50_000 {
            writer.write(error).unwrap();
        }

        assert!(writer.limited);
        let text = fs::read_to_string(writer.path).unwrap();
        assert!(text.len() <= FILE_LIMIT);
        let markers: Vec<serde_json::Value> = text
            .lines()
            .filter(|line| line.contains(r#""category":"size_limit""#))
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0]["severity"], "ERROR");
    }

    #[test]
    fn retention_preserves_an_active_session_and_unrelated_files() {
        let directory = tempfile::tempdir().unwrap();
        let old = directory
            .path()
            .join(format!("{LOG_PREFIX}{:020}-abcdef{LOG_SUFFIX}", 1));
        let active = File::create(&old).unwrap();
        active.lock().unwrap();
        for stamp in 2..=16 {
            let retired = directory
                .path()
                .join(format!("{LOG_PREFIX}{stamp:020}-abcdef{LOG_SUFFIX}"));
            File::create(retired).unwrap();
        }
        let other = directory.path().join("backup.jsonl");
        fs::write(&other, "retained").unwrap();
        let (log, guard) = SessionLog::open(Some(directory.path().into()), Severity::Error);
        drop(guard);
        let current = log.status().path.unwrap();
        assert!(old.exists());
        assert!(current.exists());
        assert_eq!(fs::read_to_string(other).unwrap(), "retained");
        assert_eq!(
            fs::read_dir(directory.path()).unwrap().count(),
            RETAINED_SESSIONS + 1
        );
    }
}
