//! Single-host snapshot storage primitive for a trusted private directory.
//! Not a distributed lease, authenticated record codec, or execution authority.
//! A future reviewed codec must verify version, SHA-256 and typed invariants.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 1_048_576;
const LOCK: &str = "exclusive.lock";
const TEMP: &str = "journal.tmp";
const SNAPSHOT: &str = "journal.snapshot";

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    PrivateDirectory,
    InvalidToken,
    LockHeld,
    LockLost,
    InvalidFile,
    InterruptedWrite,
    LegacyJournal,
    InvalidRecord,
    Poisoned,
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
fn exists(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn private_file(path: &Path, uid: u32, limit: u64) -> Result<Vec<u8>, Error> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file()
        || meta.uid() != uid
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
        || meta.len() > limit
    {
        return Err(Error::InvalidFile);
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    if opened.ino() != meta.ino() || opened.dev() != meta.dev() {
        return Err(Error::InvalidFile);
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::InvalidFile);
    }
    Ok(bytes)
}
fn sync_dir(path: &Path) -> Result<(), Error> {
    File::open(path)?.sync_all()?;
    Ok(())
}
fn valid_token(token: &str) -> bool {
    (16..=80).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Lock is intentionally retained on drop/crash; only explicit successful release removes it.
/// A lock never permits real dispatch by itself. The root and all ancestors must be trusted;
/// this primitive does not defend against a hostile same-UID process or network filesystem.
pub struct LockedStore {
    root: PathBuf,
    token: String,
    uid: u32,
    root_dev: u64,
    root_ino: u64,
    poisoned: bool,
}
impl LockedStore {
    /// Root must already exist, be owner-private and not be a symlink.
    /// Token is supplied by the caller; production requires a reviewed unique nonce source.
    pub fn acquire(root: &Path, token: &str) -> Result<Self, Error> {
        if !valid_token(token) {
            return Err(Error::InvalidToken);
        }
        let meta = fs::symlink_metadata(root)?;
        if !meta.is_dir() || meta.mode() & 0o077 != 0 {
            return Err(Error::PrivateDirectory);
        }
        let root = root.canonicalize()?;
        let resolved = fs::symlink_metadata(&root)?;
        if resolved.dev() != meta.dev() || resolved.ino() != meta.ino() {
            return Err(Error::PrivateDirectory);
        }
        let mut lock = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.join(LOCK))
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(Error::LockHeld),
            Err(e) => return Err(e.into()),
        };
        // On any error retain the lock for manual inspection, never silently steal it.
        if lock.metadata()?.uid() != meta.uid() {
            return Err(Error::PrivateDirectory);
        }
        lock.write_all(token.as_bytes())?;
        lock.sync_all()?;
        sync_dir(&root)?;
        let store = Self {
            root,
            token: token.into(),
            uid: meta.uid(),
            root_dev: meta.dev(),
            root_ino: meta.ino(),
            poisoned: false,
        };
        store.check_lock()?;
        Ok(store)
    }
    fn check_lock(&self) -> Result<(), Error> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        let meta = fs::symlink_metadata(&self.root)?;
        if !meta.is_dir()
            || meta.uid() != self.uid
            || meta.mode() & 0o077 != 0
            || meta.dev() != self.root_dev
            || meta.ino() != self.root_ino
        {
            return Err(Error::PrivateDirectory);
        }
        if private_file(&self.root.join(LOCK), self.uid, 80)? != self.token.as_bytes() {
            return Err(Error::LockLost);
        }
        // A previous JS-format journal must never be mistaken for an empty store.
        if exists(&self.root.join("journal.json"))? {
            return Err(Error::LegacyJournal);
        }
        for entry in fs::read_dir(&self.root)? {
            if entry?
                .file_name()
                .to_string_lossy()
                .starts_with("journal.tmp-")
            {
                return Err(Error::InterruptedWrite);
            }
        }
        if exists(&self.root.join(TEMP))? {
            return Err(Error::InterruptedWrite);
        }
        Ok(())
    }
    fn read_checked(&self, validate: &impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>, Error> {
        self.check_lock()?;
        let path = self.root.join(SNAPSHOT);
        if !exists(&path)? {
            return Ok(None);
        }
        let bytes = private_file(&path, self.uid, MAX_BYTES)?;
        if !validate(&bytes) {
            return Err(Error::InvalidRecord);
        }
        Ok(Some(bytes))
    }
    /// Validation is mandatory; supplied by the codec layer, not implemented here.
    pub fn read(&mut self, validate: impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>, Error> {
        let result = self.read_checked(&validate);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// Replace an opaque validated snapshot. Never overwrites an invalid prior snapshot.
    pub fn replace(&mut self, bytes: &[u8], validate: impl Fn(&[u8]) -> bool) -> Result<(), Error> {
        let result = (|| {
            self.read_checked(&validate)?;
            if bytes.is_empty() || bytes.len() as u64 > MAX_BYTES || !validate(bytes) {
                return Err(Error::InvalidRecord);
            }
            let temp = self.root.join(TEMP);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, self.root.join(SNAPSHOT))?;
            sync_dir(&self.root)?;
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// Explicitly release only a healthy lock and a codec-validated snapshot.
    /// Business-level closure and reservation settlement remain separate requirements.
    pub fn release(self, validate: impl Fn(&[u8]) -> bool) -> Result<(), Error> {
        self.read_checked(&validate)?;
        fs::remove_file(self.root.join(LOCK))?;
        sync_dir(&self.root)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    const TOKEN: &str = "mock-token-00000001";
    const OTHER: &str = "mock-token-00000002";
    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "infra-native-test-{}-{stamp}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    // Deliberately fake fixture codec. Not SHA-256 and not safe for a real journal.
    fn valid(bytes: &[u8]) -> bool {
        matches!(bytes, b"mock:pending" | b"mock:closed")
    }
    #[test]
    fn roundtrip_and_explicit_release() {
        let dir = TestDir::new();
        let mut store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        assert_eq!(store.read(valid).unwrap(), None);
        store.replace(b"mock:pending", valid).unwrap();
        store.replace(b"mock:closed", valid).unwrap();
        assert_eq!(store.read(valid).unwrap(), Some(b"mock:closed".to_vec()));
        store.release(valid).unwrap();
        let mut next = LockedStore::acquire(&dir.0, OTHER).unwrap();
        assert_eq!(next.read(valid).unwrap(), Some(b"mock:closed".to_vec()));
        next.release(valid).unwrap();
    }
    #[test]
    fn lock_contention_and_drop_do_not_steal() {
        let dir = TestDir::new();
        let store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        assert!(matches!(
            LockedStore::acquire(&dir.0, OTHER),
            Err(Error::LockHeld)
        ));
        drop(store);
        assert!(matches!(
            LockedStore::acquire(&dir.0, OTHER),
            Err(Error::LockHeld)
        ));
    }
    #[test]
    fn interrupted_write_stays_blocked() {
        let dir = TestDir::new();
        let mut store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        fs::write(dir.0.join(TEMP), b"interrupted").unwrap();
        assert!(matches!(store.read(valid), Err(Error::InterruptedWrite)));
        assert!(store.release(valid).is_err());
        assert!(dir.0.join(LOCK).exists());
    }
    #[test]
    fn corrupt_snapshot_cannot_be_overwritten() {
        let dir = TestDir::new();
        let mut store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        store.replace(b"mock:pending", valid).unwrap();
        fs::write(dir.0.join(SNAPSHOT), b"corrupt").unwrap();
        assert!(matches!(
            store.replace(b"mock:closed", valid),
            Err(Error::InvalidRecord)
        ));
        assert!(store.release(valid).is_err());
        assert_eq!(fs::read(dir.0.join(SNAPSHOT)).unwrap(), b"corrupt");
    }
    #[test]
    fn rejects_public_root_and_symlink_snapshot() {
        let dir = TestDir::new();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            LockedStore::acquire(&dir.0, TOKEN),
            Err(Error::PrivateDirectory)
        ));
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
        let mut store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        symlink(dir.0.join(LOCK), dir.0.join(SNAPSHOT)).unwrap();
        assert!(matches!(store.read(valid), Err(Error::InvalidFile)));
    }
    #[test]
    fn lost_lock_and_oversized_record_block() {
        let dir = TestDir::new();
        let mut store = LockedStore::acquire(&dir.0, TOKEN).unwrap();
        fs::write(dir.0.join(LOCK), OTHER).unwrap();
        assert!(matches!(store.read(valid), Err(Error::LockLost)));
        let other = TestDir::new();
        let mut store = LockedStore::acquire(&other.0, TOKEN).unwrap();
        assert!(matches!(
            store.replace(&vec![0; MAX_BYTES as usize + 1], |_| true),
            Err(Error::InvalidRecord)
        ));
    }
}
