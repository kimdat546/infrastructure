//! Fixed synthetic evidence only; no host, account, file or clock input.
use infra_core::placement_evidence::*;
use infra_core::{MicroUsd, Observation};
use serde_json::{Value, json};

fn gate(value: Gate) -> Value {
    match value {
        Ok(()) => json!({"status":"complete", "reason":null}),
        Err(reason) => json!({"status":"hold", "reason":reason.code()}),
    }
}

fn summary(report: Report) -> Value {
    json!({
        "status": if report.evidence_complete() { "fixture_evidence_complete" } else { "hold" },
        "capacity": gate(report.capacity),
        "cost": gate(report.cost),
        "protection": gate(report.protection),
        "recovery": gate(report.recovery)
    })
}

const NOW: u64 = 1_000;
const SCOPE: Scope = Scope {
    proposal: 1,
    target: 2,
};
const PLAN: Plan = Plan {
    scope: SCOPE,
    demand: Resources {
        memory_mib: 24,
        disk_mib: 30,
    },
    reserve: Resources {
        memory_mib: 4,
        disk_mib: 5,
    },
    duration_seconds: 30,
    restore_limits: Some(RestoreBounds {
        elapsed_seconds: 60,
        data_loss_seconds: 10,
    }),
};

const fn observed<T>(data: T) -> Observation<Scoped<T>> {
    Observation::Observed {
        value: Scoped {
            scope: Scope {
                proposal: 1,
                target: 2,
            },
            data,
        },
        observed_at_unix_seconds: NOW,
    }
}

pub fn report() -> Value {
    let cost = Cost {
        incremental_cash_upper: Some(MicroUsd::new(0)),
        credits: Credits::Eligible {
            required: MicroUsd::new(5),
            remaining: MicroUsd::new(7),
        },
        covered_through: 1_030,
    };
    let recovery = Recovery {
        rollback_reviewed: true,
        backup_evidence: true,
        restore_drill: Some(RestoreBounds {
            elapsed_seconds: 50,
            data_loss_seconds: 0,
        }),
    };
    let evidence = Evidence {
        capacity: observed(Resources {
            memory_mib: 28,
            disk_mib: 35,
        }),
        cost: observed(cost),
        protection: observed(ProtectedServices {
            dify: Protection::Unaffected,
            adguard: Protection::Unaffected,
        }),
        recovery: observed(recovery),
    };
    let missing = Evidence {
        capacity: Observation::Unknown,
        cost: observed(Cost {
            incremental_cash_upper: None,
            ..cost
        }),
        ..evidence
    };
    let constrained = Evidence {
        capacity: observed(Resources {
            memory_mib: 27,
            disk_mib: 35,
        }),
        cost: observed(Cost {
            credits: Credits::Eligible {
                required: MicroUsd::new(5),
                remaining: MicroUsd::new(4),
            },
            ..cost
        }),
        ..evidence
    };
    let unresolved_recovery = Evidence {
        protection: observed(ProtectedServices {
            dify: Protection::Unaffected,
            adguard: Protection::ImpactOrUnknown,
        }),
        recovery: observed(Recovery {
            restore_drill: None,
            ..recovery
        }),
        ..evidence
    };
    json!({
        "schema": "infra-placement-evidence-fixture-v1",
        "source": "synthetic_fixture",
        "execution": "disabled",
        "cases": {
            "scoped_fixture": summary(assess(PLAN, evidence, NOW)),
            "missing_evidence": summary(assess(PLAN, missing, NOW)),
            "insufficient_headroom": summary(assess(PLAN, constrained, NOW)),
            "unresolved_safety": summary(assess(PLAN, unresolved_recovery, NOW))
        }
    })
}
