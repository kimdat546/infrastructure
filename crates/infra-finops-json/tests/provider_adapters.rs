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
