//! Fixed synthetic replay only. No database path, production source, clock flag or sink.
use serde_json::{Value, json};

const RECEIPT: &str = include_str!("../../../fixtures/telemetry_recovery.json");
const NOW: u64 = 1_800_000_000;
const SOURCE: &str = "synthetic_sqlite_v2";
const SCOPE: &str = "infrastructure/telemetry";
// Model inputs for a drill, not real budgets, retention rules or alert schedules.
const INTAKE: u64 = 300;
const BACKUP: u64 = 3_600;
const DRILL: u64 = 86_400;
const RETENTION: u64 = 7 * DRILL;
const RPO: u64 = 300;
const RTO: u64 = 60;

fn elapsed(end: Option<u64>, start: Option<u64>) -> Option<u64> {
    end?.checked_sub(start?)
}

fn limit(
    alerts: &mut Vec<&'static str>,
    measured: Option<u64>,
    max: u64,
    unknown: &'static str,
    exceeded: &'static str,
) {
    match measured {
        None => alerts.push(unknown),
        Some(n) if n > max => alerts.push(exceeded),
        _ => {}
    }
}

fn review(packet: &Value, now: u64) -> Value {
    let scoped = packet["version"].as_u64() == Some(1)
        && packet["source"] == SOURCE
        && packet["scope"] == SCOPE;
    // Do not project even numeric observations from the wrong source or schema.
    let p = if scoped { packet } else { &Value::Null };
    let n = |k: &str| p[k].as_u64();
    let observed = n("observed_at");
    let backup = n("backup_at");
    let start = n("start");
    let end = n("end");
    let recovered = n("recovered");
    let mut alerts = Vec::new();
    if !scoped {
        alerts.push("source_or_scope_unknown");
    }
    let intake_age = elapsed(Some(now), n("intake"));
    let backup_age = elapsed(Some(now), backup);
    let drill_age = elapsed(Some(now), end);
    let rpo = elapsed(start, recovered);
    let rto = elapsed(end, start);
    let age = elapsed(Some(now), observed);
    for (value, max, unknown, exceeded) in [
        (age, INTAKE, "source_time_unknown", "source_stale"),
        (intake_age, INTAKE, "intake_unknown", "intake_late"),
        (backup_age, BACKUP, "backup_unknown", "backup_missed"),
        (drill_age, DRILL, "drill_unknown", "drill_missed"),
        (rpo, RPO, "loss_window_unknown", "rpo_exceeded"),
        (rto, RTO, "duration_unknown", "rto_exceeded"),
    ] {
        limit(&mut alerts, value, max, unknown, exceeded);
    }
    if elapsed(backup, n("intake")).is_none()
        || elapsed(backup, recovered).is_none()
        || recovered != n("intake")
        || elapsed(start, backup).is_none()
        || elapsed(observed, end).is_none()
    {
        alerts.push("timeline_unproven");
    }
    if backup_age.is_none_or(|n| n > RETENTION) {
        alerts.push("copy_retention_unproven");
    }
    let mut checks = serde_json::Map::new();
    for (key, failed) in [
        ("empty_target", "target_not_isolated_or_empty"),
        ("artifact", "artifact_changed"),
        ("integrity", "integrity_failed"),
        ("schema", "schema_mismatch"),
        ("content", "content_mismatch"),
        ("query", "query_failed"),
    ] {
        let check = p["checks"][key].as_bool();
        checks.insert(key.to_owned(), json!(check));
        match check {
            Some(true) => {}
            Some(false) => alerts.push(failed),
            None if !alerts.contains(&"restore_unproven") => alerts.push("restore_unproven"),
            None => {}
        }
    }
    match p["sqlite_error"].as_bool() {
        Some(false) => {}
        Some(true) => alerts.push("restore_failed"),
        None => alerts.push("restore_outcome_unknown"),
    }
    let size = n("image_bytes").filter(|&size| size > 0);
    let required = size.and_then(|size| size.checked_mul(2));
    match (required, n("simulated_free_bytes")) {
        (Some(required), Some(free)) if free < required => alerts.push("capacity_exhausted"),
        (Some(_), Some(_)) => {}
        _ => alerts.push("capacity_unknown"),
    }
    json!({
        "status": if alerts.is_empty() { "fixture_pass" } else { "hold" },
        "scope": SCOPE, "source": if scoped { Some(SOURCE) } else { None },
        "owner_role": "infrastructure_operator", "fixture_as_of": now,
        "live_recovery": "unknown", "authority": "none",
        "simulated_limits": {"intake_age_s": INTAKE, "backup_age_s": BACKUP,
            "drill_age_s": DRILL, "copy_retention_s": RETENTION, "rpo_s": RPO, "rto_s": RTO},
        "observations": {"source_at": observed, "backup_at": backup, "restore_start": start,
            "restore_end": end, "intake_age_s": intake_age, "backup_age_s": backup_age,
            "drill_age_s": drill_age, "modeled_loss_s": rpo, "modeled_restore_s": rto,
            "sqlite_image_bytes": size, "simulated_free_bytes": n("simulated_free_bytes")},
        "restore_checks": checks, "local_alerts": alerts
    })
}

pub fn fixture_report() -> Value {
    let packet = serde_json::from_str(RECEIPT).unwrap_or(Value::Null);
    review(&packet, NOW)
}

/// Stdin is synthetic diagnostic data, never a new source of authority.
pub fn diagnostic(input: &[u8]) -> Value {
    let canonical: Value = serde_json::from_str(RECEIPT).unwrap_or(Value::Null);
    let parsed = if input.len() <= 4096 {
        serde_json::from_slice::<unique_keys::UniqueKeys>(input)
            .ok()
            .and_then(|_| serde_json::from_slice::<Value>(input).ok())
    } else {
        None
    };
    let mut report = review(parsed.as_ref().unwrap_or(&Value::Null), NOW);
    report["input_kind"] = json!("supplied_unattested_fixture");
    if parsed.is_none() {
        report["local_alerts"] = json!(["invalid_fixture_json"]);
    } else if parsed.as_ref() != Some(&canonical) && report["status"] == "fixture_pass" {
        report["status"] = json!("hold");
        report["local_alerts"] = json!(["unrecognized_fixture"]);
    }
    report
}

#[cfg(test)]
mod tests;
mod unique_keys;
