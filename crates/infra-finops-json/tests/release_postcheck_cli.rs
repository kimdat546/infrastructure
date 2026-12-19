use serde_json::{Value, json};
use std::process::Command;

#[test]
fn release_postcheck_prints_separate_synthetic_statuses_without_sensitive_fields() {
    let output = Command::new(env!("CARGO_BIN_EXE_infra"))
        .env_clear()
        .args(["releases", "postcheck", "--fixture"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "infra-release-postcheck-fixture-v1",
            "source": "synthetic_fixture",
            "execution": "disabled",
            "cases": {
                "candidate_without_reversion": {
                    "candidate": {"status": "matches_fixture", "reason": null},
                    "reversion": {"status": "unconfirmed", "reason": "missing_receipt"}
                },
                "failed_candidate_reversion_matches": {
                    "candidate": {"status": "failed", "reason": "owner_read"},
                    "reversion": {"status": "matches_fixture", "reason": null}
                },
                "unknown_denial": {
                    "candidate": {"status": "unconfirmed", "reason": "check_unknown"},
                    "reversion": {"status": "unconfirmed", "reason": "missing_receipt"}
                },
                "wrong_reversion_release": {
                    "candidate": {"status": "matches_fixture", "reason": null},
                    "reversion": {"status": "unconfirmed", "reason": "release_mismatch"}
                },
                "reversion_not_linked": {
                    "candidate": {"status": "matches_fixture", "reason": null},
                    "reversion": {"status": "unconfirmed", "reason": "predecessor_mismatch"}
                },
                "stale_candidate": {
                    "candidate": {"status": "unconfirmed", "reason": "stale"},
                    "reversion": {"status": "unconfirmed", "reason": "predecessor_unconfirmed"}
                }
            }
        })
    );
}

#[test]
fn release_postcheck_has_no_live_input_or_action_mode() {
    for args in [
        &["releases", "postcheck", "--live"][..],
        &["releases", "postcheck", "--fixture", "--input"],
        &["releases", "postcheck", "--rollback"],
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
