use super::*;
use std::os::unix::fs::symlink;
use std::process::Command;

fn scratch() -> PathBuf {
    let mut key = [0; 8];
    SystemRandom::new().fill(&mut key).unwrap();
    let p = std::env::temp_dir().join(format!("mac-test-{:016x}", u64::from_be_bytes(key)));
    DirBuilder::new().mode(0o700).create(&p).unwrap();
    seed(&p);
    p
}

const OLD: &str = "00112233445566778899001122334455";
const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccc";

// Emit the exact #36 wire format in a disposable directory, with the earlier
// source pin and no new journal files. Never read the operator's real records.
fn seed(tmp: &Path) {
    let dir = tmp.join(DIR);
    private_dir(&dir).unwrap();
    let m = directory(&dir).unwrap();
    let intent = Intent {
        id: OLD.into(),
        source: source::LEGACY.source.into(),
        toolchain: source::LEGACY.toolchain.into(),
        dev: m.dev(),
        inode: m.ino(),
        started_unix: 1,
    };
    create(&tmp.join(INDEX), &encode(&intent).unwrap()).unwrap();
    let receipt = Receipt {
        id: OLD.into(),
        stage: Stage::Tests,
        elapsed_ms: 661,
        error: None,
    };
    create(&dir.join("receipt"), &encode(&receipt).unwrap()).unwrap();
}

fn reserve(local: &Path, id: &str) -> Result<Reservation> {
    History::open(local, true)?.reserve(id)
}
fn latest(local: &Path) -> Result<Value> {
    status(local, None, false)
}
fn cancel(local: &Path, id: &str) -> Result<Value> {
    status(local, Some(id), true)
}

// Emit #37 independently of the version the current writer would choose.
const V37: source::Version = source::Version {
    source: "a33c7d46f6fe4c2e3213b2c6f77626edcb93e670",
    toolchain: "8a3c5d864b687ed9fc2c50cf64cf3b8f0469b389896ea8340d421aef745c6f5c",
};
const FUTURE: source::Version = source::Version {
    source: "ae45116d45c46636de146e374f6259aca7725e19",
    toolchain: "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
};

fn seed_request(tmp: &Path, version: source::Version) {
    let root = tmp.join(REQUESTS);
    let dir = root.join(A);
    private_dir(&root).unwrap();
    private_dir(&dir).unwrap();
    let meta = directory(&dir).unwrap();
    let intent = Intent {
        id: A.into(),
        source: version.source.into(),
        toolchain: version.toolchain.into(),
        dev: meta.dev(),
        inode: meta.ino(),
        started_unix: 2,
    };
    let receipt = Receipt {
        id: A.into(),
        stage: Stage::Tests,
        elapsed_ms: 451,
        error: None,
    };
    let previous = anchor(&directory(&root).unwrap());
    let hash = link(&previous, &Entry::legacy(tmp).unwrap(), &intent).unwrap();
    create(&dir.join("intent"), &encode(&intent).unwrap()).unwrap();
    create(&dir.join("receipt"), &encode(&receipt).unwrap()).unwrap();
    create(&tmp.join(LEDGER), format!("{A} {hash}\n").as_bytes()).unwrap();
}

#[test]
fn a_pin_change_keeps_previous_receipts_and_replay_protection() {
    let tmp = scratch();
    seed_request(&tmp, V37);
    let first = latest(&tmp).unwrap();
    assert_eq!(first["source"], V37.source);
    assert_eq!(first["tests_verified"], 6);
    let history = History::read_versions(&tmp, true, &[V37, FUTURE]).unwrap();
    assert_eq!(history.latest().status(false).unwrap(), first);
    for id in [OLD, A] {
        assert_eq!(history.available(Some(id)), Err(Error::Reserved));
    }
    assert_eq!(history.available(Some(B)), Ok(()));
    drop(history);
    let next = reserve(&tmp, B).unwrap();
    assert_eq!(next.intent.source, source::CURRENT.source);
    assert_eq!(next.intent.toolchain, source::CURRENT.toolchain);
    let current = next.finish(Stage::Tests, Instant::now(), Ok(())).unwrap();
    assert_eq!(current["tests_verified"], 2);
    assert_eq!(status(&tmp, Some(A), false).unwrap(), first);
    assert!(matches!(reserve(&tmp, A), Err(Error::Reserved)));
}

#[test]
fn valid_checksums_cannot_authorize_unknown_legacy_or_mixed_pairs() {
    for version in [
        source::LEGACY,
        FUTURE,
        source::Version {
            source: FUTURE.source,
            ..V37
        },
        source::Version {
            toolchain: FUTURE.toolchain,
            ..V37
        },
    ] {
        let tmp = scratch();
        seed_request(&tmp, version);
        assert_eq!(latest(&tmp), Err(Error::Identity));
        assert!(matches!(reserve(&tmp, B), Err(Error::Identity)));
        let future = History::read_versions(&tmp, true, &[V37, FUTURE]);
        if version.source == FUTURE.source && version.toolchain == FUTURE.toolchain {
            assert_eq!(future.unwrap().available(Some(A)), Err(Error::Reserved));
        } else {
            assert!(matches!(future, Err(Error::Identity)));
        }
    }
}

#[test]
fn named_history_preserves_legacy_and_refuses_replay_after_reopen() {
    let tmp = scratch();
    let old = latest(&tmp).unwrap();
    let before = fs::read(tmp.join(INDEX)).unwrap();
    assert_eq!(old["tests_verified"], 6);
    assert!(matches!(reserve(&tmp, OLD), Err(Error::Reserved)));
    let first = reserve(&tmp, A)
        .unwrap()
        .finish(Stage::Tests, Instant::now(), Ok(()))
        .unwrap();
    let second = reserve(&tmp, B).unwrap();
    assert_eq!(status(&tmp, Some(A), false).unwrap(), first);
    assert_eq!(cancel(&tmp, A), Err(Error::Identity));
    assert!(!second.dir.join("cancel").exists());
    assert_eq!(cancel(&tmp, OLD), Err(Error::Identity));
    for id in [OLD, A, B] {
        assert!(matches!(reserve(&tmp, id), Err(Error::Reserved)));
    }
    assert!(matches!(reserve(&tmp, C), Err(Error::Busy)));
    let last = second.finish(Stage::Tests, Instant::now(), Ok(())).unwrap();
    assert_eq!(latest(&tmp).unwrap(), last);
    assert_eq!(status(&tmp, Some(A), false).unwrap(), first);
    assert_eq!(status(&tmp, Some("legacy"), false).unwrap(), old);
    assert_eq!(status(&tmp, Some(OLD), false).unwrap(), old);
    assert_eq!(fs::read(tmp.join(INDEX)).unwrap(), before);
    assert_eq!(History::open(&tmp, false).unwrap().count(), 2);
    assert!(matches!(reserve(&tmp, A), Err(Error::Reserved)));
    for bad in [
        "",
        "x",
        "../bad",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "00000000000000000000000000000000/",
    ] {
        assert!(matches!(reserve(&tmp, bad), Err(Error::Identity)));
    }
}

#[test]
fn missing_or_interrupted_legacy_never_grants_a_new_slot() {
    for removed in [INDEX, DIR, "m3-mac/receipt"] {
        let tmp = scratch();
        fs::rename(tmp.join(removed), tmp.join("retained")).unwrap();
        assert!(reserve(&tmp, A).is_err());
        assert!(!tmp.join(REQUESTS).exists());
    }
}

#[test]
fn missing_replaced_or_truncated_history_blocks_reuse() {
    for mode in [
        "ledger",
        "directory",
        "intent",
        "result",
        "root",
        "torn",
        "extra",
        "restore",
        "swapped",
        "cancel",
    ] {
        let tmp = scratch();
        let root = tmp.join(REQUESTS);
        let ledger = tmp.join(LEDGER);
        reserve(&tmp, A)
            .unwrap()
            .finish(Stage::Tests, Instant::now(), Ok(()))
            .unwrap();
        let prefix = fs::read(&ledger).unwrap();
        reserve(&tmp, B)
            .unwrap()
            .finish(Stage::Tests, Instant::now(), Ok(()))
            .unwrap();
        let retained = tmp.join("retained");
        match mode {
            "ledger" => fs::rename(ledger, retained).unwrap(),
            "directory" => fs::rename(root.join(A), retained).unwrap(),
            "intent" => fs::rename(root.join(A).join("intent"), retained).unwrap(),
            "result" => fs::rename(root.join(A).join("receipt"), retained).unwrap(),
            "root" => fs::rename(root, retained).unwrap(),
            "torn" => OpenOptions::new()
                .append(true)
                .open(ledger)
                .unwrap()
                .write_all(b"x")
                .unwrap(),
            "extra" => private_dir(&root.join(C)).unwrap(),
            "restore" => {
                fs::rename(&ledger, retained).unwrap();
                create(&ledger, &prefix).unwrap();
            }
            "swapped" => {
                let receipt = root.join(B).join("receipt");
                fs::rename(&receipt, retained).unwrap();
                create(&receipt, &fs::read(root.join(A).join("receipt")).unwrap()).unwrap();
            }
            "cancel" => {
                create(&root.join(B).join("cancel"), A.as_bytes()).unwrap();
            }
            _ => unreachable!(),
        }
        assert!(reserve(&tmp, C).is_err(), "{mode}");
    }
}

#[test]
fn child_holding_live_intent() {
    if std::env::var_os("M3_SUPERVISOR_FIXTURE").is_none() {
        return;
    }
    let tmp = std::env::current_dir().unwrap();
    assert!(
        tmp.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("mac-test-")
    );
    assert_eq!(latest(&tmp).unwrap()["id"], OLD);
    let r = reserve(&tmp, A).unwrap();
    let started = Instant::now();
    let poll = std::cell::Cell::new(0);
    let result = process::run(
        Command::new("/bin/sleep").env_clear().arg("2"),
        started + Duration::from_secs(5),
        512,
        || {
            poll.set(poll.get() + 1);
            // This call is after spawn. The supervisor is killed by the parent test.
            if poll.get() == 2 {
                create(&tmp.join("started"), b"ready").unwrap();
            }
            false
        },
    );
    r.finish(Stage::Compiler, started, result.map(|_| ()))
        .unwrap();
}

#[test]
fn killed_supervisor_does_not_rearm_or_cancel_from_history() {
    let tmp = scratch();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .current_dir(&tmp)
        .env_clear()
        .env("M3_SUPERVISOR_FIXTURE", "1")
        .args(["--exact", "store::tests::child_holding_live_intent"])
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while !tmp.join("started").exists() {
        assert!(child.try_wait().unwrap().is_none() && Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(latest(&tmp).unwrap()["state"], "active");
    assert!(matches!(reserve(&tmp, A), Err(Error::Reserved)));
    assert!(matches!(reserve(&tmp, B), Err(Error::Busy)));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(cancel(&tmp, A).unwrap()["state"], "interrupted");
    assert!(!tmp.join(REQUESTS).join(A).join("cancel").exists());
    assert!(matches!(reserve(&tmp, A), Err(Error::Reserved)));
    assert!(matches!(reserve(&tmp, B), Err(Error::Unconfirmed)));
    assert_eq!(status(&tmp, Some(OLD), false).unwrap()["state"], "passed");
}

#[test]
fn interrupted_owner_holds_reservation_without_signalling_a_stale_pid() {
    let tmp = scratch();
    let r = reserve(&tmp, A).unwrap();
    let id = r.intent.id.clone();
    assert_eq!(latest(&tmp).unwrap()["state"], "active");
    assert_eq!(cancel(&tmp, "other"), Err(Error::Identity));
    assert!(!r.dir.join("cancel").exists());
    drop(r);
    assert_eq!(cancel(&tmp, &id).unwrap()["state"], "interrupted");
    assert!(!tmp.join(REQUESTS).join(A).join("cancel").exists());
    assert!(reserve(&tmp, A).is_err());
    assert!(matches!(reserve(&tmp, B), Err(Error::Unconfirmed)));
}

#[test]
fn concurrent_callers_can_only_reserve_once() {
    let tmp = scratch();
    let gate = std::sync::Barrier::new(4);
    let wins = std::thread::scope(|s| {
        (0..4)
            .map(|_| {
                s.spawn(|| {
                    gate.wait();
                    reserve(&tmp, A).is_ok()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .filter(|x| *x)
            .count()
    });
    assert_eq!(wins, 1);
    assert_eq!(latest(&tmp).unwrap()["state"], "interrupted");
}

#[test]
fn missing_or_replaced_state_is_never_rearmed() {
    for name in [LEDGER, REQUESTS] {
        let tmp = scratch();
        drop(reserve(&tmp, A).unwrap());
        fs::rename(tmp.join(name), tmp.join("retained")).unwrap();
        assert!(latest(&tmp).is_err());
        assert!(reserve(&tmp, A).is_err());
        if name == REQUESTS {
            private_dir(&tmp.join(REQUESTS)).unwrap();
            assert!(latest(&tmp).is_err());
        }
    }
}

#[test]
fn rejects_symlink_and_damaged_receipt() {
    let tmp = scratch();
    symlink(&tmp, tmp.join(".local")).unwrap();
    assert_eq!(local(&tmp), Err(Error::Identity));
    let r = reserve(&tmp, A).unwrap();
    create(&r.dir.join("receipt"), b"partial").unwrap();
    drop(r);
    assert_eq!(latest(&tmp), Err(Error::Evidence));
    assert!(reserve(&tmp, A).is_err());
}

#[test]
fn success_or_failure_is_durable_and_blocks_another_run() {
    for (result, state) in [
        (Ok(()), "passed"),
        (Err(Error::Failed), "failed"),
        (Err(Error::Unconfirmed), "interrupted"),
    ] {
        let tmp = scratch();
        let r = reserve(&tmp, A).unwrap();
        let id = r.intent.id.clone();
        let report = r.finish(Stage::Tests, Instant::now(), result).unwrap();
        assert_eq!(report["state"], state);
        for p in [tmp.join(LEDGER), tmp.join(REQUESTS).join(A).join("receipt")] {
            let m = fs::metadata(p).unwrap();
            assert_eq!(m.mode() & 0o777, 0o600);
            assert!(m.len() <= 1024);
        }
        assert_eq!(cancel(&tmp, &id).unwrap(), report);
        assert_eq!(reserve(&tmp, B).is_ok(), state != "interrupted");
        assert!(!tmp.join(REQUESTS).join(A).join("cancel").exists());
        assert!(reserve(&tmp, A).is_err());
    }
}

#[test]
fn timeout_and_cancel_target_only_the_owned_process_group() {
    for should_cancel in [false, true] {
        let tmp = scratch();
        let r = reserve(&tmp, A).unwrap();
        let mut other = Command::new("/bin/sleep")
            .env_clear()
            .arg("3")
            .spawn()
            .unwrap();
        let started = Instant::now();
        let mut sleep = Command::new("/bin/sleep");
        sleep.env_clear().arg("5");
        let polls = std::cell::Cell::new(0);
        let until = started
            + if should_cancel {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(200)
            };
        let result = process::run(&mut sleep, until, 512, || {
            polls.set(polls.get() + 1);
            if should_cancel && polls.get() == 3 {
                assert_eq!(
                    cancel(&tmp, &r.intent.id).unwrap()["state"],
                    "cancel_requested"
                );
            }
            r.dir.join("cancel").exists()
        });
        let other_running = other.try_wait().unwrap().is_none();
        if other_running {
            other.kill().unwrap();
        }
        other.wait().unwrap();
        assert!(other_running);
        assert!(polls.get() >= 2);
        assert_eq!(
            result,
            Err(if should_cancel {
                Error::Cancelled
            } else {
                Error::TimedOut
            })
        );
        let report = r
            .finish(Stage::Compiler, started, result.map(|_| ()))
            .unwrap();
        assert_eq!(latest(&tmp).unwrap(), report);
        assert_eq!(
            report["state"],
            if should_cancel {
                "cancelled"
            } else {
                "timed_out"
            }
        );
    }
}

#[test]
fn output_limit_and_nonzero_exit_never_produce_test_evidence() {
    let until = Instant::now() + Duration::from_secs(5);
    let result = process::run(
        Command::new("/usr/bin/printf")
            .env_clear()
            .arg("private-marker"),
        until,
        4,
        || false,
    );
    assert_eq!(result, Err(Error::OutputLimit));
    assert_eq!(
        process::run(
            Command::new("/usr/bin/false").env_clear(),
            until,
            512,
            || false
        ),
        Err(Error::Failed)
    );
}

#[test]
fn lost_ledger_during_execution_cannot_publish_success() {
    let tmp = scratch();
    let current = reserve(&tmp, A).unwrap();
    fs::rename(tmp.join(LEDGER), tmp.join("retained")).unwrap();
    assert!(
        current
            .finish(Stage::Tests, Instant::now(), Ok(()))
            .is_err()
    );
    assert!(!tmp.join(REQUESTS).join(A).join("receipt").exists());
    assert!(reserve(&tmp, B).is_err());
    assert_eq!(status(&tmp, Some("legacy"), false).unwrap()["id"], OLD);
}
