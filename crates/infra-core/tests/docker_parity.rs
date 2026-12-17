//! Compare the typed Rust domain with a generated, checked-in JS oracle.
use infra_core::compute::{RateBasis, Size, estimate};
use infra_core::credit::{Alert, Input, assess};

const FIXTURE: &str = include_str!("../../../fixtures/migration/docker-parity.tsv");

#[test]
fn generated_docker_parity() {
    let mut rates = 0;
    let mut credits = 0;
    for line in FIXTURE.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["rate", size, seconds, foundation, lifecycle] => {
                let size = match *size {
                    "micro" => Size::Micro,
                    "small" => Size::Small,
                    "medium" => Size::Medium,
                    "large" => Size::Large,
                    "xl" => Size::Xl,
                    _ => panic!("unknown size in fixture"),
                };
                let seconds = seconds.parse::<u64>().unwrap();
                for (basis, expected) in [
                    (RateBasis::FoundationRoundedHourly, foundation),
                    (RateBasis::LifecycleConsolePerSecond, lifecycle),
                ] {
                    assert_eq!(
                        estimate(size, seconds, basis).unwrap().value(),
                        expected.parse::<u64>().unwrap(),
                        "{line}"
                    );
                    rates += 1;
                }
            }
            [
                "credit",
                snapshot,
                untracked,
                remaining,
                after,
                alert,
                can_reserve,
            ] => {
                let i = Input {
                    snapshot: Some(snapshot.parse().unwrap()),
                    observed_ms: Some(1000),
                    expires_ms: Some(200000000),
                    now_ms: 1000,
                    eligible: true,
                    account_matched: true,
                    ledger_complete: true,
                    inventory_complete: true,
                    untracked_bound: Some(untracked.parse().unwrap()),
                    charges: &[],
                    reservations: &[],
                };
                let r = assess(&i).unwrap();
                let expected_alert = match *alert {
                    "normal" => Alert::Normal,
                    "warning" => Alert::Warning,
                    "critical" => Alert::Critical,
                    "block" => Alert::Block,
                    _ => panic!("unknown alert in fixture"),
                };
                assert_eq!(r.remaining, remaining.parse::<u64>().unwrap(), "{line}");
                assert_eq!(r.after_next, after.parse::<i64>().unwrap(), "{line}");
                assert_eq!(r.alert, expected_alert, "{line}");
                assert_eq!(
                    r.can_reserve,
                    can_reserve.parse::<bool>().unwrap(),
                    "{line}"
                );
                assert!(!r.live_allowed());
                credits += 1;
            }
            _ => panic!("invalid fixture row: {line}"),
        }
    }
    assert_eq!(rates, 40);
    assert_eq!(credits, 22);
}
