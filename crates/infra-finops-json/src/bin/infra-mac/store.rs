use super::{Error, Result, evidence, process, recipe, sandbox, source};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub fn local(root: &Path) -> Result<PathBuf> {
    let dir = root.join(".local");
    let m = fs::symlink_metadata(&dir)?;
    if !m.is_dir() || m.uid() != process::uid() || m.mode() & 0o022 != 0 {
        return Err(Error::Identity);
    }
    Ok(dir)
}
pub fn private_dir(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        DirBuilder::new().mode(0o700).create(path)?;
        File::open(path.parent().unwrap())?.sync_all()?;
    }
    directory(path).map(|_| ())
}
pub fn create(path: &Path, bytes: &[u8]) -> Result<File> {
    let mut f = OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(f)
}
pub fn probe_file(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != process::uid()
        || m.mode() & 0o777 != 0o600
        || m.len() != 5
        || fs::read(path)? != b"probe"
    {
        return Err(Error::Identity);
    }
    Ok(())
}

// Keep #36's files and serialization intact. New runs only read these two paths.
const INDEX: &str = "m3-mac-reservation";
const DIR: &str = "m3-mac";
const REQUESTS: &str = "m3-mac-requests";
const LEDGER: &str = "m3-mac-ledger";
const MAX_REQUESTS: usize = 64;
const MAX_LEDGER: usize = 8192;
const LIMIT: Duration = Duration::from_secs(recipe::WALL_SECS as u64);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    id: String,
    source: String,
    toolchain: String,
    dev: u64,
    inode: u64,
    started_unix: u64,
    // Omission preserves every byte of the old checksums / chain links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    binding: Option<recipe::Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_main: Option<String>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Staging,
    Compiler,
    Tests,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Proof {
    binding: recipe::Binding,
    intent_sha256: String,
    tests: Vec<String>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Receipt {
    id: String,
    stage: Stage,
    elapsed_ms: u64,
    error: Option<Error>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof: Option<Proof>,
}

fn encode(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut body = serde_json::to_vec(value).map_err(|_| Error::Evidence)?;
    let digest = Sha256::digest(&body);
    body.extend_from_slice(format!("\n{digest:x}\n").as_bytes());
    if body.len() > 1024 {
        return Err(Error::Evidence);
    }
    Ok(body)
}

fn checked_file(path: &Path, limit: usize) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != process::uid()
        || m.mode() & 0o777 != 0o600
        || m.len() > limit as u64
    {
        return Err(Error::Identity);
    }
    Ok(())
}

fn read<T: serde::de::DeserializeOwned + Serialize>(path: &Path) -> Result<T> {
    checked_file(path, 1024)?;
    let data = fs::read(path)?;
    let rec = serde_json::from_slice(data.split(|b| *b == b'\n').next().unwrap())
        .map_err(|_| Error::Evidence)?;
    if encode(&rec)? != data {
        return Err(Error::Evidence);
    }
    Ok(rec)
}

// A short directory lock serializes admission and snapshot changes. An intent
// lock belongs to one live supervisor for the entire execution. A released
// lock without a verified receipt is never authority to start again.
struct Gate(File);

impl Gate {
    fn acquire(local: &Path, nonblocking: bool) -> Result<Self> {
        let file = File::open(local)?;
        if nonblocking {
            file.try_lock().map_err(|_| Error::Busy)?;
        } else {
            file.lock()?;
        }
        Ok(Self(file))
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn new_id() -> Result<String> {
    let mut random = [0; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| Error::Identity)?;
    Ok(format!("{:032x}", u128::from_be_bytes(random)))
}

fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Error::Io),
    }
}

fn directory(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || m.uid() != process::uid() || m.mode() & 0o777 != 0o700 {
        return Err(Error::Identity);
    }
    Ok(m)
}

impl Intent {
    fn manifest(&self) -> Result<Option<Value>> {
        self.binding
            .as_ref()
            .map(|_| recipe::manifest())
            .transpose()
    }

    fn binding_state(&self) -> &'static str {
        if self.binding.is_some() {
            "project_recipe_v1"
        } else {
            "historical_unbound"
        }
    }
}

struct Entry {
    dir: PathBuf,
    intent: Intent,
    receipt: Option<Receipt>,
    active: bool,
    requested: bool,
}

impl Entry {
    fn legacy(local: &Path) -> Result<Self> {
        Self::load(
            local.join(DIR),
            &local.join(INDEX),
            &[source::LEGACY],
            false,
        )
    }

    fn load(
        dir: PathBuf,
        index: &Path,
        versions: &[source::Version],
        bound: bool,
    ) -> Result<Self> {
        let meta = directory(&dir)?;
        let intent: Intent = read(index)?;
        if bound != intent.binding.is_some()
            || bound != intent.observed_main.is_some()
            || intent
                .observed_main
                .as_ref()
                .is_some_and(|s| !source::commit_oid(s.as_bytes()))
        {
            return Err(Error::Identity);
        }
        if let Some(binding) = &intent.binding
            && (binding != &recipe::approved()
                || intent.source != source::CURRENT.source
                || intent.toolchain != source::CURRENT.toolchain)
        {
            return Err(Error::Identity);
        }
        if meta.dev() != intent.dev
            || meta.ino() != intent.inode
            || !versions
                .iter()
                .any(|v| intent.source == v.source && intent.toolchain == v.toolchain)
            || !valid_id(&intent.id)
        {
            return Err(Error::Identity);
        }
        let file = File::open(index)?;
        let active = match file.try_lock() {
            Ok(()) => {
                file.unlock()?;
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => return Err(Error::Unconfirmed),
        };
        let flag = dir.join("cancel");
        let requested = exists(&flag)?;
        if requested {
            checked_file(&flag, 32)?;
            if fs::read(flag)? != intent.id.as_bytes() {
                return Err(Error::Identity);
            }
        }
        let path = dir.join("receipt");
        let receipt = if exists(&path)? {
            let rec: Receipt = read(&path)?;
            checked_result(&intent, &rec)?;
            if rec.error == Some(Error::Cancelled) && !requested {
                return Err(Error::Evidence);
            }
            Some(rec)
        } else {
            None
        };
        Ok(Self {
            dir,
            intent,
            receipt,
            active,
            requested,
        })
    }

    fn settled(&self) -> bool {
        !self.active
            && self
                .receipt
                .as_ref()
                .is_some_and(|r| r.error != Some(Error::Unconfirmed))
    }

    fn status(&self, cancel: bool) -> Result<Value> {
        if let Some(receipt) = &self.receipt {
            return report(&self.intent, receipt);
        }
        let state = if !self.active {
            "interrupted"
        } else if self.requested {
            "cancel_requested"
        } else if cancel {
            create(&self.dir.join("cancel"), self.intent.id.as_bytes())?;
            "cancel_requested"
        } else {
            "active"
        };
        Ok(
            json!({"state":state,"id":self.intent.id,"source":self.intent.source,"started_unix":self.intent.started_unix,
            "binding":self.intent.binding,"binding_state":self.intent.binding_state(),
            "manifest":self.intent.manifest()?,"proof":null,"observed_main":self.intent.observed_main,
            "toolchain":self.intent.toolchain}),
        )
    }
}

// Each appended digest binds this intent to the previous terminal result.
// Compare both inventories so a missing directory or a truncated log blocks.
fn link(previous: &str, entry: &Entry, next: &Intent) -> Result<String> {
    let mut h = Sha256::new();
    h.update(previous);
    h.update(encode(&entry.intent)?);
    h.update(encode(entry.receipt.as_ref().ok_or(Error::Unconfirmed)?)?);
    h.update(encode(next)?);
    Ok(format!("{:x}", h.finalize()))
}

pub struct History {
    local: PathBuf,
    _gate: Gate,
    entries: Vec<Entry>,
    tail: String,
}

impl History {
    pub fn open(local: &Path, nonblocking: bool) -> Result<Self> {
        Self::read_versions(local, nonblocking, source::REQUEST_VERSIONS)
    }

    fn read_versions(
        local: &Path,
        nonblocking: bool,
        versions: &[source::Version],
    ) -> Result<Self> {
        let gate = Gate::acquire(local, nonblocking)?;
        let legacy = Entry::legacy(local)?;
        let mut history = Self {
            local: local.into(),
            _gate: gate,
            entries: vec![legacy],
            tail: String::new(),
        };
        let root = local.join(REQUESTS);
        let ledger = local.join(LEDGER);
        if !exists(&root)? && !exists(&ledger)? {
            return Ok(history);
        }
        let meta = directory(&root)?;
        checked_file(&ledger, MAX_LEDGER)?;
        let text = fs::read_to_string(&ledger)?;
        if text.is_empty() || !text.ends_with('\n') {
            return Err(Error::Evidence);
        }
        history.tail = anchor(&meta);
        for line in text.split_terminator('\n') {
            let tagged = line.strip_prefix("v2 ");
            if tagged.is_none() && history.latest().intent.binding.is_some() {
                // An old format is a historical prefix, never a downgrade.
                return Err(Error::Evidence);
            }
            let (id, hash) = tagged
                .unwrap_or(line)
                .split_once(' ')
                .ok_or(Error::Evidence)?;
            if !valid_id(id) || history.find(id).is_some() || history.count() >= MAX_REQUESTS {
                return Err(Error::Identity);
            }
            let dir = root.join(id);
            let entry = Entry::load(dir.clone(), &dir.join("intent"), versions, tagged.is_some())?;
            let prior = history.latest();
            if !prior.settled()
                || entry.intent.id != id
                || link(&history.tail, prior, &entry.intent)? != hash
            {
                return Err(Error::Evidence);
            }
            history.tail = hash.into();
            history.entries.push(entry);
        }
        if fs::read_dir(&root)?.count() != history.count() {
            return Err(Error::Evidence);
        }
        Ok(history)
    }

    fn latest(&self) -> &Entry {
        self.entries.last().expect("legacy entry")
    }
    fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.intent.id == id)
    }
    pub fn count(&self) -> usize {
        self.entries.len() - 1
    }

    pub fn available(&self, id: Option<&str>) -> Result<()> {
        if let Some(id) = id {
            if !valid_id(id) {
                return Err(Error::Identity);
            }
            if self.find(id).is_some() {
                return Err(Error::Reserved);
            }
        }
        if self.latest().active {
            return Err(Error::Busy);
        }
        if !self.latest().settled() {
            return Err(Error::Unconfirmed);
        }
        if self.count() >= MAX_REQUESTS {
            return Err(Error::Capacity);
        }
        Ok(())
    }

    pub fn reserve(mut self, id: &str, verified: source::Verified) -> Result<Reservation> {
        self.available(Some(id))?;
        // Refuse drift before creating any directory, intent or ledger line.
        recipe::manifest()?;
        if !source::commit_oid(verified.observed_main.as_bytes()) {
            return Err(Error::Source);
        }
        let root = self.local.join(REQUESTS);
        let ledger = self.local.join(LEDGER);
        if self.count() == 0 {
            DirBuilder::new().mode(0o700).create(&root)?;
            File::open(&self.local)?.sync_all()?;
            self.tail = anchor(&directory(&root)?);
        }
        let dir = root.join(id);
        DirBuilder::new().mode(0o700).create(&dir)?;
        File::open(&root)?.sync_all()?;
        let m = directory(&dir)?;
        let intent = Intent {
            id: id.into(),
            binding: Some(recipe::approved()),
            observed_main: Some(verified.observed_main),
            dev: m.dev(),
            inode: m.ino(),
            source: source::CURRENT.source.into(),
            toolchain: source::CURRENT.toolchain.into(),
            started_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| Error::Io)?
                .as_secs(),
        };
        let file = create(&dir.join("intent"), &encode(&intent)?)?;
        file.try_lock().map_err(|_| Error::Busy)?;
        let digest = link(&self.tail, self.latest(), &intent)?;
        let line = format!("v2 {id} {digest}\n");
        if self.count() == 0 {
            create(&ledger, line.as_bytes())?;
        } else {
            let mut writer = OpenOptions::new().append(true).open(&ledger)?;
            writer.write_all(line.as_bytes())?;
            writer.sync_all()?;
        }
        Ok(Reservation {
            local: self.local,
            tail: digest,
            dir,
            intent,
            _lock: file,
            files: verified.files,
        })
    }
}

fn anchor(m: &fs::Metadata) -> String {
    format!("m3-mac-v1:{}:{}", m.dev(), m.ino())
}

pub fn status(local: &Path, id: Option<&str>, cancel: bool) -> Result<Value> {
    // This explicit read can still recover #36 when the newer ledger is torn.
    if !cancel && id == Some("legacy") {
        let _gate = Gate::acquire(local, false)?;
        return Entry::legacy(local)?.status(false);
    }
    let history = History::open(local, false)?;
    let entry = match id {
        None if !cancel => history.latest(),
        Some(id) => history.find(id).ok_or(Error::Identity)?,
        _ => return Err(Error::Identity),
    };
    if cancel
        && (entry.intent.source == source::LEGACY.source
            || entry.intent.id != history.latest().intent.id)
    {
        return Err(Error::Identity);
    }
    entry.status(cancel)
}

pub struct Reservation {
    local: PathBuf,
    tail: String,
    dir: PathBuf,
    intent: Intent,
    _lock: File,
    files: Vec<Vec<u8>>,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let _ = self._lock.unlock();
    }
}

impl Reservation {
    pub fn run(self, tools: &Path) -> Result<Value> {
        let started = Instant::now();
        let mut stage = Stage::Staging;
        let result = self.execute(tools, &mut stage, started + LIMIT);
        self.finish(stage, started, result)
    }

    fn execute(
        &self,
        tools: &Path,
        stage: &mut Stage,
        until: Instant,
    ) -> Result<evidence::Verified> {
        let dir = &self.dir;
        let cancelled = || exists(&dir.join("cancel")).unwrap_or(true);
        let src = dir.join("src");
        private_dir(&src)?;
        private_dir(&dir.join("work"))?;
        if self.files.len() != source::FILES.len() {
            return Err(Error::Source);
        }
        for path in [
            "crates",
            "crates/infra-core",
            "crates/infra-core/src",
            "crates/infra-core/tests",
            "fixtures",
            "fixtures/migration",
        ] {
            private_dir(&src.join(path))?;
        }
        for ((name, _), data) in source::FILES.iter().zip(&self.files) {
            create(&src.join(name), data)?;
        }
        *stage = Stage::Compiler;
        for step in sandbox::BUILD_STEPS {
            process::run(
                &mut sandbox::compiler(dir, tools, step)?,
                until,
                recipe::STDOUT_BYTES,
                cancelled,
            )?;
            let product = fs::symlink_metadata(dir.join("work").join(step.product()))?;
            if !product.is_file()
                || product.nlink() != 1
                || product.uid() != process::uid()
                || product.mode() & 0o022 != 0
                || !(1..=u64::from(recipe::FILE_BYTES)).contains(&product.len())
            {
                return Err(Error::Evidence);
            }
        }
        *stage = Stage::Tests;
        let output = process::run(
            &mut sandbox::tests(dir, tools)?,
            until,
            recipe::STDOUT_BYTES,
            cancelled,
        )?;
        evidence::verify(&output)
    }

    fn finish(
        self,
        stage: Stage,
        started: Instant,
        result: Result<evidence::Verified>,
    ) -> Result<Value> {
        // Re-open the whole chain under the admission lock. A successful
        // child alone cannot authorize a receipt after loss of ownership.
        let history = History::open(&self.local, false)?;
        let current = history.latest();
        if history.tail != self.tail || !current.active || current.receipt.is_some() {
            return Err(Error::Unconfirmed);
        }
        let elapsed = started.elapsed();
        let (error, tests) = match result {
            Ok(proof) if elapsed < LIMIT => (None, proof.names()),
            Ok(_) => (Some(Error::TimedOut), Vec::new()),
            Err(e) => (Some(e), Vec::new()),
        };
        let receipt = Receipt {
            id: self.intent.id.clone(),
            stage,
            elapsed_ms: elapsed.as_millis() as u64,
            error,
            proof: Some(Proof {
                binding: self.intent.binding.clone().ok_or(Error::Identity)?,
                intent_sha256: recipe::digest(&encode(&self.intent)?),
                tests,
            }),
        };
        if receipt.error == Some(Error::Cancelled) && !current.requested {
            return Err(Error::Evidence);
        }
        checked_result(&current.intent, &receipt)?;
        let path = self.dir.join("receipt");
        create(&path, &encode(&receipt)?)?;
        let persisted: Receipt = read(&path)?;
        if persisted != receipt {
            return Err(Error::Evidence);
        }
        report(&self.intent, &persisted)
    }
}

fn checked_result(intent: &Intent, rec: &Receipt) -> Result<(&'static str, usize)> {
    if intent.id != rec.id {
        return Err(Error::Identity);
    }
    let state = match rec.error {
        Some(Error::TimedOut) => "timed_out",
        Some(Error::Cancelled) => "cancelled",
        Some(Error::Unconfirmed) => "interrupted",
        Some(_) => "failed",
        None if rec.stage == Stage::Tests && u128::from(rec.elapsed_ms) < LIMIT.as_millis() => {
            "passed"
        }
        None => return Err(Error::Evidence),
    };
    match (&intent.binding, &rec.proof) {
        (Some(binding), Some(proof)) => {
            if &proof.binding != binding
                || proof.intent_sha256 != recipe::digest(&encode(intent)?)
                || (state == "passed" && proof.tests.iter().map(String::as_str).ne(evidence::NAMES))
                || (state != "passed" && !proof.tests.is_empty())
            {
                return Err(Error::Evidence);
            }
        }
        (None, None) => {}
        _ => return Err(Error::Evidence),
    }
    let verified = if let Some(proof) = &rec.proof {
        proof.tests.len()
    } else if state != "passed" {
        0
    } else if intent.source == source::PARITY_SOURCE {
        2 // #39 parity receipts predate project binding. Never infer from a newer recipe.
    } else {
        6 // #36–38 stored receipts for the original unit-test recipe.
    };
    Ok((state, verified))
}

fn report(intent: &Intent, rec: &Receipt) -> Result<Value> {
    let (state, verified) = checked_result(intent, rec)?;
    Ok(
        json!({"state":state,"id":intent.id,"source":intent.source,"stage":rec.stage,
        "started_unix":intent.started_unix,"elapsed_ms":rec.elapsed_ms,"error":rec.error,
        "tests_verified":verified,"incremental_provider_usd":0,"toolchain":intent.toolchain,
        "binding":intent.binding,"binding_state":intent.binding_state(),
        "manifest":intent.manifest()?,"proof":rec.proof,"observed_main":intent.observed_main}),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
