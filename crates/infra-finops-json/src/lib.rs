#![forbid(unsafe_code)]
//! Offline JSON boundary. No networking, credential storage or spending authority.
use infra_core::finops::ProviderStatus;
use infra_core::finops_report::*;
use serde_json::{Map, Value, json};

const MAX_BODY: usize = 1024 * 1024;
const MAX_ROWS: usize = 10_000;

fn parse(body: &[u8]) -> Option<Value> {
    if body.len() > MAX_BODY {
        return None;
    }
    serde_json::from_slice(body).ok()
}

fn records(value: &Value) -> Option<Vec<&Map<String, Value>>> {
    let rows = value.as_array()?;
    if rows.len() > MAX_ROWS {
        return None;
    }
    rows.iter().map(Value::as_object).collect()
}

fn num(row: &Map<String, Value>, key: &str) -> Option<f64> {
    row.get(key)?.as_f64().filter(|n| n.is_finite())
}

// Redact before truncation; never emit original input or parser errors.
fn clean(value: Option<&Value>, secret: &str) -> Option<String> {
    let value = value?.as_str()?;
    if value.trim().is_empty() {
        return None;
    }
    let value = if secret.is_empty() {
        value.to_owned()
    } else {
        value.replace(secret, "[redacted]")
    };
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    // A secret composed of spaces or redaction-marker characters must not escape.
    if !secret.is_empty() && cleaned.contains(secret) {
        return None;
    }
    Some(cleaned)
}

fn status(s: ProviderStatus) -> &'static str {
    match s {
        ProviderStatus::Available => "available",
        ProviderStatus::Partial => "partial",
        ProviderStatus::Denied => "denied",
        ProviderStatus::Unavailable => "unavailable",
        ProviderStatus::NotConfigured => "not_configured",
    }
}

fn ep(e: Endpoint) -> &'static str {
    match e {
        Endpoint::Ok => "ok",
        Endpoint::Denied => "denied",
        Endpoint::Unavailable => "unavailable",
    }
}

fn amount(a: Option<Amounts>) -> Value {
    a.map_or(
        Value::Null,
        |a| json!({"gross_amount":a.gross,"discount_amount":a.discount,"net_amount":a.net}),
    )
}

// Parse only the rel parameter; do not follow or emit a pagination URL.
fn has_next(link: Option<&str>) -> bool {
    // A valid previous/first/last-only Link is not an unconsumed next page.
    // Unknown or malformed parameters remain incomplete.
    let Some(link) = link.filter(|s| !s.trim().is_empty()) else {
        return false;
    };
    for part in link.split(',') {
        let Some((url, params)) = part.trim().split_once('>') else {
            return true;
        };
        if !url.starts_with('<') || !params.trim_start().starts_with(';') {
            return true;
        }
        let mut found_rel = false;
        for param in params.split(';').filter(|s| !s.trim().is_empty()) {
            let Some((key, value)) = param.trim().split_once('=') else {
                return true;
            };
            if key.trim().eq_ignore_ascii_case("rel") {
                if found_rel {
                    return true;
                }
                found_rel = true;
                let relation = value.trim().trim_matches('"').trim_matches('\'');
                if !matches!(
                    relation.to_ascii_lowercase().as_str(),
                    "prev" | "previous" | "first" | "last"
                ) {
                    return true;
                }
            }
        }
        if !found_rel {
            return true;
        }
    }
    false
}

pub fn github_usage_json(
    http: Option<u16>,
    year: u16,
    month: u8,
    body: &[u8],
    link: Option<&str>,
    secret: &str,
) -> Value {
    let decoded = parse(body);
    let rows = decoded.as_ref().and_then(|v| records(v.get("usageItems")?));
    let strings: Vec<_> = rows
        .as_ref()
        .into_iter()
        .flatten()
        .map(|r| ["date", "product", "sku", "unitType"].map(|k| clean(r.get(k), secret)))
        .collect();
    let typed = rows.as_ref().map(|rs| {
        rs.iter()
            .zip(&strings)
            .map(|(r, s)| GitHubRow {
                date: s[0].as_deref().unwrap_or(""),
                dimensions: [s[1].as_deref(), s[2].as_deref(), s[3].as_deref()],
                quantity: num(r, "quantity"),
                amounts: Amounts {
                    gross: num(r, "grossAmount"),
                    discount: num(r, "discountAmount"),
                    net: num(r, "netAmount"),
                },
            })
            .collect::<Vec<_>>()
    });
    let r = github_usage(http, year, month, typed.as_deref(), has_next(link));
    let groups: Vec<_> = r
        .groups
        .iter()
        .map(|g| {
            json!({"product":g.dimensions[0],"sku":g.dimensions[1],"unit_type":g.dimensions[2],
                "rows":g.rows,"quantity":g.quantity,"amounts":amount(Some(g.amounts))})
        })
        .collect();
    json!({
        "schema_version":1,"provider":"github","status":status(r.status),
        "endpoint_status":ep(r.endpoint),"coverage":r.coverage.map(|v| if v {"reported_rows_valid"} else {"partial_or_empty"}),
        "totals":amount(r.reported_totals),"returned_rows_totals":amount(r.returned_totals),
        "groups":groups,"currency":r.currency,"quota":r.quota,"remaining_credit":r.remaining_credit_usd,"invoice":r.invoice_usd
    })
}

#[derive(Clone, Copy)]
pub struct Response<'a> {
    pub http: Option<u16>,
    pub body: &'a [u8],
}

fn success(response: Response<'_>) -> Option<Value> {
    if !matches!(response.http, Some(200..=299)) {
        return None;
    }
    let value = parse(response.body)?;
    if value.get("success")?.as_bool() != Some(true) || value.get("result")?.is_null() {
        return None;
    }
    Some(value)
}

fn envelope_status(response: Response<'_>, array: bool) -> Endpoint {
    match response.http {
        Some(401 | 403) => Endpoint::Denied,
        Some(200..=299) => {
            let valid = success(response).is_some_and(|v| {
                if array {
                    v.get("result").and_then(records).is_some()
                } else {
                    v.get("result").is_some_and(Value::is_object)
                }
            });
            if valid {
                Endpoint::Ok
            } else {
                Endpoint::Unavailable
            }
        }
        _ => Endpoint::Unavailable,
    }
}

fn metric_rows(value: &Value) -> Option<Vec<MetricRow>> {
    Some(
        records(value)?
            .into_iter()
            .map(|r| MetricRow {
                ts: r.get("ts").and_then(Value::as_i64),
                metrics: METRICS.map(|k| num(r, k)),
            })
            .collect(),
    )
}

fn count(value: &Value) -> Option<usize> {
    let n = value.as_u64()?;
    if n > 9_007_199_254_740_991 {
        return None;
    }
    usize::try_from(n).ok()
}

pub fn cloudflare_json(
    start: i64,
    end: i64,
    usage: Response<'_>,
    subscriptions: Response<'_>,
    history: Response<'_>,
    credits: Response<'_>,
) -> Value {
    let decoded = success(usage);
    let result = decoded.as_ref().and_then(|v| v.get("result"));
    let wrapped = result.is_some_and(Value::is_object);
    let rows = result.and_then(|v| metric_rows(if wrapped { v.get("data")? } else { v }));
    let typed = rows.as_deref().map(|rs| {
        if wrapped {
            UsageRows::Wrapped {
                rows: rs,
                declared: result.and_then(|v| count(v.get("rows")?)),
            }
        } else {
            UsageRows::Array(rs)
        }
    });
    let sub_body = success(subscriptions);
    let sub_rows = sub_body.as_ref().and_then(|v| records(v.get("result")?));
    let subs = sub_rows.as_ref().map(|rs| {
        rs.iter()
            .map(|r| Subscription {
                currency: r.get("currency").and_then(Value::as_str),
                price: num(r, "price"),
            })
            .collect::<Vec<_>>()
    });
    let r = cloudflare(CloudflareInput {
        http: usage.http,
        start,
        end,
        usage: typed,
        subscriptions: subs.as_deref(),
        subscription_total_count: sub_body
            .as_ref()
            .and_then(|v| count(v.get("result_info")?.get("total_count")?)),
        history: envelope_status(history, true),
        credits: envelope_status(credits, false),
    });
    let days = r.coverage.as_ref().map(|c| {
        c.days
            .iter()
            .map(|d| {
                let mut value = Map::new();
                value.insert("ts".into(), json!(d.ts));
                for (k, metric) in METRICS.iter().zip(d.metrics) {
                    value.insert((*k).into(), json!(metric));
                }
                Value::Object(value)
            })
            .collect::<Vec<_>>()
    });
    json!({
        "schema_version":1,"provider":"cloudflare","status":status(r.status),"endpoint_status":ep(r.endpoint),
        "coverage_complete":r.coverage.as_ref().map(|c|c.complete),"invalid_rows":r.coverage.as_ref().map(|c|c.invalid_rows),
        "truncated":r.coverage.as_ref().map(|c|c.truncated),"days":days,
        "returned_subscription_sum_usd":r.subscription_sum_usd,"quota":r.quota,"invoice":r.invoice_usd
    })
}

pub fn combined_json(github: ProviderStatus, cloudflare: ProviderStatus) -> Value {
    let r = combined(github, cloudflare);
    json!({
        "schema_version":1,"provider":"combined","status":status(r.status),"github_status":status(r.github),
        "cloudflare_status":status(r.cloudflare),"quota":r.quota,"spending_guard_verified":r.spending_guard_verified,
        "new_jobs_allowed":r.new_jobs_allowed,"invoice":r.invoice_usd
    })
}

pub mod adapter;
#[cfg(unix)]
pub mod curl_transport;
pub mod dashboard;
#[cfg(unix)]
pub mod finops_cli;
pub mod inventory;
pub mod job_receipts_fixture;
pub mod job_review;
mod monthly_summary;
pub mod placement_evidence_fixture;
pub mod private_health_fixture;
pub mod release_evidence_fixture;
pub mod release_postcheck_fixture;
pub mod wire;

// Summary is supplemental, never added to primary usage totals.
fn github_summary_json(
    response: Response<'_>,
    username: &str,
    year: u16,
    month: u8,
    link: Option<&str>,
    secret: &str,
) -> Value {
    let valid = parse(response.body).and_then(|mut v| {
        if v.get("user")
            .is_some_and(|u| !u.as_str().is_some_and(|u| u.eq_ignore_ascii_case(username)))
        {
            return None;
        }
        if let Some(period) = v.get("timePeriod").filter(|p| !p.is_null()) {
            if period.get("year").and_then(Value::as_u64) != Some(u64::from(year))
                || period
                    .get("month")
                    .is_some_and(|m| m.as_u64() != Some(u64::from(month)))
            {
                return None;
            }
        }
        let rows = v.get_mut("usageItems")?.as_array_mut()?;
        if rows.len() > MAX_ROWS {
            return None;
        }
        for row in rows {
            let row = row.as_object_mut()?;
            row.insert("date".into(), json!(format!("{year:04}-{month:02}-01")));
            row.insert(
                "quantity".into(),
                row.get("grossQuantity").cloned().unwrap_or(Value::Null),
            );
        }
        serde_json::to_vec(&v).ok()
    });
    github_usage_json(
        response.http,
        year,
        month,
        valid.as_deref().unwrap_or(b""),
        link,
        secret,
    )
}

fn pagination(body: &Value, returned: usize) -> Value {
    let total = body
        .get("result_info")
        .and_then(|v| v.get("total_count"))
        .and_then(count);
    json!({"returned":returned,"total_count":total,"complete":total.map(|n| n==returned)})
}

fn cf_details_rows(response: Response<'_>, secret: &str, subscription: bool) -> Value {
    let body = success(response);
    let data = body.as_ref().and_then(|v| records(v.get("result")?));
    let items = data.as_ref().map(|rows| rows.iter().map(|r| {
        let s = |k| clean(r.get(k),secret);
        if subscription {
            let plan = r.get("rate_plan").and_then(Value::as_object);
            json!({"plan_id":clean(plan.and_then(|p|p.get("id")),secret),"plan_name":clean(plan.and_then(|p|p.get("public_name")),secret),"scope":clean(plan.and_then(|p|p.get("scope")),secret),"zone":clean(r.get("zone").and_then(|z|z.get("name")),secret),"currency":s("currency"),"reported_subscription_price":num(r,"price"),"state":s("state"),"frequency":s("frequency"),"period_start":s("current_period_start"),"period_end":s("current_period_end"),"intent":s("intent"),"included_users":r.get("component_values").and_then(Value::as_array).and_then(|a|a.iter().find(|x|x.get("name").and_then(Value::as_str)==Some("users"))).and_then(|x|x.get("value")).and_then(Value::as_f64)})
        } else {
            json!({"occurred_at":s("occurred_at"),"type":s("type"),"action":s("action"),"status":s("status"),"currency":s("currency"),"amount":num(r,"amount"),"amount_to_pay":num(r,"amount_to_pay")})
        }
    }).collect::<Vec<_>>());
    json!({"status":ep(envelope_status(response,true)),"items":items,"pagination":data.as_ref().zip(body.as_ref()).map(|(r,b)|pagination(b,r.len()))})
}

fn cloudflare_details(
    subscriptions: Response<'_>,
    history: Response<'_>,
    credits: Response<'_>,
    secret: &str,
) -> Value {
    let body = success(credits);
    let credit = body.as_ref().and_then(|v|v.get("result")).and_then(Value::as_object).map(|r| {
        json!({"currency":clean(r.get("currency"),secret),"confirmed_balance_cents":num(r,"confirmed_balance_cents"),"original_amount_cents":num(r,"original_amount_cents"),"percent_consumed":num(r,"percent_consumed"),"days_remaining":num(r,"days_remaining"),"eligible":r.get("eligible").and_then(Value::as_bool),"has_record":r.get("has_record").and_then(Value::as_bool),"valid_from":clean(r.get("valid_from"),secret),"valid_to":clean(r.get("valid_to"),secret)})
    });
    json!({"subscriptions":cf_details_rows(subscriptions,secret,true),"history":cf_details_rows(history,secret,false),"credits":{"status":ep(envelope_status(credits,false)),"data":credit}})
}

pub mod docker_wire;

pub mod docker_credit;

pub mod docker_read;

pub mod docker_plan;

pub mod mcp_policy;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_auth;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_clients;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_protocol;
