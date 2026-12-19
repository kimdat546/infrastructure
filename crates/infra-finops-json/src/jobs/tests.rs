//! Lifecycle tests against a simulated GitHub REST API (no network).
use super::engine::{Clock, Engine, JobError};
use super::journal::tests::TempDir;
use super::journal::{self, Journal, State};
use super::policy::{self, Job};
use super::transport::{Http, Method, NetError, Response};
use super::{exit_code, new_cid};
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;

const POLICY: &[u8] = include_bytes!("../../../../policies/jobs.json");
const WORKFLOW: &[u8] = include_bytes!("../../../../.github/workflows/m3-probe.yml");
const REPO: &str = "/repos/kimdat546/infrastructure";
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const CID: &str = "m3-00112233445566aa";

struct Fake {
    log: Vec<(Method, String, Option<String>)>,
    visibility: &'static str,
    workflow: Vec<u8>,
    foreign_active: bool,
    dispatch: Result<u16, NetError>,
    copies: usize,
    run_head: String,
    statuses: VecDeque<(&'static str, Option<&'static str>)>,
    cancel_status: u16,
    cancelled: bool,
    dispatched_cid: Option<String>,
    login: &'static str,
}

impl Fake {
    fn new() -> Self {
        Self {
            log: vec![],
            visibility: "public",
            workflow: WORKFLOW.to_vec(),
            foreign_active: false,
            dispatch: Ok(204),
            copies: 1,
            run_head: HEAD.into(),
            statuses: VecDeque::from([
                ("queued", None),
                ("in_progress", None),
                ("completed", Some("success")),
            ]),
            cancel_status: 202,
            cancelled: false,
            dispatched_cid: None,
            login: "kimdat546",
        }
    }
    fn posts(&self) -> Vec<&str> {
        self.log
            .iter()
            .filter(|(m, ..)| *m == Method::Post)
            .map(|(_, p, _)| p.as_str())
            .collect()
    }
    fn ok(body: Value) -> Result<Response, NetError> {
        Ok(Response {
            status: 200,
            body: serde_json::to_vec(&body).unwrap(),
        })
    }
    fn run(&self) -> Value {
        json!({
            "id": 77, "run_attempt": 1, "event": "workflow_dispatch",
            "head_sha": self.run_head, "head_branch": "main",
            "path": ".github/workflows/m3-probe.yml",
            "display_title": format!("m3-probe {}", self.dispatched_cid.clone().unwrap_or_default()),
            "html_url": "https://github.com/kimdat546/infrastructure/actions/runs/77",
            "status": "queued", "conclusion": null,
        })
    }
}

impl Http for Fake {
    fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<Response, NetError> {
        let body_text = body.map(|b| String::from_utf8(b.to_vec()).unwrap());
        self.log.push((method, path.into(), body_text.clone()));
        let rest = path.strip_prefix(REPO).unwrap_or(path);
        match (method, rest) {
            (Method::Get, "") => Self::ok(json!({
                "full_name": "kimdat546/infrastructure", "visibility": self.visibility,
                "private": self.visibility != "public", "archived": false, "disabled": false,
            })),
            (Method::Get, "/user") => Self::ok(json!({"login": self.login})),
            (Method::Get, "/git/ref/heads/main") => Self::ok(json!({
                "ref": "refs/heads/main", "object": {"type": "commit", "sha": HEAD},
            })),
            (Method::Get, p) if p.starts_with("/contents/.github/workflows/m3-probe.yml?ref=") => {
                Self::ok(json!({
                    "encoding": "base64",
                    "content": base64::engine::general_purpose::STANDARD.encode(&self.workflow),
                }))
            }
            (Method::Get, "/actions/workflows/m3-probe.yml") => Self::ok(json!({
                "path": ".github/workflows/m3-probe.yml", "state": "active",
            })),
            (Method::Get, "/actions/workflows/m3-probe.yml/runs?per_page=50") => {
                let runs = if self.foreign_active {
                    vec![json!({"status": "in_progress", "display_title": "m3-probe someone-else"})]
                } else {
                    vec![json!({"status": "completed", "display_title": "m3-probe old"})]
                };
                Self::ok(json!({"workflow_runs": runs}))
            }
            (
                Method::Get,
                "/actions/workflows/m3-probe.yml/runs?event=workflow_dispatch&per_page=50",
            ) => {
                let mut runs = vec![json!({"display_title": "m3-probe m3-ffffffffffffffff"})];
                if self.dispatched_cid.is_some() {
                    runs.extend(std::iter::repeat_n(self.run(), self.copies));
                }
                Self::ok(json!({"workflow_runs": runs}))
            }
            (Method::Post, "/actions/workflows/m3-probe.yml/dispatches") => {
                let v: Value = serde_json::from_str(body_text.as_deref().unwrap()).unwrap();
                let status = self.dispatch?;
                if !(300..500).contains(&status) {
                    self.dispatched_cid =
                        v["inputs"]["correlation_id"].as_str().map(str::to_string);
                }
                Ok(Response {
                    status,
                    body: vec![],
                })
            }
            (Method::Get, "/actions/runs/77") => {
                let (status, conclusion) = if self.cancelled {
                    ("completed", Some("cancelled"))
                } else if self.statuses.len() > 1 {
                    self.statuses.pop_front().unwrap()
                } else {
                    self.statuses[0]
                };
                let mut run = self.run();
                run["status"] = status.into();
                run["conclusion"] = conclusion.into();
                Self::ok(run)
            }
            (Method::Post, "/actions/runs/77/cancel") => {
                if self.cancel_status == 202 {
                    self.cancelled = true;
                }
                Ok(Response {
                    status: self.cancel_status,
                    body: vec![],
                })
            }
            (Method::Get, "/actions/runs/77/jobs?per_page=50") => {
                Self::ok(json!({"jobs": [{"name": "probe"}]}))
            }
            (Method::Get, "/actions/runs/77/timing") => {
                Self::ok(json!({"billable": {"UBUNTU": {"total_ms": 0, "jobs": 1}}}))
            }
            _ => Ok(Response {
                status: 404,
                body: vec![],
            }),
        }
    }
}

type Check = (&'static str, fn(&mut Fake));

struct FakeClock(u64);
impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.0
    }
    fn sleep(&mut self, seconds: u64) {
        self.0 += seconds;
    }
}

fn job() -> Job {
    policy::load(POLICY, "m3-probe").unwrap()
}

struct Harness {
    _dir: TempDir,
    journal: Journal,
    fake: Fake,
    clock: FakeClock,
}

impl Harness {
    fn new(tag: &str) -> Self {
        let dir = TempDir::new(tag);
        let journal = Journal::open(&dir.0).unwrap();
        Self {
            _dir: dir,
            journal,
            fake: Fake::new(),
            clock: FakeClock(1_797_670_000),
        }
    }
    fn engine(&mut self) -> Engine<'_, Fake, FakeClock> {
        Engine {
            http: &mut self.fake,
            clock: &mut self.clock,
            journal: &self.journal,
            poll_seconds: 10,
        }
    }
    fn dispatch(
        &mut self,
        inputs: &[(String, String)],
        cid: &str,
    ) -> Result<journal::Record, JobError> {
        let job = job();
        self.engine()
            .dispatch(&job, "main", inputs, Some(5), cid, true)
    }
}

#[test]
fn reviewed_digest_matches_workflow_file() {
    assert_eq!(
        format!("{:x}", Sha256::digest(WORKFLOW)),
        job().workflow_sha256
    );
    let cid = new_cid().unwrap();
    assert!(journal::valid_cid(&cid), "{cid}");
}

#[test]
fn success_is_watched_to_conclusion_and_journaled() {
    let mut h = Harness::new("success");
    let rec = h
        .dispatch(&[("sleep_seconds".into(), "0".into())], CID)
        .unwrap();
    assert_eq!(rec.state, State::Completed);
    assert_eq!(rec.conclusion.as_deref(), Some("success"));
    assert_eq!(rec.run_id, Some(77));
    assert_eq!(rec.jobs_verified, Some(true));
    assert_eq!(rec.quota["observed_billable_ms"], 0);
    assert_eq!(rec.commit_sha, HEAD);
    assert_eq!(rec.quota["repository_visibility"], "public");
    assert_eq!(exit_code(&rec), 0);
    assert_eq!(
        h.fake.posts(),
        ["/repos/kimdat546/infrastructure/actions/workflows/m3-probe.yml/dispatches"]
    );
    let body: Value = serde_json::from_str(
        h.fake
            .log
            .iter()
            .find(|l| l.0 == Method::Post)
            .unwrap()
            .2
            .as_deref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        body,
        json!({"ref": "main", "inputs": {"correlation_id": CID, "sleep_seconds": "0"}})
    );
    assert_eq!(h.journal.load(CID).unwrap(), rec);
    // A finished record no longer blocks the next dispatch.
    h.fake = Fake::new();
    assert!(h.dispatch(&[], "m3-00112233445566bb").is_ok());
}

#[test]
fn failed_conclusion_is_visible_and_not_retried() {
    let mut h = Harness::new("failure");
    h.fake.statuses = VecDeque::from([("completed", Some("failure"))]);
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(
        (rec.state, rec.conclusion.as_deref()),
        (State::Completed, Some("failure"))
    );
    assert_eq!(exit_code(&rec), 1);
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn deadline_cancels_only_our_run() {
    let mut h = Harness::new("timeout");
    h.fake.statuses = VecDeque::from([("in_progress", None)]);
    let rec = h
        .dispatch(&[("sleep_seconds".into(), "240".into())], CID)
        .unwrap();
    assert!(rec.timed_out && rec.cancel_requested);
    assert_eq!(
        (rec.state, rec.conclusion.as_deref()),
        (State::Completed, Some("cancelled"))
    );
    assert_eq!(exit_code(&rec), 4);
    assert_eq!(
        h.fake.posts()[1],
        "/repos/kimdat546/infrastructure/actions/runs/77/cancel"
    );
    assert_eq!(h.fake.posts().len(), 2);
}

#[test]
fn unconfirmed_cancel_keeps_record_active() {
    let mut h = Harness::new("stuck");
    h.fake.statuses = VecDeque::from([("in_progress", None)]);
    h.fake.cancel_status = 500;
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(rec.state, State::Running);
    assert!(rec.timed_out);
    assert_eq!(exit_code(&rec), 4);
    assert!(matches!(h.dispatch(&[], "m3-00112233445566bb"), Err(JobError::Busy(c)) if c == CID));
}

#[test]
fn ambiguous_dispatch_is_unresolved_and_blocks_redispatch() {
    for (tag, outcome) in [
        ("amb-timeout", Err(NetError::Timeout)),
        ("amb-502", Ok(502)),
        ("amb-429", Ok(429)),
    ] {
        let mut h = Harness::new(tag);
        h.fake.dispatch = outcome;
        let rec = h.dispatch(&[], CID).unwrap();
        assert_eq!(rec.state, State::Unresolved, "{tag}");
        assert_eq!(exit_code(&rec), 3);
        assert!(
            matches!(h.dispatch(&[], "m3-00112233445566bb"), Err(JobError::Busy(c)) if c == CID)
        );
        assert_eq!(h.fake.posts().len(), 1, "{tag}: never re-dispatched");
    }
}

#[test]
fn unresolved_is_reconciled_by_correlation_id_without_dispatch() {
    let mut h = Harness::new("reconcile");
    h.fake.dispatch = Ok(502);
    h.dispatch(&[], CID).unwrap();
    let job = job();
    let rec = h.engine().status(&job, CID, true).unwrap();
    assert_eq!((rec.state, rec.run_id), (State::Completed, Some(77)));
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn abandon_requires_no_matching_run() {
    let mut h = Harness::new("abandon");
    h.fake.dispatch = Err(NetError::Network);
    h.dispatch(&[], CID).unwrap();
    let job = job();
    h.fake.dispatched_cid = Some(CID.into());
    // GitHub did create the run: abandon is refused.
    assert!(h.engine().abandon(&job, CID).is_err());
    h.fake.dispatched_cid = None;
    let rec = h.engine().abandon(&job, CID).unwrap();
    assert_eq!(rec.state, State::Abandoned);
    assert!(h.dispatch(&[], "m3-00112233445566bb").is_ok());
}

#[test]
fn definitive_refusal_is_rejected_terminal() {
    let mut h = Harness::new("rejected");
    h.fake.dispatch = Ok(422);
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(rec.state, State::Rejected);
    assert_eq!(exit_code(&rec), 1);
}

#[test]
fn missing_or_duplicate_runs_are_unresolved() {
    let mut h = Harness::new("missing");
    h.fake.copies = 0;
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(rec.state, State::Unresolved);
    let mut h = Harness::new("dupe");
    h.fake.copies = 2;
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(rec.state, State::Unresolved);
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn provenance_mismatch_cancels_own_run() {
    let mut h = Harness::new("provenance");
    h.fake.run_head = "f".repeat(40);
    h.fake.statuses = VecDeque::from([("in_progress", None)]);
    let rec = h.dispatch(&[], CID).unwrap();
    assert!(rec.cancel_requested);
    assert_eq!(rec.conclusion.as_deref(), Some("cancelled"));
    assert!(
        rec.events
            .iter()
            .any(|e| e.detail.contains("provenance mismatch"))
    );
}

#[test]
fn denials_happen_before_any_dispatch() {
    let job = job();
    let mut h = Harness::new("deny");
    let mut e = h.engine();
    assert_eq!(
        e.dispatch(&job, "dev", &[], None, CID, true).err(),
        Some(JobError::Denied("ref not allowed for this job"))
    );
    assert_eq!(
        e.dispatch(
            &job,
            "main",
            &[("cmd".into(), "id".into())],
            None,
            CID,
            true
        )
        .err(),
        Some(JobError::Denied("input not allowed"))
    );
    assert_eq!(
        e.dispatch(&job, "main", &[], Some(60), CID, true).err(),
        Some(JobError::Denied("timeout outside reviewed bound"))
    );
    assert_eq!(
        e.dispatch(&job, "main", &[], None, "x; rm", true).err(),
        Some(JobError::Denied("invalid correlation id"))
    );
    assert!(h.fake.log.is_empty(), "no request at all");

    let checks: [Check; 4] = [
        ("token account is not the repository owner", |f| {
            f.login = "someone-else"
        }),
        ("workflow digest differs from reviewed digest", |f| {
            f.workflow.push(b'#')
        }),
        ("repository not public; Actions allowance unverified", |f| {
            f.visibility = "private"
        }),
        ("another run of this workflow is active", |f| {
            f.foreign_active = true
        }),
    ];
    for (message, mutate) in checks {
        let mut h = Harness::new("preflight");
        mutate(&mut h.fake);
        assert_eq!(
            h.dispatch(&[], CID).err(),
            Some(JobError::Preflight(message))
        );
        assert!(h.fake.posts().is_empty(), "{message}");
        assert!(h.journal.list().unwrap().is_empty());
    }
}

#[test]
fn concurrent_lock_holder_blocks_dispatch() {
    let mut h = Harness::new("lock");
    let _held = h.journal.lock("other-process").unwrap();
    assert_eq!(
        h.dispatch(&[], CID).err(),
        Some(JobError::Journal(journal::Error::LockHeld))
    );
    assert!(h.fake.log.is_empty());
}

#[test]
fn journal_and_requests_never_contain_credentials() {
    let mut h = Harness::new("secret");
    h.dispatch(&[], CID).unwrap();
    let journal_text = std::fs::read_to_string(h._dir.0.join(format!("{CID}.json"))).unwrap();
    for needle in ["Bearer", "Authorization", "ghp_", "gho_", "token"] {
        assert!(!journal_text.contains(needle), "{needle}");
        assert!(
            h.fake.log.iter().all(
                |(_, p, b)| !p.contains(needle) && !b.as_deref().unwrap_or("").contains(needle)
            )
        );
    }
}
