//! Offline experiment. Not imported by infra-agent or infra-updater.
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

const SECOND: u64 = 1_000_000_000;
const PPM: u128 = 1_000_000;
const REL_DRIFT_PPM: u128 = 1_000; // UTC vs monotonic rate, fixture contract
// At most 1.000500 monotonic ns per physical ns: exact integer product.
pub const REQUIRED_TICKS: u64 = 60 * SECOND + 30_000_000;
const MAX_WIDTH: u64 = 10_000_000;
const MAX_RES: u64 = 1_000_000;
pub const PENDING: &[u8] = b"vps-spacing:in-flight:v1\n";
const MAGIC: &[u8; 8] = b"VPSUB02\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub boot: u128,
    pub before: u64,
    pub after: u64,
    pub mono_res: u64,
    pub utc_res: u64,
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

// Each reading carries a trusted absolute-error bound in ns (not decimal
// precision). A capture that straddles a boot or changes mono resolution fails.
pub fn capture(
    mut boot: impl FnMut() -> Option<u128>,
    mut mono: impl FnMut() -> Option<(u64, u64)>,
    utc: impl FnOnce() -> Option<(u64, u64)>,
) -> Option<Mark> {
    let first = boot()?;
    let (before, mono_res) = mono()?;
    let (utc_ns, utc_res) = utc()?;
    let (after, last_res) = mono()?;
    if last_res != mono_res || boot()? != first {
        return None;
    }
    let mark = Mark {
        boot: first,
        before,
        after,
        mono_res,
        utc_res,
        utc_ns,
    };
    mark.bounds().ok()?;
    Some(mark)
}

struct Bounds {
    lo: u64,
    hi: u64,
    utc_lo: u64,
    utc_hi: u64,
}

impl Mark {
    fn bounds(self) -> Result<Bounds, Hold> {
        if self.boot == 0
            || !(1..=MAX_RES).contains(&self.mono_res)
            || !(1..=MAX_RES).contains(&self.utc_res)
            || self.after < self.before
        {
            return Err(Hold::Clock);
        }
        let lo = self.before.checked_sub(self.mono_res).ok_or(Hold::Clock)?;
        let hi = self.after.checked_add(self.mono_res).ok_or(Hold::Clock)?;
        if hi - lo > MAX_WIDTH {
            return Err(Hold::Clock);
        }
        Ok(Bounds {
            lo,
            hi,
            utc_lo: self.utc_ns.checked_sub(self.utc_res).ok_or(Hold::Clock)?,
            utc_hi: self.utc_ns.checked_add(self.utc_res).ok_or(Hold::Clock)?,
        })
    }

    // Return only monotonic evidence. UTC is a consistency veto, never credit.
    pub fn since(self, prev: Self) -> Result<u64, Hold> {
        let p = prev.bounds()?;
        let n = self.bounds()?;
        if self.boot != prev.boot || self.before < prev.after || self.utc_ns < prev.utc_ns {
            return Err(Hold::Clock);
        }
        let low = n.lo.saturating_sub(p.hi); // overlapping intervals prove zero
        let high = n.hi - p.lo;
        let utc_low = n.utc_lo.saturating_sub(p.utc_hi);
        let utc_high = n.utc_hi - p.utc_lo;
        // Intersection of feasible elapsed UTC and monotonic-rate intervals.
        // Cross-multiply in u128: even u64::MAX * (1_000_000 + 1_000) fits.
        if u128::from(utc_low) * PPM > u128::from(high) * (PPM + REL_DRIFT_PPM)
            || u128::from(utc_high) * PPM < u128::from(low) * (PPM - REL_DRIFT_PPM)
        {
            return Err(Hold::Clock);
        }
        Ok(low)
    }

    pub fn record(self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(self.boot.to_be_bytes());
        for v in [
            self.before,
            self.after,
            self.utc_ns,
            self.mono_res,
            self.utc_res,
        ] {
            bytes.extend(v.to_be_bytes());
        }
        let digest = Sha256::digest(&bytes);
        bytes.extend_from_slice(&digest);
        bytes
    }
}

fn previous(dir: &Path) -> Result<Mark, Hold> {
    let path = dir.join("bound");
    let m = fs::symlink_metadata(&path)?;
    if !m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0 || m.len() != 96 {
        return Err(Hold::History);
    }
    let mut b = [0u8; 96];
    File::open(path)?.read_exact(&mut b)?;
    if &b[..8] != MAGIC || Sha256::digest(&b[..64])[..] != b[64..] {
        return Err(Hold::History);
    }
    // Fixed-size slices of a checked record, never offsets from input.
    Ok(Mark {
        boot: u128::from_be_bytes(b[8..24].try_into().unwrap()),
        before: u64::from_be_bytes(b[24..32].try_into().unwrap()),
        after: u64::from_be_bytes(b[32..40].try_into().unwrap()),
        utc_ns: u64::from_be_bytes(b[40..48].try_into().unwrap()),
        mono_res: u64::from_be_bytes(b[48..56].try_into().unwrap()),
        utc_res: u64::from_be_bytes(b[56..64].try_into().unwrap()),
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
    if admission.since(upper)? < REQUIRED_TICKS {
        release(dir)?; // no reservation made and no callback invoked
        return Err(Hold::TooSoon);
    }

    replace(dir, PENDING)?; // durable BEFORE observation/any possible send
    let observed = clock().ok_or(Hold::Clock)?;
    observed.since(admission)?;
    if observed.since(upper)? < REQUIRED_TICKS {
        return Err(Hold::Clock); // lost the proof while reserved; keep Pending
    }
    if !send(observed) {
        return Err(Hold::Indeterminate);
    }
    // Reservation/observation time need not be anywhere near completion.
    let end = clock().ok_or(Hold::Clock)?;
    // Pairwise interval compatibility is not transitive. Keep Pending and
    // the writer unless completion is consistent with every earlier capture.
    end.since(observed)?;
    end.since(admission)?;
    end.since(upper)?;
    replace(dir, &end.record())?;
    release(dir)
}
