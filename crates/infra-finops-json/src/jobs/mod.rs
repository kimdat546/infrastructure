//! M3 bounded GitHub Actions job orchestration (`infra job ...`).
//! Only jobs reviewed in `policies/jobs.json` can be dispatched; everything
//! else is refused. No general-purpose remote shell, no automatic retries.
pub mod engine;
pub mod journal;
pub mod policy;
pub mod time;
pub mod transport;

#[cfg(test)]
mod tests;

use engine::{Engine, JobError, SystemClock};
use journal::{Journal, Record, State};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "infra job dispatch <job> --ref <branch> [--input k=v]... [--timeout-minutes N] [--no-watch]
infra job status <correlation-id> [--watch]
infra job cancel <correlation-id>
infra job abandon <correlation-id> --confirm-no-run
infra job list
Common: [--journal DIR] (default .local/m3-journal). Token: INFRA_GITHUB_TOKEN, GH_TOKEN, GITHUB_TOKEN or `gh auth token`; never printed.";

/// Exit code derived from a recorded state.
pub fn exit_code(rec: &Record) -> u8 {
    match rec.state {
        State::Completed if rec.conclusion.as_deref() == Some("success") => 0,
        State::Completed if rec.timed_out => 4,
        State::Completed | State::Rejected => 1,
        State::Unresolved | State::Intent => 3,
        State::Running if rec.cancel_requested || rec.timed_out => 4,
        State::Running | State::Dispatched | State::Abandoned => 0,
    }
}

pub fn new_cid() -> Option<String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0u8; 8];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(format!(
        "m3-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

fn report(rec: &Record) -> (Value, u8) {
    (
        json!({"status": rec.state, "exit": exit_code(rec), "record": rec}),
        exit_code(rec),
    )
}

fn failure(error: &str) -> (Value, u8) {
    (json!({"status": "refused", "error": error}), 2)
}

struct Args {
    positional: Vec<String>,
    refs: Option<String>,
    inputs: Vec<(String, String)>,
    timeout: Option<u64>,
    no_watch: bool,
    watch: bool,
    confirm: bool,
    journal: Option<PathBuf>,
}

fn parse(args: &[OsString]) -> Result<Args, &'static str> {
    let mut a = Args {
        positional: vec![],
        refs: None,
        inputs: vec![],
        timeout: None,
        no_watch: false,
        watch: false,
        confirm: false,
        journal: None,
    };
    let mut it = args.iter().map(|s| s.to_str().ok_or("non-UTF-8 argument"));
    while let Some(arg) = it.next() {
        match arg? {
            "--ref" => a.refs = Some(it.next().ok_or("missing --ref value")??.into()),
            "--input" => {
                let kv = it.next().ok_or("missing --input value")??;
                let (k, v) = kv.split_once('=').ok_or("input must be key=value")?;
                a.inputs.push((k.into(), v.into()));
            }
            "--timeout-minutes" => {
                let v = it.next().ok_or("missing --timeout-minutes value")??;
                a.timeout = Some(v.parse().map_err(|_| "invalid --timeout-minutes")?);
            }
            "--journal" => a.journal = Some(it.next().ok_or("missing --journal value")??.into()),
            "--no-watch" => a.no_watch = true,
            "--watch" => a.watch = true,
            "--confirm-no-run" => a.confirm = true,
            s if s.starts_with("--") => return Err("unknown option"),
            s => a.positional.push(s.into()),
        }
    }
    Ok(a)
}

fn load_job(root: &Path, name: &str) -> Result<policy::Job, String> {
    let bytes = std::fs::read(root.join("policies/jobs.json"))
        .map_err(|_| "cannot read policies/jobs.json".to_string())?;
    policy::load(&bytes, name).map_err(|e| format!("denied: {e}"))
}

/// Entry point for `infra job ...` (args after `job`). Returns JSON and exit code.
pub fn cli(root: &Path, args: &[OsString]) -> (Value, u8) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => return failure(e),
    };
    let journal_dir = a
        .journal
        .clone()
        .unwrap_or_else(|| root.join(".local/m3-journal"));
    let journal = match Journal::open(&journal_dir) {
        Ok(j) => j,
        Err(e) => return failure(e.code()),
    };
    let pos: Vec<&str> = a.positional.iter().map(String::as_str).collect();
    if pos == ["list"] {
        return match journal.list() {
            Ok(records) => (
                json!({"status": "ok", "records": records.iter().map(|r| json!({
                    "cid": r.cid, "job": r.job, "state": r.state, "ref": r.ref_name,
                    "run_id": r.run_id, "conclusion": r.conclusion, "created_at": r.created_at,
                })).collect::<Vec<_>>()}),
                0,
            ),
            Err(e) => failure(e.code()),
        };
    }
    let (cmd, target) = match pos.as_slice() {
        [cmd, target] => (*cmd, *target),
        _ => return failure("usage: see infra --help"),
    };
    // Resolve the job before touching the network.
    let job_name = if cmd == "dispatch" {
        target.to_string()
    } else {
        match journal.load(target) {
            Ok(r) => r.job,
            Err(e) => return failure(e.code()),
        }
    };
    let job = match load_job(root, &job_name) {
        Ok(j) => j,
        Err(e) => return failure(&e),
    };
    if cmd == "dispatch" {
        if let Err(e) = job.check_request(a.refs.as_deref().unwrap_or_default(), &a.inputs) {
            return failure(&format!("denied: {e}"));
        }
    } else if cmd == "abandon" && !a.confirm {
        return failure("abandon requires --confirm-no-run");
    } else if !matches!(cmd, "status" | "cancel" | "abandon") {
        return failure("unknown job command");
    }
    let Some(token) = transport::Token::discover() else {
        return failure("no usable GitHub token (value not printed)");
    };
    let mut http = transport::Curl::new(token);
    let mut clock = SystemClock;
    let mut engine = Engine {
        http: &mut http,
        clock: &mut clock,
        journal: &journal,
        poll_seconds: 10,
    };
    let result = match cmd {
        "dispatch" => match new_cid() {
            Some(cid) => engine.dispatch(
                &job,
                a.refs.as_deref().unwrap_or_default(),
                &a.inputs,
                a.timeout,
                &cid,
                !a.no_watch,
            ),
            None => Err(JobError::Denied("no secure randomness")),
        },
        "status" => engine.status(&job, target, a.watch),
        "cancel" => engine.cancel(&job, target),
        _ => engine.abandon(&job, target),
    };
    match result {
        Ok(rec) => report(&rec),
        Err(JobError::Journal(journal::Error::LockHeld)) if cmd == "status" => {
            // Another process is mutating; show the last durable state read-only.
            match journal.load(target) {
                Ok(rec) => {
                    let (mut v, code) = report(&rec);
                    v["lock_held"] = true.into();
                    (v, code)
                }
                Err(e) => failure(e.code()),
            }
        }
        Err(e) => failure(&e.code()),
    }
}
