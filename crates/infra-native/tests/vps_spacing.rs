//! Synthetic clock/transport only. The deployed binaries do not link this code.
#![cfg(unix)]

#[path = "support/vps_spacing.rs"]
mod guard;

use guard::{GAP, Hold, Mark, PENDING, attempt};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicU32, Ordering};

fn mark(t: u64) -> Mark {
    Mark {
        boot: 21,
        mono_ns: t,
        utc_ns: 1_800_000_000_000_000_000 + t,
    }
}

fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = manifest.parent().unwrap().parent().unwrap();
    let mut root = project.to_path_buf();
    for name in [".local", "vps-spacing-tests"] {
        root.push(name);
        match DirBuilder::new().mode(0o700).create(&root) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("create scratch: {e}"),
        }
        assert!(fs::symlink_metadata(&root).unwrap().is_dir());
    }
    root
}

fn folder() -> (PathBuf, u64) {
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let root = root();
    loop {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let id = (u64::from(process::id()) << 32) | u64::from(serial);
        let dir = root.join(id.to_string());
        match DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return (dir, id),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("create fixture: {e}"),
        }
    }
}

fn seed(dir: &Path, data: &[u8]) {
    // Only the test harness can create a reviewed starting upper bound.
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join("bound"))
        .unwrap();
    f.write_all(data).unwrap();
    f.sync_all().unwrap();
    fs::File::open(dir).unwrap().sync_all().unwrap();
}

fn seeded() -> (PathBuf, u64) {
    let (dir, id) = folder();
    seed(&dir, &mark(0).record());
    (dir, id)
}

fn denied(dir: &Path, t: Mark) -> Result<(), Hold> {
    attempt(dir, || Some(t), |_| panic!("sender must not be called"))
}

#[test]
fn durable_before_send_and_a_late_completion_bounds_the_next_observation() {
    let (dir, _) = seeded();
    assert_eq!(denied(&dir, mark(GAP - 1)), Err(Hold::TooSoon));
    let mut times = [mark(GAP), mark(4 * GAP), mark(8 * GAP)].into_iter();
    let result = attempt(
        &dir,
        || times.next(),
        |observed| {
            assert_eq!(observed, mark(4 * GAP)); // arbitrary delay AFTER reservation
            assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
            assert!(dir.join("writer").is_file());
            true
        },
    );
    assert_eq!(result, Ok(()));
    assert_eq!(fs::read(dir.join("bound")).unwrap(), mark(8 * GAP).record());
    assert_eq!(denied(&dir, mark(8 * GAP + 1)), Err(Hold::TooSoon));
    assert_eq!(denied(&dir, mark(9 * GAP - 1)), Err(Hold::TooSoon));
    assert_eq!(attempt(&dir, || Some(mark(9 * GAP)), |_| true), Ok(()));
}

#[test]
fn clock_discontinuities_hold_even_if_wall_time_looks_old_enough() {
    let healthy = mark(GAP);
    let mut rebooted = healthy;
    rebooted.boot += 1;
    let mut forward = healthy;
    forward.utc_ns += GAP;
    let mut backward = healthy;
    backward.utc_ns = 1;
    let mut regressed = healthy;
    regressed.mono_ns = 1;
    let changed = [
        None,
        Some(rebooted),
        Some(forward),
        Some(backward),
        Some(regressed),
    ];
    for bad in changed {
        for stage in 0..3 {
            let (dir, _) = seeded();
            let mut times = [Some(healthy); 3];
            times[stage] = bad;
            let mut times = times.into_iter();
            let mut sent = 0_usize;
            let result = attempt(
                &dir,
                || times.next().flatten(),
                |_| {
                    sent += 1;
                    true
                },
            );
            assert_eq!(result, Err(Hold::Clock));
            assert_eq!(sent, usize::from(stage == 2));
            assert_eq!(denied(&dir, mark(100 * GAP)), Err(Hold::Busy));
        }
    }
}

#[test]
fn ambiguous_transport_never_retries_or_upgrades_pending_to_a_bound() {
    let (dir, _) = seeded();
    let mut times = [mark(GAP); 2].into_iter();
    let mut calls = 0;
    let result = attempt(
        &dir,
        || times.next(),
        |_| {
            calls += 1;
            false // may have sent
        },
    );
    assert_eq!(result, Err(Hold::Indeterminate));
    assert_eq!(calls, 1);
    assert_eq!(denied(&dir, mark(100 * GAP)), Err(Hold::Busy));
    let bytes = fs::read(dir.join("bound")).unwrap();
    assert_eq!(bytes, PENDING);
    let (other, _) = folder();
    seed(&other, &bytes); // even a surviving Pending record alone blocks
    assert_eq!(denied(&other, mark(100 * GAP)), Err(Hold::History));
}

#[test]
fn missing_corrupt_and_unwritable_history_never_open_a_first_send() {
    let (missing, _) = folder();
    assert_eq!(denied(&missing, mark(GAP)), Err(Hold::Storage));
    assert!(!missing.join("bound").exists());

    let mut damaged = mark(0).record();
    damaged[28] ^= 1;
    for bytes in [&damaged[..], &damaged[..20], PENDING, b""] {
        let (dir, _) = folder();
        seed(&dir, bytes);
        assert_eq!(denied(&dir, mark(GAP)), Err(Hold::History));
    }

    let (dir, _) = seeded();
    fs::create_dir(dir.join("bound.next")).unwrap(); // deterministic I/O fault
    assert_eq!(denied(&dir, mark(GAP)), Err(Hold::Storage));
    assert_eq!(fs::read(dir.join("bound")).unwrap(), mark(0).record());
    assert_eq!(denied(&dir, mark(9 * GAP)), Err(Hold::Busy));

    let (dir, _) = seeded();
    let result = attempt(
        &dir,
        || Some(mark(GAP)),
        |_| {
            fs::create_dir(dir.join("bound.next")).unwrap();
            true
        },
    );
    assert_eq!(result, Err(Hold::Storage));
    assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
    assert_eq!(denied(&dir, mark(9 * GAP)), Err(Hold::Busy));
}

fn peer(id: u64, mode: &str) -> Option<i32> {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "two_processes_and_process_death"])
        .env("INFRA34_TEST_ID", id.to_string())
        .env("INFRA34_TEST_MODE", mode)
        .output()
        .unwrap()
        .status
        .code()
}

#[test]
fn two_processes_and_process_death() {
    if let Ok(id) = std::env::var("INFRA34_TEST_ID") {
        let dir = root().join(id.parse::<u64>().unwrap().to_string());
        match std::env::var("INFRA34_TEST_MODE").unwrap().as_str() {
            "contend" => {
                assert_eq!(denied(&dir, mark(2 * GAP)), Err(Hold::Busy));
                process::exit(71)
            }
            mode @ ("die-before" | "die-after") => {
                let stop = if mode == "die-before" { 2 } else { 3 };
                let mut reads = 0;
                let _ = attempt(
                    &dir,
                    || {
                        reads += 1;
                        if reads == stop {
                            // Before observation, or after send but before checkpoint.
                            process::exit(72);
                        }
                        Some(mark(GAP))
                    },
                    |_| true,
                );
                panic!("child should exit inside the reserved interval");
            }
            _ => panic!("invalid fixture mode"),
        }
    }
    let (dir, id) = seeded();
    let result = attempt(
        &dir,
        || Some(mark(GAP)),
        |_| {
            assert_eq!(peer(id, "contend"), Some(71));
            true
        },
    );
    assert_eq!(result, Ok(()));

    for mode in ["die-before", "die-after"] {
        let (dir, id) = seeded();
        assert_eq!(peer(id, mode), Some(72));
        assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
        assert_eq!(denied(&dir, mark(100 * GAP)), Err(Hold::Busy));
    }
}
