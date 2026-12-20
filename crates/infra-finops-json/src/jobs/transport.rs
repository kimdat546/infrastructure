//! GitHub REST transport for `infra job`, via the OS curl without a shell.
//! The token is passed only on curl's stdin (never argv, env, output or journal).
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const API: &str = "https://api.github.com";
const LIMIT: usize = 1024 * 1024;
const META: &str = "\nINFRA_JOB_HTTP\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    Timeout,
    Network,
    Oversize,
    Protocol,
}

impl NetError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Timeout => "network_timeout",
            Self::Network => "network_error",
            Self::Oversize => "response_too_large",
            Self::Protocol => "response_malformed",
        }
    }
}

pub trait Http {
    /// GitHub exposes setup and completion logs to every repository reader.
    /// Never infer a private log sink from a payload, caller flag or policy file.
    fn private_bounded_logs(&self) -> bool {
        false
    }

    fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<Response, NetError>;
}

/// Bearer token wrapper whose Debug/Display never reveal the value.
pub struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token([redacted])")
    }
}

impl Token {
    pub fn new(value: String) -> Option<Self> {
        let value = value.trim().to_string();
        let ok = (20..=255).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_');
        ok.then_some(Self(value))
    }

    /// INFRA_GITHUB_TOKEN, GH_TOKEN, GITHUB_TOKEN, else `gh auth token`.
    pub fn discover() -> Option<Self> {
        for name in ["INFRA_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
            if let Ok(v) = std::env::var(name)
                && !v.is_empty()
            {
                return Self::new(v);
            }
        }
        let out = Command::new("gh")
            .args(["auth", "token", "--hostname", "github.com"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Self::new(String::from_utf8(out.stdout).ok()?)
    }
}

fn safe_path(path: &str) -> bool {
    (path.starts_with("/repos/") || path == "/user" || path == "/rate_limit")
        && path.len() <= 400
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.-?=&%".contains(&b))
}

/// Header block written to curl's stdin (`--header @-`).
pub(crate) fn header_block(token: &Token, with_body: bool) -> String {
    let mut h = format!(
        "Authorization: Bearer {}\nAccept: application/vnd.github+json\nCache-Control: no-cache\nX-GitHub-Api-Version: 2026-03-10\nUser-Agent: personal-infrastructure-jobs/1\n",
        token.0
    );
    if with_body {
        h.push_str("Content-Type: application/json\n");
    }
    h
}

/// Command-line arguments; contain no credential by construction.
pub(crate) fn curl_args(method: Method, path: &str, body: Option<&[u8]>) -> Option<Vec<String>> {
    if !safe_path(path) {
        return None;
    }
    let mut args: Vec<String> = [
        "--disable",
        "--silent",
        "--globoff",
        "--proto",
        "=https",
        "--max-time",
        "20",
        "--connect-timeout",
        "8",
        "--retry",
        "0",
        "--max-redirs",
        "0",
        "--max-filesize",
        "1048576",
        "--header",
        "@-",
        "--write-out",
        "\nINFRA_JOB_HTTP\n%{http_code}",
        "--request",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    args.push(match method {
        Method::Get => "GET".into(),
        Method::Post => "POST".into(),
    });
    if let Some(body) = body {
        // A leading '@' would make curl read a file; only JSON objects are sent.
        if body.first() != Some(&b'{') {
            return None;
        }
        args.push("--data-binary".into());
        args.push(String::from_utf8(body.to_vec()).ok()?);
    }
    args.push("--url".into());
    args.push(format!("{API}{path}"));
    Some(args)
}

fn decode(bytes: &[u8]) -> Result<Response, NetError> {
    let text_meta = META.as_bytes();
    let pos = bytes
        .windows(text_meta.len())
        .rposition(|w| w == text_meta)
        .ok_or(NetError::Protocol)?;
    let status = std::str::from_utf8(&bytes[pos + text_meta.len()..])
        .ok()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|s| (100..=599).contains(s))
        .ok_or(NetError::Protocol)?;
    Ok(Response {
        status,
        body: bytes[..pos].to_vec(),
    })
}

pub struct Curl {
    token: Token,
}

impl Curl {
    pub fn new(token: Token) -> Self {
        Self { token }
    }
}

impl Http for Curl {
    fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<Response, NetError> {
        let args = curl_args(method, path, body).ok_or(NetError::Protocol)?;
        let mut child = Command::new("/usr/bin/curl")
            .env_clear()
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| NetError::Network)?;
        let headers = header_block(&self.token, body.is_some());
        let sent = child
            .stdin
            .take()
            .is_some_and(|mut s| s.write_all(headers.as_bytes()).is_ok());
        if !sent {
            let _ = child.kill();
            let _ = child.wait();
            return Err(NetError::Network);
        }
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()
            .is_some_and(|s| s.take((LIMIT + 64) as u64).read_to_end(&mut bytes).is_ok());
        if !read || bytes.len() > LIMIT + 32 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if read {
                NetError::Oversize
            } else {
                NetError::Network
            });
        }
        match child.wait().map_err(|_| NetError::Network)?.code() {
            Some(0) => decode(&bytes),
            Some(28) => Err(NetError::Timeout),
            Some(63) => Err(NetError::Oversize),
            _ => Err(NetError::Network),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_never_reaches_argv_or_debug() {
        let secret = "ghp_THISISNOTAREALTOKEN0123456789";
        let token = Token::new(secret.into()).unwrap();
        assert!(!format!("{token:?}").contains(secret));
        let args = curl_args(
            Method::Post,
            "/repos/o/r/actions/workflows/m3-probe.yml/dispatches",
            Some(br#"{"ref":"main"}"#),
        )
        .unwrap();
        assert!(args.iter().all(|a| !a.contains(secret)));
        assert!(header_block(&token, true).contains(secret));
        assert!(Token::new("bad token with spaces".into()).is_none());
        assert!(Token::new("short".into()).is_none());
    }

    #[test]
    fn paths_are_constrained_and_responses_decoded() {
        assert!(curl_args(Method::Get, "/users/x", None).is_none());
        assert!(curl_args(Method::Get, "/repos/o/r/../../x", None).is_none());
        assert!(curl_args(Method::Get, "/repos/o/r?x=1 2", None).is_none());
        let r = decode(b"{}\nINFRA_JOB_HTTP\n204").unwrap();
        assert_eq!((r.status, r.body.as_slice()), (204, b"{}".as_slice()));
        assert_eq!(decode(b"junk"), Err(NetError::Protocol));
    }
}
