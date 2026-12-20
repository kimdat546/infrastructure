//! Strictly recognize the six expected libtest results. No child-controlled
//! text goes to disk, to the terminal, or into the receipt.
use super::{Error, Result};

const NAMES: [&str; 6] = [
    "discovery::tests::feature_availability_is_not_permission",
    "discovery::tests::names_are_not_identity",
    "finops::tests::combined_requires_both_available",
    "tests::execution_is_locked",
    "tests::money_addition_checks_overflow",
    "tests::unknown_is_not_observed_zero",
];

pub fn verify(bytes: &[u8]) -> Result<()> {
    let mut lines = std::str::from_utf8(bytes)
        .map_err(|_| Error::Evidence)?
        .trim()
        .lines();
    if lines.next() != Some("running 6 tests") {
        return Err(Error::Evidence);
    }
    for name in NAMES {
        if lines.next() != Some(format!("test {name} ... ok").as_str()) {
            return Err(Error::Evidence);
        }
    }
    let summary =
        "test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in ";
    if lines.next() != Some("")
        || !lines
            .next()
            .and_then(|line| line.strip_prefix(summary))
            .and_then(|s| s.strip_suffix('s'))
            .and_then(|s| s.parse::<f64>().ok())
            .is_some_and(|s| (0.0..=60.0).contains(&s))
        || lines.next().is_some()
    {
        return Err(Error::Evidence);
    }
    Ok(())
}

#[test]
fn requires_the_six_named_results_and_exact_summary() {
    let mut text = String::from("running 6 tests\n");
    for name in NAMES {
        text.push_str(&format!("test {name} ... ok\n"));
    }
    text.push_str("\ntest result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n");
    verify(text.as_bytes()).unwrap();
    for bad in [
        text.replace(NAMES[1], NAMES[2]),
        text.replace("0 ignored", "1 ignored"),
        text.replace("0 failed", "1 failed"),
        text.replace("... ok", "... skipped"),
        text.replace("6 passed", "0 passed"),
        format!("{text}extra"),
    ] {
        assert_eq!(verify(bad.as_bytes()), Err(Error::Evidence))
    }
}
