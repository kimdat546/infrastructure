//! Evaluate one fixed synthetic placement proposal; no allocation or authority.
use crate::{MicroUsd, Observation};

const MAX_AGE_SECONDS: u64 = 300;
const MAX_DURATION_SECONDS: u64 = 3_600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    pub proposal: u64,
    pub target: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Resources {
    pub memory_mib: u64,
    pub disk_mib: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub scope: Scope,
    pub demand: Resources,
    pub reserve: Resources,
    pub duration_seconds: u64,
    /// None means a stateless proposal; otherwise pin independent restore limits.
    pub restore_limits: Option<RestoreBounds>,
}

#[derive(Clone, Copy, Debug)]
pub enum Credits {
    NotUsed,
    Eligible {
        required: MicroUsd,
        remaining: MicroUsd,
    },
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct Cost {
    // A fixture's explicit upper bound, not a provider estimate or a cash guarantee.
    pub incremental_cash_upper: Option<MicroUsd>,
    pub credits: Credits,
    pub covered_through: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Unaffected,
    ImpactOrUnknown,
}

#[derive(Clone, Copy, Debug)]
pub struct ProtectedServices {
    pub dify: Protection,
    pub adguard: Protection,
}

#[derive(Clone, Copy, Debug)]
pub struct RestoreBounds {
    pub elapsed_seconds: u64,
    pub data_loss_seconds: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Recovery {
    pub rollback_reviewed: bool,
    pub backup_evidence: bool,
    pub restore_drill: Option<RestoreBounds>,
}

#[derive(Clone, Copy, Debug)]
pub struct Scoped<T> {
    pub scope: Scope,
    pub data: T,
}

#[derive(Clone, Copy, Debug)]
pub struct Evidence {
    pub capacity: Observation<Scoped<Resources>>,
    pub cost: Observation<Scoped<Cost>>,
    pub protection: Observation<Scoped<ProtectedServices>>,
    pub recovery: Observation<Scoped<Recovery>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hold {
    InvalidPlan,
    Missing,
    ScopeMismatch,
    InvalidTime,
    Stale,
    InsufficientCapacity,
    CostWindow,
    CashUnknown,
    CashExposure,
    CreditUnknown,
    CreditInsufficient,
    ProtectedImpactUncleared,
    RollbackMissing,
    BackupOrRestoreMissing,
    RestoreOutsideBounds,
}

impl Hold {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidPlan => "invalid_plan",
            Self::Missing => "missing",
            Self::ScopeMismatch => "scope_mismatch",
            Self::InvalidTime => "invalid_time",
            Self::Stale => "stale",
            Self::InsufficientCapacity => "insufficient_capacity",
            Self::CostWindow => "cost_window",
            Self::CashUnknown => "cash_unknown",
            Self::CashExposure => "cash_exposure",
            Self::CreditUnknown => "credit_unknown",
            Self::CreditInsufficient => "credit_insufficient",
            Self::ProtectedImpactUncleared => "protected_impact_uncleared",
            Self::RollbackMissing => "rollback_missing",
            Self::BackupOrRestoreMissing => "backup_or_restore_missing",
            Self::RestoreOutsideBounds => "restore_outside_bounds",
        }
    }
}

pub type Gate = Result<(), Hold>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub capacity: Gate,
    pub cost: Gate,
    pub protection: Gate,
    pub recovery: Gate,
}

impl Report {
    /// Completeness of the synthetic fixture only, never a placement instruction.
    pub fn evidence_complete(self) -> bool {
        [self.capacity, self.cost, self.protection, self.recovery]
            .iter()
            .all(Result::is_ok)
    }
}

fn scoped<T>(input: Observation<Scoped<T>>, scope: Scope, now: u64) -> Result<T, Hold> {
    let Observation::Observed {
        value,
        observed_at_unix_seconds: at,
    } = input
    else {
        return Err(Hold::Missing);
    };
    if scope != value.scope {
        return Err(Hold::ScopeMismatch);
    }
    let age = now
        .checked_sub(at)
        .filter(|_| at != 0)
        .ok_or(Hold::InvalidTime)?;
    if age > MAX_AGE_SECONDS {
        return Err(Hold::Stale);
    }
    Ok(value.data)
}

pub fn assess(plan: Plan, evidence: Evidence, now: u64) -> Report {
    let end = now.checked_add(plan.duration_seconds);
    let memory = plan.demand.memory_mib.checked_add(plan.reserve.memory_mib);
    let disk = plan.demand.disk_mib.checked_add(plan.reserve.disk_mib);
    let invalid = Report {
        capacity: Err(Hold::InvalidPlan),
        cost: Err(Hold::InvalidPlan),
        protection: Err(Hold::InvalidPlan),
        recovery: Err(Hold::InvalidPlan),
    };
    let (Some(end), Some(memory), Some(disk)) = (end, memory, disk) else {
        return invalid;
    };
    if now == 0
        || plan.scope.proposal == 0
        || plan.scope.target == 0
        || !(1..=MAX_DURATION_SECONDS).contains(&plan.duration_seconds)
        || plan
            .restore_limits
            .is_some_and(|limits| limits.elapsed_seconds == 0)
        || [
            plan.demand.memory_mib,
            plan.demand.disk_mib,
            plan.reserve.memory_mib,
            plan.reserve.disk_mib,
        ]
        .contains(&0)
    {
        return invalid;
    }
    let capacity = scoped(evidence.capacity, plan.scope, now).and_then(|free| {
        (free.memory_mib >= memory && free.disk_mib >= disk)
            .then_some(())
            .ok_or(Hold::InsufficientCapacity)
    });
    let cost = scoped(evidence.cost, plan.scope, now).and_then(|cost| {
        if cost.covered_through < end {
            return Err(Hold::CostWindow);
        }
        let cash = cost.incremental_cash_upper.ok_or(Hold::CashUnknown)?;
        if cash.value() != 0 {
            return Err(Hold::CashExposure);
        }
        match cost.credits {
            Credits::NotUsed => Ok(()),
            Credits::Eligible {
                required,
                remaining,
            } if required <= remaining => Ok(()),
            Credits::Eligible { .. } => Err(Hold::CreditInsufficient),
            Credits::Unknown => Err(Hold::CreditUnknown),
        }
    });
    let protection = scoped(evidence.protection, plan.scope, now).and_then(|services| {
        (services.dify == Protection::Unaffected && services.adguard == Protection::Unaffected)
            .then_some(())
            .ok_or(Hold::ProtectedImpactUncleared)
    });
    let recovery = scoped(evidence.recovery, plan.scope, now).and_then(|recovery| {
        if !recovery.rollback_reviewed {
            Err(Hold::RollbackMissing)
        } else if let Some(limits) = plan.restore_limits {
            let drill = recovery
                .restore_drill
                .filter(|_| recovery.backup_evidence)
                .ok_or(Hold::BackupOrRestoreMissing)?;
            (drill.elapsed_seconds != 0
                && drill.elapsed_seconds <= limits.elapsed_seconds
                && drill.data_loss_seconds <= limits.data_loss_seconds)
                .then_some(())
                .ok_or(Hold::RestoreOutsideBounds)
        } else {
            Ok(())
        }
    });
    Report {
        capacity,
        cost,
        protection,
        recovery,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000;
    const SCOPE: Scope = Scope {
        proposal: 1,
        target: 2,
    };
    const PLAN: Plan = Plan {
        scope: SCOPE,
        demand: Resources {
            memory_mib: 20,
            disk_mib: 30,
        },
        reserve: Resources {
            memory_mib: 5,
            disk_mib: 5,
        },
        duration_seconds: 30,
        restore_limits: Some(RestoreBounds {
            elapsed_seconds: 60,
            data_loss_seconds: 10,
        }),
    };
    const FREE: Resources = Resources {
        memory_mib: 25,
        disk_mib: 35,
    };
    const COST: Cost = Cost {
        incremental_cash_upper: Some(MicroUsd::new(0)),
        credits: Credits::Eligible {
            required: MicroUsd::new(5),
            remaining: MicroUsd::new(5),
        },
        covered_through: NOW + 30,
    };
    const PROTECTION: ProtectedServices = ProtectedServices {
        dify: Protection::Unaffected,
        adguard: Protection::Unaffected,
    };
    const RECOVERY: Recovery = Recovery {
        rollback_reviewed: true,
        backup_evidence: true,
        restore_drill: Some(RestoreBounds {
            elapsed_seconds: 60,
            data_loss_seconds: 10,
        }),
    };

    const fn at<T>(data: T, at: u64) -> Observation<Scoped<T>> {
        Observation::Observed {
            value: Scoped { scope: SCOPE, data },
            observed_at_unix_seconds: at,
        }
    }
    const GOOD: Evidence = Evidence {
        capacity: at(FREE, NOW),
        cost: at(COST, NOW),
        protection: at(PROTECTION, NOW),
        recovery: at(RECOVERY, NOW),
    };

    #[test]
    fn exact_fit_after_reserve_is_only_evidence_complete() {
        assert!(assess(PLAN, GOOD, NOW).evidence_complete());
        for available in [
            Resources {
                memory_mib: 24,
                ..FREE
            },
            Resources {
                disk_mib: 34,
                ..FREE
            },
        ] {
            let evidence = Evidence {
                capacity: at(available, NOW),
                ..GOOD
            };
            let report = assess(PLAN, evidence, NOW);
            assert_eq!(report.capacity, Err(Hold::InsufficientCapacity));
            assert!(!report.evidence_complete());
        }
        let overflow = Plan {
            demand: Resources {
                memory_mib: u64::MAX,
                ..PLAN.demand
            },
            ..PLAN
        };
        assert_eq!(assess(overflow, GOOD, NOW).capacity, Err(Hold::InvalidPlan));
    }

    #[test]
    fn unknown_cash_credit_or_coverage_is_not_zero_cost() {
        for (cost, gap) in [
            (
                Cost {
                    incremental_cash_upper: None,
                    ..COST
                },
                Hold::CashUnknown,
            ),
            (
                Cost {
                    incremental_cash_upper: Some(MicroUsd::new(1)),
                    ..COST
                },
                Hold::CashExposure,
            ),
            (
                Cost {
                    credits: Credits::Unknown,
                    ..COST
                },
                Hold::CreditUnknown,
            ),
            (
                Cost {
                    credits: Credits::Eligible {
                        required: MicroUsd::new(5),
                        remaining: MicroUsd::new(4),
                    },
                    ..COST
                },
                Hold::CreditInsufficient,
            ),
            (
                Cost {
                    covered_through: NOW + 29,
                    ..COST
                },
                Hold::CostWindow,
            ),
        ] {
            let report = assess(
                PLAN,
                Evidence {
                    cost: at(cost, NOW),
                    ..GOOD
                },
                NOW,
            );
            assert_eq!(report.cost, Err(gap));
            assert!(!report.evidence_complete());
        }
        let no_credit = Cost {
            credits: Credits::NotUsed,
            ..COST
        };
        assert!(
            assess(
                PLAN,
                Evidence {
                    cost: at(no_credit, NOW),
                    ..GOOD
                },
                NOW
            )
            .evidence_complete()
        );
    }

    #[test]
    fn either_protected_service_holds_even_with_good_capacity() {
        for protection in [
            ProtectedServices {
                dify: Protection::ImpactOrUnknown,
                ..PROTECTION
            },
            ProtectedServices {
                adguard: Protection::ImpactOrUnknown,
                ..PROTECTION
            },
        ] {
            let report = assess(
                PLAN,
                Evidence {
                    protection: at(protection, NOW),
                    ..GOOD
                },
                NOW,
            );
            assert_eq!(report.capacity, Ok(()));
            assert_eq!(report.protection, Err(Hold::ProtectedImpactUncleared));
            assert!(!report.evidence_complete());
        }
    }

    #[test]
    fn rollback_always_required_and_stateful_requires_backup_and_restore() {
        for (recovery, gap) in [
            (
                Recovery {
                    rollback_reviewed: false,
                    ..RECOVERY
                },
                Hold::RollbackMissing,
            ),
            (
                Recovery {
                    backup_evidence: false,
                    ..RECOVERY
                },
                Hold::BackupOrRestoreMissing,
            ),
            (
                Recovery {
                    restore_drill: None,
                    ..RECOVERY
                },
                Hold::BackupOrRestoreMissing,
            ),
            (
                Recovery {
                    restore_drill: Some(RestoreBounds {
                        elapsed_seconds: 61,
                        data_loss_seconds: 0,
                    }),
                    ..RECOVERY
                },
                Hold::RestoreOutsideBounds,
            ),
            (
                Recovery {
                    restore_drill: Some(RestoreBounds {
                        elapsed_seconds: 30,
                        data_loss_seconds: 11,
                    }),
                    ..RECOVERY
                },
                Hold::RestoreOutsideBounds,
            ),
        ] {
            let evidence = Evidence {
                recovery: at(recovery, NOW),
                ..GOOD
            };
            assert_eq!(assess(PLAN, evidence, NOW).recovery, Err(gap));
            let stateless = Plan {
                restore_limits: None,
                ..PLAN
            };
            assert_eq!(
                assess(stateless, evidence, NOW).evidence_complete(),
                recovery.rollback_reviewed
            );
        }
    }

    #[test]
    fn evidence_requires_exact_scope_and_fresh_non_future_time() {
        assert_eq!(assess(PLAN, GOOD, u64::MAX).cost, Err(Hold::InvalidPlan));
        let stale_recovery = Evidence {
            recovery: at(RECOVERY, NOW - 301),
            ..GOOD
        };
        assert_eq!(assess(PLAN, stale_recovery, NOW).recovery, Err(Hold::Stale));
        assert!(
            assess(
                PLAN,
                Evidence {
                    capacity: at(FREE, NOW - 300),
                    ..GOOD
                },
                NOW
            )
            .evidence_complete()
        );
        let wrong = Observation::Observed {
            value: Scoped {
                scope: Scope { target: 3, ..SCOPE },
                data: FREE,
            },
            observed_at_unix_seconds: NOW,
        };
        for (capacity, gap) in [
            (wrong, Hold::ScopeMismatch),
            (at(FREE, NOW + 1), Hold::InvalidTime),
            (at(FREE, 0), Hold::InvalidTime),
            (at(FREE, NOW - 301), Hold::Stale),
            (Observation::Unknown, Hold::Missing),
        ] {
            assert_eq!(
                assess(PLAN, Evidence { capacity, ..GOOD }, NOW).capacity,
                Err(gap)
            );
        }
    }
}
