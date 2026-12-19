//! Pure projection of scoped observations, not a collector or authentication boundary.
use crate::Observation;

/// Fixture freshness rule (inclusive), not the dashboard's display policy.
pub const MAX_AGE_SECONDS: u64 = 300;
const MAX_SAFE_JSON_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    pub source_id: u64,
    pub subject_id: u64,
}

impl Scope {
    fn valid(self) -> bool {
        self.source_id != 0 && self.subject_id != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Expected {
    pub capacity: Scope,
    pub dify: Scope,
    pub adguard: Scope,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ByteCounts {
    pub total: u64,
    pub available: u64,
}

impl ByteCounts {
    fn valid(self) -> bool {
        self.total > 0 && self.total <= MAX_SAFE_JSON_INTEGER && self.available <= self.total
    }
}

/// Reuses the capacity units of host telemetry schema 1 without extending it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Capacity {
    pub cpu_bp: Option<u64>,
    pub memory_bytes: Option<ByteCounts>,
    pub root_bytes: Option<ByteCounts>,
}

impl Capacity {
    fn validate(self) -> Result<(), Gap> {
        if self.cpu_bp.is_some_and(|value| value > 10_000)
            || self.memory_bytes.is_some_and(|counts| !counts.valid())
            || self.root_bytes.is_some_and(|counts| !counts.valid())
        {
            Err(Gap::Malformed)
        } else if self.cpu_bp.is_none() && self.memory_bytes.is_none() && self.root_bytes.is_none()
        {
            Err(Gap::NoCounters)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceHealth {
    Healthy,
    Unhealthy,
}

#[derive(Clone, Copy, Debug)]
pub enum Reading<T> {
    Value(T),
    /// The scoped observation explicitly says evidence could not be obtained.
    Unavailable,
    Malformed,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample<T> {
    pub scope: Scope,
    pub reading: Reading<T>,
}

pub struct Inputs<'a> {
    pub capacity: &'a [Observation<Sample<Capacity>>],
    pub dify: &'a [Observation<Sample<ServiceHealth>>],
    pub adguard: &'a [Observation<Sample<ServiceHealth>>],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gap {
    InvalidScope,
    InvalidTime,
    Missing,
    Duplicate,
    ScopeMismatch,
    Future,
    Stale,
    NoCounters,
    Malformed,
}

impl Gap {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidScope => "invalid_scope",
            Self::InvalidTime => "invalid_time",
            Self::Missing => "missing",
            Self::Duplicate => "duplicate",
            Self::ScopeMismatch => "scope_mismatch",
            Self::Future => "future",
            Self::Stale => "stale",
            Self::NoCounters => "no_counters",
            Self::Malformed => "malformed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State<T> {
    Observed(T),
    Unavailable,
    Unknown(Gap),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub capacity: State<Capacity>,
    pub dify: State<ServiceHealth>,
    pub adguard: State<ServiceHealth>,
}

fn valid_time(value: u64) -> bool {
    (1..=MAX_SAFE_JSON_INTEGER).contains(&value)
}

fn assess<T: Copy>(
    expected: Scope,
    input: &[Observation<Sample<T>>],
    now: u64,
    validate: impl FnOnce(T) -> Result<(), Gap>,
) -> State<T> {
    use State::{Observed, Unavailable, Unknown};
    let (sample, at) = match input {
        [
            Observation::Observed {
                value,
                observed_at_unix_seconds,
            },
        ] => (*value, *observed_at_unix_seconds),
        [] | [Observation::Unknown] => return Unknown(Gap::Missing),
        _ => return Unknown(Gap::Duplicate),
    };
    if sample.scope != expected {
        return Unknown(Gap::ScopeMismatch);
    }
    if !valid_time(at) {
        return Unknown(Gap::InvalidTime);
    }
    let Some(age) = now.checked_sub(at) else {
        return Unknown(Gap::Future);
    };
    if age > MAX_AGE_SECONDS {
        return Unknown(Gap::Stale);
    }
    match sample.reading {
        Reading::Unavailable => Unavailable,
        Reading::Malformed => Unknown(Gap::Malformed),
        Reading::Value(value) => match validate(value) {
            Ok(()) => Observed(value),
            Err(gap) => Unknown(gap),
        },
    }
}

/// Compare observations against independent expectations and explicit time.
/// Subject IDs label distinct capacity/service subjects, not their topology.
pub fn project(expected: Expected, input: Inputs<'_>, now: u64) -> Report {
    let [capacity, dify, adguard] = [expected.capacity, expected.dify, expected.adguard];
    let invalid = if !valid_time(now) {
        Some(Gap::InvalidTime)
    } else if [capacity, dify, adguard].iter().any(|scope| !scope.valid())
        || capacity.subject_id == dify.subject_id
        || capacity.subject_id == adguard.subject_id
        || dify.subject_id == adguard.subject_id
    {
        Some(Gap::InvalidScope)
    } else {
        None
    };
    if let Some(gap) = invalid {
        return Report {
            capacity: State::Unknown(gap),
            dify: State::Unknown(gap),
            adguard: State::Unknown(gap),
        };
    }
    Report {
        capacity: assess(capacity, input.capacity, now, Capacity::validate),
        dify: assess(dify, input.dify, now, |_| Ok(())),
        adguard: assess(adguard, input.adguard, now, |_| Ok(())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000;
    const EXPECTED: Expected = Expected {
        capacity: Scope {
            source_id: 3,
            subject_id: 11,
        },
        dify: Scope {
            source_id: 4,
            subject_id: 12,
        },
        adguard: Scope {
            source_id: 5,
            subject_id: 13,
        },
    };
    const CAPACITY: Capacity = Capacity {
        cpu_bp: Some(0),
        memory_bytes: Some(ByteCounts {
            total: 20,
            available: 0,
        }),
        root_bytes: None,
    };

    fn at<T>(scope: Scope, reading: Reading<T>, when: u64) -> Observation<Sample<T>> {
        Observation::Observed {
            value: Sample { scope, reading },
            observed_at_unix_seconds: when,
        }
    }

    fn capacity(data: Capacity) -> State<Capacity> {
        let sample = at(EXPECTED.capacity, Reading::Value(data), NOW);
        assess(EXPECTED.capacity, &[sample], NOW, Capacity::validate)
    }

    #[test]
    fn capacity_keeps_measured_zero_and_omitted_counter_separate() {
        assert_eq!(capacity(CAPACITY), State::Observed(CAPACITY));
        assert_eq!(
            capacity(Capacity {
                cpu_bp: None,
                memory_bytes: None,
                root_bytes: None,
            }),
            State::Unknown(Gap::NoCounters)
        );
    }

    #[test]
    fn malformed_capacity_never_leaks_partial_counters() {
        for bad in [
            Capacity {
                cpu_bp: Some(10_001),
                ..CAPACITY
            },
            Capacity {
                memory_bytes: Some(ByteCounts {
                    total: 0,
                    available: 0,
                }),
                ..CAPACITY
            },
            Capacity {
                root_bytes: Some(ByteCounts {
                    total: 20,
                    available: 21,
                }),
                ..CAPACITY
            },
            Capacity {
                root_bytes: Some(ByteCounts {
                    total: MAX_SAFE_JSON_INTEGER + 1,
                    available: 0,
                }),
                ..CAPACITY
            },
        ] {
            assert_eq!(capacity(bad), State::Unknown(Gap::Malformed));
        }
    }

    #[test]
    fn service_states_are_explicit_and_independent_of_capacity() {
        let report = project(
            EXPECTED,
            Inputs {
                capacity: &[at(EXPECTED.capacity, Reading::Unavailable, NOW)],
                dify: &[at(
                    EXPECTED.dify,
                    Reading::Value(ServiceHealth::Unhealthy),
                    NOW,
                )],
                adguard: &[at(
                    EXPECTED.adguard,
                    Reading::Value(ServiceHealth::Healthy),
                    NOW,
                )],
            },
            NOW,
        );
        assert_eq!(
            report,
            Report {
                capacity: State::Unavailable,
                dify: State::Observed(ServiceHealth::Unhealthy),
                adguard: State::Observed(ServiceHealth::Healthy),
            }
        );
        for scope in [EXPECTED.dify, EXPECTED.adguard] {
            assert_eq!(
                assess::<ServiceHealth>(
                    scope,
                    &[at(scope, Reading::Unavailable, NOW)],
                    NOW,
                    |_| Ok(())
                ),
                State::Unavailable
            );
            assert_eq!(
                assess::<ServiceHealth>(scope, &[at(scope, Reading::Malformed, NOW)], NOW, |_| Ok(
                    ()
                )),
                State::Unknown(Gap::Malformed)
            );
        }
    }

    #[test]
    fn invalid_time_future_and_stale_fail_but_inclusive_edge_passes() {
        for (when, gap) in [
            (0, Gap::InvalidTime),
            (MAX_SAFE_JSON_INTEGER + 1, Gap::InvalidTime),
            (NOW + 1, Gap::Future),
            (NOW - MAX_AGE_SECONDS - 1, Gap::Stale),
        ] {
            let sample = at(EXPECTED.dify, Reading::Unavailable::<ServiceHealth>, when);
            assert_eq!(
                assess(EXPECTED.dify, &[sample], NOW, |_| Ok(())),
                State::Unknown(gap)
            );
        }
        let edge = at(
            EXPECTED.dify,
            Reading::Value(ServiceHealth::Healthy),
            NOW - MAX_AGE_SECONDS,
        );
        assert_eq!(
            assess(EXPECTED.dify, &[edge], NOW, |_| Ok(())),
            State::Observed(ServiceHealth::Healthy)
        );
    }

    #[test]
    fn wrong_identity_missing_and_duplicates_fail_closed() {
        let valid = at(EXPECTED.dify, Reading::Value(ServiceHealth::Healthy), NOW);
        let stale = at(
            EXPECTED.dify,
            Reading::Value(ServiceHealth::Unhealthy),
            NOW - MAX_AGE_SECONDS - 1,
        );
        for bad in [
            &[valid, stale][..],
            &[stale, valid][..],
            &[valid, Observation::Unknown][..],
        ] {
            assert_eq!(
                assess(EXPECTED.dify, bad, NOW, |_| Ok(())),
                State::Unknown(Gap::Duplicate)
            );
        }
        for bad in [
            Scope {
                source_id: 9,
                ..EXPECTED.dify
            },
            Scope {
                subject_id: 9,
                ..EXPECTED.dify
            },
            EXPECTED.adguard,
        ] {
            let row = at(bad, Reading::Value(ServiceHealth::Healthy), NOW);
            assert_eq!(
                assess(EXPECTED.dify, &[row], NOW, |_| Ok(())),
                State::Unknown(Gap::ScopeMismatch)
            );
        }
        assert_eq!(
            assess::<ServiceHealth>(EXPECTED.dify, &[], NOW, |_| Ok(())),
            State::Unknown(Gap::Missing)
        );
    }

    #[test]
    fn ambiguous_dify_observation_does_not_mask_capacity_or_adguard() {
        let measured = Capacity {
            root_bytes: Some(ByteCounts {
                total: 30,
                available: 30,
            }),
            ..CAPACITY
        };
        let dify = at(EXPECTED.dify, Reading::Value(ServiceHealth::Healthy), NOW);
        let report = project(
            EXPECTED,
            Inputs {
                capacity: &[at(EXPECTED.capacity, Reading::Value(measured), NOW)],
                dify: &[dify, dify],
                adguard: &[at(
                    EXPECTED.adguard,
                    Reading::Value(ServiceHealth::Unhealthy),
                    NOW,
                )],
            },
            NOW,
        );
        assert_eq!(
            report,
            Report {
                capacity: State::Observed(measured),
                dify: State::Unknown(Gap::Duplicate),
                adguard: State::Observed(ServiceHealth::Unhealthy),
            }
        );
    }

    #[test]
    fn invalid_expectations_never_mix_protected_subjects() {
        for (expected, now, gap) in [
            (
                Expected {
                    adguard: EXPECTED.dify,
                    ..EXPECTED
                },
                NOW,
                Gap::InvalidScope,
            ),
            (
                Expected {
                    dify: Scope {
                        source_id: 0,
                        ..EXPECTED.dify
                    },
                    ..EXPECTED
                },
                NOW,
                Gap::InvalidScope,
            ),
            (EXPECTED, 0, Gap::InvalidTime),
        ] {
            let report = project(
                expected,
                Inputs {
                    capacity: &[],
                    dify: &[],
                    adguard: &[at(
                        EXPECTED.adguard,
                        Reading::Value(ServiceHealth::Healthy),
                        NOW,
                    )],
                },
                now,
            );
            assert_eq!(
                report,
                Report {
                    capacity: State::Unknown(gap),
                    dify: State::Unknown(gap),
                    adguard: State::Unknown(gap),
                }
            );
        }
    }
}
