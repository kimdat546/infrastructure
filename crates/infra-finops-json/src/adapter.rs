//! Fixed, read-only provider requests and injectable transport.
use super::{Response, cloudflare_json, github_usage_json};
use serde_json::{Value, json};

const MAX_BODY: usize = 1024 * 1024;
const MAX_LINK: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    Network,
    Timeout,
    Redirect,
    Oversize,
    Protocol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    GithubUsage,
    GithubSummary,
    CloudflareSubscriptions,
    CloudflareUsage,
    CloudflareHistory,
    CloudflareCredits,
}

pub struct Request<'a> {
    route: Route,
    url: String,
    token: &'a str,
}

impl Request<'_> {
    pub fn route(&self) -> Route {
        self.route
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn bearer(&self) -> &str {
        self.token
    }
}

#[derive(Default)]
pub struct DiagnosticHeaders {
    pub rate_limit_zero: bool,
    pub accepted_plan_read: bool,
    pub retry_after_present: bool,
}

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub link: Option<String>,
    pub diagnostics: DiagnosticHeaders,
}

/// Implementations must enforce GET, TLS verification, no redirect/retry, 10s
/// total deadline, 5s connect deadline and a 1 MiB streaming body limit.
pub trait Transport {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error>;
}

fn token_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 4096
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

fn leap(y: u16) -> bool {
    y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))
}

fn month_days(y: u16, m: u8) -> u8 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, Error> {
        if !(2008..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=month_days(year, month)).contains(&day)
        {
            return Err(Error::InvalidConfig);
        }
        Ok(Self { year, month, day })
    }

    pub(crate) fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub(crate) fn seconds(self) -> i64 {
        let years: i64 = (1970..self.year)
            .map(|y| if leap(y) { 366 } else { 365 })
            .sum();
        let months: i64 = (1..self.month)
            .map(|m| i64::from(month_days(self.year, m)))
            .sum();
        (years + months + i64::from(self.day) - 1) * 86400
    }

    pub(crate) fn previous(self) -> Self {
        if self.day > 1 {
            return Self {
                day: self.day - 1,
                ..self
            };
        }
        let (year, month) = if self.month == 1 {
            (self.year - 1, 12)
        } else {
            (self.year, self.month - 1)
        };
        Self {
            year,
            month,
            day: month_days(year, month),
        }
    }
}

fn error_name(e: Error) -> &'static str {
    match e {
        Error::InvalidConfig => "invalid_config",
        Error::Network => "network",
        Error::Timeout => "timeout",
        Error::Redirect => "redirect",
        Error::Oversize => "oversize",
        Error::Protocol => "protocol",
    }
}

fn get(t: &mut impl Transport, r: Request<'_>) -> Result<Reply, Error> {
    let reply = t.get(&r)?;
    if !(100..=599).contains(&reply.status) {
        return Err(Error::Protocol);
    }
    if (300..=399).contains(&reply.status) {
        return Err(Error::Redirect);
    }
    if reply.body.len() > MAX_BODY || reply.link.as_ref().is_some_and(|s| s.len() > MAX_LINK) {
        return Err(Error::Oversize);
    }
    Ok(reply)
}

fn response(reply: &Result<Reply, Error>) -> Response<'_> {
    match reply {
        Ok(r) => Response {
            http: Some(r.status),
            body: &r.body,
        },
        Err(_) => Response {
            http: None,
            body: b"",
        },
    }
}

fn diagnostic(reply: &Result<Reply, Error>) -> Value {
    match reply {
        Ok(r) => json!({"http_status":r.status,"transport_error":null}),
        Err(e) => json!({"http_status":null,"transport_error":error_name(*e)}),
    }
}

pub(crate) fn valid_login(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= 39
        && username.as_bytes()[0].is_ascii_alphanumeric()
        && username.as_bytes()[username.len() - 1].is_ascii_alphanumeric()
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !username.contains("--")
}

fn github_request<'a>(
    username: &str,
    token: &'a str,
    year: u16,
    month: u8,
    today: Date,
    route: Route,
) -> Result<Request<'a>, Error> {
    if !valid_login(username) || !token_ok(token) || Date::new(year, month, 1)? > today {
        return Err(Error::InvalidConfig);
    }
    let suffix = match route {
        Route::GithubUsage => "",
        Route::GithubSummary => "/summary",
        _ => return Err(Error::InvalidConfig),
    };
    Ok(Request {
        route,
        url: format!(
            "https://api.github.com/users/{username}/settings/billing/usage{suffix}?year={year}&month={month}"
        ),
        token,
    })
}

fn github_requests(
    transport: &mut impl Transport,
    username: &str,
    token: &str,
    year: u16,
    month: u8,
    today: Date,
) -> Result<[Result<Reply, Error>; 2], Error> {
    let usage = github_request(username, token, year, month, today, Route::GithubUsage)?;
    let summary = github_request(username, token, year, month, today, Route::GithubSummary)?;
    Ok([get(transport, usage), get(transport, summary)])
}

pub fn github(
    transport: &mut impl Transport,
    username: &str,
    token: &str,
    year: u16,
    month: u8,
    today: Date,
) -> Result<Value, Error> {
    let [primary, summary] = github_requests(transport, username, token, year, month, today)?;
    let r = response(&primary);
    let mut report = github_usage_json(
        r.http,
        year,
        month,
        r.body,
        primary.as_ref().ok().and_then(|r| r.link.as_deref()),
        token,
    );
    let sr = response(&summary);
    report["summary_preview"] = super::github_summary_json(
        sr,
        username,
        year,
        month,
        summary.as_ref().ok().and_then(|r| r.link.as_deref()),
        token,
    );
    report["transport"] = json!({"usage":diagnostic(&primary),"summary":diagnostic(&summary)});
    Ok(report)
}

fn cloudflare_requests(
    transport: &mut impl Transport,
    account: &str,
    token: &str,
    since: Date,
    until: Date,
    today: Date,
) -> Result<[Result<Reply, Error>; 4], Error> {
    let span = until.seconds() - since.seconds();
    if account.len() != 32
        || !account.bytes().all(|b| b.is_ascii_hexdigit())
        || !token_ok(token)
        || until > today
        || !(86400..=31 * 86400).contains(&span)
    {
        return Err(Error::InvalidConfig);
    }
    let root = format!("https://api.cloudflare.com/client/v4/accounts/{account}");
    let q = format!(
        "/billing/usage?metrics=workersRequests%2CworkersKVReads&time_delta=day&limit=100&since={}T00%3A00%3A00Z&until={}T23%3A59%3A59.000Z",
        since.iso(),
        until.previous().iso()
    );
    let mut request = |route, suffix: &str| {
        get(
            transport,
            Request {
                route,
                url: format!("{root}{suffix}"),
                token,
            },
        )
    };
    let subs = request(Route::CloudflareSubscriptions, "/subscriptions");
    let usage = request(Route::CloudflareUsage, &q);
    let history = request(
        Route::CloudflareHistory,
        "/billing/history?page=1&per_page=20",
    );
    let credits = request(Route::CloudflareCredits, "/billing/credits");
    Ok([subs, usage, history, credits])
}

pub fn cloudflare(
    transport: &mut impl Transport,
    account: &str,
    token: &str,
    since: Date,
    until: Date,
    today: Date,
) -> Result<Value, Error> {
    let [subs, usage, history, credits] =
        cloudflare_requests(transport, account, token, since, until, today)?;
    let mut report = cloudflare_json(
        since.seconds(),
        until.seconds(),
        response(&usage),
        response(&subs),
        response(&history),
        response(&credits),
    );
    report["details"] = super::cloudflare_details(
        response(&subs),
        response(&history),
        response(&credits),
        token,
    );
    report["transport"] = json!({"subscriptions":diagnostic(&subs),"usage":diagnostic(&usage),"history":diagnostic(&history),"credits":diagnostic(&credits)});
    Ok(report)
}

fn wire_reply(r: &Result<Reply, Error>) -> crate::wire::WireReply<'_> {
    let reply = r.as_ref().ok();
    crate::wire::WireReply {
        response: response(r),
        link: reply.and_then(|r| r.link.as_deref()),
        rate_limit_zero: reply.is_some_and(|r| r.diagnostics.rate_limit_zero),
        accepted_plan_read: reply.is_some_and(|r| r.diagnostics.accepted_plan_read),
        retry_after_present: reply.is_some_and(|r| r.diagnostics.retry_after_present),
    }
}

pub fn collect_github(
    transport: &mut impl Transport,
    c: &crate::wire::GitHubContext<'_>,
    today: Date,
) -> Result<Value, Error> {
    let [usage, summary] =
        github_requests(transport, c.username, c.secret, c.year, c.month, today)?;
    Ok(crate::wire::github(
        c,
        wire_reply(&usage),
        wire_reply(&summary),
    ))
}

/// One bounded summary request. Never query detail, paginate, or emit a full
/// provider report. Tests use an injected transport; the Actions CLI is gated.
pub fn check_github_summary_once(
    transport: &mut impl Transport,
    c: &crate::wire::GitHubContext<'_>,
    today: Date,
) -> Result<Value, Error> {
    let request = github_request(
        c.username,
        c.secret,
        c.year,
        c.month,
        today,
        Route::GithubSummary,
    )?;
    Ok(crate::wire::github_summary_check(
        c,
        wire_reply(&get(transport, request)),
    ))
}

pub fn collect_cloudflare(
    transport: &mut impl Transport,
    account: &str,
    c: &crate::wire::CloudflareContext<'_>,
    today: Date,
) -> Result<Value, Error> {
    let replies = cloudflare_requests(transport, account, c.secret, c.since, c.until, today)?;
    Ok(crate::wire::cloudflare(
        c,
        replies.each_ref().map(wire_reply),
    ))
}
