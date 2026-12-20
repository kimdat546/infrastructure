//! Actual CLI -> SQLite over the real DDL -> --metrics JSON -> actual CLI.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const END: u64 = 1_800_000_000;
const SCHEMA: &str = include_str!("../../../apps/telemetry/history.sql");
const FIXTURE: &str = r#"
import json, sqlite3, sys
ddl, query, mode, value = sys.argv[1:]
end = 1_800_000_000
lo = end - 86400
db = sqlite3.connect(":memory:")
db.executescript(ddl)
db.row_factory = sqlite3.Row
for node in ("mac", "thinkpad-e480", "vps"):
    if node == "thinkpad-e480" and mode == "absent": continue
    def insert(t, limit):
        db.execute("INSERT INTO machine_metrics(node,observed,cpu_limit_pct) VALUES(?,?,?)",
                   (node, t, limit))
    # The open left edge is not part of the pressure aggregation.
    if (mode, node) != ("sparse", "mac"): insert(lo, 25)
    for i in range(288):
        t = lo + i*300 + 150
        if mode in ("edge", "assessment"): t += 150   # includes exactly end; starts at lo+300
        if mode == "jitter": t += 60 if i%2 else -60
        if node == "mac":
            if mode == "gap" and i == 100: t = lo + i*300 + 1
            if mode == "gap" and i == 101: t = lo + i*300 + 299
            if mode == "missing_slot" and i == 10: continue
            if mode == "missing_slot" and i == 11: insert(t-60, 100)
            if mode == "too_few" and i == 10: continue
            if mode == "old": t -= 7*86400
            if mode == "sparse": t = end - (287-i)*3600
        limit = None if value == "null" else (int(value) if i == 0 else 100)
        insert(t, limit)
    if node == "mac" and mode == "future": insert(end+1,80)
# Always use the actual three-node schema, not a handcrafted report row.
G = 1024**3
db.execute("UPDATE machine_metrics SET cpu_bp=100, memory_total=?, memory_available=?", (4*G,3*G))
if mode == "assessment":
    db.execute("UPDATE machine_metrics SET cpu_bp=1500,memory_total=?,memory_available=?,"+
               "root_total=?,root_available=?,psi_memory_bp=0,psi_io_bp=0,temp_dc=400,swap_total=?,swap_used=0",
               (8*G,4*G,160*G,90*G,G))
if mode in ("uptime_mac","uptime_thinkpad"):
    who = "mac" if mode == "uptime_mac" else "thinkpad-e480"
    db.execute("UPDATE machine_metrics SET uptime_s=3600,cpu_bp=NULL,memory_total=NULL,memory_available=NULL,cpu_limit_pct=NULL WHERE node=?", (who,))
if mode == "missing_one_ram_slot":
    db.execute("UPDATE machine_metrics SET memory_available=NULL WHERE node='mac' AND observed=?", (lo+150,))
if mode in ("ram_below_decimal","ram_minus_byte","ram_exact","ram_plus_byte"):
    avail = {"ram_below_decimal":1996*G//1000,"ram_minus_byte":2*G-1,"ram_exact":2*G,"ram_plus_byte":2*G+1}[mode]
    db.execute("UPDATE machine_metrics SET memory_available=? WHERE node='thinkpad-e480'", (avail,))
if mode in ("cpu_near","psi_near","disk_near","swap_near","mem_near","mem_exact","swap_ratio"):
    if mode=="cpu_near": db.execute("UPDATE machine_metrics SET cpu_bp=3999 WHERE node='mac'")
    if mode=="psi_near": db.execute("UPDATE machine_metrics SET psi_memory_bp=99,psi_io_bp=499 WHERE node='mac'")
    if mode=="disk_near": db.execute("UPDATE machine_metrics SET root_total=100000000000,root_available=49999999999 WHERE node='mac'")
    if mode=="swap_near": db.execute("UPDATE machine_metrics SET swap_total=?,swap_used=? WHERE node='mac'",(4*G,256*1024**2-1))
    if mode.startswith("mem_"):
        # 70% of a 10GiB total; one byte more available is below threshold.
        db.execute("UPDATE machine_metrics SET memory_total=?,memory_available=? WHERE node='mac'",(10*G,3*G+(mode=="mem_near")))
    if mode=="swap_ratio":
        db.execute("UPDATE machine_metrics SET swap_used=0,swap_total=? WHERE node='mac'",(2*G,))
        db.execute("UPDATE machine_metrics SET swap_used=?,swap_total=? WHERE node='mac' AND observed=?",(G//4,G,lo+150))
if mode == "duplicate":
    # Real DDL prevents duplicate (node, observed). Simulate a dup-producing
    # source/view to also verify the SQL/report contract, not just its PK.
    db.execute("ALTER TABLE machine_metrics RENAME TO saved")
    db.execute("CREATE VIEW machine_metrics AS SELECT * FROM saved UNION ALL "+
               "SELECT * FROM saved WHERE node='mac' AND observed="+str(lo+150))
print(json.dumps([dict(row) for row in db.execute(query)]))
"#;

fn cli(args: &[&str], input: Option<&Value>) -> (bool, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_infra"))
        .arg("placement")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(v) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(v).unwrap())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        serde_json::from_slice(&out.stdout).unwrap(),
    )
}

fn query(mode: &str, limit: &str) -> Value {
    let (ok, q) = cli(&["query", "--as-of", &END.to_string()], None);
    assert!(ok);
    assert_eq!(q["as_of"], END);
    let result = Command::new("python3")
        .args([
            "-I",
            "-S",
            "-c",
            FIXTURE,
            SCHEMA,
            q["query"].as_str().unwrap(),
            mode,
            limit,
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn report(rows: &Value, at: u64) -> Value {
    let (ok, report) = cli(
        &[
            "report",
            "--metrics",
            "/dev/stdin",
            "--as-of",
            &at.to_string(),
        ],
        Some(rows),
    );
    assert!(ok, "{report}");
    report
}

#[test]
fn actual_query_and_report_cover_steady_jitter_and_cpu_minimum_without_old_pressure() {
    for (mode, value, pressure, unknown) in [
        ("edge", "80", "high", false),
        ("edge", "100", "low", false),
        ("steady", "null", "low", true),
        ("jitter", "100", "low", false),
    ] {
        let rows = query(mode, value);
        let r = report(&json!([{"success":true,"results":rows}]), END);
        assert_eq!(r["version"], 1);
        assert_eq!(r["provisional"], false);
        assert_eq!(r["nodes"].as_array().unwrap().len(), 3);
        let mac = &r["nodes"][0];
        assert_eq!(mac["node"], "mac");
        assert_eq!(mac["samples"], 288);
        assert_eq!(mac["pressure"], pressure);
        assert_eq!(
            mac["unknown_signals"]
                .as_array()
                .unwrap()
                .contains(&json!("cpu_limit_pct")),
            unknown
        );
        assert_eq!(mac["coverage_reason"], "covered");
    }
}

#[test]
fn absent_stale_gappy_duplicate_and_future_measurements_do_not_qualify() {
    for (mode, node, reason) in [
        ("absent", "thinkpad-e480", "no_samples"),
        ("old", "mac", "no_samples"),
        ("sparse", "mac", "incomplete_slots"),
        ("missing_slot", "mac", "incomplete_slots"),
        ("too_few", "mac", "incomplete_slots"),
        ("gap", "mac", "invalid_or_excessive_gap"),
        ("duplicate", "mac", "duplicate_or_unknown_timestamps"),
        ("future", "mac", "future_or_unknown_samples"),
    ] {
        let rows = query(mode, "100");
        let r = report(&rows, END);
        assert_eq!(r["provisional"], true, "{mode}");
        let entry = r["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["node"] == node)
            .unwrap();
        assert_eq!(entry["evidence"], "partial_window");
        assert_eq!(entry["coverage_reason"], reason, "{mode}");
        assert_eq!(r["recommendations"][2]["target"], "unknown");
        assert_eq!(r["recommendations"][3]["target"], "unknown");
    }
}

#[test]
fn reject_aliases_duplicate_aggregates_and_unknown_roster() {
    let rows = query("steady", "100");
    for id in ["mac", "Mac", "thinkpad-server", "unlisted"] {
        let mut wrong = rows.clone();
        wrong[1]["node"] = json!(id);
        let (ok, r) = cli(
            &[
                "report",
                "--metrics",
                "/dev/stdin",
                "--as-of",
                &END.to_string(),
            ],
            Some(&wrong),
        );
        assert!(!ok, "{id}: {r}");
    }
    let mut incomplete = rows.clone();
    incomplete.as_array_mut().unwrap().pop();
    let r = report(&incomplete, END);
    assert_eq!(r["provisional"], true);
    assert_eq!(r["nodes"][2]["coverage_reason"], "expected_node_absent");
    let mut mixed = rows.clone();
    mixed[0]["as_of"] = json!(END - 1);
    assert_eq!(report(&mixed, END)["provisional"], true);
    for at in [END - 1, END + 301] {
        assert_eq!(report(&rows, at)["provisional"], true);
    }
    // A fresh export alone is insufficient if the final sample is stale.
    assert_eq!(
        report(&rows, END + 151)["nodes"][0]["coverage_reason"],
        "stale_or_uncovered_edges"
    );
    assert_eq!(report(&rows, END + 150)["provisional"], false);
}

#[test]
fn legacy_rows_retain_pressure_but_never_prove_a_window() {
    for (extra, high, unknown) in [
        (json!({"cpu_limit_pct":80}), true, false),
        (
            json!({"cpu_limit_pct":80,"cpu_limit_min":null}),
            false,
            true,
        ),
        (json!({}), false, true),
    ] {
        let mut rows = json!([{"node":"mac","n":288,"first":END-86400,"last":END},
                              {"node":"thinkpad-e480","n":288},{"node":"vps","n":288}]);
        rows[0]
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let r = report(&rows, END);
        assert_eq!(r["provisional"], true);
        let node = &r["nodes"][0];
        assert_eq!(node["pressure"] == "high", high);
        assert_eq!(node["coverage_reason"], "missing_window_metadata");
        assert_eq!(
            node["unknown_signals"]
                .as_array()
                .unwrap()
                .contains(&json!("cpu_limit_pct")),
            unknown
        );
    }
}

#[test]
fn sql_roster_matches_the_checked_in_machine_inventory_even_with_no_thinkpad_data() {
    let inventory: Value =
        serde_json::from_str(include_str!("../../../inventory/servers.json")).unwrap();
    let mut expected: Vec<_> = inventory["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    expected.sort_unstable();
    let rows = query("absent", "100");
    let actual: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["node"].as_str().unwrap())
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn uptime_is_not_cpu_or_ram_capacity_even_with_perfect_time_coverage() {
    for (mode, node, target_index) in [
        ("uptime_mac", 0, 3),
        ("uptime_thinkpad", 1, 2),
        ("missing_one_ram_slot", 0, 3),
    ] {
        let r = report(&query(mode, "100"), END);
        assert_eq!(
            r["provisional"], false,
            "temporal coverage remains separate"
        );
        assert_eq!(r["nodes"][node]["coverage_reason"], "covered");
        assert_eq!(r["nodes"][node]["pressure"], "unknown", "{mode}");
        assert_eq!(
            r["recommendations"][target_index]["target"], "unknown",
            "{mode}"
        );
        assert!(
            r["recommendations"][target_index]["why"]
                .as_str()
                .unwrap()
                .contains("CPU/RAM")
        );
    }
    let r = report(&query("steady", "100"), END);
    assert_eq!(r["recommendations"][2]["target"], "thinkpad-e480");
    assert_eq!(r["recommendations"][3]["target"], "mac");
}

#[test]
fn thinkpad_uses_exact_bytes_not_rounded_gib() {
    for (mode, expected) in [
        ("ram_below_decimal", "none"),
        ("ram_minus_byte", "none"),
        ("ram_exact", "thinkpad-e480"),
        ("ram_plus_byte", "thinkpad-e480"),
    ] {
        let r = report(&query(mode, "100"), END);
        assert_eq!(r["nodes"][1]["min_available_memory_gb"], 2.0);
        assert_eq!(r["recommendations"][2]["target"], expected, "{mode}");
    }
}

#[test]
fn high_mac_pressure_does_not_authorize_an_unverified_ci_destination() {
    let rows = query("steady", "80");
    for public in [false, true] {
        let t = END.to_string();
        let mut args = vec!["report", "--metrics", "/dev/stdin", "--as-of", &t];
        if public {
            args.push("--github-public");
        }
        let (ok, r) = cli(&args, Some(&rows));
        assert!(ok);
        assert_eq!(r["nodes"][0]["pressure"], "high");
        assert_eq!(r["recommendations"][3]["target"], "mac_reduce_load");
        assert_eq!(
            r["recommendations"][3]["why"]
                .as_str()
                .unwrap()
                .contains("GitHub Actions"),
            public
        );
        assert_eq!(
            r["recommendations"][0]["target"],
            if public { "github_actions" } else { "unknown" }
        );
    }
}

const PACKET: &str = include_str!("../../../fixtures/placement/minevo-audit.json");
const ASSESS: [&str; 4] = ["assess", "minevo-web", "static-asset-audit", "--fixture"];

#[test]
fn project_assessment_replays_sql_not_a_caller_authorization() {
    let packet: Value = serde_json::from_str(PACKET).unwrap();
    assert_eq!(query("assessment", "null"), packet["metrics"]["rows"]);
    let (ok, r) = cli(&ASSESS, None);
    assert!(ok, "{r}");
    assert_eq!(r["decision"], "eligible_for_review");
    assert_eq!(r["reasons"], json!([]));
    assert_eq!(r["execution_authorized"], false);
    assert_eq!(r["reserved"], false);
    assert_eq!(r["capacity"]["cpu_bp"]["after_workload"], 6000);
    let capacity = &r["capacity"];
    assert_eq!(capacity["ram_bytes"]["after_workload"], 2_415_919_104_u64);
    assert_eq!(capacity["disk_bytes"]["after_workload"], 45_563_022_336_u64);
    assert_eq!(r["cost"]["quota_after_job_s"], 300);
    assert_eq!(r["cost"]["max_gross_microusd"], 2400);
    assert_eq!(r["cost"]["max_cash_microusd"], 0);
    let (ok, r) = cli(&["assess", "other", ASSESS[2], "--fixture"], None);
    assert!(!ok);
    assert_eq!(r["reasons"], json!(["unsupported_scope"]));
}

#[test]
fn stdin_cannot_promote_a_packet_even_with_current_matching_observations() {
    let mut packet: Value = serde_json::from_str(PACKET).unwrap();
    // Use a fresh independent host clock as the CLI does. End at the last
    // sample. Leave time for a slow test process without falsifying freshness.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for row in packet["metrics"]["rows"].as_array_mut().unwrap() {
        for key in ["as_of", "first", "last"] {
            row[key] = json!(now - (END - row[key].as_u64().unwrap()));
        }
    }
    for key in ["budget", "adguard", "dify"] {
        packet[key]["observed_at"] = json!(now);
        packet[key]["valid_through"] = json!(now + 900);
    }
    packet["execution_authorized"] = json!(true);
    let mut args = ASSESS;
    args[3] = "--stdin";
    let (ok, r) = cli(&args, Some(&packet));
    assert!(!ok);
    assert_eq!(r["decision"], "hold");
    assert_eq!(r["reasons"], json!(["unattested_input"]));
    assert_eq!(r["execution_authorized"], false);
    let cost = "incremental_cash_nonzero_unknown_or_overflow";
    let allowance = "duration_allowance_insufficient_or_unknown";
    let ram_min = 3 * (1u64 << 30);
    let mut exact = packet.clone();
    exact["budget"]["quota_remaining_s"] = json!(600);
    exact["budget"]["eligible_credit_microusd"] = json!(2400);
    let (ok, r) = cli(&args, Some(&exact));
    assert!(!ok);
    assert_eq!(r["cost"]["quota_after_job_s"], 0);
    assert_eq!(r["cost"]["max_cash_microusd"], 0);
    assert_eq!(r["reasons"], json!(["unattested_input"]));
    for (pointer, value, reason) in [
        (
            "/metrics/rows/1/slots_5m",
            json!(287),
            "fleet_window_incomplete",
        ),
        (
            "/metrics/rows/1/disk_slots",
            json!(1),
            "disk_window_incomplete",
        ),
        ("/metrics/rows/1/cpu_peak_bp", json!(7501), "cpu_headroom"),
        (
            "/metrics/rows/1/mem_avail_min_bytes",
            json!(ram_min - 1),
            "ram_headroom",
        ),
        (
            "/budget/scope",
            json!("other"),
            "budget_source_scope_or_validity",
        ),
        (
            "/dify/state",
            json!("unknown"),
            "dify_unprotected_or_unknown",
        ),
        (
            "/adguard/observed_at",
            json!(now - 301),
            "adguard_unprotected_or_unknown",
        ),
        (
            "/budget/valid_through",
            json!(now + 599),
            "budget_source_scope_or_validity",
        ),
        ("/budget/quota_remaining_s", json!(599), allowance),
        ("/budget/max_rate_microusd_s", json!(u64::MAX), cost),
        ("/budget/eligible_credit_microusd", json!(2399), cost),
        ("/budget/other_cash_microusd", Value::Null, cost),
        ("/budget", Value::Null, cost),
        ("/budget/status", json!("provisional"), cost),
        ("/budget/observed_at", json!(now + 3600), cost),
        ("/budget/other_cash_microusd", json!(1), cost),
        ("/dify/reserve_cpu_bp", json!(u64::MAX), "cpu_headroom"),
        ("/adguard/reserve_ram_bytes", Value::Null, "ram_headroom"),
        (
            "/metrics/rows/1/disk_free_min_bytes",
            json!(50_000_000_000_u64),
            "disk_headroom",
        ),
    ] {
        let mut changed = packet.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let (ok, r) = cli(&args, Some(&changed));
        assert!(!ok, "{pointer}");
        assert_eq!(r["decision"], "hold");
        let reasons = r["reasons"].as_array().unwrap();
        assert!(reasons.contains(&json!(reason)), "{pointer}: {r}");
        if pointer == "/budget" || pointer == "/budget/max_rate_microusd_s" {
            assert!(r["cost"]["max_cash_microusd"].is_null());
        }
        assert_eq!(r["execution_authorized"], false);
    }
}

#[test]
fn raw_pressure_boundaries_and_paired_swap_do_not_use_display_rounding() {
    for (mode, expected) in [
        ("cpu_near", "low"),
        ("psi_near", "low"),
        ("disk_near", "medium"),
        ("swap_near", "low"),
        ("mem_near", "low"),
        ("mem_exact", "medium"),
        ("swap_ratio", "high"),
    ] {
        assert_eq!(
            report(&query(mode, "100"), END)["nodes"][0]["pressure"],
            expected,
            "{mode}"
        );
    }
}

#[test]
fn missing_or_invalid_core_evidence_in_an_export_is_not_positive_placement() {
    let clean = query("steady", "100");
    for (key, bad) in [
        ("cpu_avg", json!(-1)),
        ("cpu_avg", json!(101)),
        ("mem_total_max_bytes", json!(0)),
        ("mem_avail_min_bytes", json!(99999999999u64)),
        ("mem_avail_min_bytes", Value::Null),
        ("ram_band", json!(3)),
        ("cpu_ram_slots", json!(287)),
        ("capacity_version", Value::Null),
    ] {
        let mut rows = clean.clone();
        rows[0][key] = bad;
        let r = report(&rows, END);
        assert_eq!(r["provisional"], false);
        assert_eq!(r["nodes"][0]["pressure"], "unknown", "{key}");
        assert_eq!(r["nodes"][0]["cpu_ram_evidence"], "insufficient", "{key}");
        assert_eq!(r["recommendations"][3]["target"], "unknown");
        assert_eq!(r["recommendations"][2]["target"], "thinkpad-e480");
    }
}
