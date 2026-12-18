//! Hashes fixed inert byte strings only. No filesystem, environment or provider inputs.
use infra_core::release_evidence::{
    Environment, Identity, Manifest, ModuleDigest, ModuleRole, Outcome, Pair, Revision, Target,
    VersionPin, inspect,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const CANDIDATE_ID: Identity = Identity {
    target: Target {
        account_id: 11,
        service_id: 22,
        environment: Environment::SyntheticStaging,
    },
    revision: Revision([0x01; 20]),
    version: VersionPin(33),
};
const ROLLBACK_ID: Identity = Identity {
    target: CANDIDATE_ID.target,
    revision: Revision([0x02; 20]),
    version: VersionPin(44),
};

// This separate pin set is compiled in, never derived from the measured inputs.
const CANDIDATE_PINS: [ModuleDigest; 3] = [
    ModuleDigest {
        role: ModuleRole::Worker,
        sha256: [
            0x98, 0x92, 0x59, 0xf7, 0x51, 0x66, 0x1a, 0xbb, 0x09, 0x98, 0x40, 0x34, 0x92, 0x63,
            0xbc, 0x38, 0xb9, 0x73, 0x95, 0x72, 0x96, 0xfc, 0x7f, 0x29, 0x9e, 0xdb, 0xc8, 0xfc,
            0xa0, 0x97, 0x3a, 0x0a,
        ],
    },
    ModuleDigest {
        role: ModuleRole::Assets,
        sha256: [
            0x2f, 0x81, 0xdc, 0xc4, 0x80, 0x1c, 0x74, 0x4f, 0x9f, 0x42, 0xfd, 0x1d, 0x3b, 0x28,
            0x17, 0x27, 0xdb, 0xea, 0xec, 0xb6, 0xe8, 0x22, 0x97, 0x75, 0x16, 0x88, 0x0c, 0xa4,
            0x3f, 0x19, 0x66, 0xb6,
        ],
    },
    ModuleDigest {
        role: ModuleRole::ApiWasm,
        sha256: [
            0xad, 0xb1, 0xfb, 0x2d, 0xe8, 0x09, 0x90, 0x78, 0xcd, 0x80, 0x53, 0x63, 0x16, 0xe2,
            0x2e, 0xb9, 0x25, 0xda, 0x65, 0xc1, 0x38, 0xfa, 0xf9, 0x5b, 0xd7, 0x12, 0xc3, 0xfa,
            0xf6, 0xcf, 0xcd, 0x54,
        ],
    },
];
const ROLLBACK_PINS: [ModuleDigest; 3] = [
    ModuleDigest {
        role: ModuleRole::Worker,
        sha256: [
            0x7f, 0x93, 0xbe, 0xdd, 0x49, 0xd9, 0x7c, 0x56, 0x31, 0x36, 0x6f, 0x4f, 0x2a, 0x3a,
            0x15, 0x44, 0x2a, 0x9e, 0xd7, 0xa6, 0x79, 0x06, 0xa6, 0x8e, 0x33, 0xc5, 0x9f, 0x98,
            0x89, 0xc0, 0x83, 0x1a,
        ],
    },
    ModuleDigest {
        role: ModuleRole::Assets,
        sha256: [
            0x0d, 0x7d, 0x80, 0x9e, 0xc6, 0xb5, 0x7e, 0xd4, 0x0c, 0x16, 0xe3, 0x79, 0xaf, 0x48,
            0x9f, 0x6f, 0x32, 0x5e, 0xa0, 0xdd, 0xfe, 0xb7, 0xde, 0xa0, 0x1c, 0x67, 0xf0, 0xe1,
            0x29, 0xe8, 0x27, 0xa8,
        ],
    },
    ModuleDigest {
        role: ModuleRole::ApiWasm,
        sha256: [
            0xb9, 0x33, 0x5e, 0x5a, 0x7d, 0x66, 0x67, 0xa2, 0x10, 0x3f, 0xfc, 0x2f, 0x05, 0x23,
            0x0f, 0x14, 0x2e, 0xdc, 0x1c, 0xd1, 0x34, 0x24, 0x8e, 0xb9, 0xb0, 0xfe, 0xf6, 0xbe,
            0xd6, 0x77, 0x29, 0xa2,
        ],
    },
];

fn measure(role: ModuleRole, sample: &[u8]) -> ModuleDigest {
    ModuleDigest {
        role,
        sha256: Sha256::digest(sample).into(),
    }
}

fn summary(outcome: Outcome) -> Value {
    let (status, side, reason) = match outcome {
        Outcome::MatchesFixture => ("matches_fixture", None, None),
        Outcome::Blocked { side, reason } => ("blocked", Some(side.code()), Some(reason.code())),
    };
    json!({"status": status, "side": side, "reason": reason})
}

fn verify<'a>(
    expected: Pair<Manifest<'_>>,
    candidate: Manifest<'a>,
    rollback: Option<Manifest<'a>>,
) -> Value {
    summary(inspect(
        expected,
        Pair {
            candidate: Some(candidate),
            rollback,
        },
    ))
}

pub(crate) fn expected_pair() -> Pair<Manifest<'static>> {
    Pair {
        candidate: Manifest {
            identity: CANDIDATE_ID,
            modules: &CANDIDATE_PINS,
        },
        rollback: Manifest {
            identity: ROLLBACK_ID,
            modules: &ROLLBACK_PINS,
        },
    }
}

pub(crate) fn measured_modules() -> ([ModuleDigest; 3], [ModuleDigest; 3]) {
    (
        [
            measure(ModuleRole::Worker, b"fixture-candidate-worker-v1"),
            measure(ModuleRole::Assets, b"fixture-candidate-assets-v1"),
            measure(ModuleRole::ApiWasm, b"fixture-candidate-api-v1"),
        ],
        [
            measure(ModuleRole::Worker, b"fixture-rollback-worker-v1"),
            measure(ModuleRole::Assets, b"fixture-rollback-assets-v1"),
            measure(ModuleRole::ApiWasm, b"fixture-rollback-api-v1"),
        ],
    )
}

pub fn report() -> Value {
    // Separate fixture observations. Byte strings are not runnable modules.
    let measured_target = Target {
        account_id: 11,
        service_id: 22,
        environment: Environment::SyntheticStaging,
    };
    let (candidate, rollback) = measured_modules();
    let expected = expected_pair();
    let observed_candidate = Manifest {
        identity: Identity {
            target: measured_target,
            revision: Revision([0x01; 20]),
            version: VersionPin(33),
        },
        modules: &candidate,
    };
    let observed_rollback = Manifest {
        identity: Identity {
            target: measured_target,
            revision: Revision([0x02; 20]),
            version: VersionPin(44),
        },
        modules: &rollback,
    };
    let mut changed_candidate = candidate;
    changed_candidate[0] = measure(ModuleRole::Worker, b"changed-fixture-candidate-worker");
    let mut changed_rollback = rollback;
    changed_rollback[2] = measure(ModuleRole::ApiWasm, b"changed-fixture-rollback-api");
    let duplicate_role = [candidate[0], candidate[0], candidate[2]];
    let wrong_target = Identity {
        target: Target {
            service_id: 23,
            ..measured_target
        },
        ..observed_rollback.identity
    };
    json!({
        "schema": "infra-release-evidence-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "cases": {
            "matched_pair": verify(expected, observed_candidate, Some(observed_rollback)),
            "changed_candidate_bytes": verify(
                expected,
                Manifest { modules: &changed_candidate, ..observed_candidate },
                Some(observed_rollback)
            ),
            "changed_rollback_bytes": verify(
                expected,
                observed_candidate,
                Some(Manifest { modules: &changed_rollback, ..observed_rollback })
            ),
            "duplicate_role": verify(
                expected,
                Manifest { modules: &duplicate_role, ..observed_candidate },
                Some(observed_rollback)
            ),
            "wrong_rollback_target": verify(
                expected,
                observed_candidate,
                Some(Manifest { identity: wrong_target, ..observed_rollback })
            ),
            "missing_rollback": verify(expected, observed_candidate, None)
        }
    })
}
