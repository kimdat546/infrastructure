use super::*;
use std::process::Command;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scripts/telemetry_drill_fixture.sh"
);

fn fixture() -> Value {
    serde_json::from_str(RECEIPT).unwrap()
}

fn replay(mode: &str) -> Value {
    let out = Command::new("sh")
        .args([SCRIPT, mode])
        .output()
        .unwrap();
    assert!(out.status.success(), "SQLite fixture harness unavailable");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn holds(p: &Value, reason: &str) {
    let r = review(p, NOW);
    assert_eq!(r["status"], "hold");
    let alerts = r["local_alerts"].as_array().unwrap();
    assert!(alerts.contains(&json!(reason)));
    assert_eq!(r["live_recovery"], "unknown");
}

#[test]
fn real_sqlite_copy_closed_source_empty_restore_and_query_match_receipt() {
    let p = replay("ok");
    assert_eq!(p, fixture());
    let r = review(&p, NOW);
    assert_eq!(r["status"], "fixture_pass");
    assert_eq!(r["observations"]["modeled_loss_s"], 60);
    assert_eq!(r["observations"]["modeled_restore_s"], 5);
    assert_eq!(r["local_alerts"], json!([]));
}

#[test]
fn altered_image_invalid_database_rows_schema_missing_node_and_isolation_fail_closed() {
    for (mode, reason) in [
        ("corrupt", "restore_failed"),
        ("changed", "artifact_changed"),
        ("content", "content_mismatch"),
        ("schema", "schema_mismatch"),
        ("missing", "intake_unknown"),
        ("alias", "target_not_isolated_or_empty"),
        ("occupied", "target_not_isolated_or_empty"),
    ] {
        holds(&replay(mode), reason);
    }
}

#[test]
fn provenance_missing_evidence_future_or_contradiction_cannot_pass() {
    for key in ["scope", "source", "version"] {
        let mut p = fixture();
        p[key] = json!("wrong-private-value");
        holds(&p, "source_or_scope_unknown");
        let r = review(&p, NOW);
        assert!(r["observations"]["sqlite_image_bytes"].is_null());
        assert!(!r.to_string().contains("wrong-private-value"));
    }
    let mut p = fixture();
    let expired = json!(NOW - RETENTION - 1);
    for (k, v, alert) in [
        ("observed_at", Value::Null, "source_time_unknown"),
        ("observed_at", json!(NOW + 1), "source_time_unknown"),
        ("observed_at", json!(NOW - INTAKE - 1), "source_stale"),
        ("intake", Value::Null, "intake_unknown"),
        ("intake", json!(NOW - INTAKE - 1), "intake_late"),
        ("backup_at", Value::Null, "backup_unknown"),
        ("end", Value::Null, "drill_unknown"),
        ("end", json!(NOW - DRILL - 1), "drill_missed"),
        ("backup_at", json!(NOW - BACKUP - 1), "backup_missed"),
        ("backup_at", expired, "copy_retention_unproven"),
        ("start", json!(NOW - 51), "timeline_unproven"),
        ("end", json!(NOW - 31), "duration_unknown"),
        ("recovered", json!(NOW - 100), "timeline_unproven"),
        ("sqlite_error", Value::Null, "restore_outcome_unknown"),
        ("simulated_free_bytes", Value::Null, "capacity_unknown"),
        ("image_bytes", json!(u64::MAX), "capacity_unknown"),
    ] {
        let original = p[k].clone();
        p[k] = v;
        holds(&p, alert);
        p[k] = original;
    }
    let checks = ["integrity", "artifact", "content", "schema", "query"];
    p["checks"]["empty_target"] = Value::Null;
    holds(&p, "restore_unproven");
    p["checks"]["empty_target"] = json!(true);
    for k in checks {
        let mut bad = p.clone();
        bad["checks"].as_object_mut().unwrap().remove(k);
        holds(&bad, "restore_unproven");
    }
}

#[test]
fn modeled_bounds_are_inclusive_and_capacity_must_cover_copy_and_destination() {
    let mut p = fixture();
    // Start at NOW - 60; restore just in time. Incident minus watermark tests RPO.
    p["start"] = json!(NOW - RTO);
    p["end"] = json!(NOW);
    p["backup_at"] = json!(NOW - 70);
    p["intake"] = json!(NOW - 200);
    p["recovered"] = p["intake"].clone();
    let size = p["image_bytes"].as_u64().unwrap();
    p["simulated_free_bytes"] = json!(2 * size);
    assert_eq!(review(&p, NOW)["status"], "fixture_pass");
    p["simulated_free_bytes"] = json!(2 * size - 1);
    holds(&p, "capacity_exhausted");
    p["start"] = json!(NOW - RTO - 1);
    holds(&p, "rto_exceeded");
    p["intake"] = json!(NOW - RTO - 1 - RPO);
    p["recovered"] = p["intake"].clone();
    let r = review(&p, NOW);
    let alerts = r["local_alerts"].as_array().unwrap();
    assert!(!alerts.contains(&json!("rpo_exceeded")));
    p["recovered"] = json!(NOW - RTO - 2 - RPO);
    holds(&p, "rpo_exceeded");
}
