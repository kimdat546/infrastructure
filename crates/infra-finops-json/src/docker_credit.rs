//! Legacy credit-report schema backed by the Rust domain estimator, never live authority.
use infra_core::credit::{Alert, Debit, Input, Reject, assess};
use serde_json::{Value, json};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn integer(v: &Value) -> Option<u64> {
    let n = v.as_f64()?;
    (n.is_finite() && n >= 0.0 && n <= MAX_SAFE as f64 && n.fract() == 0.0)
        .then_some(n as u64)
}
fn reason(r: Reject) -> &'static str {
    match r {
        Reject::MissingOrStale => "evidence_missing_or_stale",
        Reject::InvalidLedger => "ledger_invalid",
        Reject::Overflow => "ledger_overflow",
    }
}
fn blocked(reason: &str) -> Value {
    json!({"status":"unknown","reason":reason,"remainingMicrousd":null,
        "estimatedAfterNextMicrousd":null,"alert":"block","canReserve":false,"liveAllowed":false})
}
fn rows<'a>(v: &'a Value, key: &str) -> Option<&'a [Value]> {
    match v.get(key) {
        None => Some(&[]),
        Some(v) => v.as_array().map(Vec::as_slice),
    }
}
fn debits(rows: &[Value]) -> Vec<Debit<'_>> {
    rows.iter()
        .map(|r| Debit {
            id: r["id"].as_str().unwrap_or(""),
            microusd: integer(&r["microusd"]).unwrap_or(u64::MAX),
        })
        .collect()
}

/// Bounded report projection. Unknown evidence or invalid inputs always block.
pub fn assess_credit_json(v: &Value) -> Value {
    let Some(now) = integer(&v["now"]) else {
        return blocked("evidence_missing_or_stale");
    };
    let input = Input {
        snapshot: integer(&v["snapshotMicrousd"]),
        observed_ms: integer(&v["observedAt"]),
        expires_ms: integer(&v["expiresAt"]),
        now_ms: now,
        eligible: v["eligible"] == true,
        account_matched: v["accountMatched"] == true,
        ledger_complete: v["ledgerComplete"] == true,
        inventory_complete: v["inventoryComplete"] == true,
        untracked_bound: integer(&v["untrackedUsageBoundMicrousd"]),
        charges: &[],
        reservations: &[],
    };
    // Preserve evidence-error precedence even if the ledger is malformed.
    if let Err(e) = assess(&input) {
        return blocked(reason(e));
    }
    let (Some(charges), Some(reservations)) = (rows(v, "charges"), rows(v, "reservations")) else {
        return blocked("ledger_invalid");
    };
    if charges.len().saturating_add(reservations.len()) > 10_000 {
        return blocked("ledger_invalid");
    }
    let charges = debits(charges);
    let reservations = debits(reservations);
    match assess(&Input {
        charges: &charges,
        reservations: &reservations,
        ..input
    }) {
        Err(e) => blocked(reason(e)),
        Ok(r) => {
            let alert = match r.alert {
                Alert::Normal => "normal",
                Alert::Warning => "warning",
                Alert::Critical => "critical",
                Alert::Block => "block",
            };
            json!({"status":"estimate","reason":null,"remainingMicrousd":r.remaining,
                "estimatedAfterNextMicrousd":r.after_next,"alert":alert,
                "canReserve":r.can_reserve,"liveAllowed":r.live_allowed()})
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_legacy_credit_report_parity() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/docker-credit-report-parity.json"
        ))
        .unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 27);
        for c in cases {
            let actual = assess_credit_json(&c["input"]);
            assert_eq!(actual, c["expected"], "{}", c["name"]);
            assert_eq!(actual["liveAllowed"], false);
        }
    }
    #[test]
    fn oversized_ledger_fails_closed() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/docker-credit-report-parity.json"
        ))
        .unwrap();
        let mut input = fixture["cases"][0]["input"].clone();
        input["charges"] = json!(vec![Value::Null; 10_001]);
        assert_eq!(assess_credit_json(&input), blocked("ledger_invalid"));
    }
}
