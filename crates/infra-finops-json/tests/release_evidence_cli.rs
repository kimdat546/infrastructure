use serde_json::{Value, json};
use std::process::Command;

#[test]
fn release_review_reports_only_synthetic_consistency_and_blockers() {
    let output = Command::new(env!("CARGO_BIN_EXE_infra"))
        .env_clear()
        .args(["releases", "review", "--fixture"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "infra-release-evidence-fixture-v1",
            "source": "synthetic_fixture",
            "execution": "disabled",
            "cases": {
                "matched_pair": {"status": "matches_fixture", "side": null, "reason": null},
                "changed_candidate_bytes": {
                    "status": "blocked", "side": "candidate", "reason": "digest_mismatch"
                },
                "changed_rollback_bytes": {
                    "status": "blocked", "side": "rollback", "reason": "digest_mismatch"
                },
                "duplicate_role": {
                    "status": "blocked", "side": "candidate", "reason": "duplicate_module"
                },
                "wrong_rollback_target": {
                    "status": "blocked", "side": "rollback", "reason": "target_mismatch"
                },
                "missing_rollback": {
                    "status": "blocked", "side": "rollback", "reason": "missing_evidence"
                }
            }
        })
    );
}

#[test]
fn release_review_has_no_live_file_input_deploy_or_rollback_mode() {
    for args in [
        &["releases", "review", "--live"][..],
        &["releases", "review", "--fixture", "--input"],
        &["releases", "deploy", "--fixture"],
        &["releases", "rollback", "--fixture"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_infra"))
            .env_clear()
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(
            output.stderr.as_slice(),
            b"No network requests made. Use infra --help.\n"
        );
    }
}
