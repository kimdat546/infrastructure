use serde_json::{Value, json};
use std::process::Command;

#[test]
fn placement_fixture_emits_only_gate_outcomes() {
    let output = Command::new(env!("CARGO_BIN_EXE_infra"))
        .env_clear()
        .args(["placement", "review", "--fixture"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let complete = json!({"status":"complete","reason":null});
    let hold = |reason| json!({"status":"hold","reason":reason});
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "infra-placement-evidence-fixture-v1",
            "source": "synthetic_fixture",
            "execution": "disabled",
            "cases": {
                "scoped_fixture": {
                    "status": "fixture_evidence_complete",
                    "capacity": complete, "cost": complete,
                    "protection": complete, "recovery": complete
                },
                "missing_evidence": {
                    "status": "hold", "capacity": hold("missing"), "cost": hold("cash_unknown"),
                    "protection": complete, "recovery": complete
                },
                "insufficient_headroom": {
                    "status": "hold", "capacity": hold("insufficient_capacity"),
                    "cost": hold("credit_insufficient"),
                    "protection": complete, "recovery": complete
                },
                "unresolved_safety": {
                    "status": "hold", "capacity": complete, "cost": complete,
                    "protection": hold("protected_impact_uncleared"),
                    "recovery": hold("backup_or_restore_missing")
                }
            }
        })
    );
}

#[test]
fn placement_cli_rejects_live_input_and_allocation_modes() {
    for args in [
        &["placement", "review", "--live"][..],
        &["placement", "review", "--fixture", "--input"],
        &["placement", "allocate", "--fixture"],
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
