//! A read model for one stateless workload, never a runner or reservation.
use crate::placement::{FULL_DAY_SAMPLES, report_at};
use serde_json::{Value, json};
use std::io::Read;

const PROJECT: &str = "minevo-web";
const WORKLOAD: &str = "static-asset-audit";
const HOST: &str = "thinkpad-e480";
const SCOPE: &str = "minevo-web/static-asset-audit/thinkpad-e480";
const DURATION: u64 = 600;
const GIB: u64 = 1 << 30;
const FIXTURE: &[u8] = include_bytes!("../../../fixtures/placement/minevo-audit.json");
const FIXTURE_CLOCK: u64 = 1_800_000_000;
const MAX_BYTES: u64 = 64 * 1024;

fn known_profile() -> bool {
    // Compile-time inventory supplies identity, never current free RAM or a permit.
    let parse = |s| serde_json::from_str::<Value>(s).unwrap_or(Value::Null);
    let projects = parse(include_str!("../../../inventory/projects.json"));
    let servers = parse(include_str!("../../../inventory/servers.json"));
    let costs = parse(include_str!("../../../policies/costs.json"));
    let compute = parse(include_str!("../../../policies/compute.json"));
    fn unique<'a>(list: &'a Value, key: &str, id: &str) -> Option<&'a Value> {
        let mut matches = list.as_array()?.iter().filter(|v| v[key] == id);
        let row = matches.next()?;
        matches.next().is_none().then_some(row)
    }
    let project = unique(&projects["vercel"], "name", PROJECT);
    let host = unique(&servers["servers"], "id", HOST);
    let machine = &compute["thinkpad"];
    project.is_some_and(|v| v["framework"] == "sveltekit")
        && host.is_some_and(|v| v["heavy_builds_allowed"] == false)
        && machine["heavy_builds_allowed"] == false
        && machine["self_hosted_runner_enabled"] == false
        // Exact reviewed policy numbers. Drift requires profile review, not a liberal default.
        && machine["minimum_available_ram_before_light_job_gib"].as_u64() == Some(3)
        && machine["reserve_ram_gib"].as_f64() == Some(1.5)
        && costs["currency"] == "USD"
        && costs["monthly_incremental_cash_budget"].as_u64() == Some(0)
        && costs["allow_paid_overage"] == false
        && costs["usage_unknown_is_zero"] == false
        && costs["unknown_cost_action"] == "block_new_potentially_billable_action"
}

#[derive(Default)]
struct Gates(Vec<&'static str>);

impl Gates {
    fn require(&mut self, ok: bool, reason: &'static str) {
        if !ok {
            self.0.push(reason);
        }
    }
}

fn scoped(v: &Value, source: &str) -> bool {
    v["scope"] == SCOPE && v["source"] == source && v["status"] == "observed"
}

// A scoped observation must be fresh now AND its bound must cover job end.
fn current(v: &Value, now: u64, end: Option<u64>) -> bool {
    v["observed_at"]
        .as_u64()
        .and_then(|at| now.checked_sub(at))
        .is_some_and(|age| age <= 300)
        && end
            .zip(v["valid_through"].as_u64())
            .is_some_and(|(e, t)| t >= e)
}

fn bound(free: Option<u64>, reserve: Option<u64>, demand: u64) -> (Value, bool) {
    let spare = free.zip(reserve).and_then(|(n, r)| n.checked_sub(r));
    let left = spare.and_then(|n| n.checked_sub(demand));
    (
        json!({"available":free,"reserve":reserve,"demand":demand,
            "after_reserve":spare,"after_workload":left}),
        left.is_some(),
    )
}

fn assess(data: &Value, now: u64, fixture: bool) -> Value {
    let end = now.checked_add(DURATION);
    let mut g = Gates::default();
    g.require(known_profile(), "inventory_or_policy_drift");
    g.require(fixture, "unattested_input");
    g.require(
        data["version"].as_u64() == Some(1),
        "unknown_evidence_version",
    );
    let metrics = &data["metrics"];
    g.require(
        scoped(metrics, "fixture:m6-query"),
        "metrics_source_or_scope",
    );
    let rows = &metrics["rows"];
    let report = report_at(rows, false, now).unwrap_or(Value::Null);
    g.require(report["provisional"] == false, "fleet_window_incomplete");
    let find_host = |v: &Value| {
        v.as_array()
            .and_then(|a| a.iter().find(|r| r["node"] == HOST))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let classified = find_host(&report["nodes"]);
    let row = find_host(rows);
    g.require(
        classified["cpu_ram_evidence"] == "sufficient" && classified["pressure"] == "low",
        "candidate_pressure_or_cpu_ram",
    );
    g.require(
        row["disk_slots"].as_u64() == Some(FULL_DAY_SAMPLES),
        "disk_window_incomplete",
    );
    let free_cpu = row["cpu_peak_bp"]
        .as_u64()
        .and_then(|n| 10_000u64.checked_sub(n));
    let free_ram = row["mem_avail_min_bytes"].as_u64();
    let mut guards = serde_json::Map::new();
    for (service, source, reason) in [
        ("dify", "fixture:dify-guard", "dify_unprotected_or_unknown"),
        (
            "adguard",
            "fixture:adguard-guard",
            "adguard_unprotected_or_unknown",
        ),
    ] {
        let obs = &data[service];
        let ok = scoped(obs, source) && current(obs, now, end) && obs["state"] == "healthy";
        g.require(ok, reason);
        let detail = json!({"expected_source":source,"current_healthy_record":ok,
            "observed_at":obs["observed_at"].as_u64(),"valid_through":obs["valid_through"].as_u64()});
        guards.insert(service.into(), detail);
    }
    // Minimum host floor or both protected services' combined additional margin,
    // whichever is greater. Missing service margin is unknown, not zero.
    let reserve = |key: &str, floor| {
        data["dify"][key]
            .as_u64()?
            .checked_add(data["adguard"][key].as_u64()?)
            .map(|v| v.max(floor))
    };
    let (cpu, cpu_ok) = bound(free_cpu, reserve("reserve_cpu_bp", 2_000), 500);
    let ram_floor = reserve("reserve_ram_bytes", 3 * GIB / 2);
    let (ram, ram_ok) = bound(free_ram, ram_floor, GIB / 4);
    let (disk, disk_ok) = bound(
        row["disk_free_min_bytes"].as_u64(),
        reserve("reserve_disk_bytes", 50_000_000_000),
        GIB,
    );
    g.require(cpu_ok, "cpu_headroom");
    g.require(
        free_ram.is_some_and(|v| v >= 3 * GIB) && ram_ok,
        "ram_headroom",
    );
    g.require(disk_ok, "disk_headroom");

    let b = &data["budget"];
    let budget_source = "fixture:bounded-local-budget";
    let valid = scoped(b, budget_source) && current(b, now, end) && b["currency"] == "USD";
    g.require(valid, "budget_source_scope_or_validity");
    let quota = b["quota_remaining_s"].as_u64();
    let remaining = quota.and_then(|q| q.checked_sub(DURATION));
    g.require(
        remaining.is_some(),
        "duration_allowance_insufficient_or_unknown",
    );
    let rate = b["max_rate_microusd_s"].as_u64();
    let gross = rate.and_then(|r| r.checked_mul(DURATION));
    let credit = b["eligible_credit_microusd"].as_u64();
    let other = b["other_cash_microusd"].as_u64();
    let cash = gross
        .zip(credit)
        .zip(other)
        .filter(|_| valid)
        .and_then(|((g, c), o)| g.saturating_sub(c).checked_add(o));
    g.require(
        cash == Some(0),
        "incremental_cash_nonzero_unknown_or_overflow",
    );
    let eligible = g.0.is_empty();
    json!({"kind":"infra.project-assessment.v1","project":PROJECT,"workload":WORKLOAD,
        "candidate":HOST,"execution_authorized":false,"reserved":false,
        "basis":if fixture {"reviewed_synthetic_replay"} else {"unattested_diagnostic"},
        "decision":if eligible {"eligible_for_review"} else {"hold"},"reasons":g.0,
        "as_of":now,"duration_s":DURATION,"end":end,"expected_metrics_source":"fixture:m6-query",
        "query_as_of":report["query_as_of"].as_u64(),"coverage":classified["coverage_reason"],
        "capacity":{"cpu_bp":cpu,"ram_bytes":ram,"disk_bytes":disk},"services":guards,
        "cost":{"expected_source":budget_source,"observed_at":b["observed_at"].as_u64(),
            "valid_through":b["valid_through"].as_u64(),"quota_remaining_s":quota,
            "quota_after_job_s":remaining,"max_rate_microusd_s":rate,"max_gross_microusd":gross,
            "eligible_credit_microusd":credit,"other_cash_microusd":other,"max_cash_microusd":cash}})
}

pub(crate) fn cli(args: &[String], clock: impl FnOnce() -> Option<u64>) -> (Value, u8) {
    fn stop(reason: &str) -> (Value, u8) {
        let report = json!({"kind":"infra.project-assessment.v1","decision":"hold",
            "execution_authorized":false,"reserved":false,"reasons":[reason]});
        (report, 2)
    }
    let [project, workload, mode] = args else {
        return stop("usage: assess PROJECT WORKLOAD (--fixture|--stdin)");
    };
    if project != PROJECT || workload != WORKLOAD {
        return stop("unsupported_scope");
    }
    let (bytes, now, fixture) = match mode.as_str() {
        "--fixture" => (FIXTURE.to_vec(), FIXTURE_CLOCK, true),
        "--stdin" => {
            let Some(now) = clock() else {
                return stop("clock_unavailable");
            };
            let mut bytes = Vec::new();
            if std::io::stdin()
                .lock()
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .is_err()
                || bytes.len() as u64 > MAX_BYTES
            {
                return stop("unreadable_or_oversize_input");
            }
            (bytes, now, false)
        }
        _ => return stop("unknown_mode"),
    };
    let Ok(data) = serde_json::from_slice::<Value>(&bytes) else {
        return stop("invalid_evidence_json");
    };
    let r = assess(&data, now, fixture);
    let code = if r["decision"] == "hold" { 2 } else { 0 };
    (r, code)
}
