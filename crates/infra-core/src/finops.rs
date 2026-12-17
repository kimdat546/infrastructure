//! Typed normalization primitives; no JSON decoding or provider transport.
use std::collections::BTreeMap;

/// Provider-reported amounts in 1e-8 units, not necessarily USD.
/// Wire conversion and rounding parity remain a separate adapter gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amounts {
    pub gross: Option<i64>,
    pub discount: Option<i64>,
    pub net: Option<i64>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillingRow {
    pub amounts: Amounts,
    pub dimensions_known: bool,
    pub quantity_known: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct UsageSummary {
    pub returned_rows: usize,
    pub totals: Amounts,
    pub rows_reconcile: bool,
    pub coverage_complete: bool,
    pub currency_verified: bool,
}
fn sum(rows: &[BillingRow], field: fn(Amounts) -> Option<i64>) -> Option<i64> {
    if rows.is_empty() {
        return None;
    }
    rows.iter()
        .try_fold(0_i64, |acc, row| acc.checked_add(field(row.amounts)?))
}
pub fn summarize_usage(rows: &[BillingRow], has_next_page: bool) -> UsageSummary {
    let totals = Amounts {
        gross: sum(rows, |a| a.gross),
        discount: sum(rows, |a| a.discount),
        net: sum(rows, |a| a.net),
    };
    let rows_reconcile = !rows.is_empty()
        && rows.iter().all(
            |r| match (r.amounts.gross, r.amounts.discount, r.amounts.net) {
                (Some(g), Some(d), Some(n)) => {
                    (i128::from(g) - i128::from(d) - i128::from(n)).abs() <= 1000
                }
                _ => false,
            },
        );
    let coverage_complete = !has_next_page
        && rows_reconcile
        && rows.iter().all(|r| r.dimensions_known && r.quantity_known)
        && totals.gross.is_some()
        && totals.discount.is_some()
        && totals.net.is_some();
    UsageSummary {
        returned_rows: rows.len(),
        totals,
        rows_reconcile,
        coverage_complete,
        currency_verified: false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageDay {
    pub utc_seconds: i64,
    pub workers_requests: Option<u64>,
    pub workers_kv_reads: Option<u64>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct DailyCoverage {
    pub days: Vec<UsageDay>,
    pub invalid_or_duplicate: usize,
    pub truncated: bool,
    pub coverage_complete: bool,
}
pub fn normalize_days(
    start: i64,
    end: i64,
    rows: &[UsageDay],
    declared_rows: Option<usize>,
) -> Option<DailyCoverage> {
    let span = end.checked_sub(start)?;
    if start % 86400 != 0
        || end % 86400 != 0
        || !(86400..=31 * 86400).contains(&span)
        || declared_rows.is_some_and(|n| n < rows.len())
    {
        return None;
    }
    let truncated = declared_rows.is_some_and(|n| n != rows.len());
    let mut seen = BTreeMap::new();
    let mut invalid = 0;
    for row in rows {
        if row.utc_seconds < start
            || row.utc_seconds >= end
            || row.utc_seconds % 86400 != 0
            || seen.contains_key(&row.utc_seconds)
        {
            invalid += 1;
            continue;
        }
        seen.insert(row.utc_seconds, *row);
    }
    let days: Vec<_> = (0..span / 86400)
        .map(|i| {
            let ts = start + i * 86400;
            seen.get(&ts).copied().unwrap_or(UsageDay {
                utc_seconds: ts,
                workers_requests: None,
                workers_kv_reads: None,
            })
        })
        .collect();
    let coverage_complete = !truncated && invalid == 0 && seen.len() == days.len();
    Some(DailyCoverage {
        days,
        invalid_or_duplicate: invalid,
        truncated,
        coverage_complete,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderStatus {
    Available,
    Partial,
    Denied,
    Unavailable,
    NotConfigured,
}
pub fn combined_status(github: ProviderStatus, cloudflare: ProviderStatus) -> ProviderStatus {
    if github == ProviderStatus::Available && cloudflare == ProviderStatus::Available {
        ProviderStatus::Available
    } else {
        ProviderStatus::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(g: Option<i64>, d: Option<i64>, n: Option<i64>) -> BillingRow {
        BillingRow {
            amounts: Amounts {
                gross: g,
                discount: d,
                net: n,
            },
            dimensions_known: true,
            quantity_known: true,
        }
    }
    #[test]
    fn empty_and_missing_are_not_zero() {
        assert_eq!(summarize_usage(&[], false).totals.net, None);
        assert!(!summarize_usage(&[row(Some(2), None, Some(0))], false).coverage_complete);
    }
    #[test]
    fn totals_do_not_imply_quota_or_currency() {
        let rows = [row(Some(20000000), Some(20000000), Some(0))];
        let s = summarize_usage(&rows, false);
        assert!(s.coverage_complete);
        assert_eq!(s.totals.net, Some(0));
        assert!(!s.currency_verified);
        assert!(!summarize_usage(&rows, true).coverage_complete);
        assert_eq!(
            combined_status(ProviderStatus::Denied, ProviderStatus::Available),
            ProviderStatus::Partial
        );
    }
    #[test]
    fn overflow_fails_closed() {
        assert_eq!(
            summarize_usage(&[row(Some(i64::MAX), Some(0), Some(i64::MAX)); 2], false)
                .totals
                .gross,
            None
        );
    }
    #[test]
    fn daily_missing_duplicate_and_truncated() {
        let d = UsageDay {
            utc_seconds: 0,
            workers_requests: Some(0),
            workers_kv_reads: None,
        };
        let r = normalize_days(0, 172800, &[d, d], Some(3)).unwrap();
        assert_eq!(r.invalid_or_duplicate, 1);
        assert!(r.truncated);
        assert!(!r.coverage_complete);
        assert_eq!(r.days[1].workers_requests, None);
        assert!(
            normalize_days(0, 86400, &[d], Some(1))
                .unwrap()
                .coverage_complete
        );
        assert!(normalize_days(0, 86400, &[d], Some(0)).is_none());
    }
}
