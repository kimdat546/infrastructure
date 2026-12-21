//! Fake transport only. An opt-in smoke uses real Linux clocks, never a sender.
#![cfg(unix)]

#[path = "support/vps_spacing.rs"]
mod guard;

use guard::{
    Clock, Hold, Mark, Op, PENDING, REQUIRED_TICKS, Source, attempt, boot_id, capture, clock_mark,
};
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Boot,
    Read(Source, Op),
}

const CAPTURE: [Call; 8] = [
    Call::Boot,
    Call::Read(Source::Monotonic, Op::Resolution),
    Call::Read(Source::Monotonic, Op::Time),
    Call::Read(Source::Utc, Op::Resolution),
    Call::Read(Source::Utc, Op::Time),
    Call::Read(Source::Monotonic, Op::Resolution),
    Call::Read(Source::Monotonic, Op::Time),
    Call::Boot,
];

#[derive(Clone, Copy)]
enum Fault {
    Missing,
    ChangedBoot,
    Raw(i64, i64),
}

struct Script {
    calls: std::cell::Cell<usize>,
    fault: Option<(usize, Fault)>,
}

impl Script {
    fn next(&self, call: Call) -> (Mark, Option<Fault>) {
        let i = self.calls.get();
        assert!(i < 3 * CAPTURE.len());
        assert_eq!(call, CAPTURE[i % CAPTURE.len()]);
        self.calls.set(i + 1);
        let m = mark(GAP + (i / CAPTURE.len()) as u64 * 1_000_000);
        (m, self.fault.filter(|(at, _)| *at == i).map(|(_, f)| f))
    }
}

impl Clock for Script {
    fn boot(&self) -> Option<u128> {
        match self.next(Call::Boot) {
            (_, Some(Fault::Missing)) => None,
            (m, Some(Fault::ChangedBoot)) => Some(m.boot + 1),
            (m, None) => Some(m.boot),
            _ => unreachable!(),
        }
    }

    fn read(&self, source: Source, op: Op) -> Option<(i64, i64)> {
        match self.next(Call::Read(source, op)) {
            (_, Some(Fault::Missing)) => None,
            (_, Some(Fault::Raw(s, n))) => Some((s, n)),
            (m, None) => {
                let ns = match (op, source) {
                    (Op::Resolution, _) => 1,
                    (Op::Time, Source::Monotonic) => m.before,
                    (Op::Time, Source::Utc) => m.utc_ns,
                };
                Some(((ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64))
            }
            _ => unreachable!(),
        }
    }
}

fn scripted_attempt(fault: Option<(usize, Fault)>) {
    let (dir, _) = seeded();
    let c = Script {
        calls: 0.into(),
        fault,
    };
    let mut callbacks = 0;
    let result = attempt(
        &dir,
        || clock_mark(&c),
        |observed| {
            assert_eq!(observed, mark(GAP + 1_000_000));
            assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
            callbacks += 1;
            true // fake sender only
        },
    );
    let bound = fs::read(dir.join("bound")).unwrap();
    if let Some((i, _)) = fault {
        assert!(c.calls.get() > i); // fault was reached
        assert_eq!(result, Err(Hold::Clock));
        let phase = i / CAPTURE.len();
        assert_eq!(callbacks, usize::from(phase == 2));
        if phase == 0 {
            assert_eq!(bound, mark(0).record());
        } else {
            assert_eq!(bound, PENDING);
        }
        assert!(dir.join("writer").is_file());
        let retry = attempt(&dir, || panic!("busy"), |_| panic!("no retry"));
        assert_eq!(retry, Err(Hold::Busy));
    } else {
        assert_eq!(result, Ok(()));
        assert_eq!(c.calls.get(), 3 * CAPTURE.len());
        assert_eq!(callbacks, 1);
        assert_eq!(bound, mark(GAP + 2_000_000).record());
        assert!(!dir.join("writer").exists());
    }
}

#[test]
fn adapter_faults_at_every_read_hold_through_the_guard() {
    scripted_attempt(None);
    for phase in 0..3 {
        for (step, call) in CAPTURE.into_iter().enumerate() {
            let at = phase * CAPTURE.len() + step;
            let check = |fault| scripted_attempt(Some((at, fault)));
            check(Fault::Missing); // each boot read, getres and gettime
            match call {
                Call::Boot => check(Fault::ChangedBoot),
                Call::Read(_, op) => {
                    for raw in [
                        // Negative or unnormalized fields.
                        (-1, 0),
                        (0, -1),
                        (0, 1_000_000_000),
                        // Overflow in seconds multiplication, then addition by 1 ns.
                        (18_446_744_074, 0),
                        (18_446_744_073, 709_551_616),
                    ] {
                        check(Fault::Raw(raw.0, raw.1));
                    }
                    if op == Op::Resolution {
                        check(Fault::Raw(0, 0));
                        check(Fault::Raw(0, 1_000_001));
                    }
                }
            }
        }
    }
}

#[test]
fn kernel_boot_line_is_exact_and_nonzero() {
    let valid = "00000000-0000-0000-0000-00000000000f\n";
    assert_eq!(boot_id(valid), Some(15));
    for line in [
        "",
        "00000000-0000-0000-0000-000000000000\n",
        "00000000-0000-0000-0000-00000000000f",
        "00000000-0000-0000-0000-00000000000z\n",
        "0000000000000-0000-0000-00000000000f\n",
    ] {
        assert_eq!(boot_id(line), None);
    }
}

// Manual, ABI-gated smoke; scheduler latency and clock rate are not CI promises.
#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
#[ignore = "manual Linux clock smoke; bounded latency/rate are not CI guarantees"]
fn linux_clock_bracket_smoke() {
    use guard::linux::LinuxClock;

    let (dir, id) = folder();
    let c = LinuxClock::fixture(u128::from(id)).expect("boot not qualified");
    let take = || clock_mark(&c);
    let a = take().expect("first clock bracket unqualified");
    let b = take().expect("second clock bracket unqualified");
    let low = b.since(a).expect("inconsistent Linux clock observations");
    assert!(low <= b.before - a.after);

    // Synthetic prior completion for this new scratch dir ONLY. Avoid a 60s
    // sleep; a young boot or a clock discontinuity must not be treated as OK.
    const OFFSET: u64 = 61_000_000_000;
    let prior = Mark {
        before: b.before.checked_sub(OFFSET).expect("young boot"),
        after: b.after.checked_sub(OFFSET).expect("young boot"),
        utc_ns: b.utc_ns.checked_sub(OFFSET).expect("UTC not qualified"),
        ..b
    };
    seed(&dir, &prior.record());
    let mut marks = Vec::new();
    let mut sent = 0;
    let result = attempt(
        &dir,
        || {
            let m = take()?;
            marks.push(m);
            Some(m)
        },
        |_| {
            assert_eq!(fs::read(dir.join("bound")).unwrap(), PENDING);
            assert!(dir.join("writer").is_file());
            sent += 1;
            true
        },
    );
    assert_eq!(result, Ok(()), "Linux guard did not qualify");
    assert_eq!((sent, marks.len()), (1, 3));
    assert_eq!(fs::read(dir.join("bound")).unwrap(), marks[2].record());
    assert!(!dir.join("writer").exists());
}
