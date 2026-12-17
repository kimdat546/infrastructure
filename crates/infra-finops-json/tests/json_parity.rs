use infra_core::finops::ProviderStatus;
use infra_finops_json::*;
use serde_json::{Value, json};

fn response(http: Option<u16>, body: &[u8]) -> Response<'_> {
    Response { http, body }
}

#[test]
fn json_reference_projections() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/migration/finops-parity.json"
    ))
    .unwrap();
    fn eq(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| eq(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|b| eq(v, b)))
            }
            _ => a == b,
        }
    }
    let mut counts = [0; 3];
    for case in fixture["cases"].as_array().unwrap() {
        let input = &case["input"];
        let expected = case["expected"].as_object().unwrap();
        let mut actual = match case["provider"].as_str().unwrap() {
            "github" => {
                counts[0] += 1;
                github_usage_json(
                    input["status"].as_u64().map(|n| n as u16),
                    2026,
                    12,
                    json!({"usageItems":input["rows"]}).to_string().as_bytes(),
                    input["link"].as_str(),
                    "fixture-secret",
                )
            }
            "cloudflare" => {
                counts[1] += 1;
                cloudflare_json(
                    1797292800,
                    1797465600,
                    response(
                        input["status"].as_u64().map(|n| n as u16),
                        json!({"success":true,"result":input["result"]})
                            .to_string()
                            .as_bytes(),
                    ),
                    response(Some(200), br#"{"success":true,"result":[{"currency":"USD","price":0}],"result_info":{"total_count":1}}"#),
                    response(Some(200), br#"{"success":true,"result":[]}"#),
                    response(Some(200), br#"{"success":true,"result":{}}"#),
                )
            }
            "combined" => {
                counts[2] += 1;
                let status = match input["scenario"].as_str().unwrap() {
                    "both_available" => ProviderStatus::Available,
                    "one_unavailable" => ProviderStatus::Unavailable,
                    "not_configured" => ProviderStatus::NotConfigured,
                    _ => panic!("scenario"),
                };
                combined_json(status, ProviderStatus::Available)
            }
            _ => panic!("provider"),
        };
        if let Some(days) = actual["days"].as_array_mut() {
            for day in days {
                day.as_object_mut().unwrap().retain(|k, _| {
                    ["ts", "workersRequests", "workersKVReads"].contains(&k.as_str())
                });
            }
        }
        for (k, v) in expected {
            assert!(
                eq(&actual[k], v),
                "{}: {k}: {} != {}",
                case["name"],
                actual[k],
                v
            );
        }
    }
    assert_eq!(counts, [6, 7, 3]);
}

#[test]
fn rejects_malformed_and_oversize_without_echoing_input() {
    for body in [b"{secret".as_slice(), b"[]", b"{\"usageItems\":[null]}"] {
        let r = github_usage_json(Some(200), 2026, 12, body, None, "secret");
        assert_eq!(r["endpoint_status"], "unavailable");
        assert!(!r.to_string().contains("secret"));
    }
    let body = vec![b' '; 1024 * 1024 + 1];
    assert_eq!(
        github_usage_json(Some(200), 2026, 12, &body, None, "")["endpoint_status"],
        "unavailable"
    );
}

#[test]
fn redacts_and_groups() {
    let row = json!({"date":"2026-12-15","product":"secret-actions","sku":"linux","unitType":"minutes","quantity":1,"grossAmount":0.02,"discountAmount":0.02,"netAmount":0});
    let body = json!({"usageItems":[row.clone(),row]}).to_string();
    let r = github_usage_json(Some(200), 2026, 12, body.as_bytes(), None, "secret");
    assert!(!r.to_string().contains("secret"));
    assert_eq!(r["groups"][0]["product"], "[redacted]-actions");
    assert_eq!(r["groups"][0]["rows"], 2);
    assert_eq!(r["groups"][0]["quantity"].as_f64(), Some(2.0));
    assert_eq!(r["quota"], false);
}

#[test]
fn rejects_failed_envelope_and_missing_subscription() {
    let usage = response(Some(200), br#"{"success":false,"result":[]}"#);
    let missing = response(Some(403), b"{}");
    let r = cloudflare_json(0, 86400, usage, missing, missing, missing);
    assert_eq!(r["endpoint_status"], "unavailable");
    assert_eq!(r["status"], "partial");
    assert!(r["returned_subscription_sum_usd"].is_null());
    assert_eq!(r["quota"], false);
}
