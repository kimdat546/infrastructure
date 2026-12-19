//! Synthetic, offline dashboard contract. No live collection or authorization.
use crate::adapter::{self, Date, Error, Reply, Request, Route, Transport};
use serde_json::{Value, json};

struct DemoTransport;

impl Transport for DemoTransport {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
        let (status, body) = match request.route() {
            Route::GithubUsage => (
                200,
                json!({"usageItems":[{"date":"2026-12-15","product":"actions","sku":"linux","unitType":"minutes","quantity":2,"grossAmount":0.02,"discountAmount":0.02,"netAmount":0}]}),
            ),
            Route::GithubSummary => (403, json!({})),
            Route::CloudflareSubscriptions => (
                200,
                json!({"success":true,"result":[{"currency":"USD","price":0}],"result_info":{"total_count":1}}),
            ),
            Route::CloudflareUsage => (403, json!({})),
            Route::CloudflareHistory => (200, json!({"success":true,"result":[]})),
            Route::CloudflareCredits => (200, json!({"success":true,"result":{}})),
        };
        Ok(Reply {
            status,
            body: body.to_string().into_bytes(),
            link: None,
            diagnostics: Default::default(),
        })
    }
}

/// Only synthetic inputs; not an operational API or a live status report.
pub fn dashboard_demo() -> Result<Value, Error> {
    let mut transport = DemoTransport;
    let today = Date::new(2026, 12, 17)?;
    let gh = adapter::github(
        &mut transport,
        "fixture-user",
        "fixture-token",
        2026,
        12,
        today,
    )?;
    let cf = adapter::cloudflare(
        &mut transport,
        &"0".repeat(32),
        "fixture-token",
        Date::new(2026, 12, 15)?,
        today,
        today,
    )?;
    Ok(json!({
        "schema_version": 1,
        "source": "synthetic_demo",
        "as_of_utc": "2026-12-17",
        "github": {
            "status": gh["status"],
            "usage_endpoint": gh["endpoint_status"],
            "period": "2026-12",
            "reported_net_amount": gh["totals"]["net_amount"],
            "currency": gh["currency"],
            "remaining_compute_credit_usd": gh["remaining_credit"]
        },
        "cloudflare": {
            "status": cf["status"],
            "usage_endpoint": cf["endpoint_status"],
            "since_utc": "2026-12-15",
            "until_exclusive_utc": "2026-12-17",
            "returned_subscription_sum_usd": cf["returned_subscription_sum_usd"]
        },
        "policy": {
            "incremental_cash_target_usd": 0,
            "actual_invoice_usd": null,
            "quota_baseline_complete": false,
            "new_jobs_allowed": false
        }
    }))
}

struct SummaryFixture;

impl Transport for SummaryFixture {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
        let (status, body): (u16, &[u8]) = match request.route() {
            Route::GithubUsage => (403, b"{}"),
            Route::GithubSummary => (
                200,
                include_bytes!("../../../fixtures/finops/github-monthly-synthetic.json"),
            ),
            _ => return Err(Error::Protocol),
        };
        Ok(Reply {
            status,
            body: body.into(),
            link: None,
            diagnostics: Default::default(),
        })
    }
}

fn summary_fixture_context() -> crate::wire::GitHubContext<'static> {
    crate::wire::GitHubContext {
        username: "fixture-user",
        secret: "fixture-token",
        year: 2024,
        month: 4,
        collected_at: "2024-04-16T10:20:30.000Z",
    }
}

/// Exercise the data-only check with the same fixture, without curl or env.
pub fn github_summary_check_fixture() -> Result<Value, Error> {
    adapter::check_github_summary_once(
        &mut SummaryFixture,
        &summary_fixture_context(),
        Date::new(2024, 4, 16)?,
    )
}

/// Deterministic, offline mapping through the real collector. Neither the
/// environment nor a network transport is consulted. No static UI import.
pub fn github_monthly_fixture() -> Result<Value, Error> {
    let c = summary_fixture_context();
    let mut report = adapter::collect_github(&mut SummaryFixture, &c, Date::new(2024, 4, 16)?)?;
    let monthly = report["verified_monthly_summary"].take();
    if monthly.is_null() {
        return Err(Error::Protocol);
    }
    Ok(monthly)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_not_live_and_never_authorizes() {
        let r = dashboard_demo().unwrap();
        assert_eq!(r["source"], "synthetic_demo");
        assert_eq!(r["github"]["status"], "available");
        assert_eq!(r["github"]["reported_net_amount"].as_f64(), Some(0.0));
        assert_eq!(r["cloudflare"]["status"], "partial");
        assert_eq!(r["cloudflare"]["usage_endpoint"], "denied");
        assert!(r["github"]["remaining_compute_credit_usd"].is_null());
        assert_eq!(r["policy"]["new_jobs_allowed"], false);
        assert!(r["policy"]["actual_invoice_usd"].is_null());
        assert!(!r.to_string().contains("fixture-token"));
    }
}
