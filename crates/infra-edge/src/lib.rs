//! Read-only Workers API. Accept only timestamped counts, never raw account responses.
use serde_json::{Value, json};

pub fn snapshot(observed: u32, now: u32, counts: [i32; 7]) -> Option<Value> {
    if observed < 1_700_000_000
        || observed > now
        || counts.iter().any(|&n| !(-1..=1_000_000).contains(&n))
    {
        return None;
    }
    let mut metrics = serde_json::Map::new();
    for (key, count) in ["workers", "pages", "d1", "r2", "zones", "access", "tunnels"]
        .into_iter()
        .zip(counts)
    {
        metrics.insert(
            key.into(),
            if count < 0 { Value::Null } else { json!(count) },
        );
    }
    Some(json!({
        "schema_version":2, "source":"cloudflare_inventory", "observed_unix":observed,
        "stale":now-observed >= 86400, "counts":metrics,
        "policy":{"incremental_cash_target_usd":0,"actual_invoice_usd":null,
            "quota_baseline_complete":false,"new_jobs_allowed":false}
    }))
}

/// Only allow bounded aggregate evidence. Never convert unavailable costs into amounts.
pub fn providers(
    observed: u32,
    now: u32,
    cloud: [i32; 7],
    github: [i32; 3],
    vercel: [i32; 4],
    billing: [i32; 4],
) -> Option<Value> {
    let mut v = snapshot(observed, now, cloud)?;
    let [public, private, archived] = github;
    let [projects, ready, failed, missing] = vercel;
    let [subscriptions, usage, credits, costs] = billing;
    if github
        .iter()
        .chain(vercel.iter())
        .any(|&n| !(0..=1_000_000).contains(&n))
        || public + private > 1_000_000
        || archived > public + private
        || ready + failed + missing > projects
        || !(-1..=1_000_000).contains(&subscriptions)
    {
        return None;
    }
    let probe = |n: i32, reason: &str| match n {
        -1 => Some("unknown".to_owned()),
        0 => Some(reason.to_owned()),
        1 => Some("readable".to_owned()),
        _ => None,
    };
    v["schema_version"] = json!(3);
    v["source"] = json!("provider_inventory");
    v["github"] =
        json!({"public":public,"private":private,"archived":archived,"total":public+private});
    v["vercel"] = json!({"projects":projects,"ready":ready,"failed":failed,"missing":missing,
        "other":projects-ready-failed-missing});
    v["billing"] = json!({"subscriptions":(subscriptions>=0).then_some(subscriptions),
        "usage":probe(usage,"denied")?,"credits":probe(credits,"denied")?,"costs":probe(costs,"not_found")?});
    Some(v)
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn inventory(
    observed: u32,
    now: u32,
    workers: i32,
    pages: i32,
    d1: i32,
    r2: i32,
    zones: i32,
    access: i32,
    tunnels: i32,
    public: i32,
    private: i32,
    archived: i32,
    projects: i32,
    ready: i32,
    failed: i32,
    missing: i32,
    subscriptions: i32,
    usage: i32,
    credits: i32,
    costs: i32,
) -> u64 {
    providers(
        observed,
        now,
        [workers, pages, d1, r2, zones, access, tunnels],
        [public, private, archived],
        [projects, ready, failed, missing],
        [subscriptions, usage, credits, costs],
    )
    .map_or(0, output)
}

// Each authenticated API call instantiates one Wasm instance, copies one response,
// then discards the entire instance. No inbound pointers or shared request memory.
#[cfg(target_arch = "wasm32")]
fn output(value: Value) -> u64 {
    let bytes = value.to_string().into_bytes().into_boxed_slice();
    let data = Box::leak(bytes);
    ((data.as_ptr() as u64) << 32) | data.len() as u64
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn session() -> u64 {
    output(json!({"schema_version":1,"authenticated":true,"role":"owner","read_only":true}))
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn dashboard(
    observed: u32,
    now: u32,
    workers: i32,
    pages: i32,
    d1: i32,
    r2: i32,
    zones: i32,
    access: i32,
    tunnels: i32,
) -> u64 {
    snapshot(
        observed,
        now,
        [workers, pages, d1, r2, zones, access, tunnels],
    )
    .map_or(0, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u32 = 1_800_000_000;
    #[test]
    fn no_quota_authority_or_invented_charges() {
        let v = snapshot(T, T, [0, 1, -1, 3, 4, 5, 6]).unwrap();
        assert_eq!(v["counts"]["workers"], 0);
        assert!(v["counts"]["d1"].is_null());
        assert_eq!(v["counts"]["tunnels"], 6);
        assert_eq!(v["policy"]["new_jobs_allowed"], false);
        assert!(v["policy"]["actual_invoice_usd"].is_null());
    }
    #[test]
    fn timestamps_and_counts_are_bounded() {
        assert!(snapshot(T + 1, T, [0; 7]).is_none());
        assert!(snapshot(0, T, [0; 7]).is_none());
        assert!(snapshot(T, T, [-2; 7]).is_none());
        assert!(snapshot(T, T, [1_000_001; 7]).is_none());
        assert_eq!(snapshot(T, T + 86399, [1; 7]).unwrap()["stale"], false);
        assert_eq!(snapshot(T, T + 86400, [1; 7]).unwrap()["stale"], true);
    }

    #[test]
    fn provider_totals_do_not_double_count_archives_or_pending_deployments() {
        let v = providers(T, T, [0; 7], [4, 2, 1], [9, 4, 2, 1], [2, 0, -1, 0]).unwrap();
        assert_eq!(v["github"]["total"], 6);
        assert_eq!(v["vercel"]["other"], 2);
        assert_eq!(v["billing"]["usage"], "denied");
        assert_eq!(v["billing"]["credits"], "unknown");
        assert_eq!(v["billing"]["costs"], "not_found");
        assert!(v["policy"]["actual_invoice_usd"].is_null());
        assert_eq!(v["policy"]["new_jobs_allowed"], false);
    }
    #[test]
    fn inconsistent_sources_never_produce_a_report() {
        assert!(providers(T, T, [0; 7], [1, 0, 2], [0; 4], [0; 4]).is_none());
        assert!(providers(T, T, [0; 7], [0; 3], [1, 1, 1, 0], [0; 4]).is_none());
        assert!(providers(T, T, [0; 7], [0; 3], [0; 4], [0, 2, 0, 0]).is_none());
        assert!(providers(T, T, [0; 7], [-1, 1, 0], [0; 4], [0; 4]).is_none());
        let v = providers(T, T + 86400, [-1; 7], [0; 3], [0; 4], [-1, 1, 1, 1]).unwrap();
        assert_eq!(v["stale"], true);
        assert!(v["billing"]["subscriptions"].is_null());
        assert!(v["policy"]["actual_invoice_usd"].is_null());
    }
}
