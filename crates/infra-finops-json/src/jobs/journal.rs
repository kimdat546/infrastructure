//! Durable single-host job journal (format v2: canonical JSON + SHA-256,
//! atomic rename, fsync, exclusive lock file). Trusted private directory only;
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
const VERSION: u64 = 2;
const LOCK: &str = "lock";
const MAX_RECORD: u64 = 256 * 1024;
const MAX_EVENTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Intent persisted; dispatch request outcome not yet recorded.
    Intent,
    /// Dispatch accepted (HTTP 2xx); run not yet identified.
    Dispatched,
    /// Our run identified by correlation id; not yet terminal.
    Running,
    /// Run reached a terminal GitHub conclusion.
    Completed,
    /// GitHub definitively refused the dispatch (4xx); no run was created.
    Rejected,
    /// Ambiguous outcome. Never re-dispatched automatically.
    Unresolved,
    /// Operator confirmed no run exists for this correlation id.
    Abandoned,
}

impl State {
    /// Active records block any new dispatch for the same job.
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Intent | Self::Dispatched | Self::Running | Self::Unresolved
        )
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
    pub run_started_at: Option<String>,
    pub run_updated_at: Option<String>,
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

/// Held while mutating the journal. Removed on normal return or unwind;
/// a hard crash leaves it in place on purpose (never stolen automatically).
pub struct LockGuard {
    path: PathBuf,
    token: String,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if fs::read_to_string(&self.path).is_ok_and(|t| t == self.token) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Journal {
    /// Opens (creating 0700 if missing) a private journal directory.
    pub fn open(root: &Path) -> Result<Self, Error> {
        match fs::symlink_metadata(root) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                DirBuilder::new().recursive(true).mode(0o700).create(root)?;
            }
            Err(_) => return Err(Error::Io),
            Ok(_) => {}
        }
        let journal = Self { root: root.into() };
        journal.check_root()?;
        Ok(journal)
    }

    fn check_root(&self) -> Result<fs::Metadata, Error> {
        let meta = fs::symlink_metadata(&self.root)?;
        if !meta.is_dir() || meta.mode() & 0o077 != 0 {
            return Err(Error::PrivateDirectory);
        }
        Ok(meta)
    }

    pub fn lock(&self, token: &str) -> Result<LockGuard, Error> {
        let root = self.check_root()?;
        let path = self.root.join(LOCK);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(Error::LockHeld),
            Err(_) => return Err(Error::Io),
        };
        let guard = LockGuard {
            path,
            token: token.into(),
        };
        if file.metadata()?.uid() != root.uid() {
            return Err(Error::PrivateDirectory);
        }
        file.write_all(token.as_bytes())?;
        file.sync_all()?;
        sync_dir(&self.root)?;
        Ok(guard)
    }

    fn path(&self, cid: &str) -> PathBuf {
        self.root.join(format!("{cid}.json"))
    }

    pub fn save(&self, _lock: &LockGuard, record: &Record) -> Result<(), Error> {
        if !valid_cid(&record.cid) {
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
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let name = entry?.file_name();
            let name = name.to_str().ok_or(Error::Unexpected)?;
            if name == LOCK {
                continue;
            }
            match name.strip_suffix(".json") {
                Some(cid) if valid_cid(cid) => out.push(self.load(cid)?),
                _ => return Err(Error::Unexpected),
            }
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
            run_started_at: None,
            run_updated_at: None,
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
        let journal = Journal::open(&dir.0).unwrap();
        let lock = journal.lock("t1").unwrap();
        assert_eq!(journal.lock("t2").err(), Some(Error::LockHeld));
        let record = sample("m3-0123456789abcdef");
        journal.save(&lock, &record).unwrap();
        assert_eq!(journal.load(&record.cid).unwrap(), record);
        assert_eq!(journal.list().unwrap().len(), 1);
        drop(lock);
        assert!(journal.lock("t3").is_ok());

        let path = dir.0.join("m3-0123456789abcdef.json");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("intent", "abandoned");
        fs::write(&path, text).unwrap();
        assert_eq!(journal.load(&record.cid).err(), Some(Error::Corrupt));
        assert_eq!(journal.list().err(), Some(Error::Corrupt));
    }

    #[test]
    fn interrupted_write_and_open_permissions_fail_closed() {
        let dir = TempDir::new("perm");
        let journal = Journal::open(&dir.0).unwrap();
        fs::write(dir.0.join("m3-0123456789abcdef.json.tmp"), b"{}").unwrap();
        assert_eq!(journal.list().err(), Some(Error::Unexpected));
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(journal.lock("t").err(), Some(Error::PrivateDirectory));
    }
}
