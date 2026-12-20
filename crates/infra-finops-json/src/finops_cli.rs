//! Explicit native FinOps command dispatch. Environment and clock injected for tests.
use crate::adapter::{self, Date, Error, Transport};
use crate::wire::{self, CloudflareContext, GitHubContext};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub enum Scope {
    Github,
    Cloudflare,
    Both,
}

struct Clock {
    today: Date,
    stamp: String,
}

impl Clock {
    fn from_epoch(seconds: u64, millis: u32) -> Result<Self, Error> {
        let mut days = seconds / 86400;
        let mut year = 1970_u16;
        let leap =
            |y: u16| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        loop {
            let length = if leap(year) { 366 } else { 365 };
            if days < length {
                break;
            }
            days -= length;
            if year == 9999 {
                return Err(Error::InvalidConfig);
            }
            year += 1;
        }
        let lengths = [
            31,
            if leap(year) { 29 } else { 28 },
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
        let mut month = 1;
        for length in lengths {
            if days < length {
                break;
            }
            days -= length;
            month += 1;
        }
        let today = Date::new(year, month, days as u8 + 1)?;
        let t = seconds % 86400;
        if millis > 999 {
            return Err(Error::InvalidConfig);
        }
        let stamp = format!(
            "{}T{:02}:{:02}:{:02}.{millis:03}Z",
            today.iso(),
            t / 3600,
            t / 60 % 60,
            t % 60
        );
        Ok(Self { today, stamp })
    }

    fn current() -> Result<Self, Error> {
        let duration = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::InvalidConfig)?;
        Self::from_epoch(duration.as_secs(), duration.subsec_millis())
    }
}

fn parse_date(s: &str) -> Result<Date, Error> {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return Err(Error::InvalidConfig);
    }
    let y = s[..4].parse().map_err(|_| Error::InvalidConfig)?;
    let m = s[5..7].parse().map_err(|_| Error::InvalidConfig)?;
    let d = s[8..].parse().map_err(|_| Error::InvalidConfig)?;
    Date::new(y, m, d)
}

fn github(
    t: &mut impl Transport,
    now: &Clock,
    env: &mut impl FnMut(&str) -> Result<Option<String>, Error>,
) -> Result<Value, Error> {
    let username = env("GITHUB_BILLING_USERNAME")?.ok_or(Error::InvalidConfig)?;
    let token = env("GH_BILLING_TOKEN")?.ok_or(Error::InvalidConfig)?;
    let iso = now.today.iso();
    let year = env("GITHUB_BILLING_YEAR")?.unwrap_or_else(|| iso[..4].to_owned());
    let month = env("GITHUB_BILLING_MONTH")?.unwrap_or_else(|| iso[5..7].to_owned());
    if year.len() != 4
        || !year.bytes().all(|b| b.is_ascii_digit())
        || !(1..=2).contains(&month.len())
        || !month.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(Error::InvalidConfig);
    }
    let c = GitHubContext {
        username: &username,
        secret: &token,
        year: year.parse().map_err(|_| Error::InvalidConfig)?,
        month: month.parse().map_err(|_| Error::InvalidConfig)?,
        collected_at: &now.stamp,
    };
    adapter::collect_github(t, &c, now.today)
}

fn canonical_summary_month(value: &str) -> Result<(u16, u8), Error> {
    let b = value.as_bytes();
    if b.len() != 7 || b[4] != b'-' || !b[..4].iter().chain(&b[5..]).all(u8::is_ascii_digit) {
        return Err(Error::InvalidConfig);
    }
    let year = value[..4].parse().map_err(|_| Error::InvalidConfig)?;
    let month = value[5..].parse().map_err(|_| Error::InvalidConfig)?;
    Date::new(year, month, 1)?;
    Ok((year, month))
}

/// Explicit, sanitized CI verification of a single personal summary. The
/// workflow approval, owner identity and reviewed branch revision are external gates.
pub fn check_github_summary_in_actions(period: &str) -> Value {
    let checked_month = if period == "2026-12" {
        canonical_summary_month(period)
    } else {
        Err(Error::InvalidConfig)
    };
    let result = (|| -> Result<Value, Error> {
        let (year, month) = checked_month?;
        // These checks prevent accidental use in another job. Workflow-level
        // checks remain authoritative for the hosted run and token envelope.
        for (key, expected) in [
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REPOSITORY", "kimdat546/infrastructure"),
            ("GITHUB_REPOSITORY_OWNER", "kimdat546"),
            ("GITHUB_ACTOR", "kimdat546"),
            ("GITHUB_TRIGGERING_ACTOR", "kimdat546"),
            ("GITHUB_REF", "refs/heads/ops/billing-read-once"),
            ("GITHUB_RUN_ATTEMPT", "1"),
            (
                "GITHUB_WORKFLOW_REF",
                "kimdat546/infrastructure/.github/workflows/billing-read-once.yml@refs/heads/ops/billing-read-once",
            ),
        ] {
            if std::env::var(key).ok().as_deref() != Some(expected) {
                return Err(Error::InvalidConfig);
            }
        }
        if std::env::var("RUNNER_DEBUG").ok().as_deref() == Some("1") {
            return Err(Error::InvalidConfig);
        }
        let now = Clock::current()?;
        let token = std::env::var("GH_BILLING_TOKEN").map_err(|_| Error::InvalidConfig)?;
        let context = GitHubContext {
            username: "kimdat546",
            secret: &token,
            year,
            month,
            collected_at: &now.stamp,
        };
        adapter::check_github_summary_once(
            &mut crate::curl_transport::SummaryOnceCurl::new()?,
            &context,
            now.today,
        )
    })();
    result.unwrap_or_else(|_| {
        json!({"status":"malformed","scope":null,"month":checked_month.ok().map(|_|period),
            "sku_count":null,"zero_net_present":null})
    })
}

fn cloudflare(
    t: &mut impl Transport,
    now: &Clock,
    env: &mut impl FnMut(&str) -> Result<Option<String>, Error>,
) -> Result<Value, Error> {
    let account = env("CLOUDFLARE_ACCOUNT_ID")?.ok_or(Error::InvalidConfig)?;
    let token = env("CLOUDFLARE_BILLING_TOKEN")?.ok_or(Error::InvalidConfig)?;
    let until = env("BILLING_UNTIL")?
        .map(|v| parse_date(&v))
        .transpose()?
        .unwrap_or(now.today);
    let mut default_since = until;
    for _ in 0..7 {
        default_since = default_since.previous();
    }
    let since = env("BILLING_SINCE")?
        .map(|v| parse_date(&v))
        .transpose()?
        .unwrap_or(default_since);
    let c = CloudflareContext {
        secret: &token,
        since,
        until,
        collected_at: &now.stamp,
    };
    adapter::collect_cloudflare(t, &account, &c, now.today)
}

fn collect(
    scope: Scope,
    t: &mut impl Transport,
    now: &Clock,
    mut env: impl FnMut(&str) -> Result<Option<String>, Error>,
) -> Result<Value, Error> {
    match scope {
        Scope::Github => github(t, now, &mut env),
        Scope::Cloudflare => cloudflare(t, now, &mut env),
        Scope::Both => {
            let g = github(t, now, &mut env);
            let c = cloudflare(t, now, &mut env);
            Ok(wire::combined(&now.stamp, Some(g), Some(c)))
        }
    }
}

/// Called only by the exact explicit --live CLI invocation; not used in CI.
/// Approval and scoped credentials are external requirements, not inferred.
#[cfg(unix)]
pub fn collect_live(scope: Scope) -> Result<Value, Error> {
    let now = Clock::current()?;
    collect(
        scope,
        &mut crate::curl_transport::CurlTransport,
        &now,
        |key| {
            std::env::var_os(key)
                .map(|v| v.into_string().map_err(|_| Error::InvalidConfig))
                .transpose()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::{Reply, Request, Route};

    struct Mock {
        routes: Vec<Route>,
        tokens: Vec<String>,
    }

    impl Transport for Mock {
        fn get(&mut self, r: &Request<'_>) -> Result<Reply, Error> {
            self.routes.push(r.route());
            self.tokens.push(r.bearer().to_owned());
            assert!(r.url().starts_with("https://"));
            Err(Error::Timeout)
        }
    }

    #[test]
    fn clock_and_default_dates() {
        let c = Clock::from_epoch(1797508800, 0).unwrap();
        assert_eq!(c.stamp, "2026-12-17T12:00:00.000Z");
        assert!(parse_date("2026-02-30").is_err());
        assert!(parse_date("2024-02-29").is_ok());
        assert!(parse_date("2026-1-01").is_err());
    }

    #[test]
    fn dispatch_isolates_credentials_and_failure() {
        let now = Clock::from_epoch(1797508800, 0).unwrap();
        let mut t = Mock {
            routes: vec![],
            tokens: vec![],
        };
        let result = collect(Scope::Both, &mut t, &now, |k| {
            Ok(match k {
                "GITHUB_BILLING_USERNAME" => Some("fixture-user".into()),
                "GH_BILLING_TOKEN" => Some("fixture-github".into()),
                "CLOUDFLARE_ACCOUNT_ID" => Some("0".repeat(32)),
                "CLOUDFLARE_BILLING_TOKEN" => Some("fixture-cloudflare".into()),
                _ => None,
            })
        })
        .unwrap();
        assert_eq!(t.routes.len(), 6);
        assert_eq!(t.tokens[..2], ["fixture-github"; 2]);
        assert_eq!(t.tokens[2..], ["fixture-cloudflare"; 4]);
        assert_eq!(result["status"], "partial");
        assert_eq!(result["new_potentially_billable_jobs_allowed"], false);
        assert!(!result.to_string().contains("fixture-github"));
        assert!(!result.to_string().contains("fixture-cloudflare"));
        let mut t = Mock {
            routes: vec![],
            tokens: vec![],
        };
        assert!(collect(Scope::Github, &mut t, &now, |_| Ok(None)).is_err());
        assert!(t.routes.is_empty());
    }
}
