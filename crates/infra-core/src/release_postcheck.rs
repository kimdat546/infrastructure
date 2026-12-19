//! Evaluate synthetic post-release and reversion evidence. This module never observes or acts.
use crate::Observation;
use crate::release_evidence::{Manifest, Pair, VersionPin, compare, validate_review};

pub const MAX_AGE_SECONDS: u64 = 300;

#[derive(Clone, Copy, Debug)]
pub struct Checkpoint {
    pub observer: u64,
    pub opens_at: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Plan<'a> {
    pub releases: Pair<Manifest<'a>>,
    pub candidate: Checkpoint,
    pub reversion: Checkpoint,
    pub expires_at: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finding {
    Met,
    Failed,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Check {
    Health,
    OwnerRead,
    NonOwnerDeniedWithoutData,
    PrivateNoStore,
}

impl Check {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::OwnerRead => "owner_read",
            Self::NonOwnerDeniedWithoutData => "non_owner_denied_without_data",
            Self::PrivateNoStore => "private_no_store",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Checks {
    pub health: Finding,
    pub owner_read: Finding,
    pub non_owner_denied_without_data: Finding,
    pub private_no_store: Finding,
}

impl Checks {
    fn evaluate(self) -> Status {
        let findings = [
            (Check::Health, self.health),
            (Check::OwnerRead, self.owner_read),
            (
                Check::NonOwnerDeniedWithoutData,
                self.non_owner_denied_without_data,
            ),
            (Check::PrivateNoStore, self.private_no_store),
        ];
        if let Some((check, _)) = findings
            .iter()
            .find(|(_, finding)| *finding == Finding::Failed)
        {
            Status::Failed(*check)
        } else if findings
            .iter()
            .any(|(_, finding)| *finding == Finding::Unknown)
        {
            Status::Unconfirmed(Gap::CheckUnknown)
        } else {
            Status::MatchesFixture
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Receipt<'a> {
    pub release: Manifest<'a>,
    pub observer: u64,
    pub supersedes: Option<VersionPin>,
    pub checks: Checks,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gap {
    InvalidPlan,
    MissingReceipt,
    InvalidTime,
    OutOfWindow,
    Stale,
    ObserverMismatch,
    ReleaseMismatch,
    PredecessorUnconfirmed,
    PredecessorMismatch,
    CheckUnknown,
}

impl Gap {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidPlan => "invalid_plan",
            Self::MissingReceipt => "missing_receipt",
            Self::InvalidTime => "invalid_time",
            Self::OutOfWindow => "out_of_window",
            Self::Stale => "stale",
            Self::ObserverMismatch => "observer_mismatch",
            Self::ReleaseMismatch => "release_mismatch",
            Self::PredecessorUnconfirmed => "predecessor_unconfirmed",
            Self::PredecessorMismatch => "predecessor_mismatch",
            Self::CheckUnknown => "check_unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    MatchesFixture,
    Failed(Check),
    Unconfirmed(Gap),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub candidate: Status,
    pub reversion: Status,
}

struct Expected<'a> {
    release: Manifest<'a>,
    pins: [[u8; 32]; 3],
    checkpoint: Checkpoint,
    closes_at: u64,
    supersedes: Option<VersionPin>,
}

fn validate(
    expected: Expected<'_>,
    receipt: Observation<Receipt<'_>>,
    now: u64,
) -> Result<Checks, Gap> {
    let Observation::Observed {
        value,
        observed_at_unix_seconds: at,
    } = receipt
    else {
        return Err(Gap::MissingReceipt);
    };
    if at == 0 || at > now {
        return Err(Gap::InvalidTime);
    }
    if at < expected.checkpoint.opens_at || at > expected.closes_at {
        return Err(Gap::OutOfWindow);
    }
    if now - at > MAX_AGE_SECONDS {
        return Err(Gap::Stale);
    }
    if value.observer != expected.checkpoint.observer {
        return Err(Gap::ObserverMismatch);
    }
    compare(
        expected.release.identity,
        expected.pins,
        Some(value.release),
    )
    .map_err(|_| Gap::ReleaseMismatch)?;
    if value.supersedes != expected.supersedes {
        return Err(Gap::PredecessorMismatch);
    }
    Ok(value.checks)
}

fn status(value: Result<Checks, Gap>) -> Status {
    value.map_or_else(Status::Unconfirmed, Checks::evaluate)
}

/// Compare two pre-bounded fixed receipts. Prior health failure is never erased
/// by reversion. Only a scoped, timely candidate receipt can anchor reversion;
/// it need not have passed its checks. No result is permission or provenance.
pub fn inspect(plan: Plan<'_>, inputs: Pair<Observation<Receipt<'_>>>, now: u64) -> Report {
    let invalid = Report {
        candidate: Status::Unconfirmed(Gap::InvalidPlan),
        reversion: Status::Unconfirmed(Gap::InvalidPlan),
    };
    if now == 0
        || plan.candidate.observer == 0
        || plan.reversion.observer == 0
        || plan.candidate.observer == plan.reversion.observer
        || plan.candidate.opens_at == 0
        || plan.candidate.opens_at >= plan.reversion.opens_at
        || plan.reversion.opens_at > plan.expires_at
        || now > plan.expires_at
    {
        return invalid;
    }
    let Ok(pins) = validate_review(plan.releases) else {
        return invalid;
    };
    let candidate = validate(
        Expected {
            release: plan.releases.candidate,
            pins: pins.candidate,
            checkpoint: plan.candidate,
            closes_at: plan.reversion.opens_at - 1,
            supersedes: None,
        },
        inputs.candidate,
        now,
    );
    let reversion = validate(
        Expected {
            release: plan.releases.rollback,
            pins: pins.rollback,
            checkpoint: plan.reversion,
            closes_at: plan.expires_at,
            supersedes: Some(plan.releases.candidate.identity.version),
        },
        inputs.rollback,
        now,
    );
    let reversion = match reversion {
        Ok(_) if candidate.is_err() => Err(Gap::PredecessorUnconfirmed),
        other => other,
    };
    Report {
        candidate: status(candidate),
        reversion: status(reversion),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_evidence::{
        Environment, Identity, ModuleDigest, ModuleRole, Revision, Target,
    };

    const TARGET: Target = Target {
        account_id: 1,
        service_id: 2,
        environment: Environment::SyntheticStaging,
    };
    const CANDIDATE: Identity = Identity {
        target: TARGET,
        revision: Revision([1; 20]),
        version: VersionPin(3),
    };
    const KNOWN_GOOD: Identity = Identity {
        target: TARGET,
        revision: Revision([2; 20]),
        version: VersionPin(4),
    };
    const fn modules(base: u8) -> [ModuleDigest; 3] {
        [
            ModuleDigest {
                role: ModuleRole::Worker,
                sha256: [base; 32],
            },
            ModuleDigest {
                role: ModuleRole::Assets,
                sha256: [base + 1; 32],
            },
            ModuleDigest {
                role: ModuleRole::ApiWasm,
                sha256: [base + 2; 32],
            },
        ]
    }
    const PLAN: Plan<'static> = Plan {
        releases: Pair {
            candidate: Manifest {
                identity: CANDIDATE,
                modules: &modules(10),
            },
            rollback: Manifest {
                identity: KNOWN_GOOD,
                modules: &modules(20),
            },
        },
        candidate: Checkpoint {
            observer: 11,
            opens_at: 900,
        },
        reversion: Checkpoint {
            observer: 12,
            opens_at: 960,
        },
        expires_at: 1_260,
    };
    const MET: Checks = Checks {
        health: Finding::Met,
        owner_read: Finding::Met,
        non_owner_denied_without_data: Finding::Met,
        private_no_store: Finding::Met,
    };
    const C: Receipt<'static> = Receipt {
        release: PLAN.releases.candidate,
        observer: PLAN.candidate.observer,
        supersedes: None,
        checks: MET,
    };
    const R: Receipt<'static> = Receipt {
        release: PLAN.releases.rollback,
        observer: PLAN.reversion.observer,
        supersedes: Some(CANDIDATE.version),
        checks: MET,
    };

    const fn at(value: Receipt<'_>, observed_at_unix_seconds: u64) -> Observation<Receipt<'_>> {
        Observation::Observed {
            value,
            observed_at_unix_seconds,
        }
    }

    const INPUTS: Pair<Observation<Receipt<'static>>> = Pair {
        candidate: at(C, 950),
        rollback: at(R, 970),
    };

    #[test]
    fn candidate_failure_is_not_erased_by_a_valid_reversion_fixture() {
        let candidate = Receipt {
            checks: Checks {
                health: Finding::Failed,
                owner_read: Finding::Unknown,
                ..MET
            },
            ..C
        };
        let inputs = Pair {
            candidate: at(candidate, 950),
            ..INPUTS
        };
        assert_eq!(
            inspect(PLAN, inputs, 1_000),
            Report {
                candidate: Status::Failed(Check::Health),
                reversion: Status::MatchesFixture,
            }
        );
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    rollback: Observation::Unknown,
                    ..INPUTS
                },
                1_000
            ),
            Report {
                candidate: Status::MatchesFixture,
                reversion: Status::Unconfirmed(Gap::MissingReceipt)
            }
        );
    }

    #[test]
    fn denied_owner_and_missing_non_owner_denial_are_not_health_passes() {
        let candidate = Receipt {
            checks: Checks {
                owner_read: Finding::Failed,
                ..MET
            },
            ..C
        };
        let reversion = Receipt {
            checks: Checks {
                non_owner_denied_without_data: Finding::Unknown,
                ..MET
            },
            ..R
        };
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    candidate: at(candidate, 950),
                    rollback: at(reversion, 970)
                },
                1_000
            ),
            Report {
                candidate: Status::Failed(Check::OwnerRead),
                reversion: Status::Unconfirmed(Gap::CheckUnknown),
            }
        );
        let visible_private_data = Receipt {
            checks: Checks {
                non_owner_denied_without_data: Finding::Failed,
                ..MET
            },
            ..R
        };
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    rollback: at(visible_private_data, 970),
                    ..INPUTS
                },
                1_000
            )
            .reversion,
            Status::Failed(Check::NonOwnerDeniedWithoutData)
        );
        let reversion = Receipt {
            checks: Checks {
                private_no_store: Finding::Failed,
                ..MET
            },
            ..R
        };
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    rollback: at(reversion, 970),
                    ..INPUTS
                },
                1_000
            )
            .reversion,
            Status::Failed(Check::PrivateNoStore)
        );
    }

    #[test]
    fn out_of_order_future_stale_and_missing_candidate_cannot_anchor_reversion() {
        for (candidate, gap) in [
            (at(C, 899), Gap::OutOfWindow),
            (at(C, 960), Gap::OutOfWindow),
            (at(C, 1_256), Gap::InvalidTime),
            (at(C, 949), Gap::Stale),
            (Observation::Unknown, Gap::MissingReceipt),
        ] {
            assert_eq!(
                inspect(
                    PLAN,
                    Pair {
                        candidate,
                        rollback: at(R, 1_240)
                    },
                    1_250
                ),
                Report {
                    candidate: Status::Unconfirmed(gap),
                    reversion: Status::Unconfirmed(Gap::PredecessorUnconfirmed),
                }
            );
        }
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    rollback: at(R, 1_240),
                    ..INPUTS
                },
                1_250
            )
            .candidate,
            Status::MatchesFixture
        );
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    rollback: at(R, 959),
                    ..INPUTS
                },
                1_000
            )
            .reversion,
            Status::Unconfirmed(Gap::OutOfWindow)
        );
    }

    #[test]
    fn stale_or_wrong_reversion_evidence_is_not_replaced_by_valid_candidate() {
        assert_eq!(
            inspect(
                Plan {
                    expires_at: 1_280,
                    ..PLAN
                },
                INPUTS,
                1_271
            )
            .reversion,
            Status::Unconfirmed(Gap::Stale)
        );
        let wrong_observer = Receipt { observer: 11, ..R };
        let wrong_predecessor = Receipt {
            supersedes: Some(KNOWN_GOOD.version),
            ..R
        };
        let wrong_target = Identity {
            target: Target {
                service_id: 8,
                ..TARGET
            },
            ..KNOWN_GOOD
        };
        let wrong_version = Identity {
            version: VersionPin(5),
            ..KNOWN_GOOD
        };
        let wrong_revision = Identity {
            revision: Revision([9; 20]),
            ..KNOWN_GOOD
        };
        for value in [wrong_target, wrong_version, wrong_revision, CANDIDATE] {
            let release = Manifest {
                identity: value,
                ..R.release
            };
            let rollback = at(Receipt { release, ..R }, 970);
            assert_eq!(
                inspect(PLAN, Pair { rollback, ..INPUTS }, 1_000).reversion,
                Status::Unconfirmed(Gap::ReleaseMismatch)
            );
        }
        let changed_modules = Manifest {
            modules: &modules(30),
            ..R.release
        };
        for (rollback, gap) in [
            (
                at(
                    Receipt {
                        release: changed_modules,
                        ..R
                    },
                    970,
                ),
                Gap::ReleaseMismatch,
            ),
            (at(wrong_observer, 970), Gap::ObserverMismatch),
            (at(wrong_predecessor, 970), Gap::PredecessorMismatch),
            (Observation::Unknown, Gap::MissingReceipt),
        ] {
            assert_eq!(
                inspect(PLAN, Pair { rollback, ..INPUTS }, 1_000),
                Report {
                    candidate: Status::MatchesFixture,
                    reversion: Status::Unconfirmed(gap)
                }
            );
        }
    }

    #[test]
    fn invalid_plan_or_candidate_artifact_withholds_progress() {
        let same_observer = Plan {
            reversion: Checkpoint {
                observer: 11,
                ..PLAN.reversion
            },
            ..PLAN
        };
        let bad_windows = Plan {
            reversion: Checkpoint {
                opens_at: 900,
                ..PLAN.reversion
            },
            ..PLAN
        };
        for (plan, now) in [(same_observer, 1_000), (bad_windows, 1_000), (PLAN, 1_261)] {
            assert_eq!(
                inspect(plan, INPUTS, now),
                Report {
                    candidate: Status::Unconfirmed(Gap::InvalidPlan),
                    reversion: Status::Unconfirmed(Gap::InvalidPlan),
                }
            );
        }
        let changed = Receipt {
            release: Manifest {
                modules: &modules(21),
                ..C.release
            },
            ..C
        };
        assert_eq!(
            inspect(
                PLAN,
                Pair {
                    candidate: at(changed, 950),
                    ..INPUTS
                },
                1_000
            ),
            Report {
                candidate: Status::Unconfirmed(Gap::ReleaseMismatch),
                reversion: Status::Unconfirmed(Gap::PredecessorUnconfirmed),
            }
        );
    }
}
