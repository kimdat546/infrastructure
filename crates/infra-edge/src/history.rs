//! Thirty complete account-day aggregates. One vector per request-local Wasm instance.
pub const DAY: u32 = 86400;
pub type Point = (u32, i32, i32, i32);
pub fn valid(observed: u32, i: usize, (date, requests, errors, subrequests): Point) -> bool {
    i < 30
        && observed >= 1_700_000_000
        && date == observed - observed % DAY - (30 - i as u32) * DAY
        && (0..=requests).contains(&errors)
        && subrequests >= 0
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
        if !valid(observed, days.len(), point) {
            return 0;
        }
        days.push(point);
        1
    })
}
#[cfg(target_arch = "wasm32")]
pub fn finish(observed: u32) -> Option<Vec<Point>> {
    let days = DAYS.take();
    (days.len() == 30 && days.iter().enumerate().all(|(i, &d)| valid(observed, i, d)))
        .then_some(days)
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
        for (a, b, c) in [(1, 2, 0), (0, -1, 0), (-1, 0, 0), (0, 0, -1)] {
            assert!(!valid(end, 29, (end - DAY, a, b, c)));
        }
    }
}
