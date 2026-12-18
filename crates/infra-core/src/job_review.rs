//! M3 review-only evidence model for one standard hosted Linux build/test job.
//!
//! Values are injected; this is not an authenticator, reservation or authorization.
//! No result can enable execution. There is no clock, storage, I/O or transport here.

/// Bounds for this offline preview, not evidence of a provider allowance.
pub const MAX_RUNTIME_MINUTES: u32 = 10;
pub const EVIDENCE_MAX_AGE_SECONDS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkflowScope {
    pub owner_id: u64,
    pub repository_id: u64,
    pub workflow_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub scope: WorkflowScope,
    pub revision: [u8; 20],
    pub timeout_minutes: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    pub candidate: Candidate,
    pub reviewed_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryState {
    /// Complete evidence for this workflow across all revisions, with no unresolved job.
    CompleteAndClear,
    ActiveOrUnresolved,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct History {
    /// Deliberately revision-independent: a previous revision may still be active.
    pub scope: WorkflowScope,
    pub observed_at: u64,
    pub state: HistoryState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaidOverage {
    VerifiedBlocked,
    UnknownOrPossible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quota {
    pub owner_id: u64,
    pub observed_at: u64,
    /// Minutes for the modeled standard hosted Linux profile only.
    pub included_minutes_remaining: u32,
    pub paid_overage: PaidOverage,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Evidence {
    pub review: Option<Review>,
    pub history: Option<History>,
    pub quota: Option<Quota>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assessment {
    /// Evidence is internally consistent. This does not authorize a job.
    ReviewReady,
    Blocked(BlockReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockReason {
    InvalidTime,
    InvalidCandidate,
    ReviewMissing,
    ReviewMismatch,
    ReviewOutsideWindow,
    HistoryMissing,
    HistoryScopeMismatch,
    HistoryOutsideWindow,
    HistoryNotClear,
    QuotaMissing,
    QuotaScopeMismatch,
    QuotaOutsideWindow,
    PaidOverageUnverified,
    InsufficientIncludedMinutes,
}

impl BlockReason {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidTime => "invalid_time",
            Self::InvalidCandidate => "invalid_candidate",
            Self::ReviewMissing => "review_missing",
            Self::ReviewMismatch => "review_mismatch",
            Self::ReviewOutsideWindow => "review_outside_window",
            Self::HistoryMissing => "history_missing",
            Self::HistoryScopeMismatch => "history_scope_mismatch",
            Self::HistoryOutsideWindow => "history_outside_window",
            Self::HistoryNotClear => "history_not_clear",
            Self::QuotaMissing => "quota_missing",
            Self::QuotaScopeMismatch => "quota_scope_mismatch",
            Self::QuotaOutsideWindow => "quota_outside_window",
            Self::PaidOverageUnverified => "paid_overage_unverified",
            Self::InsufficientIncludedMinutes => "insufficient_included_minutes",
        }
    }
}

fn fresh(observed_at: u64, now: u64) -> bool {
    observed_at != 0
        && now
            .checked_sub(observed_at)
            .is_some_and(|age| age < EVIDENCE_MAX_AGE_SECONDS)
}

/// Assess bounded evidence at an explicit UNIX time. Omissions block rather than
/// infer success. Multiple problems report the first reason in validation order.
pub fn assess(candidate: Candidate, evidence: Evidence, now: u64) -> Assessment {
    use Assessment::Blocked;
    use BlockReason::*;

    if now == 0 {
        return Blocked(InvalidTime);
    }
    let scope = candidate.scope;
    if scope.owner_id == 0
        || scope.repository_id == 0
        || scope.workflow_id == 0
        || candidate.revision == [0; 20]
        || !(1..=MAX_RUNTIME_MINUTES).contains(&candidate.timeout_minutes)
    {
        return Blocked(InvalidCandidate);
    }

    let Some(review) = evidence.review else {
        return Blocked(ReviewMissing);
    };
    if review.candidate != candidate {
        return Blocked(ReviewMismatch);
    }
    if !fresh(review.reviewed_at, now) || now >= review.expires_at {
        return Blocked(ReviewOutsideWindow);
    }

    let Some(history) = evidence.history else {
        return Blocked(HistoryMissing);
    };
    if history.scope != scope {
        return Blocked(HistoryScopeMismatch);
    }
    if !fresh(history.observed_at, now) {
        return Blocked(HistoryOutsideWindow);
    }
    if history.state != HistoryState::CompleteAndClear {
        return Blocked(HistoryNotClear);
    }

    let Some(quota) = evidence.quota else {
        return Blocked(QuotaMissing);
    };
    if quota.owner_id != scope.owner_id {
        return Blocked(QuotaScopeMismatch);
    }
    if !fresh(quota.observed_at, now) {
        return Blocked(QuotaOutsideWindow);
    }
    if quota.paid_overage != PaidOverage::VerifiedBlocked {
        return Blocked(PaidOverageUnverified);
    }
    if quota.included_minutes_remaining < candidate.timeout_minutes {
        return Blocked(InsufficientIncludedMinutes);
    }
    Assessment::ReviewReady
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000;
    const SCOPE: WorkflowScope = WorkflowScope {
        owner_id: 11,
        repository_id: 22,
        workflow_id: 33,
    };
    const CANDIDATE: Candidate = Candidate {
        scope: SCOPE,
        revision: [0xab; 20],
        timeout_minutes: MAX_RUNTIME_MINUTES,
    };
    const REVIEW: Review = Review {
        candidate: CANDIDATE,
        reviewed_at: NOW - 10,
        expires_at: NOW + 1,
    };
    const HISTORY: History = History {
        scope: SCOPE,
        observed_at: NOW - 2,
        state: HistoryState::CompleteAndClear,
    };
    const QUOTA: Quota = Quota {
        owner_id: SCOPE.owner_id,
        observed_at: NOW,
        included_minutes_remaining: MAX_RUNTIME_MINUTES,
        paid_overage: PaidOverage::VerifiedBlocked,
    };
    const GOOD: Evidence = Evidence {
        review: Some(REVIEW),
        history: Some(HISTORY),
        quota: Some(QUOTA),
    };

    fn blocked(evidence: Evidence, reason: BlockReason) {
        assert_eq!(assess(CANDIDATE, evidence, NOW), Assessment::Blocked(reason));
    }

    #[test]
    fn complete_evidence_does_not_change_execution_state() {
        assert_eq!(assess(CANDIDATE, GOOD, NOW), Assessment::ReviewReady);
        assert_eq!(assess(CANDIDATE, GOOD, NOW), Assessment::ReviewReady);
        assert_eq!(
            crate::execution_decision(),
            crate::ExecutionDecision::DisabledDuringMigration
        );
    }

    #[test]
    fn unknown_time_missing_evidence_and_invalid_candidate_block() {
        use BlockReason::*;
        assert_eq!(assess(CANDIDATE, GOOD, 0), Assessment::Blocked(InvalidTime));
        blocked(Evidence::default(), ReviewMissing);
        blocked(
            Evidence {
                history: None,
                ..GOOD
            },
            HistoryMissing,
        );
        blocked(
            Evidence {
                quota: None,
                ..GOOD
            },
            QuotaMissing,
        );
        for candidate in [
            Candidate {
                revision: [0; 20],
                ..CANDIDATE
            },
            Candidate {
                timeout_minutes: 0,
                ..CANDIDATE
            },
            Candidate {
                timeout_minutes: MAX_RUNTIME_MINUTES + 1,
                ..CANDIDATE
            },
            Candidate {
                scope: WorkflowScope {
                    workflow_id: 0,
                    ..SCOPE
                },
                ..CANDIDATE
            },
        ] {
            assert_eq!(
                assess(candidate, GOOD, NOW),
                Assessment::Blocked(InvalidCandidate)
            );
        }
    }

    #[test]
    fn revision_duration_and_every_scope_field_must_match_review() {
        for scope in [
            WorkflowScope {
                owner_id: 12,
                ..SCOPE
            },
            WorkflowScope {
                repository_id: 23,
                ..SCOPE
            },
            WorkflowScope {
                workflow_id: 34,
                ..SCOPE
            },
        ] {
            let candidate = Candidate {
                scope,
                ..CANDIDATE
            };
            assert_eq!(
                assess(candidate, GOOD, NOW),
                Assessment::Blocked(BlockReason::ReviewMismatch)
            );
        }
        for candidate in [
            Candidate {
                revision: [0xcd; 20],
                ..CANDIDATE
            },
            Candidate {
                timeout_minutes: 1,
                ..CANDIDATE
            },
        ] {
            assert_eq!(
                assess(candidate, GOOD, NOW),
                Assessment::Blocked(BlockReason::ReviewMismatch)
            );
        }
    }

    #[test]
    fn history_and_quota_are_independently_scoped() {
        use BlockReason::*;
        blocked(
            Evidence {
                history: Some(History {
                    scope: WorkflowScope {
                        repository_id: 23,
                        ..SCOPE
                    },
                    ..HISTORY
                }),
                ..GOOD
            },
            HistoryScopeMismatch,
        );
        blocked(
            Evidence {
                quota: Some(Quota {
                    owner_id: 12,
                    ..QUOTA
                }),
                ..GOOD
            },
            QuotaScopeMismatch,
        );
    }

    #[test]
    fn evidence_must_be_fresh_and_review_expiry_is_exclusive() {
        use BlockReason::*;
        for invalid_at in [0, NOW - EVIDENCE_MAX_AGE_SECONDS, NOW + 1] {
            blocked(
                Evidence {
                    review: Some(Review {
                        reviewed_at: invalid_at,
                        ..REVIEW
                    }),
                    ..GOOD
                },
                ReviewOutsideWindow,
            );
            blocked(
                Evidence {
                    history: Some(History {
                        observed_at: invalid_at,
                        ..HISTORY
                    }),
                    ..GOOD
                },
                HistoryOutsideWindow,
            );
            blocked(
                Evidence {
                    quota: Some(Quota {
                        observed_at: invalid_at,
                        ..QUOTA
                    }),
                    ..GOOD
                },
                QuotaOutsideWindow,
            );
        }
        blocked(
            Evidence {
                review: Some(Review {
                    expires_at: NOW,
                    ..REVIEW
                }),
                ..GOOD
            },
            ReviewOutsideWindow,
        );
        assert!(fresh(NOW - EVIDENCE_MAX_AGE_SECONDS + 1, NOW));
        assert!(fresh(u64::MAX - 1, u64::MAX));
    }

    #[test]
    fn prior_run_risk_or_unbounded_cost_blocks() {
        use BlockReason::*;
        for state in [HistoryState::ActiveOrUnresolved, HistoryState::Ambiguous] {
            blocked(
                Evidence {
                    history: Some(History { state, ..HISTORY }),
                    ..GOOD
                },
                HistoryNotClear,
            );
        }
        blocked(
            Evidence {
                quota: Some(Quota {
                    paid_overage: PaidOverage::UnknownOrPossible,
                    ..QUOTA
                }),
                ..GOOD
            },
            PaidOverageUnverified,
        );
        for included_minutes_remaining in [0, CANDIDATE.timeout_minutes - 1] {
            blocked(
                Evidence {
                    quota: Some(Quota {
                        included_minutes_remaining,
                        ..QUOTA
                    }),
                    ..GOOD
                },
                InsufficientIncludedMinutes,
            );
        }
    }
}
