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

/// Read-only aggregate over the retained sample history, one row per node.
pub const QUERY: &str = "SELECT node, COUNT(*) n, MIN(observed) first, MAX(observed) last, \
ROUND(AVG(cpu_bp)/100.0,1) cpu_avg, ROUND(MAX(cpu_bp)/100.0,1) cpu_max, \
ROUND(MAX(memory_total)/1073741824.0,1) mem_gb, \
ROUND(MAX(1.0-1.0*memory_available/memory_total)*100,1) mem_used_max, \
ROUND(MIN(memory_available)/1073741824.0,2) mem_avail_min_gb, \
ROUND(MAX(swap_used)/1048576.0,0) swap_mb_max, ROUND(MAX(swap_total)/1048576.0,0) swap_total_mb, \
ROUND(AVG(load1_x100)/100.0,2) load1_avg, ROUND(MAX(psi_memory_bp)/100.0,2) psi_mem_max, \
ROUND(MAX(psi_io_bp)/100.0,2) psi_io_max, ROUND(MAX(temp_dc)/10.0,1) temp_max, \
MAX(mem_pressure) mp_max, MAX(thermal) thermal_max, MIN(cpu_limit_pct) cpu_limit_min, \
ROUND(MIN(root_available)/1e9,1) disk_free_min_gb FROM machine_metrics GROUP BY node";

/// Samples in 24 hours at the 5-minute telemetry interval.
pub const FULL_DAY_SAMPLES: u64 = 288;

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
    let list = match input {
        Value::Array(items) if items.first().is_some_and(|i| i.get("results").is_some()) => items
            .iter()
            .flat_map(|i| i["results"].as_array().cloned().unwrap_or_default())
            .collect::<Vec<_>>(),
        Value::Array(items) => items.clone(),
        _ => return Err("expected a JSON array (wrangler --json output or rows)".into()),
    };
    list.into_iter()
        .map(|v| match v {
            Value::Object(m) if m.get("node").and_then(Value::as_str).is_some() => Ok(m),
            _ => Err("every row needs a string `node`".into()),
        })
        .collect()
}

/// Build the placement report. `github_public` is whether the repository is
/// public (standard GitHub-hosted runners are then free).
pub fn report(input: &Value, github_public: bool) -> Result<Value, String> {
    let rows = rows(input)?;
    if rows.is_empty() {
        return Err("no machine_metrics rows".into());
    }
    let mut nodes = Vec::new();
    let mut thinkpad = None;
    let mut mac = None;
    let mut provisional = false;
    for row in &rows {
        let node = row["node"].as_str().unwrap_or_default().to_string();
        let samples = row.get("n").and_then(Value::as_u64).unwrap_or(0);
        let (level, reasons, unknown) = classify(row);
        let span = row
            .get("first")
            .and_then(Value::as_u64)
            .zip(row.get("last").and_then(Value::as_u64))
            .and_then(|(first, last)| last.checked_sub(first));
        let partial = samples < FULL_DAY_SAMPLES || span.unwrap_or(0) < 86_400;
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
            "pressure": level.as_str(),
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
        "full_day_samples": FULL_DAY_SAMPLES,
        "nodes": nodes,
        "recommendations": [ci, heavy, always_on, interactive],
        "limits": ["offline classification of aggregates only; not an authorization to place or deploy anything"],
    }))
}

pub const USAGE: &str = "infra placement query    Print the read-only D1 aggregate SQL\n\
infra placement report --metrics FILE [--github-public]    Classify aggregates offline (no network)";

/// CLI entry: returns (report, exit code).
pub fn cli(args: &[String]) -> (Value, u8) {
    match args.first().map(String::as_str) {
        Some("query") if args.len() == 1 => (json!({"status": "ok", "query": QUERY}), 0),
        Some("report") => {
            let mut file = None;
            let mut public = false;
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--metrics" => file = it.next().cloned(),
                    "--github-public" => public = true,
                    _ => return (json!({"status": "usage", "usage": USAGE}), 2),
                }
            }
            let Some(file) = file else {
                return (json!({"status": "usage", "usage": USAGE}), 2);
            };
            let parsed = std::fs::read_to_string(&file)
                .map_err(|e| format!("read {file}: {e}"))
                .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
            match parsed.and_then(|v| report(&v, public)) {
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
        assert_eq!(target("always_on_light_service"), "thinkpad-e480");
        assert_eq!(target("interactive_dev"), "mac");
        assert_eq!(r["nodes"][0]["always_on"], false);
        assert_eq!(r["nodes"][1]["always_on"], true);
    }

    #[test]
    fn private_repo_or_busy_thinkpad_blocks() {
        let input = json!([{"node":"thinkpad-e480","n":400,"first":1800000000,"last":1800086400,"cpu_avg":80,"mem_avail_min_gb":1.0}]);
        let r = report(&input, false).unwrap();
        assert_eq!(r["provisional"], false);
        let recs = r["recommendations"].as_array().unwrap();
        assert_eq!(recs[0]["target"], "unknown");
        assert_eq!(recs[2]["target"], "none");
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
