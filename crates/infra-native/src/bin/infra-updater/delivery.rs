//! Local sample POST diagnostics. Only fixed labels cross the journal boundary.
use std::{
    io::{self, Write},
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Failure {
    Spawn,
    Write,
    Wait,
    ProcessStatus,
    Dns,
    Connect,
    Timeout,
    Tls,
    Transfer,
    Http4xx,
    Http429,
    Http5xx,
    NoHttpStatus,
    UnexpectedReply,
    Unknown,
}

impl Failure {
    fn label(self) -> &'static str {
        match self {
            Self::Spawn => "process_start",
            Self::Write => "stdin_write",
            Self::Wait => "process_wait",
            Self::ProcessStatus => "process_status",
            Self::Dns => "dns",
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Tls => "tls",
            Self::Transfer => "transfer",
            Self::Http4xx => "http_4xx",
            Self::Http429 => "http_429",
            Self::Http5xx => "http_5xx",
            Self::NoHttpStatus => "no_http_status",
            Self::UnexpectedReply => "unexpected_reply",
            Self::Unknown => "unknown",
        }
    }
}

// --fail normally exits 22 for an HTTP error. A different nonzero exit can
// describe a transfer failure *after* receipt of headers, including a 204.
fn classify(exit: Option<i32>, status: &[u8]) -> Result<(), Failure> {
    use Failure::*;
    Err(match exit {
        None => ProcessStatus,
        Some(5 | 6) => Dns,
        Some(7) => Connect,
        Some(28) => Timeout,
        Some(35 | 53 | 54 | 58 | 59 | 60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91 | 98) => Tls,
        Some(16 | 18 | 52 | 55 | 56 | 63 | 92 | 95 | 96) => Transfer,
        Some(0 | 22) => match status {
            b"204" if exit == Some(0) => return Ok(()),
            b"000" => NoHttpStatus,
            b"429" => Http429,
            [b'4', b'0'..=b'9', b'0'..=b'9'] => Http4xx,
            [b'5', b'0'..=b'9', b'0'..=b'9'] => Http5xx,
            _ => UnexpectedReply,
        },
        _ => Unknown,
    })
}

fn exchange(
    input: Option<impl Write>,
    body: &[u8],
    wait: impl FnOnce() -> io::Result<Output>,
) -> Result<(), Failure> {
    // Drop stdin before waiting; reap even if write_all failed. Incomplete
    // local input takes precedence over any child result or wait error.
    let written = input.is_some_and(|mut input| input.write_all(body).is_ok());
    let output = wait();
    if !written {
        return Err(Failure::Write);
    }
    let output = output.map_err(|_| Failure::Wait)?;
    classify(output.status.code(), &output.stdout)
}

pub(super) fn send(cmd: &mut Command, body: impl FnOnce() -> String) -> Result<(), Failure> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::Spawn)?;
    let input = child.stdin.take();
    exchange(input, body().as_bytes(), || child.wait_with_output())
}

// Same transition/hourly predicate and same two audit codes as before. Log
// one fixed local line only for a reportable sample failure, never for audit.
pub(super) fn report(
    result: Result<(), Failure>,
    delivered: Option<bool>,
    age: u64,
    mut journal: impl Write,
) -> Option<&'static str> {
    if delivered == Some(result.is_ok()) && age < 3600 {
        return None;
    }
    match result {
        Ok(()) => Some("accepted"),
        Err(reason) => {
            let _ = writeln!(journal, "sample_post reason={}", reason.label());
            Some("delivery")
        }
    }
}

#[cfg(test)]
mod tests;
