//! Offline durable typed journal, not authenticated provider evidence or live dispatch.
use crate::journal_store::{Error as StoreError, LockedStore};
use infra_core::lifecycle::{Inventory, Journal, Phase, Reject, Row, Snapshot};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

const VERSION: u64 = 2;
const MAX_BYTES: usize = 1_048_576;

#[derive(Debug)]
pub enum Error {
    Storage(StoreError),
    Rejected(Reject),
    InvalidRecord,
    UnresolvedJob,
    MissingJournal,
}
impl From<StoreError> for Error {
    fn from(value: StoreError) -> Self {
        Self::Storage(value)
    }
}
impl From<Reject> for Error {
    fn from(value: Reject) -> Self {
        Self::Rejected(value)
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::CreatePending => "create_pending",
        Phase::Owned => "owned",
        Phase::ExecPending => "exec_pending",
        Phase::CleanupPending => "cleanup_pending",
        Phase::Reconcile => "reconcile",
        Phase::Closed => "closed",
    }
}
fn phase(v: &Value) -> Option<Phase> {
    Some(match v.as_str()? {
        "create_pending" => Phase::CreatePending,
        "owned" => Phase::Owned,
        "exec_pending" => Phase::ExecPending,
        "cleanup_pending" => Phase::CleanupPending,
        "reconcile" => Phase::Reconcile,
        "closed" => Phase::Closed,
        _ => return None,
    })
}
fn record(j: &Journal) -> Value {
    let s = j.snapshot();
    json!({
        "state":phase_name(s.phase),"name":s.name,"account":s.account,
        "request_key":s.request_key,"baseline_ids":s.baseline_ids,"baseline_names":s.baseline_names,
        "resource_id":s.resource_id,"receipt_bound":s.receipt_bound,"ttl":s.ttl
    })
}
fn hash(record: &Value) -> Option<String> {
    let bytes = serde_json::to_vec(record).ok()?;
    Some(format!("{:x}", Sha256::digest(bytes)))
}
fn encode(j: &Journal) -> Option<Vec<u8>> {
    // Validate even states constructed through ordinary transitions before persistence.
    Journal::restore(j.snapshot()).ok()?;
    let r = record(j);
    let checksum = hash(&r)?;
    let bytes =
        serde_json::to_vec(&json!({"version":VERSION,"record":r,"checksum":checksum})).ok()?;
    (bytes.len() <= MAX_BYTES).then_some(bytes)
}
fn strings(v: &Value) -> Option<Vec<String>> {
    let rows = v.as_array()?;
    if rows.len() > 1000 {
        return None;
    }
    rows.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}
fn restore(v: &Value) -> Option<Journal> {
    let ttl = if v["ttl"].is_null() {
        None
    } else {
        let t = v["ttl"].as_array()?;
        if t.len() != 2 {
            return None;
        }
        Some((t[0].as_u64()?, t[1].as_u64()?))
    };
    let resource_id = if v["resource_id"].is_null() {
        None
    } else {
        Some(v["resource_id"].as_str()?.to_owned())
    };
    Journal::restore(Snapshot {
        phase: phase(&v["state"])?,
        name: v["name"].as_str()?.to_owned(),
        account: v["account"].as_str()?.to_owned(),
        request_key: v["request_key"].as_str()?.to_owned(),
        baseline_ids: strings(&v["baseline_ids"])?,
        baseline_names: strings(&v["baseline_names"])?,
        resource_id,
        receipt_bound: v["receipt_bound"].as_bool()?,
        ttl,
    })
    .ok()
}
fn decode(bytes: &[u8]) -> Option<Journal> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let envelope: Value = serde_json::from_slice(bytes).ok()?;
    if envelope["version"].as_u64()? != VERSION
        || envelope["checksum"].as_str()? != hash(&envelope["record"])?
    {
        return None;
    }
    let j = restore(&envelope["record"])?;
    // Require the exact canonical envelope. Reject extra/missing/duplicate keys,
    // alternate formats and noncanonical ordering even with a valid checksum.
    (encode(&j)?.as_slice() == bytes).then_some(j)
}
fn valid(bytes: &[u8]) -> bool {
    decode(bytes).is_some()
}

/// A checked single-host store. No network calls, commands or live permissions.
/// Caller supplies unique request keys and lock token; no automatic lock takeover.
pub struct DurableJournal {
    store: LockedStore,
}
pub enum Event<'a> {
    Receipt {
        key: &'a str,
        row: &'a Row,
        ttl_verified: bool,
        observed_ms: u64,
    },
    Exec {
        row: &'a Row,
        now_ms: u64,
    },
    Cleanup,
    Uncertain,
    Close(Inventory<'a>),
}
impl DurableJournal {
    pub fn acquire(root: &Path, lock_token: &str) -> Result<Self, Error> {
        Ok(Self {
            store: LockedStore::acquire(root, lock_token)?,
        })
    }
    pub fn read(&mut self) -> Result<Option<Journal>, Error> {
        self.store
            .read(valid)?
            .map(|bytes| decode(&bytes).ok_or(Error::InvalidRecord))
            .transpose()
    }
    fn persist(&mut self, j: Journal) -> Result<Journal, Error> {
        let bytes = encode(&j).ok_or(Error::InvalidRecord)?;
        self.store.replace(&bytes, valid)?;
        Ok(j)
    }
    pub fn start(
        &mut self,
        name: &str,
        request_key: &str,
        inventory: &Inventory<'_>,
    ) -> Result<Journal, Error> {
        if self
            .read()?
            .is_some_and(|j| j.blocks_new_jobs() || j.snapshot().request_key == request_key)
        {
            return Err(Error::UnresolvedJob);
        }
        self.persist(Journal::start(name, request_key, inventory)?)
    }
    pub fn apply(&mut self, event: Event<'_>) -> Result<Journal, Error> {
        let mut j = self.read()?.ok_or(Error::MissingJournal)?;
        match event {
            Event::Receipt {
                key,
                row,
                ttl_verified,
                observed_ms,
            } => j.receipt(key, row, ttl_verified, observed_ms)?,
            Event::Exec { row, now_ms } => j.exec(row, now_ms)?,
            Event::Cleanup => j.cleanup()?,
            Event::Uncertain => j.uncertain()?,
            Event::Close(i) => j.close(&i)?,
        }
        self.persist(j)
    }
    pub fn release(self) -> Result<(), Error> {
        Ok(self.store.release(valid)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const NAME: &str = "infra-probe-0123456789abcdef";
    const TOKEN: &str = "fixture-lock-00000001";
    static COUNT: AtomicU64 = AtomicU64::new(0);
    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "infra-typed-{}-{stamp}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn inventory(rows: &[Row]) -> Inventory<'_> {
        Inventory {
            account: "fixture-account",
            complete: true,
            rows,
        }
    }
    fn row() -> Row {
        Row {
            id: "fixture-resource".into(),
            name: NAME.into(),
            account: "fixture-account".into(),
            running: true,
            delete_on_timeout: true,
            deadline_ms: Some(3_600_001),
        }
    }
    #[test]
    fn child_lock_probe() {
        let Some(root) = std::env::var_os("INFRA_TEST_JOURNAL_ROOT") else {
            return;
        };
        let mode = std::env::var("INFRA_TEST_JOURNAL_MODE").unwrap();
        let root = PathBuf::from(root);
        if mode == "held" {
            assert!(matches!(
                DurableJournal::acquire(&root, "fixture-child-00000001"),
                Err(Error::Storage(StoreError::LockHeld))
            ));
        } else {
            assert_eq!(mode, "abandon");
            let _held = DurableJournal::acquire(&root, "fixture-child-00000001").unwrap();
            // No explicit release: process exit must retain the lock.
        }
    }
    #[test]
    fn independent_process_contention_and_abandoned_lock() {
        let dir = Dir::new();
        let journal = DurableJournal::acquire(&dir.0, TOKEN).unwrap();
        let run = |mode: &str| {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "durable_journal::tests::child_lock_probe"])
                .env_clear()
                .env("INFRA_TEST_JOURNAL_ROOT", &dir.0)
                .env("INFRA_TEST_JOURNAL_MODE", mode)
                .status()
                .unwrap();
            assert!(status.success());
        };
        run("held");
        journal.release().unwrap();
        run("abandon");
        assert!(matches!(
            DurableJournal::acquire(&dir.0, TOKEN),
            Err(Error::Storage(StoreError::LockHeld))
        ));
    }
    #[test]
    fn sha256_known_vector_and_invalid_envelopes() {
        assert_eq!(
            format!("{:x}", Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let j = Journal::start(NAME, "fixture-key", &inventory(&[])).unwrap();
        let bytes = encode(&j).unwrap();
        assert_eq!(decode(&bytes), Some(j));
        let mut v: Value = serde_json::from_slice(&bytes).unwrap();
        v["record"]["name"] = json!("modified");
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_none());
        v["checksum"] = json!(hash(&v["record"]).unwrap());
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_none());
        let mut v: Value = serde_json::from_slice(&bytes).unwrap();
        v["extra"] = json!(true);
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_none());
        assert!(decode(b"{}").is_none());
        assert!(decode(&vec![b' '; MAX_BYTES + 1]).is_none());
    }
    #[test]
    fn durable_transitions_reopen_and_verified_absence() {
        let dir = Dir::new();
        let mut j = DurableJournal::acquire(&dir.0, TOKEN).unwrap();
        j.start(NAME, "fixture-key", &inventory(&[])).unwrap();
        assert!(j.start(NAME, "other-key", &inventory(&[])).is_err());
        j.release().unwrap();
        let mut j = DurableJournal::acquire(&dir.0, "fixture-lock-00000002").unwrap();
        assert_eq!(j.read().unwrap().unwrap().phase(), Phase::CreatePending);
        let r = row();
        j.apply(Event::Receipt {
            key: "fixture-key",
            row: &r,
            ttl_verified: true,
            observed_ms: 1,
        })
        .unwrap();
        assert!(
            j.apply(Event::Exec {
                row: &r,
                now_ms: 300_001
            })
            .is_err()
        );
        j.apply(Event::Exec { row: &r, now_ms: 2 }).unwrap();
        j.apply(Event::Cleanup).unwrap();
        assert!(j.apply(Event::Close(inventory(&[r]))).is_err());
        assert_eq!(
            j.apply(Event::Close(inventory(&[]))).unwrap().phase(),
            Phase::Closed
        );
        assert!(j.start(NAME, "fixture-key", &inventory(&[])).is_err());
        j.release().unwrap();
    }
    #[test]
    fn uncertain_receipt_never_retries_or_claims_cleanup() {
        let dir = Dir::new();
        let mut j = DurableJournal::acquire(&dir.0, TOKEN).unwrap();
        j.start(NAME, "fixture-key", &inventory(&[])).unwrap();
        j.apply(Event::Uncertain).unwrap();
        assert!(j.apply(Event::Cleanup).is_err());
        assert!(j.apply(Event::Close(inventory(&[]))).is_err());
        assert!(j.start(NAME, "new-key", &inventory(&[])).is_err());
        j.release().unwrap();
    }
    #[test]
    fn legacy_and_corrupt_records_fail_closed() {
        let dir = Dir::new();
        fs::write(dir.0.join("journal.json"), b"{}").unwrap();
        assert!(matches!(
            DurableJournal::acquire(&dir.0, TOKEN),
            Err(Error::Storage(StoreError::LegacyJournal))
        ));
        let dir = Dir::new();
        let mut j = DurableJournal::acquire(&dir.0, TOKEN).unwrap();
        j.start(NAME, "fixture-key", &inventory(&[])).unwrap();
        fs::write(dir.0.join("journal.snapshot"), b"{}").unwrap();
        assert!(j.read().is_err());
        assert!(j.release().is_err());
        assert!(dir.0.join("exclusive.lock").exists());
    }
}
