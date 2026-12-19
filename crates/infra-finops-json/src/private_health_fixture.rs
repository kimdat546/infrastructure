//! Fixed synthetic capacity and health examples; no input adapters or collection.
use infra_core::Observation;
use infra_core::private_health::{
    ByteCounts, Capacity, Expected, Inputs, MAX_AGE_SECONDS, Reading, Report, Sample, Scope,
    ServiceHealth, State, project,
};
use serde_json::{Value, json};

const NOW: u64 = 1_000;
const EXPECTED: Expected = Expected {
    capacity: Scope {
        source_id: 1,
        subject_id: 11,
    },
    dify: Scope {
        source_id: 2,
        subject_id: 12,
    },
    adguard: Scope {
        source_id: 3,
        subject_id: 13,
    },
};
const CAPACITY: Capacity = Capacity {
    cpu_bp: Some(0),
    memory_bytes: Some(ByteCounts {
        total: 8_589_934_592,
        available: 0,
    }),
    root_bytes: None,
};

fn observation<T>(scope: Scope, reading: Reading<T>, at: u64) -> Observation<Sample<T>> {
    Observation::Observed {
        value: Sample { scope, reading },
        observed_at_unix_seconds: at,
    }
}

fn service(state: State<ServiceHealth>) -> Value {
    let (status, reason) = match state {
        State::Observed(ServiceHealth::Healthy) => ("healthy", None),
        State::Observed(ServiceHealth::Unhealthy) => ("unhealthy", None),
        State::Unavailable => ("unavailable", None),
        State::Unknown(gap) => ("unknown", Some(gap.code())),
    };
    json!({"status": status, "reason": reason})
}

fn capacity(state: State<Capacity>) -> Value {
    let (status, reason, measurements) = match state {
        State::Observed(value) => {
            let pair = |bytes: ByteCounts| [bytes.total, bytes.available];
            let measured = json!({
                "cpu_bp": value.cpu_bp,
                "memory_bytes": value.memory_bytes.map(pair),
                "root_bytes": value.root_bytes.map(pair)
            });
            ("observed", None, Some(measured))
        }
        State::Unavailable => ("unavailable", None, None),
        State::Unknown(gap) => ("unknown", Some(gap.code()), None),
    };
    json!({"status": status, "reason": reason, "measurements": measurements})
}

fn summary(report: Report) -> Value {
    json!({
        "capacity": capacity(report.capacity),
        "dify": service(report.dify),
        "adguard": service(report.adguard)
    })
}

pub fn report() -> Value {
    // Input and expected scopes are separate literals. Nothing in a report
    // serves as proof of identity, available workload headroom or connectivity.
    let capacity_scope = Scope {
        source_id: 1,
        subject_id: 11,
    };
    let dify_scope = Scope {
        source_id: 2,
        subject_id: 12,
    };
    let adguard_scope = Scope {
        source_id: 3,
        subject_id: 13,
    };
    let dify_healthy = observation(dify_scope, Reading::Value(ServiceHealth::Healthy), NOW);
    let adguard_healthy = observation(adguard_scope, Reading::Value(ServiceHealth::Healthy), NOW);
    let explicit_service_health = project(
        EXPECTED,
        Inputs {
            capacity: &[observation(capacity_scope, Reading::Value(CAPACITY), NOW)],
            dify: &[dify_healthy],
            adguard: &[adguard_healthy],
        },
        NOW,
    );
    let reported_problem = project(
        EXPECTED,
        Inputs {
            capacity: &[observation(capacity_scope, Reading::Unavailable, NOW)],
            dify: &[observation(
                dify_scope,
                Reading::Value(ServiceHealth::Unhealthy),
                NOW,
            )],
            adguard: &[observation(adguard_scope, Reading::Unavailable, NOW)],
        },
        NOW,
    );
    let insufficient_evidence = project(
        EXPECTED,
        Inputs {
            capacity: &[],
            dify: &[observation(
                dify_scope,
                Reading::Value(ServiceHealth::Healthy),
                NOW - MAX_AGE_SECONDS - 1,
            )],
            adguard: &[observation(
                dify_scope,
                Reading::Value(ServiceHealth::Healthy),
                NOW,
            )],
        },
        NOW,
    );
    let invalid_or_ambiguous = project(
        EXPECTED,
        Inputs {
            capacity: &[observation(
                capacity_scope,
                Reading::Value(Capacity {
                    cpu_bp: Some(10_001),
                    ..CAPACITY
                }),
                NOW,
            )],
            dify: &[dify_healthy, dify_healthy],
            adguard: &[observation(adguard_scope, Reading::Malformed, NOW)],
        },
        NOW,
    );

    json!({
        "schema": "infra-private-health-fixture-v1",
        "source": "synthetic_fixture",
        "cases": {
            "explicit_service_health": summary(explicit_service_health),
            "reported_problem": summary(reported_problem),
            "insufficient_evidence": summary(insufficient_evidence),
            "invalid_or_ambiguous": summary(invalid_or_ambiguous)
        }
    })
}
