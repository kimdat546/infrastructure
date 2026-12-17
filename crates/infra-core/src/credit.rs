//! Conservative Large builder arithmetic; never authorizes a live request.
use std::collections::BTreeSet;
pub const RESERVE: u64 = 570_000;
pub const FLOOR: u64 = 10_000_000;
pub const WARNING: u64 = 50_000_000;
pub const CRITICAL: u64 = 25_000_000;
const MAX_SAFE: u64 = 9_007_199_254_740_991;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Normal,
    Warning,
    Critical,
    Block,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    MissingOrStale,
    InvalidLedger,
    Overflow,
}
pub struct Debit<'a> {
    pub id: &'a str,
    pub microusd: u64,
}
pub struct Input<'a> {
    pub snapshot: Option<u64>,
    pub observed_ms: Option<u64>,
    pub expires_ms: Option<u64>,
    pub now_ms: u64,
    pub eligible: bool,
    pub account_matched: bool,
    pub ledger_complete: bool,
    pub inventory_complete: bool,
    pub untracked_bound: Option<u64>,
    pub charges: &'a [Debit<'a>],
    pub reservations: &'a [Debit<'a>],
}
#[derive(Debug, PartialEq, Eq)]
pub struct Estimate {
    pub remaining: u64,
    pub after_next: i64,
    pub alert: Alert,
    pub can_reserve: bool,
}
impl Estimate {
    pub const fn live_allowed(&self) -> bool {
        false
    }
}
fn valid_id(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub fn assess(i: &Input<'_>) -> Result<Estimate, Reject> {
    let (Some(snapshot), Some(observed), Some(expiry), Some(bound)) =
        (i.snapshot, i.observed_ms, i.expires_ms, i.untracked_bound)
    else {
        return Err(Reject::MissingOrStale);
    };
    if [snapshot, observed, expiry, bound, i.now_ms]
        .iter()
        .any(|n| *n > MAX_SAFE)
        || !i
            .now_ms
            .checked_sub(observed)
            .is_some_and(|age| age <= 3_600_000)
        || !expiry
            .checked_sub(i.now_ms)
            .is_some_and(|valid| valid > 86_400_000)
        || !i.eligible
        || !i.account_matched
        || !i.ledger_complete
        || !i.inventory_complete
    {
        return Err(Reject::MissingOrStale);
    }
    if i.charges.len().saturating_add(i.reservations.len()) > 10_000 {
        return Err(Reject::InvalidLedger);
    }
    let mut seen = BTreeSet::new();
    let mut debit = bound;
    for d in i.charges.iter().chain(i.reservations) {
        if !valid_id(d.id) || !seen.insert(d.id) || d.microusd > MAX_SAFE {
            return Err(Reject::InvalidLedger);
        }
        debit = debit
            .checked_add(d.microusd)
            .filter(|n| *n <= MAX_SAFE)
            .ok_or(Reject::Overflow)?;
    }
    let remaining = snapshot.saturating_sub(debit);
    let after_next = remaining as i64 - RESERVE as i64;
    let alert = if after_next < FLOOR as i64 {
        Alert::Block
    } else if after_next <= CRITICAL as i64 {
        Alert::Critical
    } else if after_next <= WARNING as i64 {
        Alert::Warning
    } else {
        Alert::Normal
    };
    Ok(Estimate {
        remaining,
        after_next,
        alert,
        can_reserve: after_next >= FLOOR as i64 && i.reservations.is_empty(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Input<'static> {
        Input {
            snapshot: Some(185_350_000),
            observed_ms: Some(1000),
            expires_ms: Some(200_000_000),
            now_ms: 1000,
            eligible: true,
            account_matched: true,
            ledger_complete: true,
            inventory_complete: true,
            untracked_bound: Some(0),
            charges: &[],
            reservations: &[],
        }
    }
    #[test]
    fn full_reserve_and_disabled() {
        let r = assess(&base()).unwrap();
        assert_eq!(r.after_next, 184_780_000);
        assert!(r.can_reserve);
        assert!(!r.live_allowed());
    }
    #[test]
    fn missing_stale_and_expiring() {
        let mut i = base();
        i.untracked_bound = None;
        assert_eq!(assess(&i), Err(Reject::MissingOrStale));
        let mut i = base();
        i.now_ms = 3_601_001;
        assert_eq!(assess(&i), Err(Reject::MissingOrStale));
        let mut i = base();
        i.expires_ms = Some(86_401_000);
        assert_eq!(assess(&i), Err(Reject::MissingOrStale));
        let mut i = base();
        i.inventory_complete = false;
        assert_eq!(assess(&i), Err(Reject::MissingOrStale));
    }
    #[test]
    fn thresholds_include_next_job() {
        for (balance, alert) in [
            (50_570_000, Alert::Warning),
            (25_570_000, Alert::Critical),
            (10_569_999, Alert::Block),
        ] {
            let mut i = base();
            i.snapshot = Some(balance);
            assert_eq!(assess(&i).unwrap().alert, alert);
        }
        let mut i = base();
        i.snapshot = Some(10_570_000);
        assert!(assess(&i).unwrap().can_reserve);
    }
    #[test]
    fn ledger_and_concurrency() {
        let charges = [Debit {
            id: "a",
            microusd: 1_000_000,
        }];
        let reservations = [Debit {
            id: "b",
            microusd: RESERVE,
        }];
        let i = Input {
            charges: &charges,
            reservations: &reservations,
            untracked_bound: Some(2_000_000),
            ..base()
        };
        let r = assess(&i).unwrap();
        assert_eq!(r.remaining, 181_780_000);
        assert!(!r.can_reserve);
    }
    #[test]
    fn duplicate_overflow() {
        let rows = [Debit {
            id: "a",
            microusd: 1,
        }];
        assert_eq!(
            assess(&Input {
                charges: &rows,
                reservations: &rows,
                ..base()
            }),
            Err(Reject::InvalidLedger)
        );
        assert_eq!(
            assess(&Input {
                charges: &rows,
                untracked_bound: Some(MAX_SAFE),
                ..base()
            }),
            Err(Reject::Overflow)
        );
    }
}
