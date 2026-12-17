//! Offline FinOps projections from decoded, sanitized inputs. No transport or authority.
use crate::finops::{ProviderStatus, combined_status};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Ok,
    Denied,
    Unavailable,
}

fn endpoint(status: Option<u16>) -> Endpoint {
    match status {
        Some(200..=299) => Endpoint::Ok,
        Some(401 | 403) => Endpoint::Denied,
        _ => Endpoint::Unavailable,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Amounts {
    pub gross: Option<f64>,
    pub discount: Option<f64>,
    pub net: Option<f64>,
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite())
}

// Match reference rounding after summation, including negative ties toward +infinity.
fn round(value: f64, scale: f64) -> Option<f64> {
    let scaled = value * scale;
    if !scaled.is_finite() {
        return None;
    }
    let floor = scaled.floor();
    let rounded = if scaled - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    finite(Some(rounded / scale))
}

fn sum(values: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut count = 0;
    let mut total = 0.0;
    for value in values {
        total += finite(value)?;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    round(total, 1e8)
}

#[derive(Debug, Clone, PartialEq)]
pub struct GitHubRow<'a> {
    pub date: &'a str,
    pub dimensions: [Option<&'a str>; 3],
    pub quantity: Option<f64>,
    pub amounts: Amounts,
}

#[derive(Debug, PartialEq)]
pub struct Aggregate<'a> {
    pub dimensions: [Option<&'a str>; 3],
    pub rows: usize,
    pub quantity: Option<f64>,
    pub amounts: Amounts,
}

#[derive(Debug, PartialEq)]
pub struct GitHubProjection<'a> {
    pub endpoint: Endpoint,
    pub status: ProviderStatus,
    pub coverage: Option<bool>,
    pub returned_totals: Option<Amounts>,
    pub reported_totals: Option<Amounts>,
    pub groups: Vec<Aggregate<'a>>,
    pub quota: bool,
    pub remaining_credit_usd: Option<f64>,
    pub invoice_usd: Option<f64>,
    pub currency: Option<&'static str>,
}

fn valid_date(date: &str, year: u16, month: u8) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        || !(2008..=9999).contains(&year)
        || !(1..=12).contains(&month)
    {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    date[..4].parse::<u16>().ok() == Some(year)
        && date[5..7].parse::<u8>().ok() == Some(month)
        && date[8..]
            .parse::<u8>()
            .is_ok_and(|d| (1..=max).contains(&d))
}

fn amounts(rows: &[&GitHubRow<'_>]) -> Amounts {
    Amounts {
        gross: sum(rows.iter().map(|r| r.amounts.gross)),
        discount: sum(rows.iter().map(|r| r.amounts.discount)),
        net: sum(rows.iter().map(|r| r.amounts.net)),
    }
}

fn dimensions<'a>(row: &GitHubRow<'a>) -> [Option<&'a str>; 3] {
    row.dimensions.map(|v| v.filter(|s| !s.trim().is_empty()))
}

pub fn github_usage<'a>(
    http: Option<u16>,
    year: u16,
    month: u8,
    rows: Option<&[GitHubRow<'a>]>,
    has_next: bool,
) -> GitHubProjection<'a> {
    let mut report = GitHubProjection {
        endpoint: endpoint(http),
        status: ProviderStatus::Partial,
        coverage: None,
        returned_totals: None,
        reported_totals: None,
        groups: vec![],
        quota: false,
        remaining_credit_usd: None,
        invoice_usd: None,
        currency: None,
    };
    if report.endpoint != Endpoint::Ok {
        return report;
    }
    let Some(rows) = rows.filter(|rs| {
        (2008..=9999).contains(&year)
            && (1..=12).contains(&month)
            && rs.iter().all(|r| valid_date(r.date, year, month))
    }) else {
        report.endpoint = Endpoint::Unavailable;
        return report;
    };
    let refs: Vec<_> = rows.iter().collect();
    let totals = amounts(&refs);
    let mut indices = BTreeMap::new();
    let mut groups: Vec<Vec<&GitHubRow<'a>>> = vec![];
    for row in rows {
        let key = row.dimensions.map(|v| v.filter(|s| !s.trim().is_empty()));
        let index = *indices.entry(key).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[index].push(row);
    }
    report.groups = groups
        .iter()
        .map(|rs| Aggregate {
            dimensions: rs[0].dimensions.map(|v| v.filter(|s| !s.trim().is_empty())),
            rows: rs.len(),
            quantity: sum(rs.iter().map(|r| r.quantity)),
            amounts: amounts(rs),
        })
        .collect();
    let complete = !has_next
        && !rows.is_empty()
        && totals.gross.is_some()
        && totals.discount.is_some()
        && totals.net.is_some()
        && rows.iter().all(|r| {
            dimensions(r).iter().all(Option::is_some)
                && finite(r.quantity).is_some()
                && match (
                    finite(r.amounts.gross),
                    finite(r.amounts.discount),
                    finite(r.amounts.net),
                ) {
                    (Some(g), Some(d), Some(n)) => (g - d - n).abs() <= 0.00001,
                    _ => false,
                }
        });
    report.returned_totals = Some(totals);
    report.coverage = Some(complete);
    if complete {
        report.status = ProviderStatus::Available;
        report.reported_totals = Some(totals);
    }
    report
}

pub const METRICS: [&str; 9] = [
    "workersRequests",
    "workersKVReads",
    "streamMinutesViewed",
    "rateLimitingRequestsAllowed",
    "loadBalancingQueries",
    "argoAcceleratedBytes",
    "imageResizingRequests",
    "spectrumBytesTransferred",
    "mediaUniqueTransformations",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricRow {
    pub ts: Option<i64>,
    pub metrics: [Option<f64>; 9],
}

#[derive(Debug, PartialEq)]
pub struct DayCoverage {
    pub days: Vec<MetricRow>,
    pub invalid_rows: usize,
    pub truncated: bool,
    pub complete: bool,
}

pub enum UsageRows<'a> {
    Array(&'a [MetricRow]),
    Wrapped {
        rows: &'a [MetricRow],
        declared: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Subscription<'a> {
    pub currency: Option<&'a str>,
    pub price: Option<f64>,
}

pub struct CloudflareInput<'a> {
    pub http: Option<u16>,
    pub start: i64,
    pub end: i64,
    pub usage: Option<UsageRows<'a>>,
    pub subscriptions: Option<&'a [Subscription<'a>]>,
    pub subscription_total_count: Option<usize>,
    pub history: Endpoint,
    pub credits: Endpoint,
}

#[derive(Debug, PartialEq)]
pub struct CloudflareProjection {
    pub endpoint: Endpoint,
    pub status: ProviderStatus,
    pub coverage: Option<DayCoverage>,
    pub subscription_sum_usd: Option<f64>,
    pub quota: bool,
    pub invoice_usd: Option<f64>,
}

fn daily(start: i64, end: i64, usage: UsageRows<'_>) -> Option<DayCoverage> {
    let span = end.checked_sub(start)?;
    if start % 86400 != 0 || end % 86400 != 0 || !(86400..=31 * 86400).contains(&span) {
        return None;
    }
    let (rows, truncated) = match usage {
        UsageRows::Array(rows) => (rows, false),
        UsageRows::Wrapped { rows, declared } => {
            let declared = declared?;
            if declared < rows.len() {
                return None;
            }
            (rows, declared != rows.len())
        }
    };
    let mut seen = BTreeMap::new();
    let mut invalid_rows = 0;
    for row in rows {
        let Some(ts) = row.ts else {
            invalid_rows += 1;
            continue;
        };
        if ts < start || ts >= end || ts % 86400 != 0 || seen.contains_key(&ts) {
            invalid_rows += 1;
            continue;
        }
        seen.insert(
            ts,
            MetricRow {
                ts: Some(ts),
                metrics: row.metrics.map(|v| finite(v).filter(|n| *n >= 0.0)),
            },
        );
    }
    let days: Vec<_> = (0..span / 86400)
        .map(|i| {
            let ts = start + i * 86400;
            seen.get(&ts).copied().unwrap_or(MetricRow {
                ts: Some(ts),
                metrics: [None; 9],
            })
        })
        .collect();
    Some(DayCoverage {
        complete: seen.len() == days.len() && invalid_rows == 0 && !truncated,
        days,
        invalid_rows,
        truncated,
    })
}

pub fn cloudflare(input: CloudflareInput<'_>) -> CloudflareProjection {
    let mut endpoint = endpoint(input.http);
    let coverage = if endpoint == Endpoint::Ok {
        input
            .usage
            .and_then(|rows| daily(input.start, input.end, rows))
    } else {
        None
    };
    if endpoint == Endpoint::Ok && coverage.is_none() {
        endpoint = Endpoint::Unavailable;
    }
    let subscription_sum_usd = input.subscriptions.and_then(|rows| {
        if rows.is_empty() || rows.iter().any(|r| r.currency != Some("USD")) {
            return None;
        }
        let total = rows
            .iter()
            .try_fold(0.0, |s, r| Some(s + finite(r.price)?))?;
        round(total, 100.0)
    });
    let complete = coverage
        .as_ref()
        .is_some_and(|c| c.complete && c.days.iter().all(|d| d.metrics[0].is_some()))
        && input.subscriptions.is_some_and(|s| {
            !s.is_empty() && input.subscription_total_count.is_none_or(|n| n == s.len())
        })
        && input.history == Endpoint::Ok
        && input.credits == Endpoint::Ok;
    CloudflareProjection {
        endpoint,
        status: if complete {
            ProviderStatus::Available
        } else {
            ProviderStatus::Partial
        },
        coverage,
        subscription_sum_usd,
        quota: false,
        invoice_usd: None,
    }
}

#[derive(Debug, PartialEq)]
pub struct CombinedProjection {
    pub status: ProviderStatus,
    pub github: ProviderStatus,
    pub cloudflare: ProviderStatus,
    pub quota: bool,
    pub spending_guard_verified: bool,
    pub new_jobs_allowed: bool,
    pub invoice_usd: Option<f64>,
}

pub fn combined(github: ProviderStatus, cloudflare: ProviderStatus) -> CombinedProjection {
    CombinedProjection {
        status: combined_status(github, cloudflare),
        github,
        cloudflare,
        quota: false,
        spending_guard_verified: false,
        new_jobs_allowed: false,
        invoice_usd: None,
    }
}
