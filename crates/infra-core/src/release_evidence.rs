//! Compare independently pinned and measured artifact identities for a fixture.
//! This is not provenance authentication, a health check or a deployment gate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Environment {
    SyntheticStaging,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    pub account_id: u64,
    pub service_id: u64,
    pub environment: Environment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Revision(pub [u8; 20]);

/// Fixture-local version label, not a Git SHA or a provider version ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VersionPin(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub target: Target,
    pub revision: Revision,
    pub version: VersionPin,
}

impl Identity {
    fn valid(self) -> bool {
        self.target.account_id != 0
            && self.target.service_id != 0
            && self.target.environment == Environment::SyntheticStaging
            && self.revision.0 != [0; 20]
            && self.version.0 != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ModuleRole {
    Worker,
    Assets,
    ApiWasm,
    Unexpected,
}

impl ModuleRole {
    fn index(self) -> Option<usize> {
        match self {
            Self::Worker => Some(0),
            Self::Assets => Some(1),
            Self::ApiWasm => Some(2),
            Self::Unexpected => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleDigest {
    pub role: ModuleRole,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug)]
pub struct Manifest<'a> {
    pub identity: Identity,
    pub modules: &'a [ModuleDigest],
}

#[derive(Clone, Copy, Debug)]
pub struct Pair<T> {
    pub candidate: T,
    pub rollback: T,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Review,
    Candidate,
    Rollback,
}

impl Side {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Candidate => "candidate",
            Self::Rollback => "rollback",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    InvalidIdentity,
    TargetMismatch,
    RevisionMismatch,
    VersionMismatch,
    NonDistinctRollback,
    MissingEvidence,
    MissingModule,
    UnexpectedModule,
    DuplicateModule,
    InvalidDigest,
    DigestMismatch,
}

impl Issue {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidIdentity => "invalid_identity",
            Self::TargetMismatch => "target_mismatch",
            Self::RevisionMismatch => "revision_mismatch",
            Self::VersionMismatch => "version_mismatch",
            Self::NonDistinctRollback => "non_distinct_rollback",
            Self::MissingEvidence => "missing_evidence",
            Self::MissingModule => "missing_module",
            Self::UnexpectedModule => "unexpected_module",
            Self::DuplicateModule => "duplicate_module",
            Self::InvalidDigest => "invalid_digest",
            Self::DigestMismatch => "digest_mismatch",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    MatchesFixture,
    Blocked { side: Side, reason: Issue },
}

fn by_role(modules: &[ModuleDigest]) -> Result<[[u8; 32]; 3], Issue> {
    if modules.len() > 3 {
        return Err(Issue::UnexpectedModule);
    }
    let mut result = [None; 3];
    for module in modules {
        let index = module.role.index().ok_or(Issue::UnexpectedModule)?;
        if module.sha256 == [0; 32] {
            return Err(Issue::InvalidDigest);
        }
        if result[index].replace(module.sha256).is_some() {
            return Err(Issue::DuplicateModule);
        }
    }
    match result {
        [Some(worker), Some(assets), Some(api)] => Ok([worker, assets, api]),
        _ => Err(Issue::MissingModule),
    }
}

pub(crate) fn compare(
    expected: Identity,
    pins: [[u8; 32]; 3],
    observed: Option<Manifest<'_>>,
) -> Result<(), Issue> {
    let observed = observed.ok_or(Issue::MissingEvidence)?;
    if !observed.identity.valid() {
        return Err(Issue::InvalidIdentity);
    }
    if observed.identity.target != expected.target {
        return Err(Issue::TargetMismatch);
    }
    if observed.identity.revision != expected.revision {
        return Err(Issue::RevisionMismatch);
    }
    if observed.identity.version != expected.version {
        return Err(Issue::VersionMismatch);
    }
    if by_role(observed.modules)? != pins {
        return Err(Issue::DigestMismatch);
    }
    Ok(())
}

pub(crate) fn validate_review(expected: Pair<Manifest<'_>>) -> Result<Pair<[[u8; 32]; 3]>, Issue> {
    let candidate = expected.candidate.identity;
    let rollback = expected.rollback.identity;
    if !candidate.valid() || !rollback.valid() {
        return Err(Issue::InvalidIdentity);
    }
    if candidate.target != rollback.target {
        return Err(Issue::TargetMismatch);
    }
    if candidate.revision == rollback.revision || candidate.version == rollback.version {
        return Err(Issue::NonDistinctRollback);
    }
    Ok(Pair {
        candidate: by_role(expected.candidate.modules)?,
        rollback: by_role(expected.rollback.modules)?,
    })
}

/// Checks exact pins only. Neither a matched pair nor any other outcome is approval.
pub fn inspect(expected: Pair<Manifest<'_>>, observed: Pair<Option<Manifest<'_>>>) -> Outcome {
    let candidate = expected.candidate.identity;
    let rollback = expected.rollback.identity;
    let checked = (|| {
        let Pair {
            candidate: candidate_pins,
            rollback: rollback_pins,
        } = validate_review(expected).map_err(|reason| (Side::Review, reason))?;
        compare(candidate, candidate_pins, observed.candidate)
            .map_err(|reason| (Side::Candidate, reason))?;
        compare(rollback, rollback_pins, observed.rollback)
            .map_err(|reason| (Side::Rollback, reason))?;
        Ok(())
    })();
    match checked {
        Ok(()) => Outcome::MatchesFixture,
        Err((side, reason)) => Outcome::Blocked { side, reason },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: Target = Target {
        account_id: 101,
        service_id: 202,
        environment: Environment::SyntheticStaging,
    };
    const CANDIDATE: Identity = Identity {
        target: TARGET,
        revision: Revision([1; 20]),
        version: VersionPin(11),
    };
    const ROLLBACK: Identity = Identity {
        target: TARGET,
        revision: Revision([2; 20]),
        version: VersionPin(22),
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
    const C: Manifest<'static> = Manifest {
        identity: CANDIDATE,
        modules: &modules(10),
    };
    const R: Manifest<'static> = Manifest {
        identity: ROLLBACK,
        modules: &modules(20),
    };
    const EXPECTED: Pair<Manifest<'static>> = Pair {
        candidate: C,
        rollback: R,
    };
    const MATCHED: Pair<Option<Manifest<'static>>> = Pair {
        candidate: Some(C),
        rollback: Some(R),
    };

    #[test]
    fn complete_pair_matches_in_any_module_order() {
        let rows = [C.modules[2], C.modules[0], C.modules[1]];
        let observed = Pair {
            candidate: Some(Manifest {
                modules: &rows,
                ..C
            }),
            ..MATCHED
        };
        assert_eq!(inspect(EXPECTED, observed), Outcome::MatchesFixture);
    }

    #[test]
    fn expected_identity_must_be_valid_and_rollback_distinct() {
        let shared_version = Identity {
            version: CANDIDATE.version,
            ..ROLLBACK
        };
        let shared_revision = Identity {
            revision: CANDIDATE.revision,
            ..ROLLBACK
        };
        let outside_fixture = Identity {
            target: Target {
                environment: Environment::Other,
                ..TARGET
            },
            ..ROLLBACK
        };
        let cross_target = Identity {
            target: Target {
                account_id: 102,
                ..TARGET
            },
            ..ROLLBACK
        };
        for (identity, reason) in [
            (shared_version, Issue::NonDistinctRollback),
            (shared_revision, Issue::NonDistinctRollback),
            (outside_fixture, Issue::InvalidIdentity),
            (cross_target, Issue::TargetMismatch),
        ] {
            let expected = Pair {
                rollback: Manifest { identity, ..R },
                ..EXPECTED
            };
            assert_eq!(
                inspect(expected, MATCHED),
                Outcome::Blocked {
                    side: Side::Review,
                    reason
                }
            );
        }
    }

    #[test]
    fn rollback_identity_cannot_be_substituted_with_candidate_or_other_target() {
        let cross_target = Identity {
            target: Target {
                service_id: 303,
                ..TARGET
            },
            ..ROLLBACK
        };
        for (identity, reason) in [
            (cross_target, Issue::TargetMismatch),
            (CANDIDATE, Issue::RevisionMismatch),
            (
                Identity {
                    version: VersionPin(23),
                    ..ROLLBACK
                },
                Issue::VersionMismatch,
            ),
        ] {
            let observed = Pair {
                rollback: Some(Manifest { identity, ..R }),
                ..MATCHED
            };
            assert_eq!(
                inspect(EXPECTED, observed),
                Outcome::Blocked {
                    side: Side::Rollback,
                    reason
                }
            );
        }
        let absent = Pair {
            rollback: None,
            ..MATCHED
        };
        assert_eq!(
            inspect(EXPECTED, absent),
            Outcome::Blocked {
                side: Side::Rollback,
                reason: Issue::MissingEvidence
            }
        );
    }

    #[test]
    fn wrong_bytes_or_module_sets_never_match() {
        let changed = modules(11);
        let duplicate = [C.modules[0], C.modules[0], C.modules[2]];
        let unexpected = [
            C.modules[0],
            ModuleDigest {
                role: ModuleRole::Unexpected,
                ..C.modules[1]
            },
            C.modules[2],
        ];
        let invalid = [
            C.modules[0],
            ModuleDigest {
                sha256: [0; 32],
                ..C.modules[1]
            },
            C.modules[2],
        ];
        let extra = [C.modules[0], C.modules[1], C.modules[2], C.modules[2]];
        for (modules, reason) in [
            (&changed[..], Issue::DigestMismatch),
            (&duplicate[..], Issue::DuplicateModule),
            (&unexpected[..], Issue::UnexpectedModule),
            (&invalid[..], Issue::InvalidDigest),
            (&extra[..], Issue::UnexpectedModule),
            (&C.modules[..2], Issue::MissingModule),
        ] {
            let observed = Pair {
                candidate: Some(Manifest { modules, ..C }),
                ..MATCHED
            };
            assert_eq!(
                inspect(EXPECTED, observed),
                Outcome::Blocked {
                    side: Side::Candidate,
                    reason
                }
            );
        }
    }

    #[test]
    fn expected_digests_and_rollback_digests_are_both_checked() {
        let review = Pair {
            rollback: Manifest {
                modules: &R.modules[..2],
                ..R
            },
            ..EXPECTED
        };
        assert_eq!(
            inspect(review, MATCHED),
            Outcome::Blocked {
                side: Side::Review,
                reason: Issue::MissingModule
            }
        );
        let observed = Pair {
            rollback: Some(Manifest {
                modules: C.modules,
                ..R
            }),
            ..MATCHED
        };
        assert_eq!(
            inspect(EXPECTED, observed),
            Outcome::Blocked {
                side: Side::Rollback,
                reason: Issue::DigestMismatch
            }
        );
    }
}
