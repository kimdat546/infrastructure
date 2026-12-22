//! Mac failure journal boundary. No caller-controlled strings in diagnostics.
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Dns,
    Tcp,
    Tls,
    Http(u16),
    Timeout,
    Unknown,
}

impl Failure {
    pub(super) fn log(self, utc: Option<u64>, mut sink: impl Write) {
        let timestamp = utc.map_or_else(|| "unknown".into(), |s| s.to_string());
        let reason = match self {
            Self::Dns => "dns",
            Self::Tcp => "tcp",
            Self::Tls => "tls",
            Self::Http(code) => {
                let _ = writeln!(
                    sink,
                    "mac_push utc_unix_s={timestamp} reason=http status={code}"
                );
                return;
            }
            Self::Timeout => "timeout",
            Self::Unknown => "unknown",
        };
        let _ = writeln!(sink, "mac_push utc_unix_s={timestamp} reason={reason}");
    }
}

fn classify(written: bool, exit: Option<i32>, status: &[u8]) -> Result<(), Failure> {
    use Failure::*;
    if !written {
        return Err(Unknown);
    }
    Err(match exit {
        Some(0) => match status {
            b"204" => return Ok(()),
            [h @ b'1'..=b'5', t @ b'0'..=b'9', u @ b'0'..=b'9'] => {
                let digit = |v: u8| u16::from(v - b'0');
                Http(digit(*h) * 100 + digit(*t) * 10 + digit(*u))
            }
            _ => Unknown,
        },
        // No --fail: HTTP evidence is the exact write-out of a completed transfer.
        // A transport error can occur even after headers have arrived.
        Some(5 | 6) => Dns,
        Some(7) => Tcp,
        Some(35 | 53 | 54 | 58 | 59 | 60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91 | 98) => Tls,
        Some(28) => Timeout,
        _ => Unknown,
    })
}

pub(super) fn send(cmd: &mut Command, config: &[u8]) -> Result<(), Failure> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::Unknown)?;
    let mut input = child.stdin.take().ok_or(Failure::Unknown)?;
    let written = input.write_all(config).is_ok();
    drop(input);
    let out = child.wait_with_output().map_err(|_| Failure::Unknown)?;
    classify(written, out.status.code(), &out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_evidence_and_old_acceptance_predicate() {
        use Failure::*;
        let status = [
            (b"204".as_slice(), Ok(())),
            (b"100", Err(Http(100))),
            (b"200", Err(Http(200))),
            (b"302", Err(Http(302))),
            (b"403", Err(Http(403))),
            (b"429", Err(Http(429))),
            (b"503", Err(Http(503))),
            (b"000", Err(Unknown)),
            (b"", Err(Unknown)),
            (b"204\n", Err(Unknown)),
            (b"600", Err(Unknown)),
            (b"204 PRIVATE", Err(Unknown)),
            (b"\xff", Err(Unknown)),
        ];
        for (bytes, expected) in status {
            assert_eq!(classify(true, Some(0), bytes), expected);
            for (exit, failure) in [
                (Some(5), Dns),
                (Some(6), Dns),
                (Some(7), Tcp),
                (Some(35), Tls),
                (Some(60), Tls),
                (Some(28), Timeout),
                (Some(55), Unknown),
                (Some(56), Unknown),
                (Some(99), Unknown),
                (None, Unknown),
            ] {
                assert_eq!(classify(true, exit, bytes), Err(failure));
                assert_eq!(classify(false, exit, bytes), Err(Unknown));
            }
            assert_eq!(classify(false, Some(0), bytes), Err(Unknown));
        }
    }

    #[test]
    fn log_is_bounded_even_without_clock() {
        for (reason, suffix) in [
            (Failure::Dns, "dns"),
            (Failure::Tcp, "tcp"),
            (Failure::Tls, "tls"),
            (Failure::Http(429), "http status=429"),
            (Failure::Timeout, "timeout"),
            (Failure::Unknown, "unknown"),
        ] {
            let mut log = Vec::new();
            reason.log(Some(1_800_000_000), &mut log);
            let expected = format!("mac_push utc_unix_s=1800000000 reason={suffix}\n");
            assert_eq!(log, expected.as_bytes());
            log.clear();
            reason.log(None, &mut log);
            let expected = format!("mac_push utc_unix_s=unknown reason={suffix}\n");
            assert_eq!(log, expected.as_bytes());
        }
    }

    #[cfg(unix)]
    #[test]
    fn fake_child_streams_stay_private() {
        const FLAG: &str = "INFRA_TEST_MAC_POST_CHILD";
        const MARKER: &str = "PRIVATE_MAC_POST_MARKER";
        if std::env::var_os(FLAG).is_none() {
            let name = "post::tests::fake_child_streams_stay_private";
            let out = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .env(FLAG, "1")
                .output()
                .unwrap();
            assert!(out.status.success());
            let marker = MARKER.as_bytes();
            let leaked = out.stdout.windows(marker.len()).any(|s| s == marker);
            assert!(!leaked);
            let expected = b"mac_push utc_unix_s=1800000000 reason=unknown\n";
            assert_eq!(out.stderr, expected);
            return;
        }
        // Synthetic stdin is copied to both child streams. Neither may reach the caller.
        let mut cmd = Command::new("/bin/sh");
        let echo_input = r#"IFS= read -r v; printf %s "$v" >&2; printf %s "$v""#;
        cmd.env_clear().args(["-c", echo_input]);
        let input = format!("{MARKER} https://invalid.invalid/PRIVATE Authorization payload\n");
        let err = send(&mut cmd, input.as_bytes()).unwrap_err();
        assert_eq!(err, Failure::Unknown);
        err.log(Some(1_800_000_000), std::io::stderr().lock());
        let mut cmd = Command::new("/bin/sh");
        cmd.env_clear();
        cmd.args(["-c", "IFS= read -r v; printf 204"]);
        assert!(send(&mut cmd, input.as_bytes()).is_ok());
    }
}
