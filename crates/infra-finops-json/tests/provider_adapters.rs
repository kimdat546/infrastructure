use infra_finops_json::adapter::*;
use std::collections::VecDeque;

struct Mock {
    replies: VecDeque<Result<Reply, Error>>,
    seen: Vec<(Route, String)>,
}

impl Transport for Mock {
    fn get(&mut self, r: &Request<'_>) -> Result<Reply, Error> {
        assert_eq!(r.bearer(), "fixture-token");
        self.seen.push((r.route(), r.url().to_owned()));
        self.replies.pop_front().expect("unexpected request")
    }
}

fn reply(status: u16, body: &str) -> Result<Reply, Error> {
    Ok(Reply {
        status,
        body: body.as_bytes().to_vec(),
        link: None,
        diagnostics: Default::default(),
    })
}

fn mock(replies: Vec<Result<Reply, Error>>) -> Mock {
    Mock {
        replies: replies.into(),
        seen: vec![],
    }
}

fn date(d: u8) -> Date {
    Date::new(2026, 12, d).unwrap()
}

#[test]
fn github_fixed_routes_and_no_double_count() {
    let primary = r#"{"usageItems":[{"date":"2026-12-15","product":"actions","sku":"linux","unitType":"minutes","quantity":2,"grossAmount":0.02,"discountAmount":0.02,"netAmount":0}]}"#;
    let summary = r#"{"user":"fixture-user","timePeriod":{"year":2026,"month":12},"usageItems":[{"product":"actions","sku":"linux","unitType":"minutes","grossQuantity":10,"grossAmount":1,"discountAmount":0,"netAmount":1}]}"#;
    let mut m = mock(vec![reply(200, primary), reply(200, summary)]);
    let r = github(&mut m, "fixture-user", "fixture-token", 2026, 12, date(17)).unwrap();
    assert_eq!(m.seen.len(), 2);
    assert_eq!(
        m.seen[0],
        (
            Route::GithubUsage,
            "https://api.github.com/users/fixture-user/settings/billing/usage?year=2026&month=12"
                .into()
        )
    );
    assert_eq!(m.seen[1].0, Route::GithubSummary);
    assert_eq!(r["totals"]["net_amount"].as_f64(), Some(0.0));
    assert_eq!(
        r["summary_preview"]["totals"]["net_amount"].as_f64(),
        Some(1.0)
    );
    assert_eq!(r["quota"], false);
}

#[test]
fn config_and_transport_fail_closed() {
    let mut m = mock(vec![]);
    assert!(matches!(
        github(&mut m, "evil/path", "fixture-token", 2026, 12, date(17)),
        Err(Error::InvalidConfig)
    ));
    assert!(matches!(
        github(&mut m, "fixture-user", "bad\nheader", 2026, 12, date(17)),
        Err(Error::InvalidConfig)
    ));
    assert!(m.seen.is_empty());
    let mut m = mock(vec![reply(302, "ignored"), Err(Error::Timeout)]);
    let r = github(&mut m, "fixture-user", "fixture-token", 2026, 12, date(17)).unwrap();
    assert_eq!(m.seen.len(), 2);
    assert_eq!(r["status"], "partial");
    assert_eq!(r["transport"]["usage"]["transport_error"], "redirect");
    assert_eq!(r["transport"]["summary"]["transport_error"], "timeout");
    assert!(r["totals"].is_null());
}

#[test]
fn cloudflare_fixed_window_and_safe_details() {
    let mut m = mock(vec![
        reply(
            200,
            r#"{"success":true,"result":[{"currency":"USD","price":0,"rate_plan":{"id":"free"}}]}"#,
        ),
        reply(
            200,
            r#"{"success":true,"result":[{"ts":1797292800,"workersRequests":0}]}"#,
        ),
        reply(
            200,
            r#"{"success":true,"result":[{"currency":"USD","amount":2,"type":"fixture-token"}]}"#,
        ),
        reply(
            200,
            r#"{"success":true,"result":{"currency":"USD","confirmed_balance_cents":0,"eligible":true}}"#,
        ),
    ]);
    let r = cloudflare(
        &mut m,
        &"0".repeat(32),
        "fixture-token",
        date(15),
        date(16),
        date(17),
    )
    .unwrap();
    assert_eq!(m.seen.len(), 4);
    assert!(
        m.seen[1]
            .1
            .ends_with("since=2026-12-15T00%3A00%3A00Z&until=2026-12-15T23%3A59%3A59.000Z")
    );
    assert_eq!(r["status"], "available");
    assert_eq!(r["details"]["history"]["items"][0]["type"], "[redacted]");
    assert_eq!(
        r["details"]["credits"]["data"]["confirmed_balance_cents"].as_f64(),
        Some(0.0)
    );
    assert!(r["invoice"].is_null());
    assert_eq!(r["quota"], false);
    assert!(!r.to_string().contains("fixture-token"));
}

#[test]
fn oversize_and_wrong_summary_account() {
    let mut m = mock(vec![
        reply(200, &" ".repeat(1024 * 1024 + 1)),
        reply(200, r#"{"user":"other","usageItems":[]}"#),
    ]);
    let r = github(&mut m, "fixture-user", "fixture-token", 2026, 12, date(17)).unwrap();
    assert_eq!(r["transport"]["usage"]["transport_error"], "oversize");
    assert_eq!(r["summary_preview"]["endpoint_status"], "unavailable");
    assert_eq!(r["quota"], false);
}

const MONTHLY_FIXTURE: &str =
    include_str!("../../../fixtures/finops/github-monthly-synthetic.json");
const DETAIL: &str = r#"{"usageItems":[{"date":"2024-04-01","product":"Actions","sku":"detail-only","unitType":"minutes","quantity":11,"grossAmount":1.75,"discountAmount":0.25,"netAmount":1.5}]}"#;

fn monthly_collect(
    detail: Result<Reply, Error>,
    summary: Result<Reply, Error>,
) -> serde_json::Value {
    let mut t = mock(vec![detail, summary]);
    let c = infra_finops_json::wire::GitHubContext {
        username: "fixture-user",
        secret: "fixture-token",
        year: 2024,
        month: 4,
        collected_at: "2024-04-16T10:20:30.000Z",
    };
    let r = collect_github(&mut t, &c, Date::new(2024, 4, 16).unwrap()).unwrap();
    assert_eq!(t.seen.len(), 2);
    assert_eq!(t.seen[0].0, Route::GithubUsage);
    assert_eq!(t.seen[1].0, Route::GithubSummary);
    assert!(!r.to_string().contains("fixture-token"));
    r
}

#[test]
fn summary_only_distinguishes_denied_detail_zero_and_small_measurements() {
    let r = monthly_collect(reply(403, "{}"), reply(200, MONTHLY_FIXTURE));
    let m = &r["verified_monthly_summary"];
    assert_eq!(m["source"], "github_usage_summary");
    assert_eq!(m["scope"], "personal_account");
    assert_eq!(m["account"], "fixture-user");
    assert_eq!(m["period"], "2024-04");
    assert_eq!(m["collected_at"], "2024-04-16T10:20:30.000Z");
    assert!(m["currency"].is_null());
    assert_eq!(m["gross_amount"].as_f64(), Some(0.320000000375));
    assert_eq!(m["discount_amount"].as_f64(), Some(0.320000000125));
    assert_eq!(m["net_amount"].as_f64(), Some(0.00000000025));
    let groups = m["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["quantity"].as_f64(), Some(8.0));
    assert_eq!(groups[0]["unit_type"], "minutes");
    assert_eq!(groups[0]["net_amount"].as_f64(), Some(0.0));
    assert_eq!(groups[1]["quantity"].as_f64(), Some(1.125));
    assert_eq!(groups[1]["unit_type"], "gigabyte-hours");
    assert!(m.get("quantity").is_none());
    assert_eq!(r["status"], "partial");
    assert_eq!(r["endpoints"]["usage"]["status"], "denied");
    assert!(r["reported_metered_totals"].is_null());
    assert!(r["actual_invoice_total_usd"].is_null());
    assert_eq!(r["quota_baseline_complete"], false);
    assert_eq!(
        *m,
        infra_finops_json::dashboard::github_monthly_fixture().unwrap()
    );
}

#[test]
fn both_sources_are_not_added_and_denial_never_inferred_from_detail() {
    let r = monthly_collect(reply(200, DETAIL), reply(200, MONTHLY_FIXTURE));
    assert_eq!(r["status"], "available");
    assert_eq!(
        r["reported_metered_totals"]["net_amount"].as_f64(),
        Some(1.5)
    );
    assert_eq!(
        r["verified_monthly_summary"]["net_amount"].as_f64(),
        Some(0.00000000025)
    );
    for status in [401, 403, 429, 500] {
        let r = monthly_collect(reply(200, DETAIL), reply(status, MONTHLY_FIXTURE));
        assert!(r["verified_monthly_summary"].is_null());
        assert_eq!(
            r["reported_metered_totals"]["net_amount"].as_f64(),
            Some(1.5)
        );
    }
}

#[test]
fn summary_requires_positive_scope_evidence_and_complete_rows() {
    use serde_json::{Value, json};
    let base: Value = serde_json::from_str(MONTHLY_FIXTURE).unwrap();
    for (path, bad) in [
        ("/user", Value::Null),
        ("/user", json!("wrong-example")),
        ("/timePeriod", Value::Null),
        ("/timePeriod", json!({"year":2024})),
        ("/timePeriod/year", json!(2025)),
        ("/timePeriod/month", json!(5)),
        ("/timePeriod", json!({"year":2024,"month":4,"day":1})),
        ("/usageItems", json!([])),
        ("/usageItems/0/product", json!(" ")),
        ("/usageItems/0/sku", Value::Null),
        ("/usageItems/0/sku", json!(" leading-example")),
        ("/usageItems/0/sku", json!("hidden\u{202e}example")),
        ("/usageItems/0/sku", json!("🍃".repeat(101))),
        ("/usageItems/0/unitType", Value::Null),
        ("/usageItems/0/grossQuantity", json!(-1)),
        ("/usageItems/0/grossAmount", json!("0")),
        ("/usageItems/0/grossAmount", Value::Null),
        ("/usageItems/0/discountAmount", json!(false)),
        ("/usageItems/0/netAmount", Value::Null),
        ("/usageItems/0/netAmount", json!(4)),
    ] {
        let mut body = base.clone();
        *body.pointer_mut(path).unwrap() = bad;
        let r = monthly_collect(reply(403, "{}"), reply(200, &body.to_string()));
        assert!(r["verified_monthly_summary"].is_null(), "{path}");
    }
    for name in ["user", "timePeriod"] {
        let mut body = base.clone();
        body.as_object_mut().unwrap().remove(name);
        let r = monthly_collect(reply(403, "{}"), reply(200, &body.to_string()));
        assert!(r["verified_monthly_summary"].is_null(), "{name}");
        assert_eq!(r["endpoints"]["summary"]["status"], "ok", "{name}");
        assert_eq!(
            r["endpoints"]["summary"]["data"]["coverage_status"], "reported_rows_valid",
            "{name}"
        );
    }
    let mut body = base;
    body["usageItems"][0]
        .as_object_mut()
        .unwrap()
        .remove("netAmount");
    assert!(monthly_collect(reply(403, "{}"), reply(200, &body.to_string()))["verified_monthly_summary"].is_null());
    for rel in ["next", "previous", "last"] {
        let mut p = reply(200, MONTHLY_FIXTURE).unwrap();
        p.link = Some(format!(
            r#"<https://example.invalid/not-followed>; rel="{rel}""#
        ));
        let r = monthly_collect(reply(403, "{}"), Ok(p));
        assert!(r["verified_monthly_summary"].is_null(), "{rel}");
    }
}

#[test]
fn monthly_groups_exact_decimals_and_trusts_reported_net_not_subtraction() {
    use serde_json::{Value, json};
    let mut b: Value = serde_json::from_str(MONTHLY_FIXTURE).unwrap();
    let mut small = b["usageItems"][1].clone();
    small["netAmount"] = json!(0.000000000249);
    small["repositoryName"] = json!("omit-me-synthetic-marker");
    b["usageItems"] = json!([small.clone(), small]);
    let m =
        &monthly_collect(reply(403, "{}"), reply(200, &b.to_string()))["verified_monthly_summary"];
    assert_eq!(m["groups"].as_array().unwrap().len(), 1);
    assert_eq!(m["groups"][0]["quantity"].as_f64(), Some(2.25));
    assert_eq!(m["net_amount"].as_f64(), Some(0.000000000498));
    assert_eq!(m["gross_amount"].as_f64(), Some(0.00000000075));
    assert!(!m.to_string().contains("omit-me-synthetic-marker"));
}

#[test]
fn grouped_provider_net_is_not_rederived_from_gross_minus_discount() {
    use serde_json::{Value, json};
    let mut b: Value = serde_json::from_str(MONTHLY_FIXTURE).unwrap();
    let mut row = b["usageItems"][0].clone();
    row["grossAmount"] = json!(1);
    row["discountAmount"] = json!(1);
    row["netAmount"] = json!(0.000009);
    b["usageItems"] = json!([row.clone(), row]);
    let r = monthly_collect(reply(403, "{}"), reply(200, &b.to_string()));
    let view = &r["verified_monthly_summary"];
    assert_eq!(view["groups"][0]["gross_amount"].as_f64(), Some(2.0));
    assert_eq!(view["groups"][0]["discount_amount"].as_f64(), Some(2.0));
    assert_eq!(view["groups"][0]["net_amount"].as_f64(), Some(0.000018));
}

#[test]
fn duplicate_scope_and_amount_fields_cannot_prove_monthly_evidence() {
    for (key, ambiguous) in [
        (
            r#""user": "fixture-user""#,
            r#""user": "somewhere-else", "user": "fixture-user""#,
        ),
        (r#""month": 4"#, r#""month": 3, "month": 4"#),
        (r#""netAmount": 0"#, r#""netAmount": 5, "netAmount": 0"#),
    ] {
        let body = MONTHLY_FIXTURE.replacen(key, ambiguous, 1);
        assert_ne!(body, MONTHLY_FIXTURE);
        let r = monthly_collect(reply(403, "{}"), reply(200, &body));
        assert!(r["verified_monthly_summary"].is_null(), "{key}");
    }
}

#[test]
fn overprecision_and_unsupported_dimensions_do_not_turn_into_zero() {
    for number in ["1e-30", "1e-400", "9007199254740992", "-0.2"] {
        let s = MONTHLY_FIXTURE.replace("0.000000000125", number);
        assert!(
            monthly_collect(reply(403, "{}"), reply(200, &s))["verified_monthly_summary"].is_null(),
            "{number}"
        );
    }
    let s = MONTHLY_FIXTURE.replace("example-runner", "private-fixture-token-not-a-label");
    assert!(
        monthly_collect(reply(403, "{}"), reply(200, &s))["verified_monthly_summary"].is_null()
    );
}

#[test]
fn exact_fixture_cli_prints_only_monthly_evidence_without_credentials() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_infra"))
        .args(["finops", "github", "--fixture"])
        .env_clear()
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        infra_finops_json::dashboard::github_monthly_fixture().unwrap()
    );
    assert_eq!(v.as_object().unwrap().len(), 12);
    assert_eq!(v["amounts_reconcile"], true);
    assert!(!v.to_string().contains("fixture-token"));
}

fn summary_check_with(response: Result<Reply, Error>) -> serde_json::Value {
    let mut t = mock(vec![response]);
    let c = infra_finops_json::wire::GitHubContext {
        username: "fixture-user",
        secret: "fixture-token",
        year: 2024,
        month: 4,
        collected_at: "2024-04-16T10:20:30.000Z",
    };
    let r = check_github_summary_once(&mut t, &c, Date::new(2024, 4, 16).unwrap()).unwrap();
    assert_eq!(
        t.seen,
        [(
            Route::GithubSummary,
            "https://api.github.com/users/fixture-user/settings/billing/usage/summary?year=2024&month=4"
                .to_owned()
        )]
    );
    assert!(t.replies.is_empty());
    r
}

#[test]
fn one_summary_request_returns_only_sanitized_verified_metadata() {
    use serde_json::{Value, json};
    let mut data: Value = serde_json::from_str(MONTHLY_FIXTURE).unwrap();
    let mut group = data["usageItems"][0].clone();
    group["unitType"] = json!("fixture-other-unit");
    data["usageItems"].as_array_mut().unwrap().push(group);
    let checked = summary_check_with(reply(200, &data.to_string()));
    assert_eq!(
        checked,
        json!({"status":"ok","scope":"personal_account","month":"2024-04","sku_count":2,"zero_net_present":true})
    );
    let tiny_group = data["usageItems"][1].clone();
    data["usageItems"] = json!([tiny_group]);
    let tiny = summary_check_with(reply(200, &data.to_string()));
    assert_eq!(tiny["status"], "ok");
    assert_eq!(tiny["sku_count"], 1);
    assert_eq!(tiny["zero_net_present"], false);
}

#[test]
fn one_summary_request_denies_or_withholds_unverified_evidence_without_retry() {
    use serde_json::json;
    let mut paged = reply(200, MONTHLY_FIXTURE).unwrap();
    paged.link = Some("<https://example.invalid/no-follow>; rel=\"next\"".into());
    for (status, outcome) in [
        ("denied", reply(401, "fixture-do-not-print")),
        ("denied", reply(403, "fixture-do-not-print")),
        ("malformed", reply(302, MONTHLY_FIXTURE)),
        ("malformed", reply(429, MONTHLY_FIXTURE)),
        ("malformed", reply(206, MONTHLY_FIXTURE)),
        ("malformed", Err(Error::Timeout)),
        ("malformed", Err(Error::Oversize)),
        ("malformed", Ok(paged)),
        (
            "malformed",
            reply(
                200,
                &MONTHLY_FIXTURE.replace("fixture-user", "outside-scope"),
            ),
        ),
        (
            "malformed",
            reply(
                200,
                &MONTHLY_FIXTURE.replace(r#""month": 4"#, r#""month": 5"#),
            ),
        ),
    ] {
        assert_eq!(
            summary_check_with(outcome),
            json!({"status":status,"scope":null,"month":"2024-04","sku_count":null,"zero_net_present":null})
        );
    }
}

#[test]
fn summary_check_fixture_cli_is_offline_and_restricted_actions_entry_fails_closed() {
    use serde_json::{Value, json};
    use std::process::Command;
    let out = Command::new(env!("CARGO_BIN_EXE_infra"))
        .args(["finops", "github", "--summary-check-fixture"])
        .env_clear()
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        json!({"status":"ok","scope":"personal_account","month":"2024-04","sku_count":2,"zero_net_present":true})
    );
    #[cfg(unix)]
    for (period, month) in [("2026-12", json!("2026-12")), ("unexpected", Value::Null)] {
        let out = Command::new(env!("CARGO_BIN_EXE_infra"))
            .args(["finops", "github", "--summary-check-once", period])
            .env_clear()
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            json!({"status":"malformed","scope":null,"month":month,"sku_count":null,"zero_net_present":null})
        );
    }
}

#[test]
fn dashboard_monthly_uses_the_verified_summary_and_withholds_invalid_month() {
    let account = "fixture-user";
    let time = "2024-04-16T10:20:30.000Z";
    let view = |body: &[u8], at: &str| {
        infra_finops_json::wire::dashboard_monthly(body, account, "fixture-token", at)
    };
    assert_eq!(
        view(MONTHLY_FIXTURE.as_bytes(), time).unwrap(),
        monthly_collect(reply(403, "{}"), reply(200, MONTHLY_FIXTURE))["verified_monthly_summary"]
    );
    let mut data: serde_json::Value = serde_json::from_str(MONTHLY_FIXTURE).unwrap();
    data["usageItems"].as_array_mut().unwrap().truncate(1);
    data["usageItems"][0]["repositoryName"] = serde_json::json!("private-fixture");
    let bytes = serde_json::to_vec(&data).unwrap();
    let summary = view(&bytes, time).unwrap();
    assert_eq!(summary["gross_amount"], 0.32);
    assert_eq!(summary["discount_amount"], 0.32);
    assert_eq!(summary["net_amount"], 0.0);
    assert!(!summary.to_string().contains("private-fixture"));
    assert!(view(&bytes, "2024-05-01T00:00:00.000Z").is_none());
    assert!(view(b"{}", time).is_none());
    data["usageItems"] = serde_json::json!([]);
    assert!(view(&serde_json::to_vec(&data).unwrap(), time).is_none());
}

#[test]
fn dashboard_displays_source_amounts_without_loosening_full_report_or_read_once() {
    use serde_json::{Value, json};
    let row = json!({
        "product":"Actions","sku":"actions_linux","unitType":"minutes",
        "grossQuantity":1317,"discountQuantity":1329,
        "grossAmount":7.902,"discountAmount":7.974,"netAmount":0
    });
    let src = json!({
        "user":"fixture-user","timePeriod":{"year":2024,"month":4},"usageItems":[row]
    });
    let body = src.to_string();
    let read = |bytes: &[u8]| {
        infra_finops_json::wire::dashboard_monthly(
            bytes,
            "fixture-user",
            "fixture-token",
            "2024-04-30T15:00:00.000Z",
        )
    };
    let summary = read(body.as_bytes()).unwrap();
    for (field, expected) in [
        ("gross_amount", 7.902),
        ("discount_amount", 7.974),
        ("net_amount", 0.0),
    ] {
        assert_eq!(summary[field].as_f64(), Some(expected));
        assert_eq!(summary["groups"][0][field].as_f64(), Some(expected));
    }
    assert_eq!(summary["groups"][0]["quantity"].as_f64(), Some(1317.0));
    assert_eq!(summary["amounts_reconcile"], false);
    let matched = read(MONTHLY_FIXTURE.as_bytes()).unwrap();
    assert_eq!(matched["amounts_reconcile"], true);
    // Feed the same monetary values to both the detail and summary endpoints.
    let detail = json!({"usageItems":[{
        "date":"2024-04-01","product":"Actions","sku":"actions_linux","unitType":"minutes",
        "quantity":1317,"grossAmount":7.902,"discountAmount":7.974,"netAmount":0
    }]});
    let report = monthly_collect(reply(200, &detail.to_string()), reply(200, &body));
    assert_eq!(report["status"], "partial");
    assert!(report["reported_metered_totals"].is_null());
    assert!(report["verified_monthly_summary"].is_null());
    assert!(report["spending_budget_usd"].is_null());
    assert_eq!(summary_check_with(reply(200, &body))["status"], "malformed");

    for (path, bad) in [
        ("/usageItems/0/netAmount", json!(-1)),
        ("/usageItems/0/grossAmount", Value::Null),
        ("/usageItems/0/grossQuantity", json!("1317")),
        ("/timePeriod/month", json!(5)),
        ("/user", json!("fixture-other")),
    ] {
        let mut wrong = src.clone();
        *wrong.pointer_mut(path).unwrap() = bad;
        let bytes = serde_json::to_vec(&wrong).unwrap();
        assert!(read(&bytes).is_none(), "{path}");
    }
    for invalid in [
        body.replace("\"netAmount\":0,", ""),
        body.replace("\"netAmount\":0", "\"netAmount\":1e999"),
        body.replace("\"netAmount\":0", "\"netAmount\":2,\"netAmount\":0"),
        format!("{body}{}", " ".repeat(1024 * 1024)),
    ] {
        assert!(read(invalid.as_bytes()).is_none());
    }
}
