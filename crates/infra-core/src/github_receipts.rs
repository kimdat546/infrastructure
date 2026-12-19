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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefreshConflict {
    NonIncreasingTime,
    StateRegression,
    TerminalConflict,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CurrentEvidence {
    Classified(Evidence),
    /// The latest snapshot may be valid on its own but cannot update this history.
    Withheld(RefreshConflict),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reconciliation {
    /// Independent classification of the prior input, never a substitute for
    /// the latest evidence. Unknown/rejected history is not comparable.
    pub historical: Evidence,
    pub current: CurrentEvidence,
}

fn phase_order(phase: Phase) -> u8 {
    match phase {
        Phase::Queued => 0,
        Phase::Running => 1,
        Phase::Completed => 2,
    }
}

fn job_regressed(previous: &JobReceipt, latest: &JobReceipt) -> bool {
    phase_order(latest.phase) < phase_order(previous.phase)
        || previous
            .conclusion
            .filter(|c| c.known())
            .is_some_and(|outcome| latest.conclusion != Some(outcome))
}

/// Compare at most two snapshots within the same reviewed run and attempt.
/// Each is classified independently. Rejected or unknown latest evidence is
/// never filled from history. No provider authentication, persistence or
/// action follows from this comparison.
pub fn reconcile(
    reviewed: &ReviewedScope<'_>,
    previous: Observation<RunReceipt<'_>>,
    latest: Observation<RunReceipt<'_>>,
    now_unix_seconds: u64,
) -> Reconciliation {
    use CurrentEvidence::{Classified, Withheld};
    use Evidence::{Empty, Pending, Terminal};
    use RefreshConflict::{NonIncreasingTime, StateRegression, TerminalConflict};

    let historical = inspect(reviewed, previous, now_unix_seconds);
    let current = inspect(reviewed, latest, now_unix_seconds);
    let mut result = Reconciliation {
        historical,
        current: Classified(current),
    };
    if !matches!(historical, Empty | Pending | Terminal(_))
        || !matches!(current, Empty | Pending | Terminal(_))
    {
        return result;
    }
    let (
        Observation::Observed {
            value: older,
            observed_at_unix_seconds: older_at,
        },
        Observation::Observed {
            value: newer,
            observed_at_unix_seconds: newer_at,
        },
    ) = (previous, latest)
    else {
        return result;
    };
    if newer_at <= older_at {
        result.current = Withheld(NonIncreasingTime);
    } else if historical == Empty {
        // An empty set has a comparable time, but no progress to preserve.
        return result;
    } else if matches!(historical, Terminal(_)) && historical != current {
        result.current = Withheld(TerminalConflict);
    } else if current == Empty
        || phase_order(newer.phase) < phase_order(older.phase)
        || older.jobs.iter().any(|old_job| {
            newer
                .jobs
                .iter()
                .find(|new_job| new_job.id == old_job.id)
                .is_none_or(|new_job| job_regressed(old_job, new_job))
        })
    {
        // The classifier already bounds both job sets; matching by ID is order independent.
        result.current = Withheld(if matches!(historical, Terminal(_)) {
            TerminalConflict
        } else {
            StateRegression
        });
    }
    result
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

    fn observed(
        value: RunReceipt<'_>,
        observed_at_unix_seconds: u64,
    ) -> Observation<RunReceipt<'_>> {
        Observation::Observed {
            value,
            observed_at_unix_seconds,
        }
    }

    fn active_receipt(jobs: &[JobReceipt]) -> RunReceipt<'_> {
        RunReceipt {
            run: RUN,
            phase: Phase::Running,
            conclusion: None,
            complete: true,
            jobs,
        }
    }

    fn compare(
        prior: Observation<RunReceipt<'_>>,
        latest: Observation<RunReceipt<'_>>,
    ) -> Reconciliation {
        reconcile(&reviewed(IDS), prior, latest, 110)
    }

    #[test]
    fn reconcile_advances_and_matches_jobs_by_id_not_order() {
        let completed = [job(12, Conclusion::Success), job(11, Conclusion::Success)];
        let active = [
            completed[1],
            JobReceipt {
                phase: Phase::Running,
                conclusion: None,
                ..completed[0]
            },
        ];
        let advanced = observed(receipt(&completed, Conclusion::Success), 108);
        assert_eq!(
            compare(observed(active_receipt(&active), 105), advanced),
            Reconciliation {
                historical: Evidence::Pending,
                current: CurrentEvidence::Classified(Evidence::Terminal(Conclusion::Success))
            }
        );
        let repeated = observed(receipt(&completed, Conclusion::Success), 109);
        assert_eq!(
            compare(advanced, repeated).current,
            CurrentEvidence::Classified(Evidence::Terminal(Conclusion::Success))
        );
    }

    #[test]
    fn reconcile_withholds_stale_and_same_timestamp() {
        let jobs = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        let successful = receipt(&jobs, Conclusion::Success);
        for t in [100, 105] {
            assert_eq!(
                compare(observed(successful, 105), observed(successful, t)),
                Reconciliation {
                    historical: Evidence::Terminal(Conclusion::Success),
                    current: CurrentEvidence::Withheld(RefreshConflict::NonIncreasingTime)
                }
            );
        }
    }

    #[test]
    fn reconcile_empty_prior_has_a_time_but_not_a_terminal_result() {
        let jobs = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        let successful = receipt(&jobs, Conclusion::Success);
        let prior = observed(receipt(&[], Conclusion::Failure), 105);
        assert_eq!(
            compare(prior, observed(successful, 104)).current,
            CurrentEvidence::Withheld(RefreshConflict::NonIncreasingTime)
        );
        assert_eq!(
            compare(prior, observed(successful, 106)),
            Reconciliation {
                historical: Evidence::Empty,
                current: CurrentEvidence::Classified(Evidence::Terminal(Conclusion::Success))
            }
        );
    }

    #[test]
    fn reconcile_blocks_run_and_job_regressions_even_if_latest_shape_is_valid() {
        let previous = [
            job(11, Conclusion::Success),
            JobReceipt {
                phase: Phase::Running,
                conclusion: None,
                ..job(12, Conclusion::Success)
            },
        ];
        let queued = previous.map(|row| JobReceipt {
            phase: Phase::Queued,
            conclusion: None,
            ..row
        });
        let reset = [queued[0], previous[1]];
        let rewrote = [job(11, Conclusion::Failure), previous[1]];
        let lost_outcome = [
            JobReceipt {
                conclusion: None,
                ..previous[0]
            },
            previous[1],
        ];
        let unrecognized_outcome = [job(11, Conclusion::Unrecognized), previous[1]];
        for newer in [
            RunReceipt {
                phase: Phase::Queued,
                ..active_receipt(&queued)
            },
            active_receipt(&reset),
            active_receipt(&rewrote),
            active_receipt(&lost_outcome),
            active_receipt(&unrecognized_outcome),
            active_receipt(&[]),
        ] {
            assert_eq!(
                compare(
                    observed(active_receipt(&previous), 105),
                    observed(newer, 107)
                )
                .current,
                CurrentEvidence::Withheld(RefreshConflict::StateRegression)
            );
        }
    }

    #[test]
    fn reconcile_does_not_downgrade_or_rewrite_terminal_evidence() {
        let previous = [job(11, Conclusion::Failure), job(12, Conclusion::Success)];
        let completed = [job(11, Conclusion::Success), previous[1]];
        let rewrote_one = [previous[0], job(12, Conclusion::Skipped)];
        let old = observed(receipt(&previous, Conclusion::Failure), 105);
        for newer in [
            active_receipt(&completed),
            receipt(&completed, Conclusion::Success),
            receipt(&rewrote_one, Conclusion::Failure),
            receipt(&[], Conclusion::Failure),
        ] {
            assert_eq!(
                compare(old, observed(newer, 106)),
                Reconciliation {
                    historical: Evidence::Terminal(Conclusion::Failure),
                    current: CurrentEvidence::Withheld(RefreshConflict::TerminalConflict)
                }
            );
        }
    }

    #[test]
    fn reconcile_does_not_hide_latest_unknown_or_rejected_behind_old_success() {
        let jobs = [job(11, Conclusion::Success), job(12, Conclusion::Success)];
        let failed = [jobs[0], job(12, Conclusion::Failure)];
        let good = receipt(&jobs, Conclusion::Success);
        let old = observed(good, 105);
        let wrong_attempt = RunReceipt {
            run: RunScope { attempt: 2, ..RUN },
            ..good
        };
        for (latest, expected) in [
            (Observation::Unknown, Evidence::Unknown(Gap::NoObservation)),
            (
                observed(
                    RunReceipt {
                        complete: false,
                        ..good
                    },
                    106,
                ),
                Evidence::Unknown(Gap::Partial),
            ),
            (
                observed(wrong_attempt, 106),
                Evidence::Rejected(Rejection::RunScopeMismatch),
            ),
            (
                observed(
                    RunReceipt {
                        jobs: &failed,
                        ..good
                    },
                    106,
                ),
                Evidence::Rejected(Rejection::InconsistentState),
            ),
        ] {
            assert_eq!(
                compare(old, latest),
                Reconciliation {
                    historical: Evidence::Terminal(Conclusion::Success),
                    current: CurrentEvidence::Classified(expected)
                }
            );
        }
        // Without accepted history there is no cross-attempt merge.
        assert_eq!(
            compare(observed(wrong_attempt, 105), observed(good, 106)),
            Reconciliation {
                historical: Evidence::Rejected(Rejection::RunScopeMismatch),
                current: CurrentEvidence::Classified(Evidence::Terminal(Conclusion::Success))
            }
        );
    }
}
