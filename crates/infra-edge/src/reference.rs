//! Context for adaptive Workers analytics only. This cannot authorize spending.
use crate::history::DAY;
use serde_json::{Value, json};

// Owner-reported plan. https://developers.cloudflare.com/workers/platform/limits/
const FREE_REQUESTS: u32 = 100_000;
const THRESHOLDS: [u32; 3] = [70, 90, 100];

pub fn daily(observed: u32, now: u32, requests: i32) -> Option<Value> {
    let count = u32::try_from(requests).ok()?;
    let reset = (observed - observed % DAY).checked_add(DAY)?;
    if observed > now || observed % DAY < 60 {
        return None;
    }
    let threshold = THRESHOLDS
        .into_iter()
        .rev()
        .find(|&pct| u64::from(count) * 100 >= u64::from(FREE_REQUESTS) * u64::from(pct));
    Some(json!({
      "basis":"owner_reported_workers_free","daily_requests":FREE_REQUESTS,
      "reset_unix":reset,"window_closed":now>=reset,
      "threshold_pct":threshold,"verified_remaining":null
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    const T: u32 = DAY * 21000 + 120;
    #[test]
    fn uses_project_thresholds() {
        let policy: Value =
            serde_json::from_str(include_str!("../../../policies/costs.json")).unwrap();
        assert_eq!(policy["alert_percent"], json!(THRESHOLDS));
        for (n, threshold) in [
            (0, None),
            (69999, None),
            (70000, Some(70)),
            (89999, Some(70)),
            (90000, Some(90)),
            (99999, Some(90)),
            (100000, Some(100)),
            (i32::MAX, Some(100)),
        ] {
            let v = daily(T, T, n).unwrap();
            assert_eq!(v["threshold_pct"], json!(threshold));
            assert!(v["verified_remaining"].is_null());
        }
    }
    #[test]
    fn utc_rollover_precedes_general_staleness() {
        let next = T - T % DAY + DAY;
        assert_eq!(
            daily(next - 1, next - 1, 1).unwrap()["window_closed"],
            false
        );
        assert_eq!(daily(next - 1, next, 1).unwrap()["window_closed"], true);
        assert_eq!(daily(next - 1, next, 1).unwrap()["reset_unix"], next);
        for (t, n, x) in [
            (T, T - 1, 0),
            (T, T, -1),
            (next + 59, next + 59, 0),
            (u32::MAX, u32::MAX, 1),
        ] {
            assert!(daily(t, n, x).is_none());
        }
    }
}
