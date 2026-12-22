//! Lifecycle tests against a simulated GitHub REST API (no network).
use super::engine::{Clock, Engine, JobError};
use super::journal::tests::TempDir;
use super::journal::{self, Journal, State};
use super::policy::{self, Job};
use super::preflight::{HISTORICAL, OWNER, REPO as REPO_ID, WORKFLOW as WF_ID};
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
    ci_runs: Value,
    ci_jobs: Value,
    foreign_active: bool,
    dispatch: Result<u16, NetError>,
    private_logs: bool,
    task: String,
    edit: fn(&str, &mut Value),
    edit_run: fn(&mut Value),
    unavailable: &'static str,
    reads: usize,
    interrupt_save: Option<std::path::PathBuf>,
    history: Vec<Value>,
    result: &'static str,
    drift_after: usize,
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
            ci_runs: json!({
                "total_count":1,"workflow_runs":[{"id":99,"run_attempt":1,"repository":{"id":REPO_ID},
                "path":".github/workflows/ci.yml","workflow_id":460112882,"head_branch":"main",
                "event":"push","head_sha":HEAD,"status":"completed","conclusion":"success"}]
            }),
            ci_jobs: json!({
                "total_count":4,
                "jobs":([
                    ("systemd-timers", "ubuntu-26.04"),
                    ("edge", "ubuntu-24.04"),
                    ("dashboard", "ubuntu-24.04"),
                    ("rust", "ubuntu-24.04"),
                ].map(|(name, label)| json!({
                    "name":name,"status":"completed","conclusion":"success","head_sha":HEAD,
                    "head_branch":"main","labels":[label],"run_attempt":1,"run_id":99
                })))
            }),
            foreign_active: false,
            dispatch: Ok(200),
            private_logs: true, // simulated protected log sink, unavailable on GitHub public
            task: "probe".into(),
            edit: |_, _| {},
            edit_run: |_| {},
            unavailable: "never",
            reads: 0,
            interrupt_save: None,
            history: vec![],
            result: "success",
            drift_after: usize::MAX,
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
            "workflow_id":WF_ID,"actor":{"id":OWNER},"triggering_actor":{"id":OWNER},
            "repository":{"id":REPO_ID},"head_repository":{"id":REPO_ID},
            "head_sha": self.run_head, "head_branch": "main",
            "path": ".github/workflows/m3-probe.yml",
            "display_title": format!("m3-{} {}", self.task,self.dispatched_cid.clone().unwrap_or_default()),
            "html_url": "https://github.com/kimdat546/infrastructure/actions/runs/77",
            "status": "queued", "conclusion": null,
        })
    }
}

impl Http for Fake {
    fn private_bounded_logs(&self) -> bool {
        self.private_logs
    }

    fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<Response, NetError> {
        let body_text = body.map(|b| String::from_utf8(b.to_vec()).unwrap());
        self.log.push((method, path.into(), body_text.clone()));
        let rest = path.strip_prefix(REPO).unwrap_or(path);
        if rest == self.unavailable {
            return Err(NetError::Timeout);
        }
        let mut data = match (method, rest) {
            (Method::Get, "") => json!({
                "id":REPO_ID,"full_name":"kimdat546/infrastructure","owner":{"id":OWNER},
                "visibility":self.visibility,"private":self.visibility!="public",
                "archived":false,"disabled":false,"default_branch":"main","permissions":{"push":true}
            }),
            (Method::Get, "/user") => json!({"login":self.login,"id":OWNER}),
            (Method::Get, "/rate_limit") => {
                json!({"resources":{"core":{"remaining":4900,"limit":5000,"reset":1_797_671_000}}})
            }
            (Method::Get, "/git/ref/heads/main") => {
                json!({"ref":"refs/heads/main","object":{"type":"commit","sha":HEAD}})
            }
            (Method::Get, p) if p.starts_with("/contents/") => {
                let file = p
                    .strip_prefix("/contents/")
                    .unwrap()
                    .strip_suffix(&format!("?ref={HEAD}"))
                    .unwrap();
                let bytes = match file {
                    ".github/workflows/ci.yml" => {
                        include_bytes!("../../../../.github/workflows/ci.yml").as_slice()
                    }
                    "policies/jobs.json" => POLICY,
                    "policies/costs.json" => {
                        include_bytes!("../../../../policies/costs.json").as_slice()
                    }
                    _ => &self.workflow,
                };
                json!({"encoding":"base64","path":file,"type":"file","content":base64::engine::general_purpose::STANDARD.encode(bytes)})
            }
            (Method::Get, "/actions/workflows/m3-probe.yml") => {
                json!({"id":WF_ID,"path":".github/workflows/m3-probe.yml","state":"active"})
            }
            (Method::Get, p) if p.starts_with("/actions/workflows/ci.yml/runs?") => {
                self.ci_runs.clone()
            }
            (Method::Get, p)
                if p.starts_with("/actions/workflows/m3-probe.yml/runs?per_page=25&page=") =>
            {
                let page = p.rsplit('=').next().unwrap().parse::<usize>().unwrap();
                let mut runs = self.history.clone();
                if self.foreign_active {
                    let mut run = self.run();
                    run["status"] = "in_progress".into();
                    runs.push(run);
                }
                json!({"total_count":runs.len(),"workflow_runs":runs.iter().skip((page-1)*25).take(25).collect::<Vec<_>>()})
            }
            (Method::Post, "/actions/workflows/m3-probe.yml/dispatches") => {
                let v: Value = serde_json::from_slice(body.unwrap()).unwrap();
                self.task = v["inputs"]["task"].as_str().unwrap().into();
                self.dispatched_cid = v["inputs"]["correlation_id"].as_str().map(String::from);
                if let Some(tmp) = &self.interrupt_save {
                    std::fs::write(tmp, b"partial").unwrap();
                }
                let status = self.dispatch?;
                let mut result = json!({"workflow_run_id":77});
                (self.edit)(rest, &mut result);
                return Ok(Response {
                    status,
                    body: serde_json::to_vec(&result).unwrap(),
                });
            }
            (Method::Get, "/actions/runs/99/attempts/1/jobs?per_page=5") => self.ci_jobs.clone(),
            (Method::Get, "/actions/runs/77") => {
                let (status, conclusion) = if self.cancelled {
                    ("completed", Some("cancelled"))
                } else if self.statuses.len() > 1 {
                    self.statuses.pop_front().unwrap()
                } else {
                    self.statuses[0]
                };
                self.reads += 1;
                let mut run = self.run();
                if self.reads > self.drift_after {
                    run["run_attempt"] = 2.into();
                }
                run["status"] = status.into();
                run["conclusion"] = conclusion.into();
                if let Some(c) = conclusion {
                    self.result = c;
                }
                (self.edit_run)(&mut run);
                run
            }
            (Method::Post, "/actions/runs/77/cancel") => {
                self.cancelled = self.cancel_status == 202;
                return Ok(Response {
                    status: self.cancel_status,
                    body: vec![],
                });
            }
            (Method::Get, "/actions/runs/77/attempts/1/jobs?per_page=2") => json!({
                "total_count":1,"jobs":[{"id":82,"name":self.task,"run_id":77,"status":"completed",
                "head_sha":HEAD,"head_branch":"main","run_attempt":1,"labels":["ubuntu-24.04"],"conclusion":self.result,
                "steps":[{"name":"Validate request","status":"completed","conclusion":"success"},
                {"name":if self.task=="probe"{"Bounded probe"}else{"Test reviewed infra-core"},"status":"completed","conclusion":"success"}]}]
            }),
            (Method::Get, "/actions/runs/77/artifacts?per_page=1") => {
                json!({"total_count":0,"artifacts":[]})
            }
            (Method::Get, "/actions/runs/77/timing") => {
                json!({"billable":{"UBUNTU":{"total_ms":0,"jobs":1,"job_runs":[{"job_id":82,"duration_ms":0}]}}})
            }
            _ => panic!("unexpected request: {method:?} {path}"),
        };
        (self.edit)(rest, &mut data);
        Self::ok(data)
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

// Only the simulated API exercises a future enabled lifecycle.
fn simulated_job(name: &str) -> Job {
    let mut job = policy::load(POLICY, name).unwrap();
    job.execution_enabled = true;
    job
}

fn core_job() -> Job {
    simulated_job("m3-core-test")
}

fn job() -> Job {
    simulated_job("m3-probe")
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
        let journal = Journal::init(&dir.0).unwrap();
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

// Exercise the same preflight as `job check`, with the checked-in paused
// policy (not simulated_job), read-only journal and an in-memory transport.
fn ci_check(fake: &mut Fake) -> Result<u64, JobError> {
    let task = policy::load(POLICY, "m3-core-test").unwrap();
    assert!(!task.execution_enabled);
    let journal = Journal::read_only(std::path::Path::new(".local/unused-ci-receipt"));
    let mut clock = FakeClock(1_797_670_000);
    let result = Engine {
        http: fake,
        clock: &mut clock,
        journal: &journal,
    }
    .preflight(&task, &[])
    .map(|proof| proof.quota["ci_run_id"].as_u64().unwrap());
    assert!(
        fake.log
            .iter()
            .all(|(method, _, body)| *method == Method::Get && body.is_none())
    );
    result
}

const INVALID_CI: JobError = JobError::Preflight("missing unique green main CI for commit");

#[test]
fn ci_receipt_requires_exact_cardinality_and_all_four_distinct_names() {
    let mut fake = Fake::new();
    // Mock order is reversed relative to the pinned workflow.
    assert_eq!(ci_check(&mut fake), Ok(99));
    let page = format!("{REPO}/actions/runs/99/attempts/1/jobs?per_page=5");
    assert!(fake.log.iter().any(|(_, path, _)| path == &page));

    for (length, total) in [(3, 3), (3, 4), (4, 3), (4, 5), (5, 4), (5, 5)] {
        let mut fake = Fake::new();
        let rows = fake.ci_jobs["jobs"].as_array_mut().unwrap();
        if length == 3 {
            rows.remove(0); // The legacy three jobs are no longer sufficient.
        } else if length == 5 {
            let mut extra = rows[0].clone();
            extra["name"] = "extra".into();
            rows.push(extra);
        }
        fake.ci_jobs["total_count"] = json!(total);
        assert_eq!(ci_check(&mut fake), Err(INVALID_CI), "{length}/{total}");
    }
    for name in ["edge", "substitute"] {
        let mut fake = Fake::new();
        fake.ci_jobs["jobs"][3]["name"] = name.into(); // Replace rust, keep its label.
        assert_eq!(ci_check(&mut fake), Err(INVALID_CI), "{name}");
    }
}

#[test]
fn ci_receipt_binds_each_successful_job_to_its_label_run_and_attempt() {
    for index in 0..4 {
        let wrong = if index == 0 {
            "ubuntu-24.04"
        } else {
            "ubuntu-26.04"
        };
        for (field, value) in [
            ("labels", json!([wrong])),
            ("labels", json!([])),
            ("labels", json!(null)),
            ("status", json!("in_progress")),
            ("conclusion", json!("skipped")),
            ("conclusion", json!("failure")),
            ("head_sha", json!("f".repeat(40))),
            ("head_branch", json!("review")),
            ("run_id", json!(98)),
            ("run_attempt", json!(2)),
        ] {
            let mut fake = Fake::new();
            fake.ci_jobs["jobs"][index][field] = value;
            assert_eq!(ci_check(&mut fake), Err(INVALID_CI), "{index}/{field}");
        }
        let mut fake = Fake::new();
        let labels = &mut fake.ci_jobs["jobs"][index]["labels"];
        labels.as_array_mut().unwrap().push(json!("self-hosted"));
        assert_eq!(ci_check(&mut fake), Err(INVALID_CI));
    }
    let mut fake = Fake::new();
    fake.ci_jobs["jobs"][0]["labels"] = json!(["ubuntu-24.04"]);
    fake.ci_jobs["jobs"][1]["labels"] = json!(["ubuntu-26.04"]);
    assert_eq!(ci_check(&mut fake), Err(INVALID_CI));
}

#[test]
fn ci_receipt_requires_the_pinned_workflow_and_unique_green_main_push() {
    for (field, value) in [
        ("id", json!(0)),
        ("run_attempt", json!(0)),
        ("workflow_id", json!(1)),
        ("repository", json!({"id":1})),
        ("path", json!(".github/workflows/other.yml")),
        ("head_sha", json!("0".repeat(40))),
        ("head_branch", json!("other")),
        ("event", json!("pull_request")),
        ("status", json!("queued")),
        ("conclusion", json!("failure")),
    ] {
        let mut fake = Fake::new();
        fake.ci_runs["workflow_runs"][0][field] = value;
        assert_eq!(ci_check(&mut fake), Err(INVALID_CI), "{field}");
    }
    let mut fake = Fake::new();
    fake.ci_runs["total_count"] = json!(2);
    assert_eq!(ci_check(&mut fake), Err(INVALID_CI));
    let mut fake = Fake::new();
    let runs = fake.ci_runs["workflow_runs"].as_array_mut().unwrap();
    runs.push(runs[0].clone());
    assert_eq!(ci_check(&mut fake), Err(INVALID_CI));
    let mut fake = Fake::new();
    fake.edit = |path, v| {
        if path.starts_with("/contents/.github/workflows/ci.yml?") {
            v["content"] = json!("e30=");
        }
    };
    assert_eq!(
        ci_check(&mut fake),
        Err(JobError::Preflight("CI digest mismatch"))
    );
}

#[test]
fn paused_policy_refuses_both_tasks_even_with_private_logs() {
    for name in ["m3-probe", "m3-core-test"] {
        let task = policy::load(POLICY, name).unwrap();
        let mut h = Harness::new("paused");
        assert_eq!(
            h.engine().dispatch(&task, "main", &[], None, CID, true),
            Err(JobError::Denied("workflow execution paused"))
        );
        assert!(h.fake.log.is_empty());
        assert!(h.journal.list().unwrap().is_empty());
        assert!(
            task.check_request("main", &[("execution_enabled".into(), "true".into())])
                .is_err()
        );
        let mut policy: Value = serde_json::from_slice(POLICY).unwrap();
        policy["jobs"][name]["execution_enabled"] = true.into();
        assert!(policy::load(&serde_json::to_vec(&policy).unwrap(), name).is_err());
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
        json!({"ref": "main", "inputs": {"correlation_id": CID, "sleep_seconds": "0","expected_sha":HEAD,"task":"probe"}})
    );
    assert_eq!(h.journal.load(CID).unwrap(), rec);
    // A finished record no longer blocks the next dispatch.
    h.fake = Fake::new();
    let next = h.dispatch(&[], "m3-00112233445566bb").unwrap();
    // Reusing a receipt is invalid even for the next intentional dispatch.
    assert_eq!(next.state, State::Unresolved);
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
fn deadline_race_preserves_timeout_when_run_finishes_before_cancel() {
    let mut h = Harness::new("deadline-race");
    let task = core_job();
    let pending = h
        .engine()
        .dispatch(&task, "main", &[], Some(1), CID, false)
        .unwrap();
    h.clock.0 = pending.deadline_unix;
    // The first poll finds a live run at the deadline. The pre-cancel
    // identity check returns a terminal run, before any cancel POST.
    h.fake.statuses = VecDeque::from([("in_progress", None), ("completed", Some("success"))]);
    let done = h.engine().status(&task, CID, true).unwrap();
    assert_eq!(done.state, State::Completed);
    assert_eq!(done.conclusion.as_deref(), Some("success"));
    assert_eq!(done.jobs_verified, Some(true));
    assert!(!done.cancel_requested);
    assert_eq!(h.fake.posts().len(), 1);
    assert_eq!(exit_code(&done), 4);
    assert!(done.timed_out);
    assert_eq!(h.journal.load(CID).unwrap(), done);
}

#[test]
fn deadline_survives_failed_account_or_attempt_check_and_restart() {
    for mode in ["account", "attempt"] {
        let mut h = Harness::new("deadline-restart");
        let pending = h
            .engine()
            .dispatch(&job(), "main", &[], None, CID, false)
            .unwrap();
        h.clock.0 = pending.deadline_unix + 1;
        if mode == "account" {
            h.fake.unavailable = "/user";
        } else {
            h.fake.drift_after = 1;
        }
        let stopped = h.engine().status(&job(), CID, true).unwrap();
        assert_eq!(stopped.state, State::Unresolved);
        assert!(!stopped.cancel_requested);
        h.journal = Journal::open(&h._dir.0).unwrap();
        assert!(h.journal.load(CID).unwrap().timed_out);
        assert!(matches!(
            h.dispatch(&[], "m3-0000000000000000"),
            Err(JobError::Busy(_))
        ));
        h.fake.unavailable = "never";
        h.fake.drift_after = usize::MAX;
        h.fake.statuses = VecDeque::from([("completed", Some("success"))]);
        let done = h.engine().status(&job(), CID, true).unwrap();
        assert_eq!(done.state, State::Completed);
        assert_eq!(exit_code(&done), 4);
        assert_eq!(h.fake.posts().len(), 1);
    }
}

#[test]
fn deadline_is_durable_before_the_next_api_request() {
    let mut h = Harness::new("deadline-crash");
    let pending = h
        .engine()
        .dispatch(&job(), "main", &[], None, CID, false)
        .unwrap();
    h.clock.0 = pending.deadline_unix;
    h.fake.edit = |path, _| {
        if path == "/user" {
            panic!("simulate interruption before account response");
        }
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        h.engine().status(&job(), CID, true)
    }));
    assert!(result.is_err());
    h.journal = Journal::open(&h._dir.0).unwrap();
    let persisted = h.journal.load(CID).unwrap();
    assert!(persisted.timed_out && !persisted.cancel_requested);
    assert_eq!(exit_code(&persisted), 4);
    h.fake.edit = |_, _| {};
    h.clock.0 -= 10;
    h.fake.statuses = VecDeque::from([("in_progress", None)]);
    let done = h.engine().status(&job(), CID, true).unwrap();
    assert!(done.timed_out && done.cancel_requested);
    assert_eq!(done.conclusion.as_deref(), Some("cancelled"));
    assert_eq!(exit_code(&done), 4);
    assert_eq!(h.fake.posts().len(), 2);
    assert!(h.fake.posts()[1].ends_with("/77/cancel"));
}

#[test]
fn deadline_single_poll_records_timeout_without_cancelling() {
    let mut h = Harness::new("deadline-single");
    let pending = h
        .engine()
        .dispatch(&job(), "main", &[], None, CID, false)
        .unwrap();
    h.fake.statuses = VecDeque::from([("in_progress", None)]);
    h.clock.0 = pending.deadline_unix - 1;
    let before = h.engine().status(&job(), CID, false).unwrap();
    assert!(!before.timed_out);
    // Status itself hasn't changed, so the deadline alone must cause a save.
    h.clock.0 = pending.deadline_unix;
    let active = h.engine().status(&job(), CID, false).unwrap();
    assert!(active.timed_out && !active.cancel_requested);
    assert!(h.journal.load(CID).unwrap().timed_out);
    h.fake.statuses = VecDeque::from([("completed", Some("success"))]);
    assert_eq!(
        exit_code(&h.engine().status(&job(), CID, false).unwrap()),
        4
    );
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn provider_timeout_survives_interrupted_evidence_read() {
    let mut h = Harness::new("provider-timeout");
    h.fake.statuses = VecDeque::from([("completed", Some("timed_out"))]);
    h.fake.edit = |path, _| {
        if path.starts_with("/actions/runs/77/attempts/1/jobs?") {
            panic!("interrupted terminal verification");
        }
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.dispatch(&[], CID)));
    assert!(result.is_err());
    h.journal = Journal::open(&h._dir.0).unwrap();
    assert!(h.journal.load(CID).unwrap().timed_out);
    h.fake.edit = |_, _| {};
    let done = h.engine().status(&job(), CID, true).unwrap();
    assert_eq!(done.state, State::Completed);
    assert_eq!(exit_code(&done), 4);
    assert_eq!(h.fake.posts().len(), 1);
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
fn lost_response_never_adopts_or_cancels_by_name_after_restart() {
    for status in [204, 502, 408] {
        let mut h = Harness::new("receipt-lost");
        h.fake.dispatch = Ok(status);
        h.dispatch(&[], CID).unwrap();
        h.journal = Journal::open(&h._dir.0).unwrap();
        let rec = h.engine().status(&job(), CID, true).unwrap();
        assert_eq!((rec.state, rec.run_id), (State::Unresolved, None));
        assert!(h.engine().cancel(&job(), CID).is_err());
        assert!(matches!(
            h.engine()
                .dispatch(&core_job(), "main", &[], None, "m3-00112233445566bb", true),
            Err(JobError::Busy(_))
        ));
        assert_eq!(h.fake.posts().len(), 1);
        assert!(
            !h.fake
                .log
                .iter()
                .any(|(_, p, _)| p.contains("event=workflow_dispatch"))
        );
    }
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
fn invalid_receipt_is_not_a_run() {
    for edit in [
        (|p: &str, v: &mut Value| {
            if p.ends_with("/dispatches") {
                *v = Value::Null
            }
        }) as fn(&str, &mut Value),
        |p, v| {
            if p.ends_with("/dispatches") {
                v["workflow_run_id"] = 0.into()
            }
        },
        |p, v| {
            if p.ends_with("/dispatches") {
                v["workflow_run_id"] = HISTORICAL[0].into()
            }
        },
    ] {
        let mut h = Harness::new("missing");
        h.fake.edit = edit;
        let rec = h.dispatch(&[], CID).unwrap();
        assert_eq!((rec.state, rec.run_id), (State::Unresolved, None));
        assert_eq!(h.fake.posts().len(), 1);
    }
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

    let checks: [Check; 5] = [
        (
            "public Actions logs violate the private log requirement",
            |f| f.private_logs = false,
        ),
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
    let _held = h.journal.lock().unwrap();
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

#[test]
fn reviewed_core_task_has_no_caller_inputs_and_resumes_from_receipt() {
    let mut h = Harness::new("core");
    for key in [
        "sleep_seconds",
        "cmd",
        "task",
        "expected_sha",
        "correlation_id",
    ] {
        assert!(
            h.engine()
                .dispatch(
                    &core_job(),
                    "main",
                    &[(key.into(), "1".into())],
                    None,
                    CID,
                    false
                )
                .is_err()
        );
    }
    assert!(h.fake.log.is_empty());
    let pending = h
        .engine()
        .dispatch(&core_job(), "main", &[], None, CID, false)
        .unwrap();
    assert_eq!(exit_code(&pending), 3);
    assert_eq!(pending.quota["incremental_cash_microusd"], 0);
    assert_eq!(pending.quota["monthly_allowance_remaining"], Value::Null);
    assert_eq!(pending.quota["reserved_runner_minutes"], 5);
    let post = h.fake.log.last().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(post.2.as_ref().unwrap()).unwrap(),
        json!({"ref":"main","inputs":{"expected_sha":HEAD,"task":"core-test","correlation_id":CID}})
    );
    h.journal = Journal::open(&h._dir.0).unwrap();
    assert!(h.engine().cancel(&job(), CID).is_err());
    let done = h.engine().status(&core_job(), CID, true).unwrap();
    assert_eq!(
        (exit_code(&done), done.job_id, done.run_attempt),
        (0, Some(82), Some(1))
    );
    assert!(done.artifacts_verified);
    assert_eq!(h.engine().status(&core_job(), CID, true).unwrap(), done);
    assert!(h.engine().cancel(&core_job(), CID).is_err());
    assert_eq!(h.fake.posts().len(), 1);
    assert!(h.dispatch(&[], CID).is_err());
}

#[test]
fn interrupted_post_leaves_intent_and_no_rearm_after_reopen() {
    let mut h = Harness::new("interrupted");
    h.fake.edit = |p, _| {
        if p.ends_with("/dispatches") {
            panic!("simulate interrupted submit")
        }
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.dispatch(&[], CID)));
    assert!(result.is_err());
    h.journal = Journal::open(&h._dir.0).unwrap();
    assert_eq!(h.journal.load(CID).unwrap().state, State::Intent);
    assert_eq!(
        h.engine().status(&job(), CID, true).unwrap().state,
        State::Unresolved
    );
    assert!(matches!(
        h.dispatch(&[], "m3-0000000000000000"),
        Err(JobError::Busy(_))
    ));
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn missing_record_directory_or_ledger_cannot_reset_ownership() {
    for part in ["record", "directory", "ledger"] {
        let mut h = Harness::new("loss");
        h.fake.dispatch = Err(NetError::Timeout);
        h.dispatch(&[], CID).unwrap();
        let root = &h._dir.0;
        let missing = match part {
            "record" => root.join(format!("{CID}.json")),
            "directory" => root.clone(),
            _ => root.with_file_name("m3-reservations"),
        };
        std::fs::rename(missing, root.with_file_name("saved")).unwrap();
        assert!(Journal::init(root).is_err());
        assert!(h.dispatch(&[], "m3-0000000000000000").is_err());
        assert_eq!(h.fake.posts().len(), 1);
    }
}

#[test]
fn stale_insufficient_or_unverified_evidence_blocks_before_reservation() {
    type Edit = fn(&str, &mut Value);
    let cases: [Edit; 9] = [
        |p, v| {
            if p.starts_with("/actions/runs/99/attempts/1/jobs?") {
                v["jobs"][0]["conclusion"] = "skipped".into()
            }
        },
        |p, v| {
            if p == "/rate_limit" {
                *v = Value::Null
            }
        },
        |p, v| {
            if p == "/rate_limit" {
                v["resources"]["core"]["remaining"] = 127.into()
            }
        },
        |p, v| {
            if p == "/rate_limit" {
                v["resources"]["core"]["reset"] = 1.into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/workflows/ci.yml/runs") {
                v["workflow_runs"][0]["head_sha"] = "f".repeat(40).into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/workflows/ci.yml/runs") {
                v["workflow_runs"][0]["conclusion"] = "failure".into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/workflows/m3-probe.yml/runs") {
                v["total_count"] = 1.into()
            }
        },
        |p, v| {
            if p.is_empty() {
                v["id"] = 1.into()
            }
        },
        |p, v| {
            if p == "/user" {
                v["id"] = 1.into()
            }
        },
    ];
    for edit in cases {
        let mut h = Harness::new("quota");
        h.fake.edit = edit;
        assert!(matches!(h.dispatch(&[], CID), Err(JobError::Preflight(_))));
        assert!(h.fake.posts().is_empty());
        assert!(h.journal.list().unwrap().is_empty());
    }
    let mut h = Harness::new("stale");
    let proof = h.engine().preflight(&job(), &[]).unwrap();
    assert!(proof.admit(h.clock.now() + 61).is_err());
    assert!(proof.admit(h.clock.now() - 1).is_err());
}

#[test]
fn checks_later_pages_unknown_receipts_and_reruns() {
    let mut h = Harness::new("pages");
    let mut records = vec![];
    for id in 100..125 {
        let mut row = h.fake.run();
        row["id"] = id.into();
        row["status"] = "completed".into();
        row["conclusion"] = "success".into();
        h.fake.history.push(row);
        let mut rec = journal::tests::sample(CID);
        rec.run_id = Some(id);
        rec.commit_sha = HEAD.into();
        rec.conclusion = Some("success".into());
        rec.state = State::Completed;
        records.push(rec);
    }
    h.fake.foreign_active = true;
    assert!(matches!(
        h.engine().preflight(&job(), &records),
        Err(JobError::Preflight(
            "another run of this workflow is active"
        ))
    ));
    assert!(h.fake.log.iter().any(|(_, p, _)| p.ends_with("&page=2")));
    h.fake.foreign_active = false;
    h.fake.history[0]["run_attempt"] = 2.into();
    assert!(h.engine().preflight(&job(), &records).is_err());
    h.fake.history[0]["run_attempt"] = 1.into();
    assert!(h.engine().preflight(&job(), &records).is_ok());
    assert!(h.dispatch(&[], CID).is_err());
    assert!(h.fake.posts().is_empty());
}

#[test]
fn explicit_cancel_and_late_completion_never_cancel_another_run() {
    let mut h = Harness::new("manual");
    h.engine()
        .dispatch(&core_job(), "main", &[], None, CID, false)
        .unwrap();
    let rec = h.engine().cancel(&core_job(), CID).unwrap();
    assert!(rec.cancel_requested && !rec.timed_out);
    assert_eq!(
        (exit_code(&rec), rec.conclusion.as_deref()),
        (1, Some("cancelled"))
    );
    assert!(h.fake.posts()[1].ends_with("/77/cancel"));
    assert_eq!(h.fake.posts().len(), 2);
    let mut h = Harness::new("late");
    h.fake.statuses = VecDeque::from([("completed", Some("success"))]);
    h.engine()
        .dispatch(&job(), "main", &[], None, CID, false)
        .unwrap();
    assert_eq!(exit_code(&h.engine().cancel(&job(), CID).unwrap()), 0);
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn mismatches_never_authorize_cancel_or_success() {
    type Edit = fn(&mut Value);
    let cases: [Edit; 12] = [
        |v| v["actor"]["id"] = 1.into(),
        |v| v["triggering_actor"]["id"] = 1.into(),
        |v| v["workflow_id"] = 1.into(),
        |v| v["repository"]["id"] = 1.into(),
        |v| v["id"] = 78.into(),
        |v| v["head_sha"] = "b".repeat(40).into(),
        |v| v["run_attempt"] = 2.into(),
        |v| v["event"] = "push".into(),
        |v| v["path"] = "other.yml".into(),
        |v| v["head_branch"] = "dev".into(),
        |v| v["display_title"] = format!("extra m3-probe {CID}").into(),
        |v| v["head_repository"]["id"] = 1.into(),
    ];
    for edit in cases {
        let mut h = Harness::new("foreign");
        h.engine()
            .dispatch(&job(), "main", &[], None, CID, false)
            .unwrap();
        h.fake.edit_run = edit;
        let rec = h.engine().cancel(&job(), CID).unwrap();
        assert_eq!((rec.state, rec.run_id), (State::Unresolved, Some(77)));
        assert!(!rec.cancel_requested);
        assert_eq!(h.fake.posts().len(), 1);
    }
    let mut h = Harness::new("rerun");
    h.fake.drift_after = 3;
    assert_eq!(h.dispatch(&[], CID).unwrap().state, State::Unresolved);
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn timeout_and_ambiguous_cancel_are_sticky_across_restart() {
    for status in [409, 500] {
        let mut h = Harness::new("ambiguous-cancel");
        h.fake.statuses = VecDeque::from([("in_progress", None)]);
        h.fake.cancel_status = status;
        let r = h.dispatch(&[], CID).unwrap();
        assert_eq!(r.state, State::Running);
        assert_eq!(h.clock.now(), r.deadline_unix + 180);
        h.journal = Journal::open(&h._dir.0).unwrap();
        let deadline = h.engine().cancel(&job(), CID).unwrap().cancel_deadline_unix;
        assert_eq!(deadline, r.cancel_deadline_unix);
        h.fake.statuses = VecDeque::from([("completed", Some("success"))]);
        let late = h.engine().status(&job(), CID, true).unwrap();
        assert_eq!(late.state, State::Completed);
        assert_eq!(exit_code(&late), 4);
        assert_eq!(h.fake.posts().len(), 2);
    }
}

#[test]
fn missing_evidence_recovers_only_on_fresh_verified_reads() {
    for path in [
        "/actions/runs/77",
        "/actions/runs/77/attempts/1/jobs?per_page=2",
        "/actions/runs/77/artifacts?per_page=1",
        "/actions/runs/77/timing",
    ] {
        let mut h = Harness::new("recover");
        h.fake.unavailable = path;
        let rec = h.dispatch(&[], CID).unwrap();
        assert_eq!(rec.state, State::Unresolved);
        assert_ne!(exit_code(&rec), 0);
        assert!(matches!(
            h.dispatch(&[], "m3-0000000000000000"),
            Err(JobError::Busy(_))
        ));
        h.journal = Journal::open(&h._dir.0).unwrap();
        h.fake.unavailable = "never";
        assert_eq!(exit_code(&h.engine().status(&job(), CID, true).unwrap()), 0);
        assert_eq!(h.fake.posts().len(), 1);
    }
}

#[test]
fn skipped_workflow_or_job_is_never_a_success_receipt() {
    for task in [job(), core_job()] {
        for scope in ["workflow", "job"] {
            let mut h = Harness::new("skipped");
            if scope == "workflow" {
                h.fake.statuses = VecDeque::from([("completed", Some("skipped"))]);
            } else {
                // An aggregate success can hide a skipped job with no runner.
                h.fake.edit = |path, body| {
                    if path.starts_with("/actions/runs/77/attempts/1/jobs?") {
                        body["jobs"][0]["conclusion"] = "skipped".into();
                        body["jobs"][0]["labels"] = json!([]);
                        body["jobs"][0]["steps"] = json!([]);
                    }
                };
            }
            let rec = h
                .engine()
                .dispatch(&task, "main", &[], None, CID, true)
                .unwrap();
            assert_eq!(rec.state, State::Unresolved);
            assert_eq!(rec.jobs_verified, Some(false));
            assert!(rec.detail.as_deref().unwrap().contains("skipped"));
            assert_eq!(exit_code(&rec), 3);
            assert_eq!(h.journal.load(CID).unwrap(), rec);
            assert!(matches!(
                h.dispatch(&[], "m3-0000000000000000"),
                Err(JobError::Busy(_))
            ));
            assert_eq!(h.fake.posts().len(), 1);
        }
    }
}

#[test]
fn incomplete_job_artifacts_or_charge_never_report_success() {
    type Edit = fn(&str, &mut Value);
    let cases: [Edit; 10] = [
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                *v = json!({"total_count":0, "jobs":[]})
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["jobs"][0]["steps"][1]["conclusion"] = "skipped".into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["total_count"] = 2.into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["jobs"][0]["name"] = "deployment".into()
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["jobs"][0]["steps"] = json!([])
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["jobs"][0]["labels"] = json!(["self-hosted"])
            }
        },
        |p, v| {
            if p.starts_with("/actions/runs/77/attempts/1/jobs?") {
                v["jobs"][0]["conclusion"] = "failure".into()
            }
        },
        |p, v| {
            if p.contains("/artifacts?") {
                v["total_count"] = 1.into()
            }
        },
        |p, v| {
            if p.ends_with("/timing") {
                v["billable"] = json!({})
            }
        },
        |p, v| {
            if p.ends_with("/timing") {
                v["billable"]["UBUNTU"]["total_ms"] = 5.into();
                v["billable"]["UBUNTU"]["job_runs"][0]["duration_ms"] = 5.into()
            }
        },
    ];
    for edit in cases {
        let mut h = Harness::new("evidence");
        h.fake.edit = edit;
        let rec = h.dispatch(&[], CID).unwrap();
        assert_eq!(rec.state, State::Unresolved);
        assert_eq!(exit_code(&rec), 3);
        assert_eq!(h.fake.posts().len(), 1);
    }
}

#[test]
fn arbitrary_provider_values_stay_out_of_the_journal() {
    let mut h = Harness::new("redact");
    h.fake.edit_run = |v| {
        v["html_url"] = "PRIVATE-MARKER".into();
        v["status"] = "PRIVATE-MARKER".into();
        v["conclusion"] = "PRIVATE-MARKER".into();
        v["updated_at"] = "PRIVATE-MARKER".into();
    };
    let rec = h.dispatch(&[], CID).unwrap();
    assert_eq!(rec.state, State::Unresolved);
    assert!(
        !serde_json::to_string(&rec)
            .unwrap()
            .contains("PRIVATE-MARKER")
    );
    assert!(!h.fake.log.iter().any(|(_, p, _)| p.ends_with("/logs")));
}

#[test]
fn cancel_revalidates_the_current_account_and_attempt() {
    for mode in ["different-account", "concurrent-rerun"] {
        let mut h = Harness::new("cancel-identity");
        h.engine()
            .dispatch(&job(), "main", &[], None, CID, false)
            .unwrap();
        if mode == "different-account" {
            h.fake.login = "other";
        } else {
            h.fake.drift_after = 1;
        }
        let r = h.engine().cancel(&job(), CID).unwrap();
        assert_eq!(r.state, State::Unresolved);
        assert!(!r.cancel_requested);
        assert_eq!(h.fake.posts().len(), 1);
    }
}

#[test]
fn pinned_request_guard_rejects_ref_case_changes_and_unbounded_inputs() {
    assert_eq!(
        format!("{:x}", Sha256::digest(WORKFLOW)),
        crate::inventory::M3_PROBE_WORKFLOW_SHA256
    );
    // Only the offline input guard is exercised, with an empty environment.
    let guard = std::str::from_utf8(WORKFLOW)
        .unwrap()
        .split_once("        run: |\n")
        .unwrap()
        .1
        .split_once("      - name: Bounded probe")
        .unwrap()
        .0;
    for (variable, value, expected) in [
        ("TASK", "core-test", true),
        ("TASK", "probe", true),
        ("TASK", "other", false),
        ("CID", "bad", false),
        ("GITHUB_REF", "refs/heads/MAIN", false),
        ("EXPECTED_SHA", "other", false),
        ("SLEEP_SECONDS", "1", false),
        ("SLEEP_SECONDS", "241", false),
        ("SLEEP_SECONDS", "01", false),
    ] {
        let status = std::process::Command::new("/bin/bash")
            .env_clear()
            .env("CID", CID)
            .env("TASK", "core-test")
            .env("GITHUB_REF", "refs/heads/main")
            .env("SLEEP_SECONDS", "0")
            .env("EXPECTED_SHA", HEAD)
            .env("GITHUB_SHA", HEAD)
            .env(variable, value)
            .args(["--noprofile", "--norc", "-eo", "pipefail", "-c", guard])
            .status()
            .unwrap();
        assert_eq!(status.success(), expected, "{variable}={value}");
    }
}

#[test]
fn failed_receipt_write_is_reported_as_unconfirmed_and_blocks_replay() {
    let mut h = Harness::new("io-failure");
    h.fake.interrupt_save = Some(h._dir.0.join(format!("{CID}.json.tmp")));
    assert_eq!(
        h.dispatch(&[], CID).unwrap_err(),
        JobError::Unconfirmed(CID.into(), "journal_io_error".into())
    );
    assert_eq!(h.journal.load(CID).unwrap().state, State::Intent);
    assert!(h.dispatch(&[], "m3-0000000000000000").is_err());
    assert_eq!(h.fake.posts().len(), 1);
}

#[test]
fn main_must_contain_the_reviewed_cost_and_job_policies() {
    let mut h = Harness::new("remote-revocation");
    h.fake.edit = |p, v| {
        if p.starts_with("/contents/policies/") {
            v["content"] = "e30=".into()
        }
    };
    assert_eq!(
        h.dispatch(&[], CID).unwrap_err(),
        JobError::Preflight("main policies differ from review")
    );
    assert!(h.fake.posts().is_empty());
}

#[test]
fn retired_probe_is_local_only_and_does_not_reinitialize_or_change_history() {
    let dir = TempDir::new("retired-cli");
    let root = dir.0.parent().unwrap();
    let call = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(|s| std::ffi::OsString::from(*s)).collect();
        super::cli(root, &args)
    };
    for cmd in ["check", "dispatch"] {
        let (value, code) = call(&[cmd, "m3-probe", "--ref", "main"]);
        assert_eq!(code, 2);
        assert!(value["error"].as_str().unwrap().contains("retired"));
    }
    assert!(!root.join(".local").exists());
    let journal = Journal::init(&root.join(".local/m3-journal")).unwrap();
    let record = journal::tests::sample(CID);
    let lock = journal.lock().unwrap();
    journal.reserve(&lock, &record).unwrap();
    for cmd in ["receipt", "status"] {
        let (value, code) = call(&[cmd, CID]);
        assert_eq!(code, 3); // No fresh provider result invented for an intent.
        assert_eq!(value["evidence_source"], "local_journal");
        assert_eq!(value["record"], serde_json::to_value(&record).unwrap());
    }
    for args in [vec!["status", CID, "--watch"], vec!["cancel", CID]] {
        let (value, code) = call(&args);
        assert_eq!(code, 2);
        assert!(value["error"].as_str().unwrap().contains("retired"));
    }
    assert_eq!(journal.list().unwrap(), vec![record]);
}

fn mac_ci_packet() -> Value {
    let mut fake = Fake::new();
    let paths = [
        format!("{REPO}/git/ref/heads/main"),
        format!("{REPO}/contents/.github/workflows/ci.yml?ref={HEAD}"),
        format!(
            "{REPO}/actions/workflows/ci.yml/runs?head_sha={HEAD}&event=push&branch=main&per_page=2"
        ),
        format!("{REPO}/actions/runs/99/attempts/1/jobs?per_page=5"),
        format!("{REPO}/git/ref/heads/main"),
    ];
    let reads: Vec<_> = paths
        .into_iter()
        .enumerate()
        .map(|(i, path)| {
            let response = fake.send(Method::Get, &path, None).unwrap();
            let body: Value = serde_json::from_slice(&response.body).unwrap();
            json!({"path":path,"status":response.status,"at_unix":2000+i,"body":body})
        })
        .collect();
    assert!(fake.posts().is_empty());
    json!({"schema":"infra.mac-main-ci.v1","main_sha":HEAD,"started_unix":2000,"reads":reads})
}

#[test]
fn mac_ci_matches_only_fresh_bracketed_observations_without_authority() {
    let p = mac_ci_packet();
    let b = serde_json::to_vec(&p).unwrap();
    for now in [2004, 2060] {
        let c = super::compare_mac_ci(HEAD, &b, now).unwrap();
        assert_eq!(c["ci_run_id"], 99);
        assert_eq!(c["ci_run_attempt"], 1);
        assert_eq!(c["execution_authorized"], false);
    }
    for now in [0, 1999, 2003, 2061, u64::MAX] {
        assert!(super::compare_mac_ci(HEAD, &b, now).is_none());
    }
    assert!(super::compare_mac_ci(&"a".repeat(40), &b, 2004).is_none());
    let mut padded = b;
    padded.resize(super::MAX_CI_PACKET, b' ');
    assert!(super::compare_mac_ci(HEAD, &padded, 2004).is_some());
    padded.push(b' ');
    assert!(super::compare_mac_ci(HEAD, &padded, 2004).is_none());
}

#[test]
fn mac_ci_rejects_inconsistent_or_ambiguous_receipts_offline() {
    let original = mac_ci_packet();
    let sha = json!("a".repeat(40));
    let cases = [
        ("/schema", json!("other")),
        ("/main_sha", sha.clone()),
        ("/started_unix", json!(2001)),
        ("/reads/0/body/object/sha", sha.clone()),
        ("/reads/1/body/content", json!("d3Jvbmc=")),
        ("/reads/2/body/total_count", json!(2)),
        ("/reads/2/body/workflow_runs/0/event", json!("pull_request")),
        ("/reads/2/body/workflow_runs/0/head_sha", sha.clone()),
        ("/reads/2/body/workflow_runs/0/head_branch", json!("dev")),
        ("/reads/2/body/workflow_runs/0/id", json!(100)),
        ("/reads/2/body/workflow_runs/0/run_attempt", json!(2)),
        ("/reads/2/body/workflow_runs/0/repository/id", json!(1)),
        ("/reads/3/body/total_count", json!(3)),
        ("/reads/3/body/jobs/0/head_sha", sha.clone()),
        ("/reads/3/body/jobs/0/labels", json!(["ubuntu-24.04"])),
        ("/reads/3/body/jobs/0/conclusion", json!("skipped")),
        ("/reads/3/body/jobs/0/name", json!("rust")),
        ("/reads/3/path", json!("/other")),
        ("/reads/3/status", json!(304)),
        ("/reads/3/at_unix", json!(2001)),
        ("/reads/4/body/object/sha", sha),
    ];
    let held = |p: &Value| {
        let bytes = serde_json::to_vec(p).unwrap();
        super::compare_mac_ci(HEAD, &bytes, 2004).is_none()
    };
    for (pointer, bad) in cases {
        let mut p = original.clone();
        *p.pointer_mut(pointer).unwrap() = bad;
        assert!(held(&p), "{pointer}");
    }
    for pointer in [
        "/reads",
        "/reads/3/body/jobs",
        "/reads/2/body/workflow_runs",
    ] {
        let mut p = original.clone();
        let rows = p.pointer_mut(pointer).unwrap().as_array_mut().unwrap();
        let r = rows.pop().unwrap();
        assert!(held(&p));
        let rows = p.pointer_mut(pointer).unwrap().as_array_mut().unwrap();
        rows.extend([r.clone(), r]);
        assert!(held(&p));
    }
    let raw = original.to_string();
    let ambiguous = raw.replace(r#""event":"push""#, r#""\u0065vent":"push","event":"push""#);
    assert_ne!(ambiguous, raw);
    assert!(super::compare_mac_ci(HEAD, ambiguous.as_bytes(), 2004).is_none());
}

fn held_ci_packet(v: &Value) -> bool {
    let bytes = serde_json::to_vec(v).unwrap();
    super::compare_mac_ci(HEAD, &bytes, 2004).is_none()
}

#[test]
fn infra39_qa_conflicting_events() {
    let original = mac_ci_packet();
    assert!(!held_ci_packet(&original));
    // A clean synthetic run inside a private wrapper is still the wrong wire
    // type. The fields and event are unmodified; only the encoding changes.
    let mut p = original.clone();
    let run = &mut p["reads"][2]["body"]["workflow_runs"][0];
    let clean = run.to_string();
    *run = json!({"$serde_json::private::RawValue":clean});
    assert!(held_ci_packet(&p));

    for pair in [
        r#"{"event":"pull_request","event":"push"}"#,
        r#"{"event":"push","event":"pull_request"}"#,
    ] {
        let wrapper = json!({"$serde_json::private::RawValue":pair});
        p["reads"][2]["body"]["workflow_runs"][0] = wrapper;
        let bytes = serde_json::to_vec(&p).unwrap();
        assert!(crate::unique_keys::parse(&bytes).is_none());
        assert!(held_ci_packet(&p));
    }

    // Even well-formed, innocuous private wrappers in ignored metadata must
    // be refused. Exercise a decoded escape and a non-leading map key.
    let mut p = original;
    let run = &mut p["reads"][2]["body"]["workflow_runs"][0];
    run["extra"] = json!([{"0":1,"FIXTURE_KEY":"null"}]);
    assert!(!held_ci_packet(&p));
    let raw = p.to_string();
    for key in [
        "$serde_json::private::RawValue",
        r"\u0024serde_json::private::RawValue",
        "$serde_json::private::Number",
        "$serde_json::private::Future",
    ] {
        let bad = raw.replace("FIXTURE_KEY", key);
        assert_ne!(bad, raw);
        assert!(super::compare_mac_ci(HEAD, bad.as_bytes(), 2004).is_none());
    }
}

#[test]
fn infra39_qa_requires_objects() {
    let p = mac_ci_packet();
    assert!(!held_ci_packet(&p));
    let positional = json!([p["schema"], p["main_sha"], p["started_unix"], p["reads"]]);
    assert!(held_ci_packet(&positional));
    for i in 0..5 {
        let row = &p["reads"][i];
        let mut q = p.clone();
        q["reads"][i] = json!([row["path"], row["status"], row["at_unix"], row["body"]]);
        assert!(held_ci_packet(&q));
        q["reads"][i] = row.clone();
        q["reads"][i]["body"] = json!([]);
        assert!(held_ci_packet(&q));
    }
}
