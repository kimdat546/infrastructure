//! M6 workload placement report (offline).
//!
//! `infra placement query` prints the fixed read-only aggregate SQL for the
//! `machine_metrics` table of the `infra-machines` D1 database.
//! `infra placement report --metrics FILE` reads the JSON that
//! `wrangler d1 execute infra-machines --remote --json --command "<query>"`
//! prints (or a bare array of the same rows) and computes a per-node pressure
//! level and a placement recommendation per workload class. It makes no
//! network request and never writes anything; it only classifies numbers.

use serde_json::{Map, Value, json};

/// A read-only snapshot. The CLI freezes the cutoff before printing the SQL.
pub const QUERY: &str = include_str!("placement_window.sql");
pub const FULL_DAY_SAMPLES: u64 = 288;
const DAY: u64 = 86_400;
const STEP: u64 = 300;
// Allow +/- 60s between consecutive nominal slots; never two missed ticks.
const MAX_GAP: u64 = STEP + 120;
const FLEET: [&str; 3] = ["mac", "thinkpad-e480", "vps"];
const EPOCH: std::ops::RangeInclusive<u64> = 1_700_000_000..=253_402_300_799;

fn now() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|t| t.as_secs())
        .filter(|t| EPOCH.contains(t))
}

fn integer(s: &str) -> Option<u64> {
    s.parse::<u64>().ok().filter(|t| EPOCH.contains(t))
}

pub fn query_at(as_of: u64) -> Result<String, String> {
    if !EPOCH.contains(&as_of) {
        return Err("invalid UTC cutoff".into());
    }
    Ok(QUERY.replace("unixepoch('now')", &as_of.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pressure {
    Low,
    Medium,
    High,
}

impl Pressure {
    fn as_str(self) -> &'static str {
        match self {
            Pressure::Low => "low",
            Pressure::Medium => "medium",
            Pressure::High => "high",
        }
    }
}

fn num(row: &Map<String, Value>, key: &str) -> Option<f64> {
    row.get(key).and_then(Value::as_f64)
}

/// Pressure level and the reasons for it. Missing signals are not treated as
/// healthy evidence: they are listed in `unknown` instead.
pub fn classify(row: &Map<String, Value>) -> (Pressure, Vec<String>, Vec<&'static str>) {
    let mut level = Pressure::Low;
    let mut reasons = Vec::new();
    let mut unknown = Vec::new();
    let mut raise = |to: Pressure, why: String| {
        if to > level {
            level = to;
        }
        reasons.push(why);
    };
    // (key, medium threshold, high threshold, label)
    let upper: [(&str, f64, f64, &str); 5] = [
        ("mem_used_max", 70.0, 85.0, "peak memory used %"),
        ("cpu_avg", 40.0, 70.0, "average CPU %"),
        ("psi_mem_max", 1.0, 10.0, "peak PSI memory some %"),
        ("psi_io_max", 5.0, 20.0, "peak PSI io some %"),
        ("temp_max", 80.0, 90.0, "peak CPU temperature °C"),
    ];
    for (key, medium, high, label) in upper {
        match num(row, key) {
            Some(v) if v >= high => raise(Pressure::High, format!("{label} {v} ≥ {high}")),
            Some(v) if v >= medium => raise(Pressure::Medium, format!("{label} {v} ≥ {medium}")),
            Some(_) => {}
            None => unknown.push(key),
        }
    }
    match num(row, "disk_free_min_gb") {
        Some(v) if v < 20.0 => raise(Pressure::High, format!("minimum free disk {v} GB < 20")),
        Some(v) if v < 50.0 => raise(Pressure::Medium, format!("minimum free disk {v} GB < 50")),
        Some(_) => {}
        None => unknown.push("disk_free_min_gb"),
    }
    if let (Some(used), Some(total)) = (num(row, "swap_mb_max"), num(row, "swap_total_mb")) {
        if total > 0.0 && used / total >= 0.25 {
            raise(
                Pressure::High,
                format!("peak swap {used} MB ≥ 25% of {total} MB"),
            );
        } else if used >= 256.0 {
            raise(Pressure::Medium, format!("peak swap {used} MB ≥ 256"));
        }
    }
    match num(row, "mp_max") {
        Some(v) if v >= 1.0 => raise(Pressure::High, format!("macOS memory pressure {v} ≥ warn")),
        _ => {}
    }
    match num(row, "thermal_max") {
        Some(v) if v >= 2.0 => raise(Pressure::High, format!("macOS thermal state {v} ≥ serious")),
        Some(v) if v >= 1.0 => raise(Pressure::Medium, format!("macOS thermal state {v} ≥ fair")),
        _ => {}
    }
    // The query returns the minimum. Accept the older bare-row spelling only
    // when the aggregate field is absent: explicit null must remain unknown.
    let limit = row
        .get("cpu_limit_min")
        .or_else(|| row.get("cpu_limit_pct"));
    match limit.and_then(Value::as_f64) {
        Some(v) if v < 100.0 => raise(Pressure::High, format!("CPU speed limit {v}% < 100")),
        Some(_) => {}
        None => unknown.push("cpu_limit_pct"),
    }
    (level, reasons, unknown)
}

fn rows(input: &Value) -> Result<Vec<Map<String, Value>>, String> {
    let items = input.as_array().ok_or("expected a JSON array")?;
    let mut list = Vec::new();
    if items.iter().any(|item| item.get("results").is_some()) {
        for item in items {
            if item
                .get("success")
                .is_some_and(|success| success.as_bool() != Some(true))
            {
                return Err("unsuccessful query result".into());
            }
            list.extend(
                item["results"]
                    .as_array()
                    .ok_or("incomplete query result")?
                    .iter()
                    .cloned(),
            );
        }
    } else {
        list.extend(items.iter().cloned());
    }
    list.into_iter()
        .map(|v| match v {
            Value::Object(m) if m.get("node").and_then(Value::as_str).is_some() => Ok(m),
            _ => Err("every row needs a string `node`".into()),
        })
        .collect()
}

/// Check the *query's* measurement window against the independently supplied
/// report time. Legacy first/last/count alone cannot imply coverage.
fn coverage(
    get: impl Fn(&str) -> Option<u64>,
    reference: u64,
    cutoff: Option<u64>,
) -> &'static str {
    let (Some(1), Some(end)) = (get("window_version"), get("as_of")) else {
        return "missing_window_metadata";
    };
    if !EPOCH.contains(&end) || cutoff != Some(end) {
        return "inconsistent_window";
    }
    if reference.checked_sub(end).is_none_or(|age| age > STEP) {
        return "stale_or_future_window";
    }
    if get("has_future") != Some(0) {
        return "future_or_unknown_samples";
    }
    let Some(n) = get("n") else {
        return "missing_count";
    };
    if n == 0 {
        return "no_samples";
    }
    if get("distinct_n") != Some(n) {
        return "duplicate_or_unknown_timestamps";
    }
    if n < FULL_DAY_SAMPLES || get("slots_5m") != Some(FULL_DAY_SAMPLES) {
        return "incomplete_slots";
    }
    let (Some(first), Some(last), Some(gap)) = (get("first"), get("last"), get("max_gap_s")) else {
        return "missing_time_metadata";
    };
    let start = end - DAY;
    if first <= start
        || first > start + STEP
        || last > end
        || last <= end - STEP
        || first >= last
        || reference - last > STEP
    {
        return "stale_or_uncovered_edges";
    }
    if !(1..=MAX_GAP).contains(&gap) || n > last - first + 1 || (last - first).div_ceil(n - 1) > gap
    {
        return "invalid_or_excessive_gap";
    }
    "covered"
}

pub fn report(input: &Value, github_public: bool) -> Result<Value, String> {
    report_at(input, github_public, now().ok_or("unavailable UTC clock")?)
}

pub fn report_at(input: &Value, github_public: bool, reference: u64) -> Result<Value, String> {
    if !EPOCH.contains(&reference) {
        return Err("invalid UTC reference".into());
    }
    let rows = rows(input)?;
    if rows.is_empty() {
        return Err("no machine_metrics rows".into());
    }
    let mut by_node = std::collections::BTreeMap::new();
    for row in &rows {
        let id = row["node"].as_str().ok_or("expected node")?;
        if !FLEET.contains(&id) || by_node.insert(id, row).is_some() {
            return Err("unexpected or duplicate telemetry node".into());
        }
    }
    let cutoff = rows
        .first()
        .and_then(|r| r.get("as_of"))
        .and_then(Value::as_u64)
        .filter(|t| {
            rows.iter()
                .all(|r| r.get("as_of").and_then(Value::as_u64) == Some(*t))
        });
    let mut nodes = Vec::new();
    let mut thinkpad = None;
    let mut mac = None;
    let mut provisional = false;
    for node in FLEET {
        let Some(row) = by_node.get(node).copied() else {
            provisional = true;
            nodes.push(json!({"node":node,"samples":0,"evidence":"partial_window",
                "coverage_reason":"expected_node_absent","pressure":null,"reasons":[],
                "unknown_signals":["telemetry"],"always_on":node!="mac","min_available_memory_gb":null}));
            continue;
        };
        let samples = row.get("n").and_then(Value::as_u64).unwrap_or(0);
        let (level, reasons, unknown) = classify(row);
        let reason = coverage(
            |key| row.get(key).and_then(Value::as_u64),
            reference,
            cutoff,
        );
        let partial = reason != "covered";
        provisional |= partial;
        let always_on = node != "mac";
        let mem_avail = num(row, "mem_avail_min_gb");
        if node == "thinkpad-e480" {
            thinkpad = Some((level, mem_avail));
        }
        if node == "mac" {
            mac = Some(level);
        }
        nodes.push(json!({
            "node": node,
            "samples": samples,
            "evidence": if partial { "partial_window" } else { "at_least_one_day" },
            "pressure": if row.get("n").and_then(Value::as_u64) == Some(0) {None} else {Some(level.as_str())},
            "coverage_reason": reason,
            "reasons": reasons,
            "unknown_signals": unknown,
            "always_on": always_on,
            "min_available_memory_gb": mem_avail,
        }));
    }

    let ci = if github_public {
        json!({"workload": "ci_build_test", "target": "github_actions",
               "why": "public repository: standard GitHub-hosted runners are free; no load on owner machines"})
    } else {
        json!({"workload": "ci_build_test", "target": "unknown",
               "why": "private repository: Actions allowance not verified; block new billable jobs"})
    };
    let always_on = match thinkpad {
        _ if provisional => {
            json!({"workload":"always_on_light_service","target":"unknown","why":"fleet observation window incomplete"})
        }
        Some((Pressure::Low, Some(gb))) if gb >= 2.0 => json!({
            "workload": "always_on_light_service", "target": "thinkpad-e480",
            "why": format!("low pressure and ≥ {gb} GB available at the observed minimum; keep Dify/AdGuard headroom")}),
        Some((level, _)) => json!({
            "workload": "always_on_light_service", "target": "none",
            "why": format!("thinkpad-e480 pressure {} or memory headroom below 2 GB", level.as_str())}),
        None => json!({"workload": "always_on_light_service", "target": "unknown",
                        "why": "no thinkpad-e480 samples"}),
    };
    let interactive = match mac {
        _ if provisional => {
            json!({"workload":"interactive_dev","target":"unknown","why":"fleet observation window incomplete"})
        }
        Some(Pressure::High) => json!({"workload": "interactive_dev", "target": "mac_reduce_load",
            "why": "Mac is under high pressure: move builds/tests to GitHub Actions"}),
        Some(level) => json!({"workload": "interactive_dev", "target": "mac",
            "why": format!("Mac pressure {}; only while the owner is using it, never as an always-on host", level.as_str())}),
        None => {
            json!({"workload": "interactive_dev", "target": "unknown", "why": "no mac samples"})
        }
    };
    let heavy = json!({"workload": "heavy_build", "target": if github_public { "github_actions" } else { "unknown" },
        "why": "long builds stay off the Mac (interactive) and the ThinkPad (Dify/AdGuard host)"});

    Ok(json!({
        "version": 1,
        "kind": "infra.placement.report",
        "provisional": provisional,
        "as_of": reference, "query_as_of": cutoff,
        "full_day_samples": FULL_DAY_SAMPLES,
        "nodes": nodes,
        "recommendations": [ci, heavy, always_on, interactive],
        "limits": ["offline classification of aggregates only; not an authorization to place or deploy anything"],
    }))
}

pub const USAGE: &str = "infra placement query [--as-of UNIX]    Print read-only single-day SQL\n\
infra placement report --metrics FILE [--as-of UNIX] [--github-public]    Classify aggregates offline (no network)";

/// CLI entry: returns (report, exit code).
pub fn cli(args: &[String]) -> (Value, u8) {
    match args.first().map(String::as_str) {
        Some("query") => {
            let t = match &args[1..] {
                [] => now(),
                [flag, value] if flag == "--as-of" => integer(value),
                _ => None,
            };
            match t.and_then(|end| query_at(end).ok().map(|sql| (end, sql))) {
                Some((end, sql)) => (json!({"status":"ok","query":sql,"as_of":end}), 0),
                None => (json!({"status":"usage","usage":USAGE}), 2),
            }
        }
        Some("report") => {
            let mut file = None;
            let mut public = false;
            let mut as_of = None;
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--metrics" => file = it.next().cloned(),
                    "--github-public" => public = true,
                    "--as-of" if as_of.is_none() => {
                        as_of = it.next().and_then(|s| integer(s));
                        if as_of.is_none() {
                            return (json!({"status":"usage","usage":USAGE}), 2);
                        }
                    }
                    _ => return (json!({"status": "usage", "usage": USAGE}), 2),
                }
            }
            let Some(file) = file else {
                return (json!({"status": "usage", "usage": USAGE}), 2);
            };
            let parsed = std::fs::read_to_string(&file)
                .map_err(|e| format!("read {file}: {e}"))
                .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
            let Some(t) = as_of.or_else(now) else {
                return (json!({"status":"error","error":"unavailable UTC clock"}), 1);
            };
            match parsed.and_then(|v| report_at(&v, public, t)) {
                Ok(mut r) => {
                    r["status"] = json!("ok");
                    (r, 0)
                }
                Err(error) => (json!({"status": "error", "error": error}), 1),
            }
        }
        _ => (json!({"status": "usage", "usage": USAGE}), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn quiet_linux_node_is_low() {
        let r = row(
            json!({"node":"thinkpad-e480","n":300,"cpu_avg":1.8,"mem_used_max":46.7,
            "psi_mem_max":0,"psi_io_max":0,"temp_max":48,"disk_free_min_gb":213.1,
            "swap_mb_max":0,"swap_total_mb":8088}),
        );
        let (level, reasons, unknown) = classify(&r);
        assert_eq!(level, Pressure::Low);
        assert!(reasons.is_empty());
        assert_eq!(unknown, ["cpu_limit_pct"]);
    }

    #[test]
    fn mac_without_psi_reports_unknown_not_healthy() {
        let r = row(json!({"node":"mac","n":11,"cpu_avg":14,"mem_used_max":75.1,
            "disk_free_min_gb":36.2,"mp_max":0,"thermal_max":0}));
        let (level, reasons, unknown) = classify(&r);
        assert_eq!(level, Pressure::Medium);
        assert_eq!(reasons.len(), 2, "{reasons:?}");
        assert!(unknown.contains(&"psi_mem_max") && unknown.contains(&"temp_max"));
    }

    #[test]
    fn high_signals_dominate() {
        for extra in [
            json!({"mem_used_max": 90}),
            json!({"mp_max": 1}),
            json!({"thermal_max": 2}),
            json!({"cpu_limit_pct": 80}),
            json!({"swap_mb_max": 3000, "swap_total_mb": 8000}),
            json!({"disk_free_min_gb": 5}),
        ] {
            let mut r = row(json!({"node":"x","cpu_avg":1}));
            r.extend(extra.as_object().cloned().unwrap());
            assert_eq!(classify(&r).0, Pressure::High, "{extra}");
        }
    }

    #[test]
    fn report_from_wrangler_shape() {
        let input = json!([{"results":[
            {"node":"mac","n":11,"cpu_avg":14,"mem_used_max":75.1,"disk_free_min_gb":36.2,"mp_max":0,"thermal_max":0},
            {"node":"thinkpad-e480","n":12,"cpu_avg":1.8,"mem_used_max":46.7,"mem_avail_min_gb":4.09,
             "psi_mem_max":0,"psi_io_max":0,"temp_max":48,"disk_free_min_gb":213.1,"swap_mb_max":0,"swap_total_mb":8088}
        ],"success":true}]);
        let r = report(&input, true).unwrap();
        assert_eq!(r["provisional"], true);
        let recs = r["recommendations"].as_array().unwrap();
        let target = |w: &str| {
            recs.iter().find(|x| x["workload"] == w).unwrap()["target"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(target("ci_build_test"), "github_actions");
        assert_eq!(target("heavy_build"), "github_actions");
        assert_eq!(target("always_on_light_service"), "unknown");
        assert_eq!(target("interactive_dev"), "unknown");
        assert_eq!(r["nodes"][0]["always_on"], false);
        assert_eq!(r["nodes"][1]["always_on"], true);
    }

    #[test]
    fn private_repo_or_busy_thinkpad_blocks() {
        let input = json!([{"node":"thinkpad-e480","n":400,"first":1800000000,"last":1800086400,"cpu_avg":80,"mem_avail_min_gb":1.0}]);
        let r = report(&input, false).unwrap();
        assert_eq!(r["provisional"], true);
        let recs = r["recommendations"].as_array().unwrap();
        assert_eq!(recs[0]["target"], "unknown");
        assert_eq!(recs[2]["target"], "unknown");
        assert_eq!(recs[3]["target"], "unknown");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(report(&json!({}), true).is_err());
        assert!(report(&json!([]), true).is_err());
        assert!(report(&json!([{"n":1}]), true).is_err());
        assert_eq!(cli(&["report".into()]).1, 2);
        assert_eq!(cli(&["query".into()]).1, 0);
    }
}
