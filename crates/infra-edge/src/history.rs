//! Thirty complete account-day aggregates. One vector per request-local Wasm instance.
//! A day older than the analytics retention window is `(date, -1, -1, -1)` and is
//! emitted as JSON `null` values. It is never turned into zero, and unavailable
//! days may only precede available ones (retention is a contiguous recent window).
use serde_json::{Value, json};
pub const DAY: u32 = 86400;
pub type Point = (u32, i32, i32, i32);
pub fn unavailable((_, requests, errors, subrequests): Point) -> bool {
    requests == -1 && errors == -1 && subrequests == -1
}
pub fn valid(observed: u32, i: usize, point: Point) -> bool {
    let (date, requests, errors, subrequests) = point;
    i < 30
        && observed >= 1_700_000_000
        && date == observed - observed % DAY - (30 - i as u32) * DAY
        && (unavailable(point) || ((0..=requests).contains(&errors) && subrequests >= 0))
}
/// Valid points in order, with no unavailable day after an available one.
pub fn complete(observed: u32, days: &[Point]) -> bool {
    days.len() == 30
        && days.iter().enumerate().all(|(i, &d)| valid(observed, i, d))
        && days
            .windows(2)
            .all(|w| unavailable(w[0]) || !unavailable(w[1]))
}
pub fn to_json(days: &[Point]) -> Value {
    Value::Array(
        days.iter()
            .map(|&p| {
                if unavailable(p) {
                    json!([p.0, null, null, null])
                } else {
                    json!([p.0, p.1, p.2, p.3])
                }
            })
            .collect(),
    )
}
#[cfg(target_arch = "wasm32")]
thread_local! {
    static DAYS:std::cell::RefCell<Vec<Point>>=const {std::cell::RefCell::new(Vec::new())};
}
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn push_day(observed: u32, date: u32, requests: i32, errors: i32, subs: i32) -> u32 {
    DAYS.with_borrow_mut(|days| {
        let point = (date, requests, errors, subs);
        if !valid(observed, days.len(), point)
            || days
                .last()
                .is_some_and(|&prev| !unavailable(prev) && unavailable(point))
        {
            return 0;
        }
        days.push(point);
        1
    })
}
#[cfg(target_arch = "wasm32")]
pub fn finish(observed: u32) -> Option<Value> {
    let days = DAYS.take();
    complete(observed, &days).then(|| to_json(&days))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_utc_days_only() {
        let midnight = 21000 * DAY;
        assert!(valid(midnight, 0, (midnight - 30 * DAY, 0, 0, 9)));
        assert!(valid(midnight + DAY - 1, 29, (midnight - DAY, 1, 1, 0)));
        for (i, date) in [
            (0, midnight - DAY),
            (30, midnight),
            (29, midnight - DAY + 1),
        ] {
            assert!(!valid(midnight, i, (date, 1, 0, 0)));
        }
    }
    #[test]
    fn reject_bad_counts() {
        let end = 21000 * DAY;
        for (a, b, c) in [(1, 2, 0), (0, -1, 0), (-1, 0, 0), (0, 0, -1), (-1, -1, 0)] {
            assert!(!valid(end, 29, (end - DAY, a, b, c)));
        }
    }
    fn series(observed: u32, missing: usize) -> Vec<Point> {
        let midnight = observed - observed % DAY;
        (0..30)
            .map(|i| {
                let date = midnight - (30 - i as u32) * DAY;
                if i < missing {
                    (date, -1, -1, -1)
                } else {
                    (date, 5, 1, 2)
                }
            })
            .collect()
    }
    #[test]
    fn retention_gap_is_null_never_zero() {
        let t = 21000 * DAY + 3600;
        let days = series(t, 22);
        assert!(complete(t, &days));
        let v = to_json(&days);
        assert_eq!(v[21], json!([days[21].0, null, null, null]));
        assert_eq!(v[22], json!([days[22].0, 5, 1, 2]));
        assert!(complete(t, &series(t, 0)));
        assert!(complete(t, &series(t, 30)));
    }
    #[test]
    fn unavailable_days_only_before_available_ones() {
        let t = 21000 * DAY + 3600;
        let mut days = series(t, 0);
        days[10] = (days[10].0, -1, -1, -1);
        assert!(!complete(t, &days));
        assert!(!complete(t, &days[..29]));
    }
}
