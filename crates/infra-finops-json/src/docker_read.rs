//! Fixed Docker metadata routes. No create, exec, delete, resume or pagination.
use crate::docker_wire::{self, Reply, secret, username_ok};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Auth,
    OpenApi,
    Features,
    List,
}
impl Route {
    pub fn url(self) -> &'static str {
        match self {
            Self::Auth => "https://hub.docker.com/v2/auth/token",
            Self::OpenApi => "https://public-api.docker.com/v0/openapi",
            Self::Features => "https://public-api.docker.com/v0/features",
            Self::List => "https://public-api.docker.com/v0/sandboxes",
        }
    }
    pub fn limit(self) -> usize {
        match self {
            Self::Auth => 65_536,
            Self::OpenApi => 8_388_608,
            Self::Features | Self::List => 1_048_576,
        }
    }
}
enum Credential<'a> {
    Auth { username: &'a str, pat: &'a str },
    Bearer(&'a str),
}
pub struct Request<'a> {
    route: Route,
    credential: Credential<'a>,
}
impl Request<'_> {
    pub fn route(&self) -> Route {
        self.route
    }
    pub fn method(&self) -> &'static str {
        if self.route == Route::Auth {
            "POST"
        } else {
            "GET"
        }
    }
    pub fn auth_body(&self) -> Option<Vec<u8>> {
        match self.credential {
            Credential::Auth { username, pat } => {
                serde_json::to_vec(&json!({"identifier":username,"secret":pat})).ok()
            }
            Credential::Bearer(_) => None,
        }
    }
    pub fn bearer(&self) -> Option<&str> {
        match self.credential {
            Credential::Bearer(v) => Some(v),
            Credential::Auth { .. } => None,
        }
    }
}
pub struct HttpReply {
    pub status: u16,
    pub body: Vec<u8>,
}
#[derive(Debug, Clone, Copy)]
pub enum Error {
    Network,
    Timeout,
    Redirect,
    Oversize,
    Protocol,
}
/// Implementations must use only the fixed route, verify TLS, reject redirects,
/// use 10 s total / 5 s connect deadlines, limit streamed bytes and never retry.
pub trait Transport {
    fn send(&mut self, request: &Request<'_>) -> Result<HttpReply, Error>;
}

enum Captured {
    Network,
    Invalid(u16),
    Json(u16, Value, Option<(String, usize)>),
}
impl Captured {
    fn status(&self) -> Option<u16> {
        match self {
            Self::Network => None,
            Self::Invalid(s) | Self::Json(s, _, _) => Some(*s),
        }
    }
    fn reply(&self) -> Reply<'_> {
        match self {
            Self::Network => Reply::Network,
            Self::Invalid(s) => Reply::InvalidJson(*s),
            Self::Json(s, v, _) => Reply::Json(*s, v),
        }
    }
    fn token(&self) -> Option<&str> {
        match self {
            Self::Json(200..=299, v, _) => v["access_token"].as_str().filter(|v| secret(v)),
            _ => None,
        }
    }
}
fn capture(t: &mut impl Transport, request: Request<'_>) -> Captured {
    let Ok(r) = t.send(&request) else {
        return Captured::Network;
    };
    if !(100..=599).contains(&r.status) || (300..=399).contains(&r.status) {
        return Captured::Network;
    }
    if !(200..=299).contains(&r.status) || r.body.len() > request.route.limit() {
        return Captured::Invalid(r.status);
    }
    let Ok(value) = serde_json::from_slice(&r.body) else {
        return Captured::Invalid(r.status);
    };
    let digest = (request.route == Route::OpenApi)
        .then(|| (format!("{:x}", Sha256::digest(&r.body)), r.body.len()));
    Captured::Json(r.status, value, digest)
}
fn auth(t: &mut impl Transport, username: &str, pat: &str) -> Captured {
    capture(
        t,
        Request {
            route: Route::Auth,
            credential: Credential::Auth { username, pat },
        },
    )
}
fn metadata(t: &mut impl Transport, route: Route, token: &str) -> Captured {
    capture(
        t,
        Request {
            route,
            credential: Credential::Bearer(token),
        },
    )
}
pub fn list(t: &mut impl Transport, approved: bool, username: &str, pat: &str) -> Value {
    if !approved || !username_ok(username) || !secret(pat) {
        return docker_wire::list_projection(approved, username, pat, &[]);
    }
    let a = auth(t, username, pat);
    let Some(token) = a.token() else {
        return docker_wire::list_projection(approved, username, pat, &[a.reply()]);
    };
    let b = metadata(t, Route::List, token);
    docker_wire::list_projection(approved, username, pat, &[a.reply(), b.reply()])
}
pub fn discover(t: &mut impl Transport, approved: bool, username: &str, pat: &str) -> Value {
    let mut report = json!({"status":"blocked","auth_http_status":null,"endpoints":{},
        "account_identity_verified":false,"provider_hard_stop_verified":false,"live_mutation_allowed":false});
    if !approved || !username_ok(username) || !secret(pat) {
        return report;
    }
    let a = auth(t, username, pat);
    report["auth_http_status"] = json!(a.status());
    let Some(token) = a.token() else {
        return report;
    };
    report["status"] = json!("partial");
    for (key, route) in [
        ("openapi", Route::OpenApi),
        ("features", Route::Features),
        ("identity_evidence", Route::List),
    ] {
        let result = metadata(t, route, token);
        let mut e = json!({"http_status":result.status(),"status":"unavailable","data":null});
        match result {
            Captured::Json(_, data, digest) => {
                if let Some(summary) = docker_wire::summarize(key, &data) {
                    e["data"] = summary;
                    e["status"] = json!("observed");
                    if let Some((hash, size)) = digest {
                        e["sha256"] = json!(hash);
                        e["bytes"] = json!(size);
                    }
                } else {
                    e["status"] = json!("invalid_or_network_error");
                }
            }
            Captured::Invalid(200..=299) | Captured::Network => {
                e["status"] = json!("invalid_or_network_error");
            }
            Captured::Invalid(_) => {}
        }
        report["endpoints"][key] = e;
    }
    report
}

#[cfg(unix)]
pub mod native {
    use super::*;
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};

    pub struct Curl;
    const MARKER: &[u8] = b"\nINFRA_DOCKER_STATUS\n";

    fn decode(bytes: &[u8], limit: usize) -> Result<HttpReply, Error> {
        let pos = bytes
            .windows(MARKER.len())
            .rposition(|b| b == MARKER)
            .ok_or(Error::Protocol)?;
        if pos > limit {
            return Err(Error::Oversize);
        }
        let tail = &bytes[pos + MARKER.len()..];
        if tail.len() != 3 || !tail.iter().all(u8::is_ascii_digit) {
            return Err(Error::Protocol);
        }
        let status = std::str::from_utf8(tail)
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or(Error::Protocol)?;
        if !(100..=599).contains(&status) {
            return Err(Error::Protocol);
        }
        if (300..=399).contains(&status) {
            return Err(Error::Redirect);
        }
        Ok(HttpReply {
            status,
            body: bytes[..pos].to_vec(),
        })
    }
    impl Transport for Curl {
        fn send(&mut self, request: &Request<'_>) -> Result<HttpReply, Error> {
            let route = request.route();
            let max = route.limit().to_string();
            let mut cmd = Command::new("/usr/bin/curl");
            cmd.env_clear().args([
                "--disable",
                "--silent",
                "--globoff",
                "--proto",
                "=https",
                "--noproxy",
                "*",
                "--request",
                request.method(),
                "--connect-timeout",
                "5",
                "--max-time",
                "10",
                "--retry",
                "0",
                "--max-redirs",
                "0",
                "--max-filesize",
                &max,
                "--header",
                "Accept: application/json",
                "--write-out",
                "\nINFRA_DOCKER_STATUS\n%{http_code}",
                "--url",
                route.url(),
            ]);
            let input = if route == Route::Auth {
                cmd.args([
                    "--header",
                    "Content-Type: application/json",
                    "--data-binary",
                    "@-",
                ]);
                request.auth_body().ok_or(Error::Protocol)?
            } else {
                let token = request
                    .bearer()
                    .filter(|s| secret(s))
                    .ok_or(Error::Protocol)?;
                cmd.args(["--header", "@-"]);
                format!("Authorization: Bearer {token}\n").into_bytes()
            };
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = cmd.spawn().map_err(|_| Error::Network)?;
            let sent = child
                .stdin
                .take()
                .is_some_and(|mut s| s.write_all(&input).is_ok());
            if !sent {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Network);
            }
            let cap = route.limit() + MARKER.len() + 3;
            let mut bytes = Vec::new();
            let read = child
                .stdout
                .take()
                .is_some_and(|s| s.take((cap + 1) as u64).read_to_end(&mut bytes).is_ok());
            if !read || bytes.len() > cap {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if read {
                    Error::Oversize
                } else {
                    Error::Network
                });
            }
            let status = child.wait().map_err(|_| Error::Network)?;
            match status.code() {
                Some(0) => decode(&bytes, route.limit()),
                Some(28) => Err(Error::Timeout),
                Some(63) => Err(Error::Oversize),
                _ => Err(Error::Network),
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn bounded_native_output_never_follows_redirect() {
            assert_eq!(
                decode(b"{}\nINFRA_DOCKER_STATUS\n200", 2).unwrap().body,
                b"{}"
            );
            assert!(matches!(
                decode(b"{}\nINFRA_DOCKER_STATUS\n302", 2),
                Err(Error::Redirect)
            ));
            assert!(matches!(
                decode(b"{}\nINFRA_DOCKER_STATUS\n200", 1),
                Err(Error::Oversize)
            ));
            assert!(matches!(
                decode(b"{}\nINFRA_DOCKER_STATUS\n200junk", 2),
                Err(Error::Protocol)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    struct Mock {
        replies: VecDeque<Result<HttpReply, Error>>,
        calls: Vec<Route>,
    }
    impl Transport for Mock {
        fn send(&mut self, r: &Request<'_>) -> Result<HttpReply, Error> {
            self.calls.push(r.route());
            if r.route() == Route::Auth {
                assert_eq!(r.method(), "POST");
                assert_eq!(r.route().url(), "https://hub.docker.com/v2/auth/token");
                assert_eq!(
                    serde_json::from_slice::<Value>(&r.auth_body().unwrap()).unwrap(),
                    json!({"identifier":"fixture-user","secret":"fixture-pat"})
                );
                assert!(r.bearer().is_none());
            } else {
                assert_eq!(r.method(), "GET");
                assert!(
                    r.route()
                        .url()
                        .starts_with("https://public-api.docker.com/v0/")
                );
                assert_eq!(r.bearer(), Some("fixture-bearer"));
                assert!(r.auth_body().is_none());
            }
            self.replies.pop_front().expect("unexpected request")
        }
    }
    fn response(status: u16, body: Value) -> Result<HttpReply, Error> {
        Ok(HttpReply {
            status,
            body: body.to_string().into_bytes(),
        })
    }
    fn mock(replies: Vec<Result<HttpReply, Error>>) -> Mock {
        Mock {
            replies: replies.into(),
            calls: vec![],
        }
    }
    fn token() -> Result<HttpReply, Error> {
        response(200, json!({"access_token":"fixture-bearer"}))
    }
    #[test]
    fn all_list_oracles_match_through_fixed_transport() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/docker-wire-parity.json"
        ))
        .unwrap();
        for c in fixture["lists"].as_array().unwrap() {
            let rs = c["replies"].as_array().unwrap();
            let mut t = mock(
                rs.iter()
                    .map(|r| {
                        if r["network"] == true {
                            return Err(Error::Network);
                        }
                        let status = r["status"].as_u64().unwrap() as u16;
                        if r["invalid"] == true {
                            Ok(HttpReply {
                                status,
                                body: b"{".to_vec(),
                            })
                        } else {
                            response(status, r["body"].clone())
                        }
                    })
                    .collect(),
            );
            let actual = list(
                &mut t,
                c["approved"].as_bool().unwrap(),
                "fixture-user",
                "fixture-pat",
            );
            assert_eq!(actual, c["expected"], "{}", c["name"]);
            assert_eq!(t.calls.len(), rs.len());
            assert!(!actual.to_string().contains("fixture-"));
        }
    }
    #[test]
    fn discovery_fixed_routes_digest_and_partial_evidence() {
        let spec = json!({"openapi":"3.1.0","paths":{"/v0/sandboxes":{"post":{"requestBody":{},"responses":{"202":{}}}}},"private":"fixture-pat"});
        let raw = spec.to_string();
        let mut t = mock(vec![
            token(),
            response(200, spec),
            response(
                200,
                json!({"actions":{"sandbox.create":{"served":true,"inputs":["timeout_seconds","on_timeout"]}}}),
            ),
            response(
                200,
                json!({"sandboxes":[{"name":"fixture-private","id":"fixture-id"}]}),
            ),
        ]);
        let r = discover(&mut t, true, "fixture-user", "fixture-pat");
        assert_eq!(
            t.calls,
            [Route::Auth, Route::OpenApi, Route::Features, Route::List]
        );
        assert_eq!(
            r["endpoints"]["openapi"]["bytes"].as_u64(),
            Some(raw.len() as u64)
        );
        assert_eq!(
            r["endpoints"]["openapi"]["sha256"],
            format!("{:x}", Sha256::digest(raw.as_bytes()))
        );
        assert_eq!(r["endpoints"]["features"]["data"]["on_timeout_input"], true);
        assert_eq!(r["account_identity_verified"], false);
        assert_eq!(r["live_mutation_allowed"], false);
        assert!(!r.to_string().contains("fixture-"));
    }
    #[test]
    fn discovery_partial_denial_and_protected_name_counts() {
        let mut t = mock(vec![
            token(),
            response(403, json!({})),
            response(
                200,
                json!({"actions":{"sandbox.create":{"served":true,"inputs":{"on_timeout":true}}}}),
            ),
            response(
                200,
                json!({"sandboxes":[{"name":"mono-reset-log"},{"name":"mono-settings-parity"},{"name":"web-box"}]}),
            ),
        ]);
        let r = discover(&mut t, true, "fixture-user", "fixture-pat");
        assert_eq!(t.calls.len(), 4);
        assert_eq!(r["endpoints"]["openapi"]["http_status"], 403);
        assert_eq!(r["endpoints"]["openapi"]["status"], "unavailable");
        assert!(r["endpoints"]["features"]["data"]["on_timeout_input"].is_null());
        assert_eq!(
            r["endpoints"]["identity_evidence"]["data"]["all_three_match"],
            true
        );
        assert_eq!(r["account_identity_verified"], false);
        assert_eq!(r["live_mutation_allowed"], false);
    }
    #[test]
    fn blocked_auth_oversize_redirect_and_failure_never_retry() {
        let mut t = mock(vec![]);
        assert_eq!(
            discover(&mut t, false, "fixture-user", "fixture-pat")["status"],
            "blocked"
        );
        assert_eq!(
            discover(&mut t, true, "fixture-user", "bad\nheader")["status"],
            "blocked"
        );
        assert!(t.calls.is_empty());
        let mut t = mock(vec![response(403, json!({}))]);
        assert_eq!(
            discover(&mut t, true, "fixture-user", "fixture-pat")["status"],
            "blocked"
        );
        assert_eq!(t.calls.len(), 1);
        let mut t = mock(vec![
            token(),
            response(302, json!({})),
            Ok(HttpReply {
                status: 200,
                body: vec![b' '; Route::Features.limit() + 1],
            }),
            Err(Error::Timeout),
        ]);
        let r = discover(&mut t, true, "fixture-user", "fixture-pat");
        assert_eq!(t.calls.len(), 4);
        for k in ["openapi", "features", "identity_evidence"] {
            assert_eq!(r["endpoints"][k]["status"], "invalid_or_network_error");
            assert!(r["endpoints"][k]["data"].is_null());
        }
    }
}
