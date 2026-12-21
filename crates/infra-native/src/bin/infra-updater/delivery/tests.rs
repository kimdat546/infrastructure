use super::*;
use std::{cell::Cell, os::unix::process::ExitStatusExt, process::ExitStatus};

#[test]
fn status_is_exact_and_fail_is_not_a_transport_error() {
    use Failure::*;
    for (text, with_zero, with_fail) in [
        (b"204".as_slice(), Ok(()), Err(UnexpectedReply)),
        (b"000", Err(NoHttpStatus), Err(NoHttpStatus)),
        (b"400", Err(Http4xx), Err(Http4xx)),
        (b"409", Err(Http4xx), Err(Http4xx)),
        (b"429", Err(Http429), Err(Http429)),
        (b"499", Err(Http4xx), Err(Http4xx)),
        (b"500", Err(Http5xx), Err(Http5xx)),
        (b"599", Err(Http5xx), Err(Http5xx)),
    ] {
        assert_eq!(classify(Some(0), text), with_zero);
        assert_eq!(classify(Some(22), text), with_fail);
    }
    for text in [
        b"".as_slice(),
        b"100",
        b"200",
        b"302",
        b"600",
        b"204\n",
        b" 204",
        b"4x9",
        b"500private",
        b"\xff",
    ] {
        for exit in [0, 22] {
            assert_eq!(classify(Some(exit), text), Err(UnexpectedReply));
        }
    }
}

#[test]
fn process_and_transport_failures_win_even_after_http_headers() {
    use Failure::*;
    let tls = [35, 53, 54, 58, 59, 60, 64, 66, 77, 80, 82, 83, 90, 91, 98];
    for (codes, reason) in [
        (&[5, 6][..], Dns),
        (&[7], Connect),
        (&[28], Timeout),
        (&tls, Tls),
        (&[16, 18, 52, 55, 56, 63, 92, 95, 96], Transfer),
        (&[2, 99, 255], Unknown),
    ] {
        for &code in codes {
            for text in [b"000", b"204", b"429", b"503", b"bad"] {
                assert_eq!(classify(Some(code), text), Err(reason));
            }
        }
    }
    assert_eq!(classify(None, b"204"), Err(ProcessStatus));
}

#[test]
fn fake_process_exercises_fail_and_transport_without_network() {
    use Failure::*;
    for (status, exit, expected) in [
        ("204", "0", Ok(())),
        ("429", "22", Err(Http429)),
        ("503", "22", Err(Http5xx)),
        ("000", "6", Err(Dns)),
        ("204", "28", Err(Timeout)),
        ("409", "56", Err(Transfer)),
        ("204", "22", Err(UnexpectedReply)),
    ] {
        let mut cmd = Command::new("/bin/sh");
        let script = "IFS= read -r input || :; printf %s \"$1\"; exit \"$2\"";
        cmd.env_clear().args(["-c", script, "fake", status, exit]);
        assert_eq!(send(&mut cmd, || "synthetic".into()), expected);
    }
}

fn success_output() -> Output {
    Output {
        status: ExitStatus::from_raw(0),
        stdout: b"204".to_vec(),
        stderr: b"PRIVATE_STDERR".to_vec(),
    }
}

#[test]
fn partial_input_missing_pipe_and_wait_failure_cannot_succeed() {
    let waited = Cell::new(0);
    let wait = || {
        waited.set(waited.get() + 1);
        Ok(success_output())
    };
    // The slice accepts the first byte then returns WriteZero to write_all.
    let mut byte = [0];
    let partial = exchange(Some(&mut byte[..]), b"abc", wait);
    assert_eq!(partial, Err(Failure::Write));
    assert_eq!(byte, *b"a");
    assert_eq!(exchange(None::<Vec<u8>>, b"a", wait), Err(Failure::Write));
    let fail = || {
        waited.set(waited.get() + 1);
        Err(io::Error::other("PRIVATE_WAIT"))
    };
    assert_eq!(exchange(None::<Vec<u8>>, b"a", fail), Err(Failure::Write));
    assert_eq!(exchange(Some(Vec::new()), b"a", fail), Err(Failure::Wait));
    assert_eq!(waited.get(), 4);
    let mut missing = Command::new("/dev/null/PRIVATE_PATH");
    assert_eq!(send(&mut missing, || unreachable!()), Err(Failure::Spawn));
}

#[test]
fn report_matches_legacy_transitions_and_hourly_heartbeat() {
    for previous in [None, Some(false), Some(true)] {
        for age in [0, 1, 3599, 3600, 3601] {
            for result in [Ok(()), Err(Failure::Timeout), Err(Failure::Http429)] {
                let mut log = Vec::new();
                let code = report(result, previous, age, &mut log);
                let due = previous != Some(result.is_ok()) || age >= 3600;
                let old = match result {
                    Ok(()) => "accepted",
                    Err(_) => "delivery",
                };
                assert_eq!(code, due.then_some(old));
                let expected = match (due, result) {
                    (true, Err(Failure::Timeout)) => b"sample_post reason=timeout\n".as_slice(),
                    (true, Err(Failure::Http429)) => b"sample_post reason=http_429\n",
                    _ => b"",
                };
                assert_eq!(log, expected);
            }
        }
    }
    // A closed journal fd must not change the audit decision.
    let mut closed = [];
    let code = report(Err(Failure::Wait), None, 0, &mut closed[..]);
    assert_eq!(code, Some("delivery"));
}

// Capture the entire fake caller, not just its returned category: this fails
// if the child's stderr is accidentally inherited or if raw stdout is logged.
#[test]
fn child_streams_are_private() {
    const FLAG: &str = "INFRA_TEST_FAKE_POST_CHILD";
    const MARKER: &str = "PRIVATE_POST_MARKER";
    if std::env::var_os(FLAG).is_none() {
        let name = "delivery::tests::child_streams_are_private";
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(FLAG, "1")
            .output()
            .unwrap();
        assert!(out.status.success());
        for stream in [&out.stdout, &out.stderr] {
            let leaked = stream.windows(MARKER.len()).any(|s| s == MARKER.as_bytes());
            assert!(!leaked);
        }
        assert_eq!(out.stderr, b"sample_post reason=unexpected_reply\n");
        return;
    }
    let mut cmd = Command::new("/bin/sh");
    cmd.env_clear().args([
        "-c",
        concat!(
            "IFS= read -r body || :; [ \"$body\" = \"$1\" ] || exit 3; ",
            "printf %s \"$body\" >&2; printf %s \"$body\""
        ),
        "fake",
        MARKER,
    ]);
    let result = send(&mut cmd, || MARKER.into());
    assert_eq!(result, Err(Failure::UnexpectedReply));
    assert_eq!(report(result, None, 0, io::stderr()), Some("delivery"));
    let mut cmd = Command::new("/bin/sh");
    cmd.env_clear()
        .args(["-c", "IFS= read -r body || :; printf 204"]);
    assert_eq!(send(&mut cmd, || MARKER.into()), Ok(()));
}
