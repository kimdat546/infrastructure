use super::{Error, Result, evidence, process, sandbox, source};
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
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || m.uid() != process::uid() || m.mode() & 0o777 != 0o700 {
        return Err(Error::Identity);
    }
    Ok(())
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
pub fn reserved(local: &Path) -> Result<bool> {
    Ok(local.join(DIR).try_exists()? || local.join(INDEX).try_exists()?)
}

// One irreversible reservation per pinned build and checkout. Either surviving
// path prevents replay, including a crash between mkdir and syncing the intent.
const INDEX: &str = "m3-mac-reservation";
const DIR: &str = "m3-mac";
const LIMIT: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    id: String,
    source: String,
    toolchain: String,
    dev: u64,
    inode: u64,
    started_unix: u64,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Staging,
    Compiler,
    Tests,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    id: String,
    stage: Stage,
    elapsed_ms: u64,
    error: Option<Error>,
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

fn read<T: serde::de::DeserializeOwned + Serialize>(path: &Path) -> Result<T> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != process::uid()
        || m.mode() & 0o777 != 0o600
        || m.len() > 1024
    {
        return Err(Error::Identity);
    }
    let data = fs::read(path)?;
    let rec = serde_json::from_slice(data.split(|b| *b == b'\n').next().unwrap())
        .map_err(|_| Error::Evidence)?;
    if encode(&rec)? != data {
        return Err(Error::Evidence);
    }
    Ok(rec)
}

struct Reservation {
    dir: PathBuf,
    intent: Intent,
    _lock: File,
}

fn reserve(local: &Path) -> Result<Reservation> {
    if reserved(local)? {
        return Err(Error::Reserved);
    }
    let dir = local.join(DIR);
    DirBuilder::new().mode(0o700).create(&dir)?;
    File::open(local)?.sync_all()?;
    let mut random = [0; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| Error::Identity)?;
    let meta = fs::symlink_metadata(&dir)?;
    let intent = Intent {
        id: format!("{:032x}", u128::from_be_bytes(random)),
        dev: meta.dev(),
        inode: meta.ino(),
        source: source::MAIN.into(),
        toolchain: sandbox::TOOLCHAIN.into(),
        started_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Io)?
            .as_secs(),
    };
    let file = create(&local.join(INDEX), &encode(&intent)?)?;
    file.try_lock().map_err(|_| Error::Reserved)?;
    Ok(Reservation {
        dir,
        intent,
        _lock: file,
    })
}

impl Reservation {
    fn execute(
        &self,
        files: &[Vec<u8>],
        tools: &Path,
        stage: &mut Stage,
        until: Instant,
    ) -> Result<()> {
        let dir = &self.dir;
        let cancelled = || dir.join("cancel").try_exists().unwrap_or(true);
        let src = dir.join("src");
        private_dir(&src)?;
        private_dir(&dir.join("work"))?;
        for ((name, _), data) in source::FILES.iter().zip(files) {
            create(&src.join(name), data)?;
        }
        *stage = Stage::Compiler;
        process::run(&mut sandbox::compiler(dir, tools)?, until, 8192, cancelled)?;
        let binary = fs::symlink_metadata(dir.join("work/core-tests"))?;
        if !binary.is_file()
            || binary.nlink() != 1
            || binary.uid() != process::uid()
            || binary.mode() & 0o022 != 0
            || binary.len() > 32 * 1024 * 1024
        {
            return Err(Error::Evidence);
        }
        *stage = Stage::Tests;
        let output = process::run(&mut sandbox::tests(dir, tools)?, until, 8192, cancelled)?;
        evidence::verify(&output)
    }

    fn finish(&self, stage: Stage, started: Instant, result: Result<()>) -> Result<Value> {
        let elapsed = started.elapsed();
        let receipt = Receipt {
            id: self.intent.id.clone(),
            stage,
            elapsed_ms: elapsed.as_millis() as u64,
            error: result
                .err()
                .or_else(|| (elapsed >= LIMIT).then_some(Error::TimedOut)),
        };
        create(&self.dir.join("receipt"), &encode(&receipt)?)?;
        report(&self.intent, &receipt)
    }
}

fn report(intent: &Intent, rec: &Receipt) -> Result<Value> {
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
    Ok(
        json!({"state":state,"id":intent.id,"source":intent.source,"stage":rec.stage,
        "started_unix":intent.started_unix,"elapsed_ms":rec.elapsed_ms,"error":rec.error,
        "tests_verified":if state=="passed"{6}else{0},"incremental_provider_usd":0}),
    )
}

pub fn run(local: &Path, files: &[Vec<u8>], tools: &Path) -> Result<Value> {
    let res = reserve(local)?;
    let started = Instant::now();
    let mut stage = Stage::Staging;
    let result = res.execute(files, tools, &mut stage, started + LIMIT);
    res.finish(stage, started, result)
}

pub fn status(local: &Path, cancel: Option<&str>) -> Result<Value> {
    let dir = local.join(DIR);
    let meta = fs::symlink_metadata(&dir)?;
    let index = local.join(INDEX);
    let intent: Intent = read(&index)?;
    if !meta.is_dir()
        || meta.uid() != process::uid()
        || meta.mode() & 0o777 != 0o700
        || meta.dev() != intent.dev
        || meta.ino() != intent.inode
        || intent.source != source::MAIN
        || intent.toolchain != sandbox::TOOLCHAIN
        || intent.id.len() != 32
        || !intent.id.bytes().all(|b| b.is_ascii_hexdigit())
        || cancel.is_some_and(|id| id != intent.id)
    {
        return Err(Error::Identity);
    }
    let file = File::open(index)?;
    let active = match file.try_lock() {
        Ok(()) => false,
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(_) => return Err(Error::Unconfirmed),
    };
    if dir.join("receipt").try_exists()? {
        return report(&intent, &read(&dir.join("receipt"))?);
    }
    let flag = dir.join("cancel");
    let state = if !active {
        "interrupted"
    } else if flag.try_exists()? {
        "cancel_requested"
    } else if cancel.is_some() {
        create(&flag, intent.id.as_bytes())?;
        "cancel_requested"
    } else {
        "active"
    };
    Ok(
        json!({"state":state,"id":intent.id,"source":intent.source,"started_unix":intent.started_unix}),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
