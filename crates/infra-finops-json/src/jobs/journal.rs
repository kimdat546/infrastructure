//! Durable single-host job journal (format v3: canonical JSON + SHA-256,
//! atomic rename, fsync, OS writer lock). Trusted private directory only;
//! not a distributed lease. Any unexpected or corrupt entry fails closed.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const FORMAT: &str = "infra-job-journal";
const VERSION: u64 = 3;
const MAX_RECORDS: usize = 512;
const MAX_RECORD: u64 = 256 * 1024;
const MAX_EVENTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Intent persisted; dispatch request outcome not yet recorded.
    Intent,
    /// Dispatch returned a persistent run id, verify it on every read.
    Running,
    /// Run reached a terminal GitHub conclusion.
    Completed,
    /// GitHub definitively refused the dispatch (4xx); no run was created.
    Rejected,
    /// Ambiguous outcome. Never re-dispatched automatically.
    Unresolved,
}

impl State {
    /// Active records block any new dispatch across the workflow.
    pub fn active(self) -> bool {
        matches!(self, Self::Intent | Self::Running | Self::Unresolved)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at: String,
    pub state: State,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub cid: String,
    pub job: String,
    pub repo: String,
    pub workflow: String,
    pub ref_name: String,
    pub commit_sha: String,
    pub workflow_sha256: String,
    pub inputs: BTreeMap<String, String>,
    pub state: State,
    pub created_at: String,
    pub updated_at: String,
    pub timeout_minutes: u64,
    pub deadline_unix: u64,
    pub run_id: Option<u64>,
    pub run_attempt: Option<u64>,
    pub run_url: Option<String>,
    pub run_status: Option<String>,
    pub conclusion: Option<String>,
    pub cancel_deadline_unix: Option<u64>,
    pub job_id: Option<u64>,
    pub artifacts_verified: bool,
    pub cancel_requested: bool,
    pub timed_out: bool,
    pub jobs_verified: Option<bool>,
    pub detail: Option<String>,
    pub quota: Value,
    pub events: Vec<Event>,
}

impl Record {
    pub fn transition(&mut self, state: State, detail: &str, at: String) {
        self.state = state;
        self.note(detail, at);
    }

    pub fn note(&mut self, detail: &str, at: String) {
        self.detail = Some(detail.into());
        self.updated_at = at.clone();
        if self.events.len() >= MAX_EVENTS {
            self.events.remove(1);
        }
        self.events.push(Event {
            at,
            state: self.state,
            detail: detail.into(),
        });
    }
}

#[derive(Debug, PartialEq)]
pub enum Error {
    NotInitialized,
    PrivateDirectory,
    LockHeld,
    Corrupt,
    Unexpected,
    NotFound,
    Io,
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotInitialized => "journal_missing_or_uninitialized",
            Self::PrivateDirectory => "journal_directory_not_private",
            Self::LockHeld => "journal_lock_held",
            Self::Corrupt => "journal_record_corrupt",
            Self::Unexpected => "journal_unexpected_entry",
            Self::NotFound => "journal_record_not_found",
            Self::Io => "journal_io_error",
        }
    }
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}

pub fn valid_cid(cid: &str) -> bool {
    cid.len() == 19
        && cid.starts_with("m3-")
        && cid[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn digest(record: &Value) -> String {
    // serde_json maps are ordered, so re-serialising a Value is canonical.
    let bytes = serde_json::to_vec(record).unwrap_or_default();
    format!("{:x}", Sha256::digest(bytes))
}

fn sync_dir(path: &Path) -> Result<(), Error> {
    File::open(path)?.sync_all()?;
    Ok(())
}

pub struct Journal {
    root: PathBuf,
}

/// A crash drops only the kernel lock, never the durable reservation.
pub struct LockGuard(File);

impl Drop for LockGuard {
    fn drop(&mut self) {
        // Closing our descriptor alone may leave the lock on a copy
        // inherited during a concurrent fork. Release it before close.
        let _ = self.0.unlock();
    }
}

impl Journal {
    pub fn read_only(root: &Path) -> Self {
        Self { root: root.into() }
    }

    fn ledger(&self) -> PathBuf {
        self.root.with_file_name("m3-reservations")
    }

    fn header(&self) -> Result<String, Error> {
        let m = self.check_root()?;
        Ok(format!("{FORMAT} {VERSION} {} {}\n", m.dev(), m.ino()))
    }

    /// Explicit one-time bootstrap only. Refuse an existing directory or ledger.
    pub fn init(root: &Path) -> Result<Self, Error> {
        let journal = Self { root: root.into() };
        let parent = root.parent().ok_or(Error::PrivateDirectory)?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
        journal.check_parent()?;
        if journal.ledger().try_exists()? || root.try_exists()? {
            return Err(Error::Unexpected);
        }
        DirBuilder::new().mode(0o700).create(root)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(journal.ledger())?;
        file.write_all(journal.header()?.as_bytes())?;
        file.sync_all()?;
        sync_dir(parent)?;
        Self::open(root)
    }

    pub fn open(root: &Path) -> Result<Self, Error> {
        let journal = Self { root: root.into() };
        if !root.try_exists()? || !journal.ledger().try_exists()? {
            return Err(Error::NotInitialized);
        }
        journal.check_ledger()?;
        Ok(journal)
    }

    fn check_parent(&self) -> Result<(), Error> {
        let meta = fs::symlink_metadata(self.root.parent().ok_or(Error::PrivateDirectory)?)?;
        if !meta.is_dir() || meta.mode() & 0o022 != 0 {
            return Err(Error::PrivateDirectory);
        }
        Ok(())
    }

    fn check_root(&self) -> Result<fs::Metadata, Error> {
        self.check_parent()?;
        let meta = fs::symlink_metadata(&self.root)?;
        if !meta.is_dir() || meta.mode() & 0o077 != 0 {
            return Err(Error::PrivateDirectory);
        }
        Ok(meta)
    }

    fn check_ledger(&self) -> Result<fs::Metadata, Error> {
        let meta = fs::symlink_metadata(self.ledger())?;
        if !meta.is_file()
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
            || meta.uid() != self.check_root()?.uid()
            || meta.len() > (MAX_RECORDS * 20 + 128) as u64
        {
            return Err(Error::PrivateDirectory);
        }
        Ok(meta)
    }

    pub fn lock(&self) -> Result<LockGuard, Error> {
        self.check_ledger()?;
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .open(self.ledger())?;
        file.try_lock().map_err(|e| match e {
            std::fs::TryLockError::WouldBlock => Error::LockHeld,
            std::fs::TryLockError::Error(_) => Error::Io,
        })?;
        let guard = LockGuard(file);
        self.check_lock(&guard)?;
        Ok(guard)
    }

    pub fn check_lock(&self, guard: &LockGuard) -> Result<(), Error> {
        let meta = self.check_ledger()?;
        let held = guard.0.metadata()?;
        if (meta.dev(), meta.ino()) != (held.dev(), held.ino()) {
            return Err(Error::Corrupt);
        }
        Ok(())
    }

    // The independent append-only index detects missing records, even if
    // the entire journal directory was replaced. A torn pair blocks mutation.
    pub fn reserve(&self, lock: &LockGuard, record: &Record) -> Result<(), Error> {
        self.check_lock(lock)?;
        let records = self.list()?;
        if !valid_cid(&record.cid)
            || record.state != State::Intent
            || records.len() >= MAX_RECORDS
            || records
                .iter()
                .any(|r| r.cid == record.cid || r.state.active())
        {
            return Err(Error::Unexpected);
        }
        writeln!(&lock.0, "{}", record.cid)?;
        lock.0.sync_all()?;
        self.save(lock, record)
    }

    fn path(&self, cid: &str) -> PathBuf {
        self.root.join(format!("{cid}.json"))
    }

    pub fn save(&self, lock: &LockGuard, record: &Record) -> Result<(), Error> {
        self.check_lock(lock)?;
        if !valid_cid(&record.cid) || record.events.len() > MAX_EVENTS {
            return Err(Error::Corrupt);
        }
        let value = serde_json::to_value(record).map_err(|_| Error::Corrupt)?;
        let envelope = serde_json::json!({
            "format": FORMAT,
            "version": VERSION,
            "sha256": digest(&value),
            "record": value,
        });
        let bytes = serde_json::to_vec_pretty(&envelope).map_err(|_| Error::Corrupt)?;
        if bytes.len() as u64 >= MAX_RECORD {
            return Err(Error::Corrupt);
        }
        let tmp = self.root.join(format!("{}.json.tmp", record.cid));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(&bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, self.path(&record.cid))?;
        sync_dir(&self.root)
    }

    pub fn load(&self, cid: &str) -> Result<Record, Error> {
        if !valid_cid(cid) {
            return Err(Error::NotFound);
        }
        let path = self.path(cid);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::NotFound),
            Err(_) => return Err(Error::Io),
            Ok(meta) => {
                let root = self.check_root()?;
                if !meta.is_file()
                    || meta.mode() & 0o077 != 0
                    || meta.uid() != root.uid()
                    || meta.nlink() != 1
                    || meta.len() > MAX_RECORD
                {
                    return Err(Error::Corrupt);
                }
            }
        }
        let mut bytes = Vec::new();
        File::open(&path)?
            .take(MAX_RECORD + 1)
            .read_to_end(&mut bytes)?;
        let envelope: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt)?;
        let record = &envelope["record"];
        if envelope["format"] != FORMAT
            || envelope["version"] != VERSION
            || envelope["sha256"].as_str() != Some(digest(record).as_str())
        {
            return Err(Error::Corrupt);
        }
        let record: Record = serde_json::from_value(record.clone()).map_err(|_| Error::Corrupt)?;
        if record.cid != cid {
            return Err(Error::Corrupt);
        }
        Ok(record)
    }

    /// Every record; unexpected files (including interrupted writes) fail closed.
    pub fn list(&self) -> Result<Vec<Record>, Error> {
        self.check_root()?;
        self.check_ledger()?;
        let ledger = fs::read_to_string(self.ledger())?;
        let ids = ledger.strip_prefix(&self.header()?).ok_or(Error::Corrupt)?;
        let mut expected = std::collections::BTreeSet::new();
        if !ledger.ends_with('\n')
            || !ids.lines().all(|id| valid_cid(id) && expected.insert(id))
            || expected.len() > MAX_RECORDS
        {
            return Err(Error::Corrupt);
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let name = entry?.file_name();
            let name = name.to_str().ok_or(Error::Unexpected)?;
            match name.strip_suffix(".json") {
                Some(cid) if expected.remove(cid) => out.push(self.load(cid)?),
                _ => return Err(Error::Unexpected),
            }
        }
        if !expected.is_empty() {
            return Err(Error::Corrupt);
        }
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub(crate) struct TempDir(pub PathBuf);
    impl TempDir {
        pub(crate) fn new(tag: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "infra-jobs-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = fs::remove_dir_all(&base);
            Self(base.join("journal"))
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            if let Some(parent) = self.0.parent() {
                let _ = fs::remove_dir_all(parent);
            }
        }
    }

    pub(crate) fn sample(cid: &str) -> Record {
        Record {
            cid: cid.into(),
            job: "m3-probe".into(),
            repo: "o/r".into(),
            workflow: ".github/workflows/m3-probe.yml".into(),
            ref_name: "main".into(),
            commit_sha: "a".repeat(40),
            workflow_sha256: "b".repeat(64),
            inputs: BTreeMap::new(),
            state: State::Intent,
            created_at: "2026-12-19T00:00:00Z".into(),
            updated_at: "2026-12-19T00:00:00Z".into(),
            timeout_minutes: 5,
            deadline_unix: 0,
            run_id: None,
            run_attempt: None,
            run_url: None,
            run_status: None,
            conclusion: None,
            cancel_deadline_unix: None,
            job_id: None,
            artifacts_verified: false,
            cancel_requested: false,
            timed_out: false,
            jobs_verified: None,
            detail: None,
            quota: Value::Null,
            events: vec![],
        }
    }

    #[test]
    fn round_trip_lock_and_tamper_detection() {
        let dir = TempDir::new("journal");
        let journal = Journal::init(&dir.0).unwrap();
        let lock = journal.lock().unwrap();
        assert_eq!(journal.lock().err(), Some(Error::LockHeld));
        let record = sample("m3-0123456789abcdef");
        journal.reserve(&lock, &record).unwrap();
        assert_eq!(journal.load(&record.cid).unwrap(), record);
        assert_eq!(journal.list().unwrap().len(), 1);
        drop(lock);
        assert!(journal.lock().is_ok());

        let path = dir.0.join("m3-0123456789abcdef.json");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("intent", "abandoned");
        fs::write(&path, text).unwrap();
        assert_eq!(journal.load(&record.cid).err(), Some(Error::Corrupt));
        assert_eq!(journal.list().err(), Some(Error::Corrupt));
    }

    #[test]
    fn writer_release_does_not_wait_for_a_duplicated_descriptor() {
        let dir = TempDir::new("duplicate-fd");
        let journal = Journal::init(&dir.0).unwrap();
        let guard = journal.lock().unwrap();
        // Simulate a concurrent process launch holding the same open file
        // description between fork and exec.
        let inherited = guard.0.try_clone().unwrap();
        assert_eq!(journal.lock().err(), Some(Error::LockHeld));
        drop(guard);
        let second = journal.lock().unwrap();
        drop(inherited);
        assert_eq!(journal.lock().err(), Some(Error::LockHeld));
        drop(second);
    }

    #[test]
    fn interrupted_write_and_open_permissions_fail_closed() {
        let dir = TempDir::new("perm");
        let journal = Journal::init(&dir.0).unwrap();
        fs::write(dir.0.join("m3-0123456789abcdef.json.tmp"), b"{}").unwrap();
        assert_eq!(journal.list().err(), Some(Error::Unexpected));
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(journal.lock().err(), Some(Error::PrivateDirectory));
    }
}
