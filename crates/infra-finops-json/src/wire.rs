//! Complete legacy report schema on the new bounded Rust projections.
//! Only fixed, sanitized evidence fields are emitted; no spending authority.
use super::{
    Response, cf_details_rows, clean, cloudflare_details, cloudflare_json, github_summary_json,
    github_usage_json, has_next, num, parse, records, success,
};
use crate::adapter::{Date, Error};
use infra_core::finops_report::METRICS;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub struct WireReply<'a> {
    pub response: Response<'a>,
    pub link: Option<&'a str>,
    pub rate_limit_zero: bool,
    pub accepted_plan_read: bool,
    pub retry_after_present: bool,
}

pub struct GitHubContext<'a> {
    pub username: &'a str,
    pub secret: &'a str,
    pub year: u16,
    pub month: u8,
    pub collected_at: &'a str,
}

pub struct CloudflareContext<'a> {
    pub secret: &'a str,
    pub since: Date,
    pub until: Date,
    pub collected_at: &'a str,
}

fn endpoint(reply: WireReply<'_>, status: &Value, data: Value) -> Value {
    let http = reply.response.http;
    let error = match http {
        None => Some("network_timeout_or_redirect"),
        Some(200..=299) if status == "ok" => None,
        Some(200..=299) => Some("invalid_response"),
        Some(429) => Some("rate_limited"),
        _ => Some("http_error"),
    };
    json!({"status":status,"http_status":http,"error":error,"data":data})
}

fn denial(reply: WireReply<'_>) -> Value {
    let body = parse(reply.response.body);
    let message: String = body
        .as_ref()
        .and_then(|b| b.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(500)
        .collect::<String>()
        .to_lowercase();
    let category = if reply.rate_limit_zero || message.contains("rate limit") {
        "rate_limit"
    } else if message.contains("resource not accessible") {
        "resource_not_accessible"
    } else if message.contains("enhanced billing") {
        "enhanced_billing_mentioned"
    } else if message.contains("user-agent") {
        "user_agent_mentioned"
    } else {
        "unknown"
    };
    json!({"category":category,"accepted_plan_read":reply.accepted_plan_read,"retry_after_present":reply.retry_after_present})
}

fn github_rows(reply: WireReply<'_>, c: &GitHubContext<'_>, summary: bool) -> Option<Vec<Value>> {
    let body = parse(reply.response.body)?;
    Some(
        records(body.get("usageItems")?)?
            .iter()
            .map(|r| {
                let s = |k| clean(r.get(k), c.secret);
                json!({
                    "date":if summary {None} else {s("date")},
                    "product":s("product"),"sku":s("sku"),"unit_type":s("unitType"),
                    "repository":if summary {None} else {s("repositoryName")},
                    "quantity":num(r,if summary {"grossQuantity"} else {"quantity"}),
                    "discount_quantity":if summary {num(r,"discountQuantity")} else {None},
                    "net_quantity":if summary {num(r,"netQuantity")} else {None},
                    "gross_amount":num(r,"grossAmount"),"discount_amount":num(r,"discountAmount"),"net_amount":num(r,"netAmount")
                })
            })
            .collect(),
    )
}

fn github_endpoint(reply: WireReply<'_>, c: &GitHubContext<'_>, summary: bool) -> Value {
    let response = reply.response;
    let p = if summary {
        github_summary_json(response, c.username, c.year, c.month, reply.link, c.secret)
    } else {
        github_usage_json(
            response.http,
            c.year,
            c.month,
            response.body,
            reply.link,
            c.secret,
        )
    };
    let data = if p["endpoint_status"] == "ok" {
        let rows = github_rows(reply, c, summary).unwrap_or_default();
        let reconciles = !rows.is_empty()
            && rows.iter().all(|r| {
                match (
                    r["gross_amount"].as_f64(),
                    r["discount_amount"].as_f64(),
                    r["net_amount"].as_f64(),
                ) {
                    (Some(g), Some(d), Some(n)) => (g - d - n).abs() <= 0.00001,
                    _ => false,
                }
            });
        let groups: Vec<_> = p["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| json!({"product":g["product"],"sku":g["sku"],"unit_type":g["unit_type"],"rows":g["rows"],"quantity":g["quantity"],"gross_amount":g["amounts"]["gross_amount"],"discount_amount":g["amounts"]["discount_amount"],"net_amount":g["amounts"]["net_amount"]}))
            .collect();
        json!({"row_count":rows.len(),"has_next_page":has_next(reply.link),"coverage_status":p["coverage"],
            "amounts_reconcile":reconciles,"rows":rows,"by_product_sku_unit":groups,"returned_rows_totals":p["returned_rows_totals"],
            "amount_currency":null,"amount_currency_note":"Usage endpoint does not return a currency field; amounts retained in provider-reported units. Confirm billing currency separately.",
            "notes":"Totals cover returned rows only. Not a final invoice, spending budget, quota balance or cash paid. Discounts may include public runner and other discounts; do not subtract all discounts from included compute credit."})
    } else {
        Value::Null
    };
    let mut out = endpoint(reply, &p["endpoint_status"], data);
    if matches!(reply.response.http, Some(403 | 429)) {
        out["diagnostic"] = denial(reply);
    }
    out
}

fn github_monthly(c: &GitHubContext<'_>, summary: WireReply<'_>) -> (Value, Option<Value>) {
    let endpoint = github_endpoint(summary, c, true);
    // Full reports and read-once checks still require strict coverage, including
    // arithmetic agreement on every row. Only the owner dashboard is advisory.
    let view = if endpoint["data"]["coverage_status"] == "reported_rows_valid" {
        crate::monthly_summary::project(c, &endpoint, summary.response.body, summary.link)
    } else {
        None
    };
    (endpoint, view)
}

/// Wasm host already made the single bounded GET and rejected non-200, redirects
/// and pagination. Only the verified summary (never the legacy raw rows) leaves here.
pub fn dashboard_monthly(body: &[u8], account: &str, token: &str, at: &str) -> Option<Value> {
    if body.len() > super::MAX_BODY || at.len() != 24 || !at.is_ascii() {
        return None;
    }
    crate::unique_keys::parse(body)?;
    let c = GitHubContext {
        username: account,
        secret: token,
        year: at.get(..4)?.parse().ok()?,
        month: at.get(5..7)?.parse().ok()?,
        collected_at: at,
    };
    let reply = WireReply {
        response: Response {
            http: Some(200),
            body,
        },
        link: None,
        rate_limit_zero: false,
        accepted_plan_read: false,
        retry_after_present: false,
    };
    let endpoint = github_endpoint(reply, &c, true);
    crate::monthly_summary::project(&c, &endpoint, body, reply.link)
}

pub(crate) fn github_summary_check(c: &GitHubContext<'_>, reply: WireReply<'_>) -> Value {
    let month = format!("{:04}-{:02}", c.year, c.month);
    if matches!(reply.response.http, Some(401 | 403)) {
        return json!({"status":"denied","scope":null,"month":month,"sku_count":null,"zero_net_present":null});
    }
    let view = if reply.response.http == Some(200) {
        github_monthly(c, reply).1
    } else {
        None
    };
    if let Some(groups) = view.as_ref().and_then(|v| v["groups"].as_array()) {
        let distinct: BTreeSet<_> = groups
            .iter()
            .filter_map(|g| Some((g["product"].as_str()?, g["sku"].as_str()?)))
            .collect();
        let zero = groups.iter().any(|g| g["net_amount"].as_f64() == Some(0.0));
        return json!({"status":"ok","scope":"personal_account","month":month,"sku_count":distinct.len(),"zero_net_present":zero});
    }
    json!({"status":"malformed","scope":null,"month":month,"sku_count":null,"zero_net_present":null})
}

pub fn github(c: &GitHubContext<'_>, usage: WireReply<'_>, summary: WireReply<'_>) -> Value {
    let usage = github_endpoint(usage, c, false);
    let (summary, monthly) = github_monthly(c, summary);
    let complete = usage["data"]["coverage_status"] == "reported_rows_valid";
    let totals = if complete {
        usage["data"]["returned_rows_totals"].clone()
    } else {
        Value::Null
    };
    json!({"schema_version":1,"provider":"github","collected_at":c.collected_at,"source":"GitHub personal billing REST API",
        "period":{"year":c.year,"month":c.month,"timezone":"UTC","kind":"calendar_month"},
        "status":if complete {"available"} else {"partial"},"primary_endpoint":"usage","summary_preview":true,
        "verified_monthly_summary":monthly,"reported_metered_totals":totals,"actual_invoice_total_usd":null,"cash_paid_usd":null,"accrued_cost_usd":null,
        "quota_baseline_complete":false,"remaining_compute_credit_usd":null,"spending_budget_usd":null,"stop_usage_when_limit_reached":null,
        "endpoints":{"usage":usage,"summary":summary},"notes":"Do not sum usage and summary. Summary is preview and supplementary. No personal budget verification, quota balance or invoice inference."})
}

fn value_type(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn known_types(v: Option<&Value>, fields: &[&str]) -> Value {
    Value::Object(
        fields
            .iter()
            .map(|k| ((*k).into(), json!(value_type(v.and_then(|v| v.get(k))))))
            .collect(),
    )
}

fn usage_shape(reply: WireReply<'_>) -> Value {
    let Some(body) = parse(reply.response.body) else {
        return json!({"body_type":"unparseable"});
    };
    let result = body.get("result");
    let sample = result
        .and_then(|v| {
            v.as_array()
                .or_else(|| v.get("data").and_then(Value::as_array))
        })
        .map_or(&[][..], |rows| &rows[..rows.len().min(3)]);
    json!({"body_type":value_type(Some(&body)),"success_type":value_type(body.get("success")),
        "success_is_true":body["success"]==true,"result_type":value_type(result),
        "result_count":result.and_then(Value::as_array).map(Vec::len),
        "nested_data_count":result.and_then(|v| v.get("data")).and_then(Value::as_array).map(Vec::len),
        "known_container_types":known_types(result,&["data","rows","usage","result"]),
        "sample_row_types":sample.iter().map(|v|value_type(Some(v))).collect::<Vec<_>>(),
        "known_field_types":sample.iter().map(|v|known_types(Some(v),&["ts","workersRequests","workersKVReads"])).collect::<Vec<_>>()})
}

fn cf_usage_data(c: &CloudflareContext<'_>, usage: WireReply<'_>, projection: &Value) -> Value {
    if projection["endpoint_status"] != "ok" {
        return Value::Null;
    }
    let body = success(usage.response).expect("validated usage");
    let result = &body["result"];
    let wrapped = result.is_object();
    let raw = if wrapped { &result["data"] } else { result };
    let start = c.since.seconds();
    let end = c.until.seconds();
    let seen: BTreeSet<_> = raw
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["ts"].as_i64())
        .filter(|ts| *ts >= start && *ts < end && *ts % 86400 == 0)
        .collect();
    let days: Vec<_> = projection["days"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let metrics: Map<String, Value> = METRICS
                .iter()
                .map(|k| ((*k).into(), d[*k].clone()))
                .collect();
            json!({"ts":d["ts"],"metrics":metrics})
        })
        .collect();
    json!({"since_utc":c.since.iso(),"until_exclusive_utc":c.until.iso(),"granularity":"day",
        "expected_days":(end-start)/86400,"observed_days":seen.len(),"unexpected_or_duplicate_rows":projection["invalid_rows"],
        "coverage_complete":projection["coverage_complete"],"wrapper":if wrapped {"data_rows"} else {"array"},
        "declared_rows":if wrapped {result["rows"].clone()} else {Value::Null},"truncated":projection["truncated"],"days":days,
        "notes":"Only provider-returned billing metrics. Missing metrics remain null. Not a quota total or invoice. R2 and D1 usage require separate analytics."})
}

pub fn cloudflare(c: &CloudflareContext<'_>, replies: [WireReply<'_>; 4]) -> Value {
    let [subscriptions, usage, history, credits] = replies;
    let p = cloudflare_json(
        c.since.seconds(),
        c.until.seconds(),
        usage.response,
        subscriptions.response,
        history.response,
        credits.response,
    );
    let subs = cf_details_rows(subscriptions.response, c.secret, true);
    let hist = cf_details_rows(history.response, c.secret, false);
    let details = cloudflare_details(
        subscriptions.response,
        history.response,
        credits.response,
        c.secret,
    );
    let sub_data = if subs["status"] == "ok" {
        json!({"items":subs["items"],"pagination":subs["pagination"],"returned_price_sum_usd":p["returned_subscription_sum_usd"],"price_sum_scope":"returned subscriptions only; not invoice, accrued cost or cash paid"})
    } else {
        Value::Null
    };
    let history_data = if hist["status"] == "ok" {
        json!({"items":hist["items"],"pagination":hist["pagination"],"scope":"first page only; no invoice totals inferred"})
    } else {
        Value::Null
    };
    let usage_data = cf_usage_data(c, usage, &p);
    let usage_incomplete = p["coverage_complete"] != true
        || p["days"]
            .as_array()
            .is_none_or(|rows| rows.iter().any(|d| d["workersRequests"].is_null()));
    let mut usage_endpoint = endpoint(usage, &p["endpoint_status"], usage_data);
    if matches!(usage.response.http, Some(200..=299)) && usage_incomplete {
        usage_endpoint["diagnostic"] = usage_shape(usage);
    }
    json!({"schema_version":1,"provider":"cloudflare","collected_at":c.collected_at,"source":"Cloudflare REST API via scoped token",
        "status":p["status"],"cash_paid_usd":null,"actual_invoice_total_usd":null,"accrued_cost_usd":null,"quota_baseline_complete":false,
        "endpoints":{"subscriptions":endpoint(subscriptions,&subs["status"],sub_data),"usage":usage_endpoint,"history":endpoint(history,&hist["status"],history_data),
            "credits":endpoint(credits,&details["credits"]["status"],details["credits"]["data"].clone())},
        "notes":"Endpoint success is not proof of zero cost. This collector does not establish the full quota baseline or authorize paid work."})
}

/// Inputs must be the sanitized provider reports from the read-only adapter.
pub fn combined(
    collected_at: &str,
    github: Option<Result<Value, Error>>,
    cloudflare: Option<Result<Value, Error>>,
) -> Value {
    fn provider(name: &str, value: Option<Result<Value, Error>>) -> Value {
        match value {
            None => json!({"status":"not_configured","data":null}),
            Some(Ok(data))
                if data["provider"] == name
                    && matches!(
                        data["status"].as_str(),
                        Some("available" | "partial" | "denied" | "unavailable" | "not_configured")
                    ) =>
            {
                json!({"status":data["status"],"data":data})
            }
            _ => {
                json!({"status":"unavailable","data":null,"error":"configuration_or_collection_failed"})
            }
        }
    }
    let g = provider("github", github);
    let c = provider("cloudflare", cloudflare);
    let complete = g["status"] == "available" && c["status"] == "available";
    json!({"schema_version":1,"kind":"finops_report","collected_at":collected_at,"status":if complete {"available"} else {"partial"},
        "providers":{"github":g,"cloudflare":c},"monthly_incremental_cash_budget_usd":0,"actual_total_invoice_usd":null,
        "actual_total_cash_paid_usd":null,"quota_baseline_complete":false,"spending_guard_verified":false,"new_potentially_billable_jobs_allowed":false,
        "notes":"Provider windows, currencies, discounts and credit types differ; no cross-provider cost totals. Read-only collection never authorizes compute or deployment."})
}
