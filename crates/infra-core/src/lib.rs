#![forbid(unsafe_code)]
// M3 offline review preview; never an execution gate.
pub mod job_review;

// Offline migration: pure domain primitives, not authorization or provider adapters.
pub mod compute;
pub mod coordination;
pub mod credit;
pub mod discovery;
pub mod finops;
pub mod finops_report;
pub mod github_receipts;
pub mod lifecycle;
pub mod placement_evidence;
pub mod private_health;
pub mod release_evidence;
pub mod release_postcheck;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MicroUsd(u64);

impl MicroUsd {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn value(self) -> u64 {
        self.0
    }
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation<T> {
    Unknown,
    Observed {
        value: T,
        observed_at_unix_seconds: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionDecision {
    DisabledDuringMigration,
}

// No input, flag, feature or runtime configuration can enable execution here.
pub const fn execution_decision() -> ExecutionDecision {
    ExecutionDecision::DisabledDuringMigration
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_is_not_observed_zero() {
        assert_ne!(
            Observation::<MicroUsd>::Unknown,
            Observation::Observed {
                value: MicroUsd::new(0),
                observed_at_unix_seconds: 1
            }
        );
    }

    #[test]
    fn money_addition_checks_overflow() {
        assert_eq!(
            MicroUsd::new(69984).checked_add(MicroUsd::new(16)),
            Some(MicroUsd::new(70000))
        );
        assert_eq!(MicroUsd::new(u64::MAX).checked_add(MicroUsd::new(1)), None);
        assert_eq!(MicroUsd::new(69984).value(), 69984);
    }

    #[test]
    fn execution_is_locked() {
        assert_eq!(
            execution_decision(),
            ExecutionDecision::DisabledDuringMigration
        );
    }
}
