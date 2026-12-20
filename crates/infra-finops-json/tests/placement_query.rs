//! Exercise the actual query against the checked-in SQLite schema, then feed
//! its real column names and nulls to the production report, without D1.
use infra_finops_json::placement::{QUERY, report};
use serde_json::{Value, json};
use std::process::Command;

const SCHEMA: &str = include_str!("../../../apps/telemetry/history.sql");
const FIXTURE: &str = r#"
import json, sqlite3, sys
ddl, query, limit, span, count = sys.argv[1:]
db = sqlite3.connect(":memory:")
db.executescript(ddl)
db.row_factory = sqlite3.Row
n, width = int(count), int(span)
v = None if limit == "null" else int(limit)
for node, window in (("mac", width), ("vps", 86_400)):
    for i in range(n):
        at = 1_800_000_000 + i * window // (n-1)
        db.execute("INSERT INTO machine_metrics(node, observed, cpu_limit_pct) VALUES(?,?,?)",
                   (node, at, v if i == 0 else (None if v is None else 100)))
print(json.dumps([dict(row) for row in db.execute(query)]))
"#;

fn query(limit: &str, span: &str, count: &str) -> Value {
    let result = Command::new("python3")
        .args(["-I", "-S", "-c", FIXTURE, SCHEMA, QUERY, limit, span, count])
        .output()
        .expect("python3 with stdlib sqlite3 required for query/report contract");
    assert!(result.status.success());
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn actual_sql_to_report_distinguishes_throttled_normal_and_unknown() {
    for (value, pressure, unknown) in [
        ("80", "high", false),
        ("100", "low", false),
        ("null", "low", true),
    ] {
        let rows = query(value, "86400", "288");
        let r = report(&json!([{"success": true, "results": rows}]), false).unwrap();
        let mac = &r["nodes"][0];
        assert_eq!(mac["node"], "mac");
        assert_eq!(mac["pressure"], pressure, "SQL minimum {value}");
        assert_eq!(
            mac["unknown_signals"]
                .as_array()
                .unwrap()
                .contains(&json!("cpu_limit_pct")),
            unknown
        );
        assert_eq!(r["version"], 1);
    }
}

#[test]
fn full_day_requires_count_and_elapsed_seconds_for_each_node() {
    for (span, count, mac_full, vps_full) in [
        ("86400", "288", true, true),
        ("86399", "288", false, true),
        ("3600", "290", false, true),
        ("90000", "287", false, false),
    ] {
        let rows = query("100", span, count);
        let r = report(&rows, false).unwrap();
        assert_eq!(r["provisional"], !mac_full || !vps_full);
        for (index, full) in [(0, mac_full), (1, vps_full)] {
            assert_eq!(r["nodes"][index]["evidence"] == "at_least_one_day", full);
        }
    }
}

#[test]
fn old_key_is_supported_but_cannot_override_an_explicit_null() {
    for (row, high, unknown) in [
        (json!({"node":"mac","cpu_limit_pct":80}), true, false),
        (
            json!({"node":"mac","cpu_limit_pct":80,"cpu_limit_min":null}),
            false,
            true,
        ),
        (json!({"node":"mac"}), false, true),
    ] {
        let r = report(&json!([row]), false).unwrap();
        let node = &r["nodes"][0];
        assert_eq!(node["pressure"] == "high", high);
        assert_eq!(node["evidence"], "partial_window");
        assert_eq!(
            node["unknown_signals"]
                .as_array()
                .unwrap()
                .contains(&json!("cpu_limit_pct")),
            unknown
        );
    }
}
