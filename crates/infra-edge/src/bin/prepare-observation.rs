//! Offline collector adapter. Accept only a pre-scoped provider aggregate and GraphQL rows.
//! Stdout is private input to the D1 uploader. Reject the whole observation on any gap.
use infra_edge::{
    history::{DAY, Point, valid},
    providers, traffic,
};
use serde_json::{Value, json};
use std::io::{self, Read};
use std::time::{SystemTime, UNIX_EPOCH};

fn utc_date(epoch: u32) -> String {
    let mut day = epoch / DAY;
    let mut year = 1970;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let size = 365 + u32::from(leap);
        if day < size {
            let months = [
                31,
                28 + u32::from(leap),
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            for (i, length) in months.into_iter().enumerate() {
                if day < length {
                    return format!("{year}-{:02}-{:02}", i + 1, day + 1);
                }
                day -= length;
            }
        }
        day -= size;
        year += 1;
    }
}
fn read_days(observed: u32, rows: &[Value]) -> Option<Vec<Point>> {
    if rows.len() != 30 || observed < 1_700_000_000 {
        return None;
    }
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let date = observed - observed % DAY - (30 - i as u32) * DAY;
            if row["dimensions"]["date"].as_str()? != utc_date(date) {
                return None;
            }
            let metric = |k: &str| i32::try_from(row["sum"][k].as_u64()?).ok();
            let point = (
                date,
                metric("requests")?,
                metric("errors")?,
                metric("subrequests")?,
            );
            valid(observed, i, point).then_some(point)
        })
        .collect()
}
fn prepare(input: &Value, now: u32) -> Option<Value> {
    let raw = input["inventory"].as_array()?;
    if raw.len() != 25 {
        return None;
    }
    let observed = u32::try_from(raw[0].as_u64()?).ok()?;
    if now.checked_sub(observed)? > 600 {
        return None;
    }
    let n = raw[1..]
        .iter()
        .map(|x| i32::try_from(x.as_i64()?).ok())
        .collect::<Option<Vec<_>>>()?;
    providers(
        observed,
        now,
        n[..7].try_into().ok()?,
        n[7..10].try_into().ok()?,
        n[10..14].try_into().ok()?,
        n[14..18].try_into().ok()?,
    )?;
    traffic(observed, n[18..].try_into().ok()?)?;
    let days = read_days(observed, input["rows"].as_array()?)?;
    Some(json!({"inventory":raw,"days":days}))
}
fn run() -> Option<Value> {
    let mut data = Vec::new();
    io::stdin().take(32769).read_to_end(&mut data).ok()?;
    if data.len() > 32768 {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    prepare(&serde_json::from_slice(&data).ok()?, now.try_into().ok()?)
}
fn main() {
    if let Some(record) = run() {
        println!("{record}");
    } else {
        eprintln!("Invalid provider snapshot. No data prepared.");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(1709164800), "2024-02-29");
        assert_eq!(utc_date(4107542400), "2100-03-01");
    }
    fn sample() -> Value {
        let t = 21000 * DAY + 75;
        let rows:Vec<_>=(1..=30).rev().map(|i|json!({"dimensions":{"date":utc_date(t-i*DAY)},"sum":{"requests":12,"errors":1,"subrequests":4}})).collect();
        json!({"inventory":[t,5,1,2,0,1,1,0,2,4,1,2,1,1,0,0,-1,0,1,10,1,1,5,0,1],"rows":rows})
    }
    #[test]
    fn requires_fresh_and_consistent() {
        let t = 21000 * DAY + 75;
        let mut input = sample();
        assert!(prepare(&input, t + 600).is_some());
        assert!(prepare(&input, t + 601).is_none());
        assert!(prepare(&input, t - 1).is_none());
        input["inventory"][12] = json!(2);
        assert!(prepare(&input, t).is_none());
    }
    #[test]
    fn reject_partial_or_repeated_dates() {
        let mut input = sample();
        input["rows"][1] = input["rows"][0].clone();
        assert!(prepare(&input, 21000 * DAY + 75).is_none());
        input["rows"].as_array_mut().unwrap().pop();
        assert!(prepare(&input, 21000 * DAY + 75).is_none());
    }
}
