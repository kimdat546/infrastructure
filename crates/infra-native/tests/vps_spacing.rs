//! Synthetic clock/transport only. The deployed binaries do not link this code.
#![cfg(unix)]

#[path = "support/vps_spacing.rs"]
mod guard;

use guard::{Hold, Mark, PENDING, REQUIRED_TICKS, attempt, capture};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicU32, Ordering};

// Point-read fixture error is ±1 ns at each endpoint.
const GAP: u64 = REQUIRED_TICKS + 2;

fn mark(t: u64) -> Mark {
    Mark {
        boot: 21,
        before: 100 + t,
        after: 100 + t,
        mono_res: 1,
        utc_res: 1,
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
    regressed.before = 1;
    regressed.after = 1;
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

#[test]
fn bracketed_reads_prove_the_gap_from_the_previous_completion() {
    // UTC may be read anywhere inside each bracket. These unequal skews
    // disagree even after accounting for quantization in the old point model.
    let reading = |t, width, skew| {
        let m = mark(t);
        let mut mono = [m.before, m.before + width].into_iter();
        capture(
            || Some(m.boot),
            || Some((mono.next()?, 4)),
            || Some((m.utc_ns + skew, 8)),
        )
        .unwrap()
    };
    let first = reading(0, 900_000, 100);
    let next = reading(61_000_000_000, 500_000, 450_000);
    let observation = reading(61_100_000_000, 600_000, 15);
    let end = reading(68_000_000_000, 800_000, 799_000);
    let (dir, _) = folder();
    seed(&dir, &first.record());
    let mut clock = [next, observation, end].into_iter();
    assert_eq!(
        attempt(&dir, || clock.next(), |sample| sample == observation),
        Ok(())
    );
    assert_eq!(fs::read(dir.join("bound")).unwrap(), end.record());

    // Upper = end.after + 4; lower = next.before - 4. Width of the
    // NEXT bracket and delayed UTC must not inflate the certified gap.
    let threshold = end.after - 100 + 8 + REQUIRED_TICKS;
    for delta in [-1_i64, 0, 1] {
        let t = threshold.checked_add_signed(delta).unwrap();
        let current = reading(t, 700_000, 650_000);
        let (dir, _) = folder();
        seed(&dir, &end.record());
        if delta < 0 {
            assert_eq!(denied(&dir, current), Err(Hold::TooSoon));
        } else {
            let observed = reading(t + 1_000_000, 200_000, 35);
            let done = reading(t + 2_000_000, 700_000, 310_000);
            let mut times = [current, observed, done].into_iter();
            assert_eq!(attempt(&dir, || times.next(), |_| true), Ok(()));
        }
    }
}

#[test]
fn completion_checks_every_prior_capture_before_committing() {
    const T: u64 = 62_000_000_000;
    let reading = |before, after, offset: u64| Mark {
        before,
        after,
        utc_ns: 1_800_000_000_000_000_000 + offset,
        ..mark(0)
    };
    let p = reading(1_000_000_000, 1_000_000_000, 1_000_000_000);
    for (bias, width) in [(0, 0), (61_000_000, 1_000_000), (61_000_000, 0)] {
        let a = reading(T - width, T, T + bias);
        let o = reading(T + 1, T + 1_000_001, T + 500_001 + bias);
        for x in [1003, 1004, 1005] {
            let t = T + 1_000_002;
            let e = reading(t, t, t + bias + x);
            // At 1005 ns: only A objects, only P objects, or both object.
            // O admits E in every row; an adjacent-pair check misses all three.
            assert!(e.since(o).is_ok());
            assert_eq!(e.since(p).is_err(), x == 1005 && bias != 0);
            assert_eq!(e.since(a).is_err(), x == 1005 && width == 0);

            let (dir, _) = folder();
            seed(&dir, &p.record());
            let mut times = [a, o, e].into_iter();
            let mut calls = 0;
            let result = attempt(
                &dir,
                || times.next(),
                |observed| {
                    assert_eq!(observed, o);
                    calls += 1;
                    true
                },
            );
            assert_eq!(calls, 1);
            if x == 1005 {
                assert_eq!(result, Err(Hold::Clock));
                assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
                assert!(dir.join("writer").is_file());
                assert_eq!(denied(&dir, mark(100 * GAP)), Err(Hold::Busy));
            } else {
                assert_eq!(result, Ok(()));
                assert_eq!(fs::read(dir.join("bound")).unwrap(), e.record());
                assert!(!dir.join("writer").exists());
            }
        }
    }
}

#[test]
fn bounded_capture_rejects_unproven_clocks() {
    let sample = |boots: [Option<u128>; 2], mono: [Option<(u64, u64)>; 2], utc| {
        let mut boots = boots.into_iter();
        let mut mono = mono.into_iter();
        let boot = || boots.next().flatten();
        let tick = || mono.next().flatten();
        capture(boot, tick, || utc)
    };
    let b = [Some(21); 2];
    let m = [Some((100, 1)), Some((110, 1))];
    let u = Some((1_000, 1));
    assert!(sample(b, m, u).is_some());
    for boots in [[None, Some(21)], [Some(21), None], [Some(21), Some(22)]] {
        assert_eq!(sample(boots, m, u), None);
    }
    for pair in [
        [None, m[1]],
        [m[0], None],
        [m[1], m[0]],
        [m[0], Some((110, 2))],
        [Some((0, 1)), m[1]],
        [m[0], Some((u64::MAX, 1))],
        [m[0], Some((10_000_100, 1))],
        [Some((100, 0)); 2],
        [Some((2_000_000, 1_000_001)); 2],
    ] {
        assert_eq!(sample(b, pair, u), None);
    }
    for utc in [None, Some((0, 1)), Some((u64::MAX, 1)), Some((1, 0))] {
        assert_eq!(sample(b, m, utc), None);
    }

    let start = mark(0);
    let mut later = mark(61_000_000_000);
    later.utc_ns += 60_000_000; // 60ms within the relative rate envelope
    assert!(later.since(start).is_ok());
    later.utc_ns += 2_000_000;
    assert_eq!(later.since(start), Err(Hold::Clock));
}

#[test]
fn an_uncertain_observation_cannot_spend_the_admission_proof() {
    let first = mark(GAP);
    // Same raw instant but larger resolution: the second lower bound is
    // not sufficient. No callback; unresolved reservation remains durable.
    let wide = Mark {
        mono_res: 4,
        ..first
    };
    let (dir, _) = seeded();
    let mut times = [first, wide].into_iter();
    assert_eq!(
        attempt(&dir, || times.next(), |_| panic!("no send")),
        Err(Hold::Clock)
    );
    assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
    assert_eq!(denied(&dir, mark(9 * GAP)), Err(Hold::Busy));
}

#[test]
fn legacy_point_checkpoint_is_not_an_interval() {
    use sha2::{Digest, Sha256};

    let mut old = b"VPSUB01\0".to_vec();
    old.extend(21_u128.to_be_bytes());
    old.extend(100_u64.to_be_bytes());
    old.extend(mark(0).utc_ns.to_be_bytes());
    let checksum = Sha256::digest(&old);
    old.extend_from_slice(&checksum);
    let (dir, _) = folder();
    seed(&dir, &old);
    assert_eq!(denied(&dir, mark(GAP)), Err(Hold::History));
    assert_eq!(fs::read(dir.join("bound")).unwrap(), old);
}

// Manual clock-only smoke for the native 64-bit Linux timespec ABI. No
// persistent host identity, state, sender or 60-second wait. CI relies on
// deterministic injected traces, not scheduler latency or host time sync.
#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
#[ignore = "manual Linux clock smoke; bounded latency/rate are not CI guarantees"]
fn linux_clock_bracket_smoke() {
    use std::ffi::{c_int, c_long};

    #[repr(C)]
    #[derive(Default)]
    struct Timespec {
        sec: c_long,
        nsec: c_long,
    }
    impl Timespec {
        fn ns(self) -> Option<u64> {
            if !(0..1_000_000_000).contains(&self.nsec) {
                return None;
            }
            u64::try_from(self.sec)
                .ok()?
                .checked_mul(1_000_000_000)?
                .checked_add(self.nsec as u64)
        }
    }
    unsafe extern "C" {
        fn clock_gettime(clock: c_int, ts: *mut Timespec) -> c_int;
        fn clock_getres(clock: c_int, ts: *mut Timespec) -> c_int;
    }
    fn read(id: c_int) -> Option<(u64, u64)> {
        let mut t = Timespec::default();
        let mut r = Timespec::default();
        // SAFETY: on the gated 64-bit Linux ABIs both outputs have the native
        // timespec layout, are exclusively writable and live for the call.
        let resolution = unsafe { clock_getres(id, &mut r) };
        let reading = unsafe { clock_gettime(id, &mut t) };
        if resolution != 0 || reading != 0 {
            return None;
        }
        Some((t.ns()?, r.ns()?))
    }
    let take = || capture(|| Some(21), || read(1), || read(0)); // MONOTONIC, REALTIME
    let a = take().expect("first clock bracket unqualified");
    let b = take().expect("second clock bracket unqualified");
    let low = b.since(a).expect("inconsistent Linux clock observations");
    assert!(low <= b.before - a.after);
}
