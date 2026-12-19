//! Fixed local fixture; no input, storage, real evidence or transport.
use infra_core::job_review::{
    Assessment, Candidate, Evidence, History, HistoryState, PaidOverage, Quota, Review,
    WorkflowScope, assess,
};
use serde_json::{Value, json};

pub(crate) fn decision(evidence: Evidence, candidate: Candidate, now: u64) -> Value {
    let (status, reason) = match assess(candidate, evidence, now) {
        Assessment::ReviewReady => ("review_ready", None),
        Assessment::Blocked(reason) => ("blocked", Some(reason.code())),
    };
    json!({"decision": status, "reason": reason})
}

pub(crate) fn fixture_input() -> (Candidate, Evidence, u64) {
    const NOW: u64 = 1_000;
    const SCOPE: WorkflowScope = WorkflowScope {
        owner_id: 1,
        repository_id: 2,
        workflow_id: 3,
    };
    const CANDIDATE: Candidate = Candidate {
        scope: SCOPE,
        revision: [0x12; 20],
        timeout_minutes: 3,
    };
    const EVIDENCE: Evidence = Evidence {
        review: Some(Review {
            candidate: CANDIDATE,
            reviewed_at: NOW - 10,
            expires_at: NOW + 10,
        }),
        history: Some(History {
            scope: SCOPE,
            observed_at: NOW - 2,
            state: HistoryState::CompleteAndClear,
        }),
        quota: Some(Quota {
            owner_id: SCOPE.owner_id,
            observed_at: NOW,
            included_minutes_remaining: 3,
            paid_overage: PaidOverage::VerifiedBlocked,
        }),
    };
    (CANDIDATE, EVIDENCE, NOW)
}

/// A pair of in-memory fixtures, not actual workload, authorization or quota data.
pub fn fixture_report() -> Value {
    let (candidate, evidence, now) = fixture_input();
    let missing_quota = Evidence {
        quota: None,
        ..evidence
    };
    json!({
        "schema": "infra-job-review-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "complete_evidence": decision(evidence, candidate, now),
        "missing_quota": decision(missing_quota, candidate, now)
    })
}
