//! Offline JSON views of historical Docker plans. UTC evidence timestamps are milliseconds.
use infra_core::compute::{
    self, Block, CleanupAction, Credit, Evidence, FoundationBlock, FoundationCredit,
    FoundationInput, Job, RateBasis, ResourceState, Size, Task, TimeoutAction,
};
use infra_core::{MicroUsd, Observation};
use serde_json::{Value, json};

fn size(v: &Value) -> Option<Size> {
    Some(match v.as_str()? {
        "micro" => Size::Micro,
        "small" => Size::Small,
        "medium" => Size::Medium,
        "large" => Size::Large,
        "xl" => Size::Xl,
        _ => return None,
    })
}
fn amount(v: &Value) -> Option<MicroUsd> {
    let n = v.as_f64()? * 1_000_000.0;
    (n.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(&n))
        .then(|| MicroUsd::new(n.floor() as u64))
}
fn usd(n: MicroUsd) -> f64 {
    n.value() as f64 / 1_000_000.0
}
pub fn foundation(v: &Value) -> Value {
    let c = &v["credit"];
    let credit = amount(&c["available_usd"])
        .zip(c["observed_ms"].as_u64())
        .zip(c["expires_ms"].as_u64())
        .map(|((balance, observed_ms), expires_ms)| FoundationCredit {
            balance,
            observed_ms,
            expires_ms,
            eligible: c["eligible"] == true,
            currency_usd: c["currency"] == "USD",
        });
    let size = size(&v["size"]);
    let ttl = v["ttl_minutes"].as_u64();
    let p = compute::foundation_plan(&FoundationInput {
        size,
        work_minutes: v["work_minutes"].as_u64(),
        ttl_minutes: ttl,
        now_ms: v["now_ms"].as_u64(),
        credit,
        policy_disabled: v["policy_disabled"] == true,
    });
    let estimate = p.estimate.map(|n| {
        json!({"size":v["size"],"seconds":ttl.unwrap_or_default()*60,
        "micro_usd":n.value(),"estimated_compute_usd":usd(n),
        "rate_source":"owner screenshot rounded hourly estimates; not live",
        "excludes":"tax, storage, inference, other jobs, rate changes"})
    });
    let reasons: Vec<_> = p
        .blockers
        .iter()
        .map(|b| match b {
            FoundationBlock::Policy => "foundation_policy_missing_or_changed",
            FoundationBlock::Size => "large_or_xl_requires_separate_review",
            FoundationBlock::Work => "invalid_work_window",
            FoundationBlock::Ttl => "ttl_requires_60_minutes_and_cleanup_margin",
            FoundationBlock::Estimate => "invalid_estimate",
            FoundationBlock::Reserve => "exceeds_proposed_half_dollar_cap",
            FoundationBlock::Credit => "credit_unverified_stale_or_insufficient",
            FoundationBlock::Disabled => "foundation_execution_disabled",
        })
        .collect();
    json!({"launch_allowed":p.launch_allowed(),"estimate":estimate,"work_minutes":v["work_minutes"],
        "provider_ttl_minutes":v["ttl_minutes"],"proposed_timeout_action":"delete","reasons":reasons})
}
pub fn cleanup(v: &Value) -> Value {
    let state = match v["state"].as_str() {
        Some("absent") => ResourceState::Absent,
        Some("stopped") => ResourceState::Stopped,
        _ => ResourceState::Other,
    };
    let action = compute::assess_cleanup(
        v["ownedId"].as_str().unwrap_or(""),
        v["observedId"].as_str().unwrap_or(""),
        v["createOutcome"] == "uncertain",
        state,
        v["providerTtlVerified"] == true,
        v["deadlinePassed"] == true,
        v["confirmedAbsent"] == true,
    );
    let code = match action {
        CleanupAction::ReconcileIdentity => "manual_reconcile_identity",
        CleanupAction::ReconcileNoRetry => "reconcile_no_create_retry",
        CleanupAction::VerifiedAbsent => "none",
        CleanupAction::StoppedNotDeleted => "stopped_but_deletion_unverified",
        CleanupAction::ManualCleanup => "manual_cleanup_required",
        CleanupAction::Observe => "observe_no_mutation",
    };
    json!({"cleanup_verified":action==CleanupAction::VerifiedAbsent,"action":code})
}
fn job(v: &Value) -> Job<'_> {
    let parsed = size(&v["size"]);
    Job {
        name: v["name"].as_str().unwrap_or(""),
        size: parsed.unwrap_or(Size::Xl),
        work_seconds: v["workSeconds"].as_u64().unwrap_or(0),
        ttl_seconds: if parsed.is_some() {
            v["ttlSeconds"].as_u64().unwrap_or(0)
        } else {
            0
        },
        timeout: if v["onTimeout"] == "delete" {
            TimeoutAction::Delete
        } else {
            TimeoutAction::Unknown
        },
        task: if v["task"] == "smoke_echo" {
            Task::SmokeEcho
        } else {
            Task::Other
        },
    }
}
pub fn preflight(v: &Value) -> Value {
    let c = &v["credit"];
    let e = &v["evidence"];
    // Round times conservatively for the core's seconds-based API.
    let raw_now = v["now_ms"].as_u64().filter(|n| *n <= 9_007_199_254_740_991);
    let now = raw_now.map(|n| n.div_ceil(1000));
    let balance = if let Some((value, observed)) = amount(&c["available_usd"])
        .zip(c["observed_ms"].as_u64())
        .filter(|(_, observed)| {
            raw_now.is_some_and(|n| n.checked_sub(*observed).is_some_and(|age| age <= 3_600_000))
        }) {
        Observation::Observed {
            value,
            observed_at_unix_seconds: observed / 1000,
        }
    } else {
        Observation::Unknown
    };
    let credit = Credit {
        balance,
        expires_at_unix_seconds: c["expires_ms"].as_u64().map(|n| n / 1000),
        eligible: c["eligible"] == true,
        currency_usd: c["currency"] == "USD",
    };
    let evidence = Evidence {
        account_identity: e["accountIdentity"] == true,
        tariff: e["tariff"] == true,
        ttl_delete: e["ttlDelete"] == true,
        no_paid_overage: e["noPaidOverage"] == true,
        complete_inventory: e["completeInventory"] == true,
        exclusive_lease: e["exclusiveLease"] == true,
        durable_journal: e["durableJournal"] == true,
        restricted_network: e["restrictedNetwork"] == true,
        approved_exact_job: e["approvedExactJob"] == true,
        schema_verified: e["schemaVerified"] == true,
        active_jobs: e["activeJobs"].as_u64().and_then(|n| u32::try_from(n).ok()),
        unresolved_jobs: e["unresolvedJobs"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok()),
    };
    let p = compute::preflight(&job(&v["job"]), &credit, &evidence, now.unwrap_or_default());
    let reasons: Vec<_> = p
        .blockers
        .iter()
        .map(|b| match b {
            Block::Job => "job_not_allowed",
            Block::Estimate => "estimate_invalid",
            Block::Reserve => "reserve_exceeds_cap",
            Block::Credit => "credit_not_verified",
            Block::Account => "accountIdentity_unverified",
            Block::Tariff => "tariff_unverified",
            Block::Ttl => "ttlDelete_unverified",
            Block::Overage => "noPaidOverage_unverified",
            Block::Inventory => "completeInventory_unverified",
            Block::Lease => "exclusiveLease_unverified",
            Block::Journal => "durableJournal_unverified",
            Block::Network => "restrictedNetwork_unverified",
            Block::Approval => "approvedExactJob_unverified",
            Block::Schema => "schemaVerified_unverified",
            Block::Concurrency => "concurrency_or_orphan_block",
            Block::TransportDisabled => "live_transport_disabled",
        })
        .collect();
    json!({"readyForSimulation":p.ready_for_simulation,"liveAllowed":p.live_allowed,"reservedComputeUsd":p.reserve.map(usd),"reasons":reasons})
}
pub fn create_intent(v: &Value) -> Option<Value> {
    let plan = infra_core::lifecycle::create_plan(&job(v)).ok()?;
    Some(
        json!({"method":"POST","url":"https://public-api.docker.com/v0/sandboxes","semantic":{
        "name":plan.name,"kit":plan.kit,"size":plan.size,"ttlSeconds":plan.ttl_seconds,"onTimeout":plan.on_timeout,
        "network":plan.network,"credentials":[],"mounts":[],"ports":[]},"wireBody":plan.wire_body(),"liveAllowed":plan.live_allowed()}),
    )
}
pub fn rate(size_value: &Value, seconds: u64) -> Option<MicroUsd> {
    compute::estimate(
        size(size_value)?,
        seconds,
        RateBasis::FoundationRoundedHourly,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|b| same(v, b)))
            }
            _ => a == b,
        }
    }
    #[test]
    fn frozen_foundation_cleanup_preflight_reports() {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/docker-plan-parity.json"
        ))
        .unwrap();
        for (name, project) in [
            ("foundation", foundation as fn(&Value) -> Value),
            ("cleanup", cleanup),
            ("preflight", preflight),
        ] {
            for c in f[name].as_array().unwrap() {
                let actual = project(&c["input"]);
                assert!(
                    same(&actual, &c["expected"]),
                    "{name} {} actual={actual} expected={}",
                    c["name"],
                    c["expected"]
                );
            }
        }
        let j = &f["preflight"][0]["input"]["job"];
        assert_eq!(create_intent(j).unwrap(), f["create_intent"]);
        let mut invalid = j.clone();
        invalid["name"] = json!("web-box");
        assert!(create_intent(&invalid).is_none());
    }
}
