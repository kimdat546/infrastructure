//! Strictly recognize the integration suite’s expected libtest results. No child-controlled
//! text goes to disk, to the terminal, or into the receipt.
use super::{Error, Result, recipe};

pub const NAMES: [&str; 2] = [
    "nine_metrics_and_subscription_currency",
    "reference_projections",
];

pub const HEADER: &str = "running 2 tests";
pub const SUMMARY: &str =
    "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in ";

// Only the strict output recognizer can mint success evidence.
#[derive(Debug, PartialEq, Eq)]
pub struct Verified(());

impl Verified {
    pub fn names(self) -> Vec<String> {
        NAMES.map(str::to_owned).into()
    }
}

pub fn verify(bytes: &[u8]) -> Result<Verified> {
    let mut lines = std::str::from_utf8(bytes)
        .map_err(|_| Error::Evidence)?
        .trim()
        .lines();
    if lines.next() != Some(HEADER) {
        return Err(Error::Evidence);
    }
    for name in NAMES {
        if lines.next() != Some(format!("test {name} ... ok").as_str()) {
            return Err(Error::Evidence);
        }
    }
    if lines.next() != Some("")
        || !lines
            .next()
            .and_then(|line| line.strip_prefix(SUMMARY))
            .and_then(|s| s.strip_suffix('s'))
            .and_then(|s| s.parse::<f64>().ok())
            .is_some_and(|s| (0.0..=f64::from(recipe::WALL_SECS)).contains(&s))
        || lines.next().is_some()
    {
        return Err(Error::Evidence);
    }
    Ok(Verified(()))
}

#[test]
fn requires_both_named_results_and_exact_summary() {
    let mut text = String::from("running 2 tests\n");
    for name in NAMES {
        text.push_str(&format!("test {name} ... ok\n"));
    }
    text.push_str("\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n");
    verify(text.as_bytes()).unwrap();
    for bad in [
        text.replace(NAMES[1], NAMES[0]),
        text.replace("0 ignored", "1 ignored"),
        text.replace("0 failed", "1 failed"),
        text.replace("... ok", "... skipped"),
        text.replace("2 passed", "0 passed"),
        format!("{text}extra"),
    ] {
        assert_eq!(verify(bad.as_bytes()), Err(Error::Evidence))
    }
}
