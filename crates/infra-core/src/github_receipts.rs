//! Offline classification of normalized GitHub job evidence. No transport,
//! provider mapping, credentials, logs, storage, or permission to act.
use crate::Observation;
use std::collections::BTreeSet;

const MAX_JOBS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunScope {
    pub owner_id: u64,
    pub repository_id: u64,
    pub workflow_id: u64,
    pub run_id: u64,
    pub attempt: u32,
    /// Binary immutable SHA-1 Git object ID, not a branch or ref name.
    pub revision: [u8; 20],
}

impl RunScope {
    fn valid(self) -> bool {
        ![
            self.owner_id,
            self.repository_id,
            self.workflow_id,
            self.run_id,
        ]
        .contains(&0)
            && self.attempt != 0
            && self.revision != [0; 20]
    }
}

/// Obtain these independently of the receipt being classified. This value
/// describes the local review boundary; constructing it grants no authority.
pub struct ReviewedScope<'a> {
    pub run: RunScope,
    pub required_job_ids: &'a [u64],
    pub window_started_unix_seconds: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Queued,
    Running,
    Completed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Conclusion {
    Success,
    Failure,
    Cancelled,
    TimedOut,
    Skipped,
    Unrecognized,
}

impl Conclusion {
    fn known(self) -> bool {
        self != Self::Unrecognized
    }
}

#[derive(Clone, Copy, Debug)]
pub struct JobReceipt {
    pub id: u64,
    pub run: RunScope,
    pub phase: Phase,
    pub conclusion: Option<Conclusion>,
}

#[derive(Clone, Copy, Debug)]
pub struct RunReceipt<'a> {
    pub run: RunScope,
    pub phase: Phase,
    pub conclusion: Option<Conclusion>,
    /// Upstream evidence that the set is complete. An unverified/partial
    /// response must never set this, even if it looks plausible.
    pub complete: bool,
    pub jobs: &'a [JobReceipt],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gap {
    NoObservation,
    OutsideReviewWindow,
    Partial,
    MissingJobs,
    UnknownConclusion,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rejection {
    InvalidReview,
    RunScopeMismatch,
    JobScopeMismatch,
    TooManyJobs,
    UnreviewedJob,
    DuplicateJob,
    InconsistentState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Evidence {
    Unknown(Gap),
    Empty,
    Pending,
    Terminal(Conclusion),
    Rejected(Rejection),
}

/// Classifies one bounded receipt against a reviewed scope. Does not persist
/// state or authorize dispatch, retry, cancellation, cleanup, or deployment.
pub fn inspect(
    reviewed: &ReviewedScope<'_>,
    observed: Observation<RunReceipt<'_>>,
    now_unix_seconds: u64,
) -> Evidence {
    let ids = reviewed.required_job_ids;
    if !reviewed.run.valid()
        || ids.is_empty()
        || ids.len() > MAX_JOBS
        || ids.contains(&0)
        || reviewed.window_started_unix_seconds == 0
        || reviewed.window_started_unix_seconds > now_unix_seconds
    {
        return Evidence::Rejected(Rejection::InvalidReview);
    }
    let required: BTreeSet<_> = ids.iter().copied().collect();
    if required.len() != ids.len() {
        return Evidence::Rejected(Rejection::InvalidReview);
    }
    let Observation::Observed {
        value: receipt,
        observed_at_unix_seconds,
    } = observed
    else {
        return Evidence::Unknown(Gap::NoObservation);
    };
    if !(reviewed.window_started_unix_seconds..=now_unix_seconds)
        .contains(&observed_at_unix_seconds)
    {
        return Evidence::Unknown(Gap::OutsideReviewWindow);
    }
    if receipt.run != reviewed.run {
        return Evidence::Rejected(Rejection::RunScopeMismatch);
    }
    if receipt.jobs.len() > MAX_JOBS {
        return Evidence::Rejected(Rejection::TooManyJobs);
    }
    if !receipt.complete {
        return Evidence::Unknown(Gap::Partial);
    }
    if receipt.phase != Phase::Completed && receipt.conclusion.is_some() {
        return Evidence::Rejected(Rejection::InconsistentState);
    }
    let mut seen = BTreeSet::new();
    for job in receipt.jobs {
        if job.run != reviewed.run {
            return Evidence::Rejected(Rejection::JobScopeMismatch);
        }
        if !required.contains(&job.id) {
            return Evidence::Rejected(Rejection::UnreviewedJob);
        }
        if !seen.insert(job.id) {
            return Evidence::Rejected(Rejection::DuplicateJob);
        }
        if (job.phase != Phase::Completed && job.conclusion.is_some())
            || (receipt.phase == Phase::Completed && job.phase != Phase::Completed)
            || (receipt.phase == Phase::Queued && job.phase != Phase::Queued)
        {
            return Evidence::Rejected(Rejection::InconsistentState);
        }
    }
    if seen.is_empty() {
        return Evidence::Empty;
    }
    if seen != required {
        return Evidence::Unknown(Gap::MissingJobs);
    }
    if receipt.phase != Phase::Completed {
        return Evidence::Pending;
    }

    let Some(conclusion) = receipt.conclusion.filter(|c| c.known()) else {
        return Evidence::Unknown(Gap::UnknownConclusion);
    };
    if receipt
        .jobs
        .iter()
        .any(|job| !job.conclusion.is_some_and(Conclusion::known))
    {
        return Evidence::Unknown(Gap::UnknownConclusion);
    }
    // All reviewed jobs are required to succeed for a successful run. For
    // another terminal result, at least one child must corroborate it.
    let matches = |job: &JobReceipt| job.conclusion == Some(conclusion);
    if (conclusion == Conclusion::Success && receipt.jobs.iter().all(matches))
        || (conclusion != Conclusion::Success && receipt.jobs.iter().any(matches))
    {
        Evidence::Terminal(conclusion)
    } else {
        Evidence::Rejected(Rejection::InconsistentState)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: RunScope = RunScope {
        owner_id: 1,
        repository_id: 2,
        workflow_id: 3,
        run_id: 4,
        attempt: 1,
        revision: [17; 20],
    };
    const IDS: &[u64] = &[11, 12];

    fn reviewed(ids: &[u64]) -> ReviewedScope<'_> {
        ReviewedScope {
            run: RUN,
            required_job_ids: ids,
            window_started_unix_seconds: 100,
        }
    }

    fn job(id: u64, conclusion: Conclusion) -> JobReceipt {
        JobReceipt {
            id,
            run: RUN,
            phase: Phase::Completed,
            conclusion: Some(conclusion),
        }
    }

    fn receipt(jobs: &[JobReceipt], conclusion: Conclusion) -> RunReceipt<'_> {
        RunReceipt {
            run: RUN,
            phase: Phase::Completed,
            conclusion: Some(conclusion),
            complete: true,
            jobs,
        }
    }

    fn at(value: RunReceipt<'_>, observed_at_unix_seconds: u64) -> Evidence {
        inspect(
            &reviewed(IDS),
            Observation::Observed {
                value,
                observed_at_unix_seconds,
            },
            110,
        )
    }

    #[test]
    fn success_and_failure_need_matching_terminal_evidence() {
        let successful = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        assert_eq!(
            at(receipt(&successful, Conclusion::Success), 100),
            Evidence::Terminal(Conclusion::Success)
        );
        for outcome in [
            Conclusion::Failure,
            Conclusion::Cancelled,
            Conclusion::TimedOut,
        ] {
            let failed = [job(11, Conclusion::Success), job(12, outcome)];
            assert_eq!(
                at(receipt(&failed, outcome), 110),
                Evidence::Terminal(outcome)
            );
            assert_eq!(
                at(receipt(&failed, Conclusion::Success), 110),
                Evidence::Rejected(Rejection::InconsistentState)
            );
            assert_eq!(
                at(receipt(&successful, outcome), 110),
                Evidence::Rejected(Rejection::InconsistentState)
            );
        }
        assert_eq!(
            crate::execution_decision(),
            crate::ExecutionDecision::DisabledDuringMigration
        );
    }

    #[test]
    fn missing_empty_partial_and_pending_do_not_become_success() {
        assert_eq!(
            inspect(&reviewed(IDS), Observation::Unknown, 110),
            Evidence::Unknown(Gap::NoObservation)
        );
        assert_eq!(at(receipt(&[], Conclusion::Success), 110), Evidence::Empty);
        let one = [job(11, Conclusion::Success)];
        let mut observed = receipt(&one, Conclusion::Success);
        assert_eq!(at(observed, 110), Evidence::Unknown(Gap::MissingJobs));
        observed.complete = false;
        assert_eq!(at(observed, 110), Evidence::Unknown(Gap::Partial));
        let mut pending = job(12, Conclusion::Success);
        pending.phase = Phase::Running;
        pending.conclusion = None;
        let rows = [one[0], pending];
        observed = receipt(&rows, Conclusion::Success);
        assert_eq!(
            at(observed, 110),
            Evidence::Rejected(Rejection::InconsistentState)
        );
        observed.phase = Phase::Running;
        observed.conclusion = None;
        assert_eq!(at(observed, 110), Evidence::Pending);
    }

    #[test]
    fn ownership_attempt_revision_and_allowlist_are_exact() {
        let rows = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        for run in [
            RunScope { owner_id: 2, ..RUN },
            RunScope {
                repository_id: 3,
                ..RUN
            },
            RunScope {
                workflow_id: 4,
                ..RUN
            },
            RunScope { run_id: 5, ..RUN },
            RunScope { attempt: 2, ..RUN },
            RunScope {
                revision: [18; 20],
                ..RUN
            },
        ] {
            let mut observed = receipt(&rows, Conclusion::Success);
            observed.run = run;
            assert_eq!(
                at(observed, 110),
                Evidence::Rejected(Rejection::RunScopeMismatch)
            );
            let wrong_jobs = [rows[0], JobReceipt { run, ..rows[1] }];
            assert_eq!(
                at(receipt(&wrong_jobs, Conclusion::Success), 110),
                Evidence::Rejected(Rejection::JobScopeMismatch)
            );
        }
        let extra = [rows[0], rows[1], job(13, Conclusion::Success)];
        assert_eq!(
            at(receipt(&extra, Conclusion::Success), 110),
            Evidence::Rejected(Rejection::UnreviewedJob)
        );
        let duplicate = [rows[0], rows[1], rows[1]];
        assert_eq!(
            at(receipt(&duplicate, Conclusion::Success), 110),
            Evidence::Rejected(Rejection::DuplicateJob)
        );
    }

    #[test]
    fn unknown_results_and_observations_outside_the_review_window_are_not_terminal() {
        let rows = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        let actual = receipt(&rows, Conclusion::Success);
        for t in [0, 99, 111] {
            assert_eq!(at(actual, t), Evidence::Unknown(Gap::OutsideReviewWindow));
        }
        let mut unknown_run = actual;
        unknown_run.conclusion = None;
        assert_eq!(
            at(unknown_run, 110),
            Evidence::Unknown(Gap::UnknownConclusion)
        );
        let mut unknown_jobs = rows;
        unknown_jobs[1].conclusion = Some(Conclusion::Unrecognized);
        assert_eq!(
            at(receipt(&unknown_jobs, Conclusion::Success), 110),
            Evidence::Unknown(Gap::UnknownConclusion)
        );
    }

    #[test]
    fn bounded_inputs_and_contradictory_queued_state_fail_closed() {
        let excessive = [job(11, Conclusion::Success); MAX_JOBS + 1];
        assert_eq!(
            at(receipt(&excessive, Conclusion::Success), 110),
            Evidence::Rejected(Rejection::TooManyJobs)
        );
        let invalid_ids: [&[u64]; 3] = [&[], &[0, 12], &[11, 11]];
        for invalid in invalid_ids {
            assert_eq!(
                inspect(&reviewed(invalid), Observation::Unknown, 110),
                Evidence::Rejected(Rejection::InvalidReview)
            );
        }
        let rows = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        let mut observed = receipt(&rows, Conclusion::Success);
        observed.phase = Phase::Queued;
        for conclusion in [None, Some(Conclusion::Success)] {
            observed.conclusion = conclusion;
            assert_eq!(
                at(observed, 110),
                Evidence::Rejected(Rejection::InconsistentState)
            );
        }
    }
}
