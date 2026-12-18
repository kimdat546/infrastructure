use infra_finops_json::Response;
use infra_finops_json::adapter::{self, Date, DiagnosticHeaders, Error, Reply, Request, Transport};
use infra_finops_json::wire::{self, CloudflareContext, GitHubContext, WireReply};
use serde_json::{Value, json};
use std::collections::VecDeque;

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|b| same(v, b)))
        }
        _ => a == b,
    }
}

// The independent v1 oracle is frozen. Compare *every* original field;
// only the separately tested, additive monthly evidence field is new.
fn matches_legacy(actual: &Value, case: &Value) -> bool {
    let mut v = actual.clone();
    if case["provider"] == "github" {
        assert!(
            v.as_object_mut()
                .unwrap()
                .remove("verified_monthly_summary")
                .is_some()
        );
    }
    same(&v, &case["expected"])
}

fn reply<'a>(r: &'a Value, body: &'a [u8]) -> WireReply<'a> {
    let headers = &r["headers"];
    WireReply {
        response: Response {
            http: r["status"].as_u64().map(|n| n as u16),
            body,
        },
        link: headers["link"].as_str(),
        rate_limit_zero: headers["x-ratelimit-remaining"] == "0",
        accepted_plan_read: headers["x-accepted-github-permissions"] == "plan=read",
        retry_after_present: !headers["retry-after"].is_null(),
    }
}

struct Mock {
    replies: VecDeque<Result<Reply, Error>>,
    calls: usize,
}

impl Transport for Mock {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
        assert_eq!(request.bearer(), "fixture-secret");
        self.calls += 1;
        self.replies.pop_front().expect("unexpected request")
    }
}

fn owned_reply(r: &WireReply<'_>) -> Result<Reply, Error> {
    Ok(Reply {
        status: r.response.http.ok_or(Error::Network)?,
        body: r.response.body.to_vec(),
        link: r.link.map(str::to_owned),
        diagnostics: DiagnosticHeaders {
            rate_limit_zero: r.rate_limit_zero,
            accepted_plan_read: r.accepted_plan_read,
            retry_after_present: r.retry_after_present,
        },
    })
}

#[test]
fn full_wire_reports_match_independent_oracle() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/migration/finops-wire-parity.json"
    ))
    .unwrap();
    let now = fixture["now"].as_str().unwrap();
    let g = GitHubContext {
        username: "fixture-user",
        secret: "fixture-secret",
        year: 2026,
        month: 12,
        collected_at: now,
    };
    let c = CloudflareContext {
        secret: "fixture-secret",
        since: Date::new(2026, 12, 15).unwrap(),
        until: Date::new(2026, 12, 17).unwrap(),
        collected_at: now,
    };
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 24);
    for case in cases {
        let rs = case["replies"].as_array().unwrap();
        let bodies: Vec<_> = rs
            .iter()
            .map(|r| {
                if r["failure"] == "json" {
                    b"{".to_vec()
                } else {
                    r["body"].to_string().into_bytes()
                }
            })
            .collect();
        let replies: Vec<_> = rs.iter().zip(&bodies).map(|(r, b)| reply(r, b)).collect();
        let mut transport = Mock {
            replies: replies.iter().map(owned_reply).collect(),
            calls: 0,
        };
        let today = Date::new(2026, 12, 17).unwrap();
        let collected = if case["provider"] == "github" {
            adapter::collect_github(&mut transport, &g, today).unwrap()
        } else {
            adapter::collect_cloudflare(&mut transport, &"0".repeat(32), &c, today).unwrap()
        };
        assert_eq!(transport.calls, rs.len());
        assert!(transport.replies.is_empty());
        assert!(
            matches_legacy(&collected, case),
            "adapter {}",
            case["name"]
        );
        let result = if case["provider"] == "github" {
            wire::github(&g, replies[0], replies[1])
        } else {
            wire::cloudflare(
                &c,
                replies.try_into().unwrap_or_else(|_| panic!("reply count")),
            )
        };
        assert!(!result.to_string().contains("fixture-secret"));
        assert!(
            matches_legacy(&result, case),
            "{} {} actual={} expected={}",
            case["provider"],
            case["name"],
            result,
            case["expected"]
        );
    }
    let cases = fixture["combined"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let g = Some(if name == "one_unavailable" {
            Err(Error::Network)
        } else {
            Ok(json!({"provider":"github","status":"available"}))
        });
        let c = if name == "not_configured" {
            None
        } else {
            Some(Ok(
                json!({"provider":if name=="incorrect_identity" {"github"} else {"cloudflare"},"status":"available"}),
            ))
        };
        let result = wire::combined(now, g, c);
        assert!(same(&result, &case["expected"]), "{name}");
    }
}
