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
        binding: None,
        observed_main: None,
    };
    create(&tmp.join(INDEX), &encode(&intent).unwrap()).unwrap();
    let receipt = Receipt {
        id: OLD.into(),
        stage: Stage::Tests,
        elapsed_ms: 661,
        error: None,
        proof: None,
    };
    create(&dir.join("receipt"), &encode(&receipt).unwrap()).unwrap();
}

fn passed() -> Result<evidence::Verified> {
    let transcript = concat!(
        "running 2 tests\n",
        "test nine_metrics_and_subscription_currency ... ok\n",
        "test reference_projections ... ok\n\n",
        "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; ",
        "0 filtered out; finished in 0.01s\n"
    );
    evidence::verify(transcript.as_bytes())
}

fn reserve(local: &Path, id: &str) -> Result<Reservation> {
    History::open(local, true)?.reserve(
        id,
        source::Verified {
            observed_main: source::CURRENT.source.into(),
            files: Vec::new(), // Store fixture only; never stage or launch a payload.
        },
    )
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
        binding: None,
        observed_main: None,
    };
    let receipt = Receipt {
        id: A.into(),
        stage: Stage::Tests,
        elapsed_ms: 451,
        error: None,
        proof: None,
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
    let current = next.finish(Stage::Tests, Instant::now(), passed()).unwrap();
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
        .finish(Stage::Tests, Instant::now(), passed())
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
    let last = second
        .finish(Stage::Tests, Instant::now(), passed())
        .unwrap();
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
            .finish(Stage::Tests, Instant::now(), passed())
            .unwrap();
        let prefix = fs::read(&ledger).unwrap();
        reserve(&tmp, B)
            .unwrap()
            .finish(Stage::Tests, Instant::now(), passed())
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
    r.finish(
        Stage::Compiler,
        started,
        result.and_then(|bytes| evidence::verify(&bytes)),
    )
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
        (passed(), "passed"),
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
            .finish(
                Stage::Compiler,
                started,
                result.and_then(|bytes| evidence::verify(&bytes)),
            )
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
            .finish(Stage::Tests, Instant::now(), passed())
            .is_err()
    );
    assert!(!tmp.join(REQUESTS).join(A).join("receipt").exists());
    assert!(reserve(&tmp, B).is_err());
    assert_eq!(status(&tmp, Some("legacy"), false).unwrap()["id"], OLD);
}

#[test]
fn same_source_old_receipt_is_history_only_and_cannot_claim_new_binding() {
    let tmp = scratch();
    seed_request(&tmp, source::CURRENT); // #39 used exactly this source/toolchain.
    let dir = tmp.join(REQUESTS).join(A);
    let ledger = tmp.join(LEDGER);
    let original = [
        fs::read(dir.join("intent")).unwrap(),
        fs::read(dir.join("receipt")).unwrap(),
        fs::read(&ledger).unwrap(),
    ];
    // Wire sentinels independent of the current writer. Test the original
    // field order too: a hidden migration changes the legacy hash chain.
    assert_eq!(
        original[1].split(|b| *b == b'\n').next().unwrap(),
        format!(r#"{{"id":"{A}","stage":"tests","elapsed_ms":451,"error":null}}"#).as_bytes()
    );
    let old = status(&tmp, Some(A), false).unwrap();
    assert_eq!(old["tests_verified"], 2);
    assert_eq!(old["binding_state"], "historical_unbound");
    assert!(old["binding"].is_null() && old["proof"].is_null() && old["manifest"].is_null());

    let check = super::super::check_report(
        &source::Verified {
            observed_main: source::CURRENT.source.into(),
            files: vec![Vec::new(); source::FILES.len()],
        },
        1,
    )
    .unwrap();
    let r = reserve(&tmp, B).unwrap();
    let active = latest(&tmp).unwrap();
    assert_eq!(active["state"], "active");
    assert_eq!(active["binding"], check["binding"]);
    assert_eq!(active["manifest"], check["manifest"]);
    assert_eq!(check["binding"]["project"], "kimdat546/infrastructure");
    assert_eq!(check["binding"]["recipe"], "infra-core-finops-parity");
    assert_eq!(check["binding"]["version"], 1);
    assert_eq!(check["binding"]["slot"], "mac-foreground-1");
    assert_eq!(active["proof"], Value::Null);
    assert!(matches!(reserve(&tmp, C), Err(Error::Busy)));
    let intent_hash = recipe::digest(&fs::read(r.dir.join("intent")).unwrap());
    let new = r.finish(Stage::Tests, Instant::now(), passed()).unwrap();
    assert_eq!(new, status(&tmp, Some(B), false).unwrap());
    assert_eq!(new["binding_state"], "project_recipe_v1");
    assert_eq!(new["proof"]["binding"], check["binding"]);
    assert_eq!(new["observed_main"], check["observed_main"]);
    assert_eq!(new["proof"]["intent_sha256"], intent_hash);
    assert_eq!(new["proof"]["tests"], check["manifest"]["expected_tests"]);
    assert_eq!(new["manifest"]["inputs"].as_array().unwrap().len(), 6);
    assert_eq!(new["manifest"]["stages"].as_array().unwrap().len(), 3);
    assert_eq!(old["tests_verified"], new["tests_verified"]);
    assert_eq!(status(&tmp, Some(A), false).unwrap(), old);
    assert!(matches!(reserve(&tmp, A), Err(Error::Reserved)));
    assert!(matches!(reserve(&tmp, B), Err(Error::Reserved)));
    assert_eq!(fs::read(dir.join("intent")).unwrap(), original[0]);
    assert_eq!(fs::read(dir.join("receipt")).unwrap(), original[1]);
    assert!(fs::read(ledger).unwrap().starts_with(&original[2]));
}

#[test]
fn well_checksummed_mixed_records_never_free_the_slot_or_verify_a_result() {
    for fault in [
        "other_project",
        "other_recipe",
        "other_version",
        "other_slot",
        "other_manifest",
        "other_source",
        "other_toolchain",
        "missing_observed_main",
        "malformed_observed_main",
        "other_receipt_recipe",
        "other_intent_hash",
        "other_id",
        "no_binding",
        "unmarked_line",
        "old_receipt",
        "missing_case",
        "duplicate_case",
        "failed_with_passes",
        "bad_stage",
        "late_pass",
    ] {
        let tmp = scratch();
        let root = tmp.join(REQUESTS);
        let dir = root.join(A);
        let ledger = tmp.join(LEDGER);
        reserve(&tmp, A)
            .unwrap()
            .finish(Stage::Tests, Instant::now(), passed())
            .unwrap();
        let mut i: Intent = read(&dir.join("intent")).unwrap();
        let mut r: Receipt = read(&dir.join("receipt")).unwrap();
        let binding = i.binding.as_mut().unwrap();
        let proof = r.proof.as_mut().unwrap();
        match fault {
            "other_project" => binding.project = "other/infrastructure".into(),
            "other_recipe" => binding.recipe = "other-recipe".into(),
            "other_version" => binding.version += 1,
            "other_slot" => binding.slot = "mac-foreground-2".into(),
            "other_manifest" => binding.sha256 = "0".repeat(64),
            "other_source" => i.source = V37.source.into(),
            "other_toolchain" => i.toolchain = FUTURE.toolchain.into(),
            "missing_observed_main" => i.observed_main = None,
            "malformed_observed_main" => i.observed_main = Some("not-a-commit".into()),
            "other_receipt_recipe" => proof.binding.version += 1,
            "other_intent_hash" => proof.intent_sha256 = "a".repeat(64),
            "other_id" => r.id = B.into(),
            "no_binding" => i.binding = None,
            "unmarked_line" => {}
            "old_receipt" => r.proof = None,
            "missing_case" => proof.tests.clear(),
            "duplicate_case" => proof.tests[1] = proof.tests[0].clone(),
            "failed_with_passes" => r.error = Some(Error::Failed),
            "bad_stage" => r.stage = Stage::Compiler,
            "late_pass" => r.elapsed_ms = LIMIT.as_millis() as u64,
            _ => unreachable!(),
        }
        if matches!(
            fault,
            "other_project" | "other_recipe" | "other_version" | "other_slot" | "other_manifest"
        ) {
            // Even an internally consistent pair cannot expand the compiled allowlist.
            let proof = r.proof.as_mut().unwrap();
            proof.binding = i.binding.clone().unwrap();
            proof.intent_sha256 = recipe::digest(&encode(&i).unwrap());
        }
        // Recompute ordinary checksums and the ledger link; checksum failures
        // alone would not demonstrate project/recipe/evidence validation.
        let tail = anchor(&directory(&root).unwrap());
        let hash = link(&tail, &Entry::legacy(&tmp).unwrap(), &i).unwrap();
        let tag = if fault == "unmarked_line" { "" } else { "v2 " };
        fs::write(&ledger, format!("{tag}{A} {hash}\n")).unwrap();
        fs::write(dir.join("intent"), encode(&i).unwrap()).unwrap();
        fs::write(dir.join("receipt"), encode(&r).unwrap()).unwrap();
        assert!(status(&tmp, Some(A), false).is_err(), "{fault}");
        assert!(reserve(&tmp, B).is_err(), "{fault}");
        assert!(!root.join(B).exists());
        assert_eq!(status(&tmp, Some("legacy"), false).unwrap()["id"], OLD);
    }
}

#[test]
fn a_consistent_old_wire_record_after_a_bound_slot_is_not_a_valid_prefix() {
    let tmp = scratch();
    reserve(&tmp, A)
        .unwrap()
        .finish(Stage::Tests, Instant::now(), passed())
        .unwrap();
    let r = reserve(&tmp, B).unwrap();
    let root = tmp.join(REQUESTS);
    let path = root.join(B).join("intent");
    let ledger = tmp.join(LEDGER);
    let old_ledger = fs::read_to_string(&ledger).unwrap();
    let (first, _) = old_ledger.split_once('\n').unwrap();
    let (_, tail) = first.rsplit_once(' ').unwrap();
    drop(r);
    let mut i: Intent = read(&path).unwrap();
    i.binding = None;
    i.observed_main = None;
    let dir = root.join(A);
    let prior = Entry::load(
        dir.clone(),
        &dir.join("intent"),
        source::REQUEST_VERSIONS,
        true,
    )
    .unwrap();
    let hash = link(tail, &prior, &i).unwrap();
    fs::write(path, encode(&i).unwrap()).unwrap();
    fs::write(ledger, format!("{first}\n{B} {hash}\n")).unwrap();
    assert!(latest(&tmp).is_err());
    assert!(reserve(&tmp, C).is_err());
}

#[test]
fn coordinator_check_matches_local_observation_not_the_build_pin() {
    use base64::Engine as _;
    use serde_json::json;
    let sha = "1111111111111111111111111111111111111111";
    let verified = source::Verified {
        observed_main: sha.into(),
        files: vec![Vec::new(); source::FILES.len()],
    };
    let local = super::super::check_report(&verified, 0).unwrap();
    assert_ne!(local["source"], local["observed_main"]);
    assert!(local.get("ci_comparison").is_none());
    assert!(local.get("execution_authorized").is_none());

    let ci = ".github/workflows/ci.yml";
    const WORKFLOW: &[u8] = include_bytes!("../../../../../.github/workflows/ci.yml");
    let content = base64::engine::general_purpose::STANDARD.encode(WORKFLOW);
    let read = |path: &str, body: Value| {
        json!({"path":format!("/repos/kimdat546/infrastructure/{path}"),
            "status":200,"at_unix":3000,"body":body})
    };
    let head = read(
        "git/ref/heads/main",
        json!({"ref":"refs/heads/main","object":{"type":"commit","sha":sha}}),
    );
    let jobs = [
        ("rust", "ubuntu-24.04"),
        ("edge", "ubuntu-24.04"),
        ("systemd-timers", "ubuntu-26.04"),
        ("dashboard", "ubuntu-24.04"),
    ]
    .map(|(name, label)| {
        json!({"name":name,"status":"completed","conclusion":"success","head_branch":"main",
            "head_sha":sha,"labels":[label],"run_attempt":2,"run_id":41})
    });
    let query = "event=push&branch=main&per_page=2";
    let runs = format!("actions/workflows/ci.yml/runs?head_sha={sha}&{query}");
    let reads = [
        head.clone(),
        read(
            &format!("contents/{ci}?ref={sha}"),
            json!({"type":"file","encoding":"base64","path":ci,"content":content}),
        ),
        read(
            &runs,
            json!({"total_count":1,"workflow_runs":[{"id":41,"run_attempt":2,"repository":{"id":1500336467},
                "workflow_id":460112882,"path":ci,"event":"push","head_branch":"main",
                "head_sha":sha,"status":"completed","conclusion":"success"}]}),
        ),
        read(
            "actions/runs/41/attempts/2/jobs?per_page=5",
            json!({"total_count":4,"jobs":jobs}),
        ),
        head,
    ];
    let p = json!({
        "schema":"infra.mac-main-ci.v1","main_sha":sha,"started_unix":3000,"reads":reads
    });
    let bytes = serde_json::to_vec(&p).unwrap();
    let checked = super::super::compare_check(local, &bytes, 3001).unwrap();
    assert_eq!(checked["ci_comparison"]["main_sha"], sha);
    assert_eq!(checked["ci_comparison"]["ci_run_attempt"], 2);
    assert_eq!(checked["reserved"], false);
    assert_eq!(checked["execution_authorized"], false);

    let other = source::Verified {
        observed_main: source::CURRENT.source.into(),
        files: verified.files,
    };
    let mismatch = super::super::check_report(&other, 0).unwrap();
    assert_eq!(
        super::super::compare_check(mismatch, &bytes, 3001),
        Err(Error::Evidence)
    );
}
