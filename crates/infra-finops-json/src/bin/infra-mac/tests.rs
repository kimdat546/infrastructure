use super::*;
use std::os::unix::fs::symlink;
use std::process::Command;

fn scratch() -> PathBuf {
    let mut key = [0; 8];
    SystemRandom::new().fill(&mut key).unwrap();
    let p = std::env::temp_dir().join(format!("mac-test-{:016x}", u64::from_be_bytes(key)));
    DirBuilder::new().mode(0o700).create(&p).unwrap();
    p
}

#[test]
fn interrupted_owner_holds_reservation_without_signalling_a_stale_pid() {
    let tmp = scratch();
    let r = reserve(&tmp).unwrap();
    let id = r.intent.id.clone();
    assert_eq!(status(&tmp, None).unwrap()["state"], "active");
    assert_eq!(status(&tmp, Some("other")), Err(Error::Identity));
    assert!(!r.dir.join("cancel").exists());
    drop(r);
    assert_eq!(status(&tmp, Some(&id)).unwrap()["state"], "interrupted");
    assert!(!tmp.join(DIR).join("cancel").exists());
    assert!(matches!(reserve(&tmp), Err(Error::Reserved)));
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
                    reserve(&tmp).is_ok()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .filter(|x| *x)
            .count()
    });
    assert_eq!(wins, 1);
    assert_eq!(status(&tmp, None).unwrap()["state"], "interrupted");
}

#[test]
fn missing_or_replaced_state_is_never_rearmed() {
    for name in [INDEX, DIR] {
        let tmp = scratch();
        drop(reserve(&tmp).unwrap());
        fs::rename(tmp.join(name), tmp.join("retained")).unwrap();
        assert!(status(&tmp, None).is_err());
        assert!(matches!(reserve(&tmp), Err(Error::Reserved)));
        if name == DIR {
            private_dir(&tmp.join(DIR)).unwrap();
            assert_eq!(status(&tmp, None), Err(Error::Identity));
        }
    }
}

#[test]
fn rejects_symlink_and_damaged_receipt() {
    let tmp = scratch();
    symlink(&tmp, tmp.join(".local")).unwrap();
    assert_eq!(local(&tmp), Err(Error::Identity));
    let r = reserve(&tmp).unwrap();
    create(&r.dir.join("receipt"), b"partial").unwrap();
    drop(r);
    assert_eq!(status(&tmp, None), Err(Error::Evidence));
    assert!(matches!(reserve(&tmp), Err(Error::Reserved)));
}

#[test]
fn success_or_failure_is_durable_and_blocks_another_run() {
    for (result, state) in [
        (Ok(()), "passed"),
        (Err(Error::Failed), "failed"),
        (Err(Error::Unconfirmed), "interrupted"),
    ] {
        let tmp = scratch();
        let r = reserve(&tmp).unwrap();
        let id = r.intent.id.clone();
        let report = r.finish(Stage::Tests, Instant::now(), result).unwrap();
        assert_eq!(report["state"], state);
        for p in [tmp.join(INDEX), r.dir.join("receipt")] {
            let m = fs::metadata(p).unwrap();
            assert_eq!(m.mode() & 0o777, 0o600);
            assert!(m.len() <= 1024);
        }
        drop(r);
        assert_eq!(status(&tmp, Some(&id)).unwrap(), report);
        assert!(!tmp.join(DIR).join("cancel").exists());
        assert!(matches!(reserve(&tmp), Err(Error::Reserved)));
    }
}

#[test]
fn timeout_and_cancel_target_only_the_owned_process_group() {
    for cancel in [false, true] {
        let tmp = scratch();
        let r = reserve(&tmp).unwrap();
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
            + if cancel {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(200)
            };
        let result = process::run(&mut sleep, until, 512, || {
            polls.set(polls.get() + 1);
            if cancel && polls.get() == 3 {
                assert_eq!(
                    status(&tmp, Some(&r.intent.id)).unwrap()["state"],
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
            Err(if cancel {
                Error::Cancelled
            } else {
                Error::TimedOut
            })
        );
        let report = r
            .finish(Stage::Compiler, started, result.map(|_| ()))
            .unwrap();
        drop(r);
        assert_eq!(status(&tmp, None).unwrap(), report);
        assert_eq!(
            report["state"],
            if cancel { "cancelled" } else { "timed_out" }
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
