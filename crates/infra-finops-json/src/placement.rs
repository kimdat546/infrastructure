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

pub mod capacity;
mod evidence;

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
    Unknown,
    Low,
    Medium,
    High,
}

impl Pressure {
    fn as_str(self) -> &'static str {
        match self {
            Pressure::Unknown => "unknown",
            Pressure::Low => "low",
            Pressure::Medium => "medium",
            Pressure::High => "high",
        }
    }
}

fn num(row: &Map<String, Value>, key: &str) -> Option<f64> {
    row.get(key).and_then(Value::as_f64)
}

fn uint(row: &Map<String, Value>, key: &str) -> Option<u64> {
    row.get(key).and_then(Value::as_u64)
}

fn bounded(row: &Map<String, Value>, key: &str, lo: f64, hi: f64) -> Option<f64> {
    num(row, key).filter(|v| (lo..=hi).contains(v))
}

// A time-qualified slot is not necessarily evidence of CPU and RAM. Require
// both on a valid sample in each slot. Older rounded exports cannot attest it.
fn core_observed(row: &Map<String, Value>) -> bool {
    uint(row, "capacity_version") == Some(1)
        && uint(row, "cpu_ram_slots") == Some(FULL_DAY_SAMPLES)
        && bounded(row, "cpu_avg", 0.0, 100.0).is_some()
        && uint(row, "ram_band").is_some_and(|band| band <= 2)
        && uint(row, "mem_avail_min_bytes")
            .zip(uint(row, "mem_total_max_bytes"))
            .is_some_and(|(available, total)| total > 0 && available <= total)
}

/// A positive overload signal is still a warning when other signals are
/// missing; an absence of warnings is not evidence that a machine is quiet.
pub fn classify(row: &Map<String, Value>) -> (Pressure, Vec<String>, Vec<&'static str>) {
    let mut level = Pressure::Low;
    let mut reasons = Vec::new();
    let mut unknown = Vec::new();
    let mut raise = |to: Pressure, why: String| {
        level = level.max(to);
        reasons.push(why);
    };
    if uint(row, "capacity_version") == Some(1) {
        for (key, lo, hi, medium, high, label) in [
            ("cpu_avg", 0.0, 100.0, 40.0, 70.0, "average CPU %"),
            (
                "psi_mem_max",
                0.0,
                100.0,
                1.0,
                10.0,
                "peak PSI memory some %",
            ),
            ("psi_io_max", 0.0, 100.0, 5.0, 20.0, "peak PSI io some %"),
            (
                "temp_max",
                -40.0,
                150.0,
                80.0,
                90.0,
                "peak CPU temperature °C",
            ),
        ] {
            match bounded(row, key, lo, hi) {
                Some(v) if v >= high => raise(Pressure::High, format!("{label} {v} ≥ {high}")),
                Some(v) if v >= medium => {
                    raise(Pressure::Medium, format!("{label} {v} ≥ {medium}"))
                }
                Some(_) => {}
                None => unknown.push(key),
            }
        }
        match uint(row, "ram_band") {
            Some(2) => raise(Pressure::High, "peak memory used ≥ 85%".into()),
            Some(1) => raise(Pressure::Medium, "peak memory used ≥ 70%".into()),
            Some(0) => {}
            _ => unknown.push("mem_used_max"),
        }
        match uint(row, "disk_free_min_bytes") {
            Some(v) if v < 20_000_000_000 => {
                raise(Pressure::High, "minimum free disk < 20 GB".into())
            }
            Some(v) if v < 50_000_000_000 => {
                raise(Pressure::Medium, "minimum free disk < 50 GB".into())
            }
            Some(_) => {}
            None => unknown.push("disk_free_min_gb"),
        }
        match uint(row, "swap_band") {
            Some(2) => raise(
                Pressure::High,
                "swap used ≥ 25% of contemporaneous total".into(),
            ),
            Some(1) => raise(Pressure::Medium, "swap used ≥ 256 MiB".into()),
            _ => {}
        }
    }
    // Integer OS categories and the exact CPU-speed limit remain readable
    // even from legacy exports. Never fall back from an explicit SQL null.
    if let Some(v @ 1..=2) = uint(row, "mp_max") {
        raise(Pressure::High, format!("macOS memory pressure {v} ≥ warn"));
    }
    match uint(row, "thermal_max") {
        Some(v @ 2..=3) => raise(Pressure::High, format!("macOS thermal state {v} ≥ serious")),
        Some(1) => raise(Pressure::Medium, "macOS thermal state fair".into()),
        _ => {}
    }
    let limit = row
        .get("cpu_limit_min")
        .or_else(|| row.get("cpu_limit_pct"));
    match limit
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=100.0).contains(v))
    {
        Some(v) if v < 100.0 => raise(Pressure::High, format!("CPU speed limit {v}% < 100")),
        Some(_) => {}
        None => unknown.push("cpu_limit_pct"),
    }
    if !core_observed(row) {
        unknown.push("valid_cpu_ram_each_slot");
        if level == Pressure::Low {
            level = Pressure::Unknown;
        }
    }
    (level, reasons, unknown)
}

fn thinkpad_target(
    level: Pressure,
    ready: bool,
    bytes: Option<u64>,
) -> (&'static str, &'static str) {
    match (level, ready, bytes) {
        (_, false, _) | (_, _, None) | (Pressure::Unknown, _, _) => (
            "unknown",
            "cannot verify CPU/RAM and unrounded headroom for the full window",
        ),
        (Pressure::Low, true, Some(v)) if v >= 2 * 1024 * 1024 * 1024 => (
            "thinkpad-e480",
            "low pressure and at least 2 GiB actually available; preserve Dify/AdGuard headroom",
        ),
        _ => (
            "none",
            "pressure is not low or available memory fell below 2 GiB",
        ),
    }
}

fn mac_target(level: Pressure, ready: bool, github_public: bool) -> (&'static str, &'static str) {
    match (level, ready, github_public) {
        (Pressure::High, _, true) => (
            "mac_reduce_load",
            "Mac is under high pressure; the caller-confirmed public-repo condition allows suggesting standard GitHub Actions",
        ),
        (Pressure::High, _, false) => (
            "mac_reduce_load",
            "Mac is under high pressure; defer heavy work until a zero-cost destination is verified",
        ),
        (Pressure::Unknown, _, _) | (_, false, _) => {
            ("unknown", "cannot verify CPU/RAM for the full window")
        }
        _ => (
            "mac",
            "sufficient CPU/RAM observations and no high pressure; interactive use only, never always-on",
        ),
    }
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
    report_rows(&rows(input)?, github_public, reference)
}

fn report_rows(
    rows: &[Map<String, Value>],
    github_public: bool,
    reference: u64,
) -> Result<Value, String> {
    if rows.is_empty() {
        return Err("no machine_metrics rows".into());
    }
    let mut by_node = std::collections::BTreeMap::new();
    for row in rows {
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
                "coverage_reason":"expected_node_absent","cpu_ram_evidence":"insufficient","pressure":null,"reasons":[],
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
        let ready = core_observed(row);
        if node == "thinkpad-e480" {
            thinkpad = Some(thinkpad_target(
                level,
                ready,
                uint(row, "mem_avail_min_bytes"),
            ));
        }
        if node == "mac" {
            mac = Some(mac_target(level, ready, github_public));
        }
        nodes.push(json!({
            "node": node,
            "samples": samples,
            "evidence": if partial { "partial_window" } else { "at_least_one_day" },
            "pressure": if row.get("n").and_then(Value::as_u64) == Some(0) {None} else {Some(level.as_str())},
            "coverage_reason": reason,
            "cpu_ram_evidence": if ready {"sufficient"} else {"insufficient"},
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
               "why": "public-repo eligibility or Actions allowance not verified; block new billable jobs"})
    };
    let local = |candidate: Option<(&str, &str)>, workload: &str| {
        let (target, why) = if provisional {
            ("unknown", "fleet observation window incomplete")
        } else {
            candidate.unwrap_or(("unknown", "no machine observations"))
        };
        json!({"workload":workload,"target":target,"why":why})
    };
    let always_on = local(thinkpad, "always_on_light_service");
    let interactive = local(mac, "interactive_dev");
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
infra placement report --metrics FILE [--as-of UNIX] [--github-public]    Classify aggregates offline (no network)\n\
infra placement export --stdin [--as-of UNIX]    Export v1 machine evidence (no recommendations)\n\
infra placement assess PROJECT WORKLOAD (--fixture|--stdin)    Review one bounded workload, never allocate";

/// Preserve the recognized export's error contract even when a later
/// argument cannot be decoded. Older subcommands retain their usage response.
pub fn cli_os(args: &[std::ffi::OsString]) -> (Value, u8) {
    let utf8 = |s: &std::ffi::OsString| s.to_str().map(String::from);
    let parsed: Option<Vec<_>> = args.iter().map(utf8).collect();
    match parsed {
        Some(strings) => cli(&strings),
        None if args.first().is_some_and(|a| a == "export") => evidence::invalid_arguments(),
        None => cli(&[]),
    }
}

/// CLI entry: returns (report, exit code).
pub fn cli(args: &[String]) -> (Value, u8) {
    match args.first().map(String::as_str) {
        Some("export") => evidence::cli(&args[1..]),
        Some("assess") => crate::project_assessment::cli(&args[1..], now),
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
            json!({"node":"thinkpad-e480","capacity_version":1,"ram_band":0,"cpu_ram_slots":288,"disk_free_min_bytes":213100000000u64,"mem_avail_min_bytes":4294967296u64,"mem_total_max_bytes":8589934592u64,"n":300,"cpu_avg":1.8,"mem_used_max":46.7,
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
        let r = row(
            json!({"node":"mac","capacity_version":1,"ram_band":1,"n":11,"cpu_avg":14,"mem_used_max":75.1,
            "disk_free_min_bytes":36200000000u64,"disk_free_min_gb":36.2,"mp_max":0,"thermal_max":0}),
        );
        let (level, reasons, unknown) = classify(&r);
        assert_eq!(level, Pressure::Medium);
        assert_eq!(reasons.len(), 2, "{reasons:?}");
        assert!(unknown.contains(&"psi_mem_max") && unknown.contains(&"temp_max"));
    }

    #[test]
    fn high_signals_dominate() {
        for extra in [
            json!({"ram_band": 2}),
            json!({"mp_max": 1}),
            json!({"thermal_max": 2}),
            json!({"cpu_limit_pct": 80}),
            json!({"swap_band": 2}),
            json!({"disk_free_min_bytes": 5000000000u64}),
        ] {
            let mut r = row(json!({"node":"x","capacity_version":1,"cpu_avg":1}));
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
