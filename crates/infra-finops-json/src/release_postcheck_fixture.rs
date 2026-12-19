//! Synthetic observations only: no HTTP, filesystem, clock or provider adapters.
use crate::release_evidence_fixture::{expected_pair, measured_modules};
use infra_core::Observation;
use infra_core::release_evidence::{
    Environment, Identity, Manifest, Pair, Revision, Target, VersionPin,
};
use infra_core::release_postcheck::{
    Checkpoint, Checks, Finding, Plan, Receipt, Report, Status, inspect,
};
use serde_json::{Value, json};

fn status(value: Status) -> Value {
    let (status, reason) = match value {
        Status::MatchesFixture => ("matches_fixture", None),
        Status::Failed(check) => ("failed", Some(check.code())),
        Status::Unconfirmed(gap) => ("unconfirmed", Some(gap.code())),
    };
    json!({"status": status, "reason": reason})
}

fn summary(report: Report) -> Value {
    json!({"candidate": status(report.candidate), "reversion": status(report.reversion)})
}

fn observed(value: Receipt<'_>, observed_at_unix_seconds: u64) -> Observation<Receipt<'_>> {
    Observation::Observed {
        value,
        observed_at_unix_seconds,
    }
}

pub fn report() -> Value {
    let plan = Plan {
        releases: expected_pair(),
        candidate: Checkpoint {
            observer: 51,
            opens_at: 900,
        },
        reversion: Checkpoint {
            observer: 52,
            opens_at: 960,
        },
        expires_at: 1_260,
    };
    // Observations are separate fixed fixture literals, not manufactured from the pins.
    let target = Target {
        account_id: 11,
        service_id: 22,
        environment: Environment::SyntheticStaging,
    };
    let (candidate_modules, known_good_modules) = measured_modules();
    let candidate = Receipt {
        release: Manifest {
            identity: Identity {
                target,
                revision: Revision([0x01; 20]),
                version: VersionPin(33),
            },
            modules: &candidate_modules,
        },
        observer: 51,
        supersedes: None,
        checks: Checks {
            health: Finding::Met,
            owner_read: Finding::Met,
            non_owner_denied_without_data: Finding::Met,
            private_no_store: Finding::Met,
        },
    };
    let reverted = Receipt {
        release: Manifest {
            identity: Identity {
                target,
                revision: Revision([0x02; 20]),
                version: VersionPin(44),
            },
            modules: &known_good_modules,
        },
        observer: 52,
        supersedes: Some(VersionPin(33)),
        checks: Checks {
            health: Finding::Met,
            owner_read: Finding::Met,
            non_owner_denied_without_data: Finding::Met,
            private_no_store: Finding::Met,
        },
    };
    let owner_failure = Receipt {
        checks: Checks {
            owner_read: Finding::Failed,
            ..candidate.checks
        },
        ..candidate
    };
    let incomplete_denial = Receipt {
        checks: Checks {
            non_owner_denied_without_data: Finding::Unknown,
            ..candidate.checks
        },
        ..candidate
    };
    let wrong_previous = Receipt {
        supersedes: Some(VersionPin(34)),
        ..reverted
    };
    let wrong_version = Receipt {
        release: Manifest {
            identity: Identity {
                version: VersionPin(45),
                ..reverted.release.identity
            },
            ..reverted.release
        },
        ..reverted
    };
    let inspect_at = |candidate, rollback, now| {
        summary(inspect(
            plan,
            Pair {
                candidate,
                rollback,
            },
            now,
        ))
    };
    json!({
        "schema": "infra-release-postcheck-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "cases": {
            "candidate_without_reversion": inspect_at(observed(candidate, 950), Observation::Unknown, 1_000),
            "failed_candidate_reversion_matches": inspect_at(observed(owner_failure, 950), observed(reverted, 971), 1_000),
            "unknown_denial": inspect_at(observed(incomplete_denial, 950), Observation::Unknown, 1_000),
            "wrong_reversion_release": inspect_at(observed(candidate, 950), observed(wrong_version, 971), 1_000),
            "reversion_not_linked": inspect_at(observed(candidate, 950), observed(wrong_previous, 971), 1_000),
            "stale_candidate": inspect_at(observed(candidate, 901), observed(reverted, 1_210), 1_220)
        }
    })
}
