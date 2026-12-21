//! Offline experiment. Not imported by infra-agent or infra-updater.
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

const SECOND: u64 = 1_000_000_000;
pub const GAP: u64 = 60 * SECOND;
pub const PENDING: &[u8] = b"vps-spacing:in-flight:v1\n";
const MAGIC: &[u8; 8] = b"VPSUB01\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub boot: u128,
    pub mono_ns: u64,
    pub utc_ns: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Busy,
    Storage,
    History,
    Clock,
    TooSoon,
    Indeterminate,
}

impl From<std::io::Error> for Hold {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}

impl Mark {
    // Exact, coherent synthetic clock pairs. Never substitute rounded seconds,
    // a process-relative Instant, or elapsed realtime for same-boot elapsed time.
    fn since(self, prev: Self) -> Result<u64, Hold> {
        let elapsed = self.mono_ns.checked_sub(prev.mono_ns).ok_or(Hold::Clock)?;
        if self.boot == 0
            || self.boot != prev.boot
            || self.utc_ns.checked_sub(prev.utc_ns) != Some(elapsed)
        {
            return Err(Hold::Clock);
        }
        Ok(elapsed)
    }

    pub fn record(self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(self.boot.to_be_bytes());
        bytes.extend(self.mono_ns.to_be_bytes());
        bytes.extend(self.utc_ns.to_be_bytes());
        let digest = Sha256::digest(&bytes);
        bytes.extend_from_slice(&digest);
        bytes
    }
}

fn previous(dir: &Path) -> Result<Mark, Hold> {
    let path = dir.join("bound");
    let m = fs::symlink_metadata(&path)?;
    if !m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0 || m.len() != 72 {
        return Err(Hold::History);
    }
    let mut b = [0u8; 72];
    File::open(path)?.read_exact(&mut b)?;
    if &b[..8] != MAGIC || Sha256::digest(&b[..40])[..] != b[40..] {
        return Err(Hold::History);
    }
    // Fixed-size slices of a checked record, never offsets from input.
    Ok(Mark {
        boot: u128::from_be_bytes(b[8..24].try_into().unwrap()),
        mono_ns: u64::from_be_bytes(b[24..32].try_into().unwrap()),
        utc_ns: u64::from_be_bytes(b[32..40].try_into().unwrap()),
    })
}

fn exclusive(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

fn sync_dir(dir: &Path) -> Result<(), Hold> {
    Ok(File::open(dir)?.sync_all()?)
}

// Same file-sync, rename, directory-sync ordering as infra-updater/pilot.rs.
// Unlike the updater, never reuse/remove an unexpected staging file.
fn replace(dir: &Path, data: &[u8]) -> Result<(), Hold> {
    let path = dir.join("bound.next");
    let mut f = exclusive(&path)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(path, dir.join("bound"))?;
    sync_dir(dir)
}

fn release(dir: &Path) -> Result<(), Hold> {
    fs::remove_file(dir.join("writer"))?;
    sync_dir(dir)
}

/// Exactly one attempt under a private, local, durable directory. The caller
/// supplies trusted clock readings and a synchronous observe+send operation.
/// true means the one attempt is finished and no further emission is possible.
/// false/panic/death is unresolved: no automatic clearing, even after 60s.
pub fn attempt(
    dir: &Path,
    mut clock: impl FnMut() -> Option<Mark>,
    send: impl FnOnce(Mark) -> bool,
) -> Result<(), Hold> {
    let m = fs::symlink_metadata(dir)?;
    if !m.is_dir() || m.mode() & 0o077 != 0 {
        return Err(Hold::Storage);
    }
    // No Drop-unlock: a crashed/uncertain writer leaves an interprocess latch.
    // Never break one based on its age or a possibly recycled PID.
    let owner = exclusive(&dir.join("writer")).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => Hold::Busy,
        _ => Hold::Storage,
    })?;
    owner.sync_all()?;
    sync_dir(dir)?;
    let upper = previous(dir)?;
    let admission = clock().ok_or(Hold::Clock)?;
    if admission.since(upper)? < GAP {
        release(dir)?; // no reservation made and no callback invoked
        return Err(Hold::TooSoon);
    }

    replace(dir, PENDING)?; // durable BEFORE observation/any possible send
    let observed = clock().ok_or(Hold::Clock)?;
    observed.since(admission)?;
    if !send(observed) {
        return Err(Hold::Indeterminate);
    }
    // Reservation/observation time need not be anywhere near completion.
    let end = clock().ok_or(Hold::Clock)?;
    end.since(observed)?;
    replace(dir, &end.record())?;
    release(dir)
}
