use serde_json::{Value, json};
use std::process::Command;

#[test]
fn private_health_cli_prints_only_synthetic_values_and_scoped_statuses() {
    let output = Command::new(env!("CARGO_BIN_EXE_infra"))
        .env_clear()
        .args(["machines", "health", "--fixture"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "infra-private-health-fixture-v1",
            "source": "synthetic_fixture",
            "cases": {
                "explicit_service_health": {
                    "capacity": {
                        "status": "observed",
                        "reason": null,
                        "measurements": {
                            "cpu_bp": 0,
                            "memory_bytes": [8_589_934_592_u64, 0],
                            "root_bytes": null
                        }
                    },
                    "dify": {"status": "healthy", "reason": null},
                    "adguard": {"status": "healthy", "reason": null}
                },
                "reported_problem": {
                    "capacity": {"status": "unavailable", "reason": null, "measurements": null},
                    "dify": {"status": "unhealthy", "reason": null},
                    "adguard": {"status": "unavailable", "reason": null}
                },
                "insufficient_evidence": {
                    "capacity": {"status": "unknown", "reason": "missing", "measurements": null},
                    "dify": {"status": "unknown", "reason": "stale"},
                    "adguard": {"status": "unknown", "reason": "scope_mismatch"}
                },
                "invalid_or_ambiguous": {
                    "capacity": {"status": "unknown", "reason": "malformed", "measurements": null},
                    "dify": {"status": "unknown", "reason": "duplicate"},
                    "adguard": {"status": "unknown", "reason": "malformed"}
                }
            }
        })
    );
}

#[test]
fn private_health_cli_has_no_live_or_input_mode() {
    for args in [
        &["machines", "health"][..],
        &["machines", "health", "--live"],
        &["machines", "health", "--fixture", "--input"],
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
