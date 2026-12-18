//! Native transport using the OS-provided curl executable, without a shell.
use super::adapter::{DiagnosticHeaders, Error, Reply, Request, Route, Transport};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const LIMIT: usize = 1024 * 1024 + 128 * 1024;
const META: &[u8] = b"\nINFRA_HTTP_META\n";

pub struct CurlTransport;

fn decode(bytes: &[u8]) -> Result<Reply, Error> {
    let pos = bytes
        .windows(META.len())
        .rposition(|b| b == META)
        .ok_or(Error::Protocol)?;
    if pos > 1024 * 1024 {
        return Err(Error::Oversize);
    }
    let tail = &bytes[pos + META.len()..];
    let split = tail
        .iter()
        .position(|b| *b == b'\n')
        .ok_or(Error::Protocol)?;
    let status = std::str::from_utf8(&tail[..split])
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(Error::Protocol)?;
    let headers: serde_json::Value =
        serde_json::from_slice(&tail[split + 1..]).map_err(|_| Error::Protocol)?;
    if !headers.is_object() {
        return Err(Error::Protocol);
    }
    let header = |name: &str| -> Option<String> {
        let value = headers.get(name)?;
        let fields = value.as_array()?;
        if fields.is_empty() || fields.iter().any(|v| !v.is_string()) {
            return None;
        }
        Some(
            fields
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect::<Vec<_>>()
                .join(","),
        )
    };
    let link = headers
        .get("link")
        .map(|_| header("link").unwrap_or_else(|| "invalid".into()));
    let diagnostics = DiagnosticHeaders {
        rate_limit_zero: header("x-ratelimit-remaining").is_some_and(|v| v.trim() == "0"),
        accepted_plan_read: header("x-accepted-github-permissions").is_some_and(|v| {
            v.split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace())
                .any(|s| s == "plan=read")
        }),
        retry_after_present: headers.get("retry-after").is_some(),
    };
    Ok(Reply {
        status,
        body: bytes[..pos].to_vec(),
        link,
        diagnostics,
    })
}

impl Transport for CurlTransport {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
        curl_get(request, false)
    }
}

/// Isolated stricter transport for the reviewed Actions verification only.
/// Curl >=8.4.0 enforces --max-filesize during lengthless transfers.
pub(crate) struct SummaryOnceCurl {
    used: bool,
}

fn streaming_cap_supported(version: &[u8]) -> bool {
    let Some(line) = std::str::from_utf8(version)
        .ok()
        .and_then(|s| s.lines().next())
    else {
        return false;
    };
    let mut fields = line.split_ascii_whitespace();
    if fields.next() != Some("curl") {
        return false;
    }
    let mut pieces = fields.next().unwrap_or_default().split('.');
    let (Some(major), Some(minor), Some(_patch)) = (
        pieces.next().and_then(|v| v.parse::<u32>().ok()),
        pieces.next().and_then(|v| v.parse::<u32>().ok()),
        pieces.next().and_then(|v| v.parse::<u32>().ok()),
    ) else {
        return false;
    };
    pieces.next().is_none() && (major, minor) >= (8, 4)
}

impl SummaryOnceCurl {
    pub(crate) fn new() -> Result<Self, Error> {
        let curl = Command::new("/usr/bin/curl")
            .env_clear()
            .args(["--disable", "--version"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| Error::InvalidConfig)?;
        if !curl.status.success() || !streaming_cap_supported(&curl.stdout) {
            return Err(Error::InvalidConfig);
        }
        Ok(Self { used: false })
    }
}

impl Transport for SummaryOnceCurl {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
        if self.used || request.route() != Route::GithubSummary {
            return Err(Error::InvalidConfig);
        }
        self.used = true;
        curl_get(request, true)
    }
}

fn curl_get(request: &Request<'_>, strict_once: bool) -> Result<Reply, Error> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.env_clear()
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "--request",
            "GET",
            "--max-time",
            "10",
            "--connect-timeout",
            "5",
            "--retry",
            "0",
            "--max-redirs",
            "0",
            "--max-filesize",
            "1048576",
            "--header",
            "@-",
            "--write-out",
            "\nINFRA_HTTP_META\n%{http_code}\n%{header_json}",
            "--url",
            request.url(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if strict_once {
        // One fresh HTTP/1.1 transfer; do not use HTTP/2 stream reissue.
        cmd.arg("--http1.1");
    }
    let mut child = cmd.spawn().map_err(|_| Error::Network)?;
    let mut headers = format!("Authorization: Bearer {}\n", request.bearer());
    match request.route() {
        Route::GithubUsage | Route::GithubSummary => headers.push_str("Accept: application/vnd.github+json\nX-GitHub-Api-Version: 2026-03-10\nUser-Agent: personal-infrastructure-finops/1\n"),
        _ => headers.push_str("Accept: application/json\n"),
    }
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut s| s.write_all(headers.as_bytes()).is_ok());
    if !sent {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Network);
    }
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .is_some_and(|s| s.take((LIMIT + 1) as u64).read_to_end(&mut bytes).is_ok());
    if !read || bytes.len() > LIMIT {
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
        Some(0) => decode(&bytes),
        Some(28) => Err(Error::Timeout),
        Some(63) => Err(Error::Oversize),
        _ => Err(Error::Network),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_limit_needs_supported_native_curl() {
        for old in [
            b"curl 7.88.1".as_slice(),
            b"curl 8.3.0",
            b"curl 8.4",
            b"other 8.8.0",
        ] {
            assert!(!streaming_cap_supported(old));
        }
        assert!(streaming_cap_supported(b"curl 8.4.0 x86_64\n"));
        assert!(streaming_cap_supported(b"curl 8.5.0 aarch64\n"));
    }

    #[test]
    fn decode_bounded_response() {
        let r = decode(b"{}\nINFRA_HTTP_META\n200\n{\"link\":[\"ignored\"]}").unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"{}");
        assert_eq!(r.link.as_deref(), Some("ignored"));
        assert!(matches!(decode(b"malformed"), Err(Error::Protocol)));
        let mut big = vec![b' '; 1024 * 1024 + 1];
        big.extend_from_slice(b"\nINFRA_HTTP_META\n200\n{}");
        assert!(matches!(decode(&big), Err(Error::Oversize)));
    }
}
