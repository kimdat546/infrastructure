//! Exercise the receipt classifier with fixed inputs only. No provider mapping or I/O.
use crate::job_review::{decision, fixture_input};
use infra_core::Observation;
use infra_core::github_receipts::{
    Conclusion, CurrentEvidence, Evidence, Gap, JobReceipt, Phase, RefreshConflict, Rejection,
    ReviewedScope, RunReceipt, RunScope, inspect, reconcile,
};
use infra_core::job_review::Review;
use serde_json::{Value, json};

fn summary(evidence: Evidence) -> Value {
    let (state, detail) = match evidence {
        Evidence::Empty => ("empty", None),
        Evidence::Pending => ("pending", None),
        Evidence::Unknown(gap) => (
            "unknown",
            Some(match gap {
                Gap::NoObservation => "no_observation",
                Gap::OutsideReviewWindow => "outside_review_window",
                Gap::Partial => "partial",
                Gap::MissingJobs => "missing_jobs",
                Gap::UnknownConclusion => "unknown_conclusion",
            }),
        ),
        Evidence::Terminal(conclusion) => match conclusion {
            Conclusion::Success => ("terminal", Some("success")),
            Conclusion::Failure => ("terminal", Some("failure")),
            Conclusion::Cancelled => ("terminal", Some("cancelled")),
            Conclusion::TimedOut => ("terminal", Some("timed_out")),
            Conclusion::Skipped => ("terminal", Some("skipped")),
            Conclusion::Unrecognized => ("unknown", Some("unknown_conclusion")),
        },
        Evidence::Rejected(reason) => (
            "rejected",
            Some(match reason {
                Rejection::InvalidReview => "invalid_review",
                Rejection::RunScopeMismatch => "run_scope_mismatch",
                Rejection::JobScopeMismatch => "job_scope_mismatch",
                Rejection::TooManyJobs => "too_many_jobs",
                Rejection::UnreviewedJob => "unreviewed_job",
                Rejection::DuplicateJob => "duplicate_job",
                Rejection::InconsistentState => "inconsistent_state",
            }),
        ),
    };
    json!({"state": state, "detail": detail})
}

const OBSERVED_RUN: RunScope = RunScope {
    owner_id: 1,
    repository_id: 2,
    workflow_id: 3,
    run_id: 4,
    attempt: 1,
    revision: [0x12; 20],
};

fn completed_job(id: u64, conclusion: Conclusion) -> JobReceipt {
    JobReceipt {
        id,
        run: OBSERVED_RUN,
        phase: Phase::Completed,
        conclusion: Some(conclusion),
    }
}

fn reviewed_scope(pinned: Review) -> ReviewedScope<'static> {
    ReviewedScope {
        run: RunScope {
            owner_id: pinned.candidate.scope.owner_id,
            repository_id: pinned.candidate.scope.repository_id,
            workflow_id: pinned.candidate.scope.workflow_id,
            run_id: 4,
            attempt: 1,
            revision: pinned.candidate.revision,
        },
        required_job_ids: &[11, 12],
        window_started_unix_seconds: pinned.reviewed_at,
    }
}

/// Render statuses without emitting run/job IDs, input evidence, logs or revision.
pub fn report() -> Option<Value> {
    let (candidate, evidence, now) = fixture_input();
    let reviewed = reviewed_scope(evidence.review?);
    // Observed rows are separate fixtures, not filled in from the reviewed scope.
    let successful = [
        completed_job(11, Conclusion::Success),
        completed_job(12, Conclusion::Success),
    ];
    let failed = [successful[0], completed_job(12, Conclusion::Failure)];
    let active = [
        successful[0],
        JobReceipt {
            phase: Phase::Running,
            conclusion: None,
            ..successful[1]
        },
    ];
    let complete = RunReceipt {
        run: OBSERVED_RUN,
        phase: Phase::Completed,
        conclusion: Some(Conclusion::Success),
        complete: true,
        jobs: &successful,
    };
    let observed = |value| Observation::Observed {
        value,
        observed_at_unix_seconds: 998,
    };
    let project = |receipt| summary(inspect(&reviewed, receipt, now));
    Some(json!({
        "schema": "infra-job-receipts-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "review": decision(evidence, candidate, now),
        "no_observation": project(Observation::Unknown),
        "partial": project(observed(RunReceipt { complete: false, ..complete })),
        "empty": project(observed(RunReceipt { jobs: &[], ..complete })),
        "pending": project(observed(RunReceipt {
            phase: Phase::Running,
            conclusion: None,
            jobs: &active,
            ..complete
        })),
        "completed_success": project(observed(complete)),
        "completed_failure": project(observed(RunReceipt {
            conclusion: Some(Conclusion::Failure),
            jobs: &failed,
            ..complete
        })),
        "wrong_attempt": project(observed(RunReceipt {
            run: RunScope { attempt: 2, ..OBSERVED_RUN },
            ..complete
        })),
        "wrong_revision": project(observed(RunReceipt {
            run: RunScope { revision: [0x13; 20], ..OBSERVED_RUN },
            ..complete
        })),
        "false_success": project(observed(RunReceipt { jobs: &failed, ..complete }))
    }))
}

/// Show fixed comparisons without disclosing the inputs or deriving any action.
pub fn reconciliation_report() -> Option<Value> {
    let (_, evidence, now) = fixture_input();
    let reviewed = reviewed_scope(evidence.review?);
    let jobs = [
        completed_job(11, Conclusion::Success),
        completed_job(12, Conclusion::Success),
    ];
    let active = [
        jobs[0],
        JobReceipt {
            phase: Phase::Running,
            conclusion: None,
            ..jobs[1]
        },
    ];
    let failed = [jobs[0], completed_job(12, Conclusion::Failure)];
    let complete = RunReceipt {
        run: OBSERVED_RUN,
        phase: Phase::Completed,
        conclusion: Some(Conclusion::Success),
        complete: true,
        jobs: &jobs,
    };
    let pending = RunReceipt {
        phase: Phase::Running,
        conclusion: None,
        jobs: &active,
        ..complete
    };
    let at = |value, observed_at_unix_seconds| Observation::Observed {
        value,
        observed_at_unix_seconds,
    };
    let compare = |previous, latest| {
        let result = reconcile(&reviewed, previous, latest, now);
        let current = match result.current {
            CurrentEvidence::Classified(evidence) => summary(evidence),
            CurrentEvidence::Withheld(reason) => {
                let reason = match reason {
                    RefreshConflict::NonIncreasingTime => "non_increasing_time",
                    RefreshConflict::StateRegression => "state_regression",
                    RefreshConflict::TerminalConflict => "terminal_conflict",
                };
                json!({"state": "withheld", "detail": reason})
            }
        };
        json!({"historical": summary(result.historical), "current": current})
    };
    let prior_pending = at(pending, 994);
    let prior_terminal = at(complete, 997);
    let partial = RunReceipt {
        complete: false,
        ..complete
    };
    let wrong_attempt = RunReceipt {
        run: RunScope {
            attempt: 2,
            ..OBSERVED_RUN
        },
        ..complete
    };
    let false_success = RunReceipt {
        jobs: &failed,
        ..complete
    };
    Some(json!({
        "schema": "infra-job-reconciliation-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "advances": compare(prior_pending, at(complete, 998)),
        "out_of_order": compare(prior_terminal, at(complete, 996)),
        "same_timestamp": compare(prior_terminal, at(complete, 997)),
        "terminal_downgrade": compare(prior_terminal, at(pending, 998)),
        "missing_latest": compare(prior_terminal, Observation::Unknown),
        "partial_latest": compare(prior_terminal, at(partial, 998)),
        "wrong_attempt": compare(prior_terminal, at(wrong_attempt, 998)),
        "false_success": compare(prior_pending, at(false_success, 998))
    }))
}
