use serde_json::Value;
use std::process::Command;

#[test]
fn recovery_cli_is_a_fixed_public_safe_replay_not_a_path_interface() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_infra"))
            .args(args)
            .output()
            .unwrap()
    };
    let ok = run(&["telemetry", "recovery", "--fixture"]);
    assert!(ok.status.success());
    let report: Value = serde_json::from_slice(&ok.stdout).unwrap();
    let expected = infra_finops_json::telemetry_recovery::fixture_report();
    assert_eq!(report, expected);
    assert_eq!(report["status"], "fixture_pass");
    assert_eq!(report["authority"], "none");
    for private_field in ["payload", "trace", "node", "receipt"] {
        assert!(!report.to_string().contains(private_field));
    }
    for args in [
        vec!["telemetry", "recovery"],
        vec!["telemetry", "recovery", "--live"],
        vec!["telemetry", "recovery", "--fixture", "caller.db"],
    ] {
        let bad = run(&args);
        assert!(!bad.status.success());
        assert!(bad.stdout.is_empty());
    }
}

#[test]
fn checks_consumed_fixture_on_stdin_but_never_promotes_other_clean_packets() {
    use std::io::Write;
    use std::process::Stdio;

    let check = |bytes: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_infra"))
            .args(["telemetry", "recovery", "--fixture-stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.stderr.is_empty());
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code().unwrap(), r)
    };
    let bytes = include_bytes!("../../../fixtures/telemetry_recovery.json");
    let (code, r) = check(bytes);
    assert_eq!(code, 0);
    assert_eq!(r["input_kind"], "supplied_unattested_fixture");
    let raw = std::str::from_utf8(bytes).unwrap();
    let err = r#""sqlite_error": false"#;
    let scope = r#""scope": "infrastructure/telemetry""#;
    let integrity = r#""integrity": true"#;
    let escaped = r#""\u0069ntegrity": true"#;
    let array = r#""extra":[{"x":0,"\u0078":1}]"#;
    let other = r#""scope": "private_probe""#;
    let invalid = serde_json::json!(["invalid_fixture_json"]);
    for (needle, pair) in [
        (err, format!(r#""sqlite_error": true, {err}"#)),
        (err, format!(r#"{err}, "sqlite_error": true"#)),
        (err, format!("{err}, {err}")),
        (scope, format!("{other}, {scope}")),
        (scope, format!("{scope}, {other}")),
        (integrity, format!(r#""integrity": false, {integrity}"#)),
        (integrity, format!(r#"{integrity}, "integrity": false"#)),
        (integrity, format!("{escaped}, {integrity}")),
        (err, format!("{err}, {array}")),
    ] {
        assert_eq!(raw.matches(needle).count(), 1);
        let (code, r) = check(raw.replacen(needle, &pair, 1).as_bytes());
        assert_eq!(code, 2);
        assert_eq!(r["status"], "hold");
        assert_eq!(r["authority"], "none");
        assert_eq!(r["live_recovery"], "unknown");
        assert_eq!(r["local_alerts"], invalid);
        assert!(r["source"].is_null());
        assert!(!r.to_string().contains("private_probe"));
    }

    // Move the first member to the end. Whitespace counts towards the byte cap.
    let tail = raw.strip_prefix("{\n  \"version\": 1,\n").unwrap();
    let tail = tail.trim_end().strip_suffix('}').unwrap();
    let mut reordered = format!("{{ {tail}, \"version\" : 1 }}").into_bytes();
    reordered.resize(4096, b' ');
    let (code, r) = check(&reordered);
    assert_eq!(code, 0);
    assert_eq!(r["status"], "fixture_pass");
    reordered.push(b' ');
    assert_eq!(check(&reordered).0, 2);

    let mut modified: Value = serde_json::from_slice(bytes).unwrap();
    modified["simulated_free_bytes"] = 2_000_000.into();
    let (code, r) = check(&serde_json::to_vec(&modified).unwrap());
    assert_eq!(code, 2);
    assert_eq!(r["local_alerts"][0], "unrecognized_fixture");
    modified["simulated_free_bytes"] = 0.into();
    let (code, r) = check(&serde_json::to_vec(&modified).unwrap());
    assert_eq!(code, 2);
    assert_eq!(r["local_alerts"][0], "capacity_exhausted");
    let oversized = [b' '; 4097];
    for bytes in [b"not json".as_slice(), oversized.as_slice()] {
        assert_eq!(check(bytes).0, 2);
    }
}
