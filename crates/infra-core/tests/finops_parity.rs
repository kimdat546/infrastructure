use infra_core::finops::ProviderStatus;
use infra_core::finops_report::*;

fn status(s: &str) -> ProviderStatus {
    match s {
        "available" => ProviderStatus::Available,
        "partial" => ProviderStatus::Partial,
        "unavailable" => ProviderStatus::Unavailable,
        "not_configured" => ProviderStatus::NotConfigured,
        _ => panic!("unexpected status"),
    }
}

fn ep(s: &str) -> Endpoint {
    match s {
        "ok" => Endpoint::Ok,
        "denied" => Endpoint::Denied,
        "unavailable" => Endpoint::Unavailable,
        _ => panic!("unexpected endpoint"),
    }
}

fn opt<T: std::str::FromStr>(s: &str) -> Option<T> {
    if s == "~" {
        None
    } else {
        Some(s.parse().ok().expect("fixture value"))
    }
}

fn amt(s: &str) -> Option<Amounts> {
    if s == "~" {
        return None;
    }
    let f: Vec<_> = s.split(',').collect();
    Some(Amounts {
        gross: opt(f[0]),
        discount: opt(f[1]),
        net: opt(f[2]),
    })
}

fn metric_rows(s: &str) -> Vec<MetricRow> {
    if s == "~" || s.is_empty() {
        return vec![];
    }
    s.split(';')
        .map(|r| {
            let f: Vec<_> = r.split(',').collect();
            let mut metrics = [None; 9];
            metrics[0] = opt(f[1]);
            metrics[1] = opt(f[2]);
            MetricRow {
                ts: opt(f[0]),
                metrics,
            }
        })
        .collect()
}

#[test]
fn reference_projections() {
    let fixture = include_str!("../../../fixtures/migration/finops-parity.tsv");
    let mut counts = [0; 3];
    for line in fixture.lines() {
        let f: Vec<_> = line.split('\t').collect();
        match f[0] {
            "github" => {
                counts[0] += 1;
                let rows: Vec<_> = f[4]
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(|r| {
                        let x: Vec<_> = r.split(',').collect();
                        GitHubRow {
                            date: x[0],
                            dimensions: [x[1], x[2], x[3]].map(|v| (v != "~").then_some(v)),
                            quantity: opt(x[4]),
                            amounts: Amounts {
                                gross: opt(x[5]),
                                discount: opt(x[6]),
                                net: opt(x[7]),
                            },
                        }
                    })
                    .collect();
                let r = github_usage(opt(f[2]), 2026, 12, Some(&rows), f[3] == "true");
                assert_eq!(r.status, status(f[5]), "{line}");
                assert_eq!(r.endpoint, ep(f[6]), "{line}");
                assert_eq!(
                    r.coverage,
                    match f[7] {
                        "~" => None,
                        "reported_rows_valid" => Some(true),
                        "partial_or_empty" => Some(false),
                        _ => panic!("coverage"),
                    },
                    "{line}"
                );
                assert_eq!(r.reported_totals, amt(f[8]), "{line}");
                assert_eq!(r.returned_totals, amt(f[9]), "{line}");
                assert_eq!(r.quota, f[10] == "true");
                assert_eq!(r.remaining_credit_usd, opt(f[11]));
                assert_eq!(r.invoice_usd, opt(f[12]));
                assert!(r.currency.is_none() && f[13] == "~");
            }
            "cloudflare" => {
                counts[1] += 1;
                let rows = metric_rows(f[4]);
                let subscriptions = [Subscription {
                    currency: Some("USD"),
                    price: Some(0.0),
                }];
                let r = cloudflare(CloudflareInput {
                    http: opt(f[2]),
                    start: 1797292800,
                    end: 1797465600,
                    usage: (f[4] != "~").then_some(UsageRows::Wrapped {
                        rows: &rows,
                        declared: opt(f[3]),
                    }),
                    subscriptions: Some(&subscriptions),
                    subscription_total_count: Some(1),
                    history: Endpoint::Ok,
                    credits: Endpoint::Ok,
                });
                assert_eq!(r.status, status(f[5]), "{line}");
                assert_eq!(r.endpoint, ep(f[6]), "{line}");
                assert_eq!(r.coverage.as_ref().map(|c| c.complete), opt(f[7]));
                assert_eq!(r.coverage.as_ref().map(|c| c.invalid_rows), opt(f[8]));
                assert_eq!(r.coverage.as_ref().map(|c| c.truncated), opt(f[9]));
                if let Some(c) = r.coverage {
                    assert_eq!(c.days, metric_rows(f[10]), "{line}");
                } else {
                    assert_eq!(f[10], "~");
                }
                assert_eq!(r.subscription_sum_usd, opt(f[11]));
                assert_eq!(r.quota, f[12] == "true");
                assert_eq!(r.invoice_usd, opt(f[13]));
            }
            "combined" => {
                counts[2] += 1;
                let github = match f[2] {
                    "both_available" => ProviderStatus::Available,
                    "one_unavailable" => ProviderStatus::Unavailable,
                    "not_configured" => ProviderStatus::NotConfigured,
                    _ => panic!("scenario"),
                };
                let r = combined(github, ProviderStatus::Available);
                assert_eq!(r.status, status(f[3]));
                assert_eq!(r.github, status(f[4]));
                assert_eq!(r.cloudflare, status(f[5]));
                assert_eq!(r.quota, f[6] == "true");
                assert_eq!(r.spending_guard_verified, f[7] == "true");
                assert_eq!(r.new_jobs_allowed, f[8] == "true");
                assert_eq!(r.invoice_usd, opt(f[9]));
            }
            _ => panic!("provider"),
        }
    }
    assert_eq!(counts, [6, 7, 3]);
}

#[test]
fn nine_metrics_and_subscription_currency() {
    let rows = [MetricRow {
        ts: Some(0),
        metrics: [Some(0.5); 9],
    }];
    let subs = [Subscription {
        currency: Some("EUR"),
        price: Some(1.0),
    }];
    let r = cloudflare(CloudflareInput {
        http: Some(200),
        start: 0,
        end: 86400,
        usage: Some(UsageRows::Array(&rows)),
        subscriptions: Some(&subs),
        subscription_total_count: Some(1),
        history: Endpoint::Ok,
        credits: Endpoint::Ok,
    });
    assert_eq!(r.coverage.unwrap().days[0].metrics, [Some(0.5); 9]);
    assert_eq!(r.subscription_sum_usd, None);
    assert!(!r.quota);
}
