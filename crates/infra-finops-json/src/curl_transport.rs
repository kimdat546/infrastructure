//! Native transport using the OS-provided curl executable, without a shell.
use super::adapter::{Error, Reply, Request, Route, Transport};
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
    // Any Link header means incomplete until pagination parsing is reviewed.
    let link = headers.get("link").map(|_| "present".to_owned());
    Ok(Reply {
        status,
        body: bytes[..pos].to_vec(),
        link,
    })
}

impl Transport for CurlTransport {
    fn get(&mut self, request: &Request<'_>) -> Result<Reply, Error> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_bounded_response() {
        let r = decode(b"{}\nINFRA_HTTP_META\n200\n{\"link\":[\"ignored\"]}").unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"{}");
        assert_eq!(r.link.as_deref(), Some("present"));
        assert!(matches!(decode(b"malformed"), Err(Error::Protocol)));
        let mut big = vec![b' '; 1024 * 1024 + 1];
        big.extend_from_slice(b"\nINFRA_HTTP_META\n200\n{}");
        assert!(matches!(decode(&big), Err(Error::Oversize)));
    }
}
