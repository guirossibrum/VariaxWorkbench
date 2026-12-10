use super::OWNER_FILE_LIMIT;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

const RETAINED_SESSIONS: usize = 2;
pub(super) const LOG_PREFIX: &str = "workbench-session-";
pub(super) const LOG_SUFFIX: &str = ".jsonl";
pub(super) const SESSION_ID_LEN: usize = 24;
const PART_SEPARATOR: &str = "-part-";

pub(super) fn part_path(first: &Path, number: u64) -> PathBuf {
    debug_assert!(number >= 2);
    let mut name = first.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("{PART_SEPARATOR}{number:06}{LOG_SUFFIX}"));
    first.with_file_name(name)
}

// The original file name is part 1. It is also the lock anchor and CLI entry.
fn session_name(name: &OsStr) -> Option<(&str, u64)> {
    let stem = name.to_str()?.strip_suffix(LOG_SUFFIX)?;
    let (first, part) = match stem.rsplit_once(PART_SEPARATOR) {
        Some((first, digits)) => {
            let part: u64 = digits.parse().ok()?;
            if part < 2 || digits != format!("{part:06}") {
                return None;
            }
            (first, part)
        }
        None => (stem, 1),
    };
    let (stamp, id) = first.strip_prefix(LOG_PREFIX)?.split_once('-')?;
    (stamp.len() == 20
        && stamp.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(id.len(), 6 | SESSION_ID_LEN)
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
    .then_some((first, part))
}

fn session_groups(folder: &Path) -> io::Result<BTreeMap<PathBuf, Vec<PathBuf>>> {
    let mut groups = BTreeMap::<_, BTreeMap<_, _>>::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let name = entry.file_name();
        if let Some((first, part)) = session_name(&name)
            && entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            let first = folder.join(format!("{first}{LOG_SUFFIX}"));
            groups.entry(first).or_default().insert(part, entry.path());
        }
    }
    Ok(groups
        .into_iter()
        .filter(|(_, parts)| parts.contains_key(&1))
        .map(|(first, parts)| (first, parts.into_values().collect()))
        .collect())
}

/// List the first part of each retained session, oldest first.
pub fn session_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(session_groups(folder)?.into_keys().collect())
}

pub(super) fn prune(folder: &Path, current: &Path) {
    if !session_groups(folder).is_ok_and(|groups| groups.len() > RETAINED_SESSIONS) {
        return;
    }
    // Serialize the count and removals across processes. The first part's own
    // lock protects every part from retention and concurrent offline exports.
    let Ok(maintenance) = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join(".workbench-session-retention.lock"))
    else {
        return;
    };
    if maintenance.lock().is_err() {
        return;
    }
    if let Ok(groups) = session_groups(folder) {
        let mut excess = groups.len().saturating_sub(RETAINED_SESSIONS);
        for (first, parts) in groups {
            if excess == 0 {
                break;
            }
            if first != current
                && let Ok(file) = File::options().read(true).write(true).open(&first)
                && file.try_lock().is_ok()
            {
                // Remove the anchor last so an interrupted cleanup still has
                // a session entry. Only complete removals count toward the cap.
                if parts.iter().rev().all(|path| fs::remove_file(path).is_ok()) {
                    excess -= 1;
                }
                let _ = file.unlock();
            }
        }
    }
    let _ = maintenance.unlock();
}

pub(super) fn publish_copy(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let mut copy = tempfile::NamedTempFile::new_in(parent_folder(destination))?;
    write(copy.as_file_mut())?;
    copy.as_file().sync_all()?;
    copy.persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

pub(super) fn parent_folder(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedLogStatus {
    InUse,
    Snapshot { finished: bool, size_limit: bool },
}

/// Inspect an explicitly selected log. Selecting any part inspects the session.
pub fn inspect_selected(path: &Path) -> io::Result<SelectedLogStatus> {
    match read_snapshot(path, None) {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(SelectedLogStatus::InUse),
        result => result,
    }
}

/// Atomically copy a closed session into one JSONL file, in part order.
pub fn export_selected(source: &Path, destination: &Path) -> io::Result<()> {
    publish_copy(destination, |copy| {
        read_snapshot(source, Some(copy)).map(|_| ())
    })
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Workbench session log")
}

fn read_snapshot(path: &Path, mut copy: Option<&mut File>) -> io::Result<SelectedLogStatus> {
    if !crate::path_facts(path)?.regular_file {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "session log must be a regular file",
        ));
    }
    // Resolve aliases before finding siblings or taking the session lock.
    let path = fs::canonicalize(path)?;
    let named = path.file_name().and_then(session_name);
    let folder = parent_folder(&path);
    let first = match named {
        Some((stem, number)) if number > 1 => folder.join(format!("{stem}{LOG_SUFFIX}")),
        _ => path.clone(),
    };
    if !crate::path_facts(&first)?.regular_file {
        return Err(invalid());
    }
    let file = crate::open_regular_file(&first)?;
    file.try_lock_shared().map_err(io::Error::from)?;

    let mut snapshot = Snapshot::default();
    snapshot.read(&file, &mut copy)?;
    if let Some((stem, _)) = named {
        let first = folder.join(format!("{stem}{LOG_SUFFIX}"));
        if let Some(parts) = session_groups(folder)?.remove(&first) {
            for part in parts.into_iter().skip(1) {
                snapshot.read(crate::open_regular_file(&part)?, &mut copy)?;
            }
        }
    }
    if snapshot.session_id.is_empty() && named.is_none() {
        // A public session file can legitimately contain no ERROR records.
        return Err(invalid());
    }
    Ok(SelectedLogStatus::Snapshot {
        finished: snapshot.finished,
        size_limit: snapshot.size_limit,
    })
}

#[derive(Default)]
struct Snapshot {
    session_id: String,
    finished: bool,
    size_limit: bool,
}

impl Snapshot {
    fn read(&mut self, file: impl Read, copy: &mut Option<&mut File>) -> io::Result<()> {
        #[derive(Deserialize)]
        struct Entry<'a> {
            schema: u8,
            session_id: &'a str,
            category: &'a str,
        }

        // Exports can span several parts. Bound each record in memory while
        // streaming the complete session to the optional destination.
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let bytes = (&mut reader)
                .take(OWNER_FILE_LIMIT as u64 + 1)
                .read_until(b'\n', &mut line)?;
            if bytes == 0 {
                return Ok(());
            }
            if bytes > OWNER_FILE_LIMIT || !line.ends_with(b"\n") {
                return Err(invalid());
            }
            let entry: Entry<'_> = serde_json::from_slice(&line).map_err(|_| invalid())?;
            if entry.schema != 1 || entry.session_id.is_empty() {
                return Err(invalid());
            }
            if self.session_id.is_empty() {
                self.session_id = entry.session_id.into();
            } else if self.session_id != entry.session_id {
                return Err(invalid());
            }
            self.finished = entry.category == "session_finished";
            self.size_limit |= entry.category == "size_limit";
            if let Some(copy) = copy.as_deref_mut() {
                copy.write_all(&line)?;
            }
        }
    }
}
