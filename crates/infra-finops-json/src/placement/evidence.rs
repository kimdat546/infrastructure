//! Public v1 observation-only projection. Never serialize an input object or a recommendation.
use super::{DAY, EPOCH, FLEET, FULL_DAY_SAMPLES, STEP, bounded, integer, now, report_rows, rows};
use serde_json::{Map, Value, json};
use std::io::{self, Read};

const MAX_BYTES: u64 = 65_536;

fn envelope(reference: Option<u64>) -> Value {
    json!({
        "kind":"infra.placement.machine_evidence", "version":1,
        "source":"offline_unattested_m6_aggregate", "evaluated_at_utc_s":reference,
        "cost":{"status":"unknown","incremental_usd":null},
        "reserved":false, "execution_authorized":false
    })
}

fn refused(reference: Option<u64>, reason: &'static str) -> (Value, u8) {
    let mut out = envelope(reference);
    out["status"] = json!("refused");
    out["reason"] = json!(reason);
    (out, 2)
}

fn machine(id: &str, node: &Value, row: Option<&Map<String, Value>>) -> Value {
    let number = |key: &str| row.and_then(|r| r.get(key)?.as_u64());
    let sampled = number("n").is_some_and(|n| n > 0);
    let precise = sampled && number("capacity_version") == Some(1);
    let total = number("mem_total_max_bytes").filter(|&n| precise && n > 0);
    let avail = number("mem_avail_min_bytes").filter(|&a| total.is_some_and(|t| a <= t));
    let cpu = row.and_then(|r| bounded(r, "cpu_avg", 0.0, 100.0).filter(|_| precise));
    let cutoff = number("as_of").filter(|t| EPOCH.contains(t));
    let in_window = |&t: &u64| sampled && cutoff.is_some_and(|end| t > end - DAY && t <= end);
    let last = number("last").filter(in_window);
    let cpu_slots = number("cpu_ram_slots").filter(|&v| {
        number("capacity_version") == Some(1)
            && v <= FULL_DAY_SAMPLES
            && number("n").is_some_and(|n| v <= n)
            && number("slots_5m").is_some_and(|n| v <= n)
    });
    let covered = node["coverage_reason"] == "covered";
    // A valid sample with zero available bytes and positive total always sets
    // band 2. Other extrema may come from different samples; never divide them.
    let ram_conflict = avail == Some(0) && number("ram_band") != Some(2);
    let has_core = node["cpu_ram_evidence"] == "sufficient"
        && cpu_slots == Some(FULL_DAY_SAMPLES)
        && !ram_conflict;
    // Insufficient evidence must never read as a clean bill of health. Retain
    // an actual M6 warning in a partial window, distinctly historical.
    let pressure = match node["pressure"].as_str() {
        Some("high") if sampled => "high",
        Some("medium") if sampled => "medium",
        Some("low") if covered && has_core => "low",
        _ => "unknown",
    };
    let reasons = if sampled {
        node["reasons"].clone()
    } else {
        json!([])
    };
    let mut holds = Vec::new();
    if !covered {
        holds.push("window_incomplete");
    }
    if ram_conflict {
        holds.push("zero_ram_conflicts_with_band");
    } else if !has_core {
        holds.push("missing_cpu_ram_evidence");
    }
    json!({
        "machine_id":id, "latest_in_window_utc_s":last,
        "coverage":{"reason":node["coverage_reason"],"samples":number("n"),
            "distinct_samples":number("distinct_n"),"occupied_5m_slots":number("slots_5m"),
            "max_gap_s":number("max_gap_s")},
        "observations":{"cpu_avg_pct":cpu, "ram_total_max_bytes":total,
            "ram_available_min_bytes":avail, "ram_allocatable_bytes":null, "cpu_ram_slots":cpu_slots},
        "cpu_ram_evidence":if covered && has_core { "sufficient" } else { "insufficient" },
        "pressure_at_reference":if covered { pressure } else { "unknown" },
        "window_pressure":pressure,
        "pressure_reasons":reasons, "unknown_signals":node["unknown_signals"],
        "evidence_holds":holds
    })
}

fn export(input: &[u8], reference: u64) -> Option<Value> {
    let input = crate::unique_keys::parse(input)?;
    project(&input, reference)
}

pub(super) fn project(input: &Value, reference: u64) -> Option<Value> {
    let rows = rows(input).ok()?;
    // The legacy report owns the canonical roster, coverage and pressure rules.
    let report = report_rows(&rows, false, reference).ok()?;
    let nodes = report["nodes"].as_array()?;
    let mut machines = Vec::with_capacity(FLEET.len());
    for id in FLEET {
        let node = nodes.iter().find(|n| n["node"] == id)?;
        let row = rows.iter().find(|r| r["node"] == id);
        machines.push(machine(id, node, row));
    }
    let mut out = envelope(Some(reference));
    out["status"] = json!("reported");
    let cutoff = report["query_as_of"].as_u64().filter(|t| EPOCH.contains(t));
    out["query_cutoff_utc_s"] = json!(cutoff);
    out["window"] = json!({"duration_s":DAY,"slot_s":STEP,"required_slots":FULL_DAY_SAMPLES,
        "provisional":report["provisional"]});
    out["machines"] = json!(machines);
    Some(out)
}

pub(super) fn invalid_arguments() -> (Value, u8) {
    refused(None, "invalid_arguments_or_clock")
}

pub(super) fn cli(args: &[String]) -> (Value, u8) {
    let (reference, clock) = match args {
        [stdin] if stdin == "--stdin" => (now(), "system_utc"),
        [stdin, flag, value] if stdin == "--stdin" && flag == "--as-of" => {
            (integer(value), "replay")
        }
        _ => (None, "unknown"),
    };
    let Some(reference) = reference else {
        return invalid_arguments();
    };
    let mut bytes = Vec::new();
    if io::stdin()
        .lock()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_BYTES
    {
        return refused(Some(reference), "invalid_input");
    }
    match export(&bytes, reference) {
        Some(mut out) => {
            out["evaluation_clock"] = json!(clock);
            (out, 0)
        }
        None => refused(Some(reference), "invalid_input"),
    }
}
