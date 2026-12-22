//! M3 bounded GitHub Actions job orchestration (`infra job ...`).
//! Only jobs reviewed in `policies/jobs.json` can be dispatched; everything
//! else is refused. No general-purpose remote shell, no automatic retries.
mod engine;
mod journal;
mod mac_ci;
mod policy;
mod preflight;
mod time;
mod transport;

#[cfg(test)]
mod tests;

use engine::{Engine, JobError, SystemClock};
use journal::{Journal, Record, State};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::Path;

pub use mac_ci::{MAX_CI_PACKET, compare_mac_ci};

pub const USAGE: &str = "infra job check <job> --ref main
infra job init
infra job dispatch m3-core-test --ref main [--timeout-minutes N] [--no-watch]
infra job status <correlation-id> [--watch]
infra job receipt <correlation-id> (local journal only)
infra job cancel <correlation-id>
infra job list
Fixed journal in .local/. GitHub credential from existing environment or gh login.";

/// Only a verified terminal success returns zero for a job.
pub fn exit_code(rec: &Record) -> u8 {
    match rec.state {
        State::Completed if rec.timed_out => 4,
        State::Completed
            if rec.conclusion.as_deref() == Some("success")
                && rec.jobs_verified == Some(true)
                && rec.artifacts_verified
                && rec.quota["observed_billable_ms"] == 0 =>
        {
            0
        }
        State::Completed | State::Rejected => 1,
        State::Running if rec.cancel_requested || rec.timed_out => 4,
        State::Running | State::Unresolved | State::Intent => 3,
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
}

fn parse(args: &[OsString]) -> Result<Args, &'static str> {
    let mut a = Args {
        positional: vec![],
        refs: None,
        inputs: vec![],
        timeout: None,
        no_watch: false,
        watch: false,
    };
    let mut it = args.iter().map(|s| s.to_str().ok_or("non-UTF-8 argument"));
    while let Some(arg) = it.next() {
        match arg? {
            "--ref" if a.refs.is_none() => {
                a.refs = Some(it.next().ok_or("missing --ref value")??.into())
            }
            "--input" => {
                let kv = it.next().ok_or("missing --input value")??;
                let (k, v) = kv.split_once('=').ok_or("input must be key=value")?;
                a.inputs.push((k.into(), v.into()));
            }
            "--timeout-minutes" if a.timeout.is_none() => {
                let v = it.next().ok_or("missing --timeout-minutes value")??;
                a.timeout = Some(v.parse().map_err(|_| "invalid --timeout-minutes")?);
            }
            "--no-watch" => a.no_watch = true,
            "--watch" => a.watch = true,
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
    let pos: Vec<&str> = a.positional.iter().map(String::as_str).collect();
    let journal_dir = root.join(".local/m3-journal");
    let cmd = pos.first().copied().unwrap_or_default();
    if (cmd != "dispatch" && (!a.inputs.is_empty() || a.timeout.is_some() || a.no_watch))
        || (cmd != "status" && a.watch)
        || (!matches!(cmd, "dispatch" | "check") && a.refs.is_some())
    {
        return failure("option not supported by this job command");
    }
    // The probe is history, not a submission or preflight target. Refuse even
    // when the checkout has never been initialized, before looking for auth.
    if matches!(pos.as_slice(), ["check" | "dispatch", "m3-probe"]) {
        return failure("m3-probe retired; use job list or job receipt");
    }
    if pos == ["init"] {
        return match Journal::init(&journal_dir) {
            Ok(_) => (json!({"status":"initialized"}), 0),
            Err(e) => failure(e.code()),
        };
    }
    let journal = match Journal::open(&journal_dir) {
        Ok(j) => j,
        Err(journal::Error::NotInitialized) if cmd == "check" => Journal::read_only(&journal_dir),
        Err(e) => return failure(e.code()),
    };
    if pos == ["list"] {
        return match journal.list() {
            Ok(records) => (
                json!({"status": "ok", "records": records.iter().map(|r| json!({
                    "cid": r.cid, "job": r.job, "state": r.state, "ref": r.ref_name,
                    "run_id": r.run_id, "conclusion": r.conclusion, "created_at": r.created_at,
                    "jobs_verified": r.jobs_verified, "timed_out": r.timed_out, "exit": exit_code(r),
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
    let job_name = if matches!(cmd, "dispatch" | "check") {
        target.to_string()
    } else {
        let rec = match journal.load(target) {
            Ok(rec) => rec,
            Err(e) => return failure(e.code()),
        };
        if cmd == "receipt" || (cmd == "status" && !a.watch && rec.job == "m3-probe") {
            // Validate the complete reservation index. A receipt is local
            // evidence, not a fresh statement about GitHub or authority to act.
            return match journal.list() {
                Ok(rows) => match rows.into_iter().find(|r| r.cid == target) {
                    Some(row) => {
                        let (mut value, code) = report(&row);
                        value["evidence_source"] = "local_journal".into();
                        (value, code)
                    }
                    None => failure("record not found in reservation index"),
                },
                Err(e) => failure(e.code()),
            };
        }
        if rec.job == "m3-probe" {
            return failure("m3-probe retired; no watch or cancellation; preserve the receipt");
        }
        rec.job
    };
    let job = match load_job(root, &job_name) {
        Ok(j) => j,
        Err(e) => return failure(&e),
    };
    if matches!(cmd, "dispatch" | "check") {
        if std::fs::read(root.join("policies/costs.json"))
            .ok()
            .as_deref()
            != Some(include_bytes!("../../../../policies/costs.json").as_slice())
            || crate::inventory::validate_checkout(root).is_err()
        {
            return failure("inventory or cost policy differs from review");
        }
        if let Err(e) = job.check_request(a.refs.as_deref().unwrap_or_default(), &a.inputs) {
            return failure(&format!("denied: {e}"));
        }
    } else if !matches!(cmd, "status" | "cancel") {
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
    };
    // This command never opens a writer, creates a journal or sends a POST.
    if cmd == "check" {
        let records = journal.list();
        let evidence = match engine.preflight(&job, records.as_deref().unwrap_or_default()) {
            Ok(value) => value,
            Err(e) => return failure(&e.code()),
        };
        let mut blockers = vec![];
        if !job.execution_enabled {
            blockers.push("workflow_execution_paused");
        }
        if !evidence.reviewed {
            blockers.push("workflow_digest_mismatch");
        }
        if !evidence.policies_match {
            blockers.push("main_policy_mismatch");
        }
        if !evidence.private_logs {
            blockers.push("public_actions_logs");
        }
        match records {
            Err(_) => blockers.push("journal_unavailable"),
            Ok(rows) if rows.iter().any(|r| r.state.active()) => {
                blockers.push("active_reservation")
            }
            _ => {}
        }
        let allowed = blockers.is_empty();
        return (
            json!({"status":if allowed{"ready"}else{"blocked"},"job":job.name,
            "main_sha":evidence.commit,"evidence":evidence.quota,"blockers":blockers}),
            if allowed { 0 } else { 2 },
        );
    }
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
        _ => return failure("unknown job command"),
    };
    match result {
        Ok(rec) => report(&rec),
        Err(JobError::Unconfirmed(cid, cause)) => (
            json!({"status":"unresolved", "cid":cid, "cause":cause, "error":"mutation result not confirmed, preserve journal and reconcile"}),
            3,
        ),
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
