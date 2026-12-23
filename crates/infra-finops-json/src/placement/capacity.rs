//! Pure projection of two bounded SELECT result sets. It never accepts a DB handle.
use super::{EPOCH, FLEET, evidence};
use serde_json::{Value, json};

const SAFE: u64 = (1 << 53) - 1;

fn missing(reason: &'static str) -> Value {
    json!({"observed_utc_s":null,"age_s":null,"freshness":"missing","cpu_used_pct":null,
        "ram_total_bytes":null,"ram_available_bytes":null,"root_available_bytes":null,
        "reasons":[reason]})
}

fn storage(v: &Value) -> (Option<u64>, Option<u64>) {
    let Some(pair) = v.as_array().filter(|a| a.len() == 2) else {
        return (None, None);
    };
    let total = pair[0].as_u64().filter(|t| (1..=SAFE).contains(t));
    let available = pair[1].as_u64().filter(|a| total.is_some_and(|t| *a <= t));
    (total, available)
}

fn latest(id: &str, now: u64, rows: &[Value]) -> Value {
    let mut hits = rows.iter().filter(|r| r["node"] == id);
    let Some(r) = hits.next() else {
        return missing("no_status_row");
    };
    if hits.next().is_some() {
        return missing("ambiguous_status");
    }
    let Some(at) = r["observed"].as_u64().filter(|n| EPOCH.contains(n)) else {
        return missing("invalid_time");
    };
    let Some(age) = now.checked_sub(at) else {
        return missing("future_sample");
    };
    let Some(p) = r["payload"]
        .as_str()
        .filter(|s| s.len() <= 1024)
        .and_then(|s| crate::unique_keys::parse(s.as_bytes()))
        .filter(|p| {
            matches!(p["schema"].as_u64(), Some(1 | 2))
                && p["node"] == id
                && p["observed"].as_u64() == Some(at)
        })
    else {
        return missing("invalid_status");
    };
    let cpu = p["cpu_bp"].as_u64().filter(|n| *n <= 10_000);
    let (total, available) = storage(&p["memory_bytes"]);
    let (_, root) = storage(&p["root_bytes"]);
    let mut reasons = Vec::new();
    for (absent, why) in [
        (age > 420, "stale_sample"),
        (cpu.is_none(), "missing_or_invalid_cpu"),
        (total.is_none(), "missing_or_invalid_ram_total"),
        (available.is_none(), "missing_or_invalid_ram_available"),
        (root.is_none(), "missing_or_invalid_root_available"),
    ] {
        if absent {
            reasons.push(why);
        }
    }
    json!({"observed_utc_s":at,"age_s":age,"freshness":if age <= 420 {"fresh"} else {"stale"},
        "cpu_used_pct":cpu.map(|v| v as f64 / 100.0),"ram_total_bytes":total,
        "ram_available_bytes":available,"root_available_bytes":root,"reasons":reasons})
}

/// No recommendation or authority. Only fields constructed here or by the
/// existing placement v1 allowlist can cross the protocol boundary.
pub fn project(input: &[u8]) -> Option<Value> {
    if input.len() > 32_768 {
        return None;
    }
    let v = crate::unique_keys::parse(input)?;
    let now = v["now"].as_u64().filter(|n| EPOCH.contains(n))?;
    let status = v["latest"].as_array().filter(|r| r.len() <= FLEET.len())?;
    let known = |r: &Value| r["node"].as_str().is_some_and(|id| FLEET.contains(&id));
    if !status.iter().all(known) {
        return None;
    }
    let window = &v["window"];
    let rows = window.as_array().filter(|r| r.len() == FLEET.len())?;
    if rows.iter().any(|r| r["as_of"].as_u64() != Some(now)) {
        return None;
    }
    let projected = evidence::project(window, now)?;
    let by_machine = projected["machines"].as_array()?;
    let machines: Vec<_> = FLEET
        .iter()
        .zip(by_machine)
        .map(|(id, history)| {
            json!({"machine_id":id,"latest":latest(id, now, status),"window_24h":history,
                "ram_allocatable_bytes":null})
        })
        .collect();
    Some(json!({
        "kind":"infra.machine_capacity","version":1,"evaluated_at_utc_s":now,"machines":machines,
        "cost":{"status":"unknown","incremental_usd":null},"quota":{"status":"unknown"},
        "reserved":false,"execution_authorized":false
    }))
}

#[cfg(test)]
mod tests;
