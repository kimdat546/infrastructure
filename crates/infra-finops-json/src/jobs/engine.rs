//! Bounded job lifecycle: preflight → durable intent → single dispatch →
//! discovery by correlation id → watch to conclusion → cancel own run on
//! deadline. Ambiguous outcomes are recorded as `unresolved` and never retried.
use super::journal::{self, Journal, LockGuard, Record, State, valid_cid};
use super::policy::Job;
use super::time::rfc3339;
use super::transport::{Http, Method};
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const CANCEL_GRACE_SECONDS: u64 = 180;

pub trait Clock {
    fn now(&self) -> u64;
    fn sleep(&mut self, seconds: u64);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
    fn sleep(&mut self, seconds: u64) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}

#[derive(Debug, PartialEq)]
pub enum JobError {
    /// Refused by reviewed policy before any network request.
    Denied(&'static str),
    /// Preflight verification failed; nothing was dispatched.
    Preflight(&'static str),
    /// Another active record for this job exists (by correlation id).
    Busy(String),
    Journal(journal::Error),
}

impl JobError {
    pub fn code(&self) -> String {
        match self {
            Self::Denied(m) => format!("denied: {m}"),
            Self::Preflight(m) => format!("preflight_failed: {m}"),
            Self::Busy(cid) => format!("busy: active record {cid}"),
            Self::Journal(e) => e.code().into(),
        }
    }
}

impl From<journal::Error> for JobError {
    fn from(e: journal::Error) -> Self {
        Self::Journal(e)
    }
}

pub struct Engine<'a, H: Http, C: Clock> {
    pub http: &'a mut H,
    pub clock: &'a mut C,
    pub journal: &'a Journal,
    pub poll_seconds: u64,
}

fn http_detail(status: u16) -> String {
    format!("http_{status}")
}

impl<H: Http, C: Clock> Engine<'_, H, C> {
    fn stamp(&self) -> String {
        rfc3339(self.clock.now())
    }

    fn get_json(&mut self, path: &str) -> Result<Value, String> {
        let r = self
            .http
            .send(Method::Get, path, None)
            .map_err(|e| e.code().to_string())?;
        if r.status != 200 {
            return Err(http_detail(r.status));
        }
        serde_json::from_slice(&r.body).map_err(|_| "response_malformed".into())
    }

    fn preflight(&mut self, job: &Job, ref_name: &str) -> Result<(String, Value), JobError> {
        let pf = |_| JobError::Preflight("repository read failed");
        let repo = self.get_json(&format!("/repos/{}", job.repo)).map_err(pf)?;
        if repo["full_name"].as_str() != Some(job.repo.as_str()) {
            return Err(JobError::Preflight("repository identity mismatch"));
        }
        let visibility = repo["visibility"].as_str().unwrap_or("unknown").to_string();
        if job.require_public_repo && (visibility != "public" || repo["private"] != false) {
            return Err(JobError::Preflight(
                "repository not public; Actions allowance unverified",
            ));
        }
        if repo["archived"] != false || repo["disabled"] != false {
            return Err(JobError::Preflight("repository archived or disabled"));
        }
        // Account: the credential must belong to the repository owner.
        let owner = job.repo.split('/').next().unwrap_or_default();
        let user = self
            .get_json("/user")
            .map_err(|_| JobError::Preflight("token account unreadable"))?;
        if user["login"].as_str() != Some(owner) {
            return Err(JobError::Preflight(
                "token account is not the repository owner",
            ));
        }
        let git_ref = self
            .get_json(&format!("/repos/{}/git/ref/heads/{}", job.repo, ref_name))
            .map_err(|_| JobError::Preflight("ref not found"))?;
        let commit = git_ref["object"]["sha"].as_str().unwrap_or_default();
        if git_ref["ref"].as_str() != Some(format!("refs/heads/{ref_name}").as_str())
            || git_ref["object"]["type"] != "commit"
            || commit.len() != 40
            || !commit.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(JobError::Preflight("ref is not a branch commit"));
        }
        let commit = commit.to_ascii_lowercase();
        let contents = self
            .get_json(&format!(
                "/repos/{}/contents/{}?ref={commit}",
                job.repo, job.workflow
            ))
            .map_err(|_| JobError::Preflight("workflow not found at commit"))?;
        let encoded: String = contents["content"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        let bytes = (contents["encoding"] == "base64")
            .then(|| {
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
            })
            .flatten()
            .ok_or(JobError::Preflight("workflow content unreadable"))?;
        if format!("{:x}", Sha256::digest(&bytes)) != job.workflow_sha256 {
            return Err(JobError::Preflight(
                "workflow digest differs from reviewed digest",
            ));
        }
        let wf = self
            .get_json(&format!(
                "/repos/{}/actions/workflows/{}",
                job.repo,
                job.workflow_file()
            ))
            .map_err(|_| JobError::Preflight("workflow not registered"))?;
        if wf["path"].as_str() != Some(job.workflow.as_str()) || wf["state"] != "active" {
            return Err(JobError::Preflight("workflow not active"));
        }
        // Ownership: refuse while any run of this workflow is not completed,
        // whoever started it and whatever revision or attempt it is.
        let runs = self
            .get_json(&format!(
                "/repos/{}/actions/workflows/{}/runs?per_page=50",
                job.repo,
                job.workflow_file()
            ))
            .map_err(|_| JobError::Preflight("workflow runs unreadable"))?;
        let list = runs["workflow_runs"]
            .as_array()
            .ok_or(JobError::Preflight("workflow runs unreadable"))?;
        if list.iter().any(|r| r["status"] != "completed") {
            return Err(JobError::Preflight(
                "another run of this workflow is active",
            ));
        }
        let quota = json!({
            "checked_at": self.stamp(),
            "repository_visibility": visibility,
            "credential_login": owner,
            "runner": "GitHub-hosted standard runner pinned by reviewed workflow digest",
            "basis": "GitHub Actions is free for standard GitHub-hosted runners in public repositories",
            "paid_overage_possible": false,
        });
        Ok((commit, quota))
    }

    /// Validates and dispatches once. Errors are returned only before intent
    /// is persisted; afterwards every outcome is a recorded state.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch(
        &mut self,
        job: &Job,
        ref_name: &str,
        inputs: &[(String, String)],
        timeout_minutes: Option<u64>,
        cid: &str,
        watch: bool,
    ) -> Result<Record, JobError> {
        let inputs = job
            .check_request(ref_name, inputs)
            .map_err(JobError::Denied)?;
        let minutes = timeout_minutes.unwrap_or(job.max_minutes);
        if minutes == 0 || minutes > job.max_minutes {
            return Err(JobError::Denied("timeout outside reviewed bound"));
        }
        if !valid_cid(cid) {
            return Err(JobError::Denied("invalid correlation id"));
        }
        let lock = self.journal.lock(cid)?;
        let records = self.journal.list()?;
        if let Some(active) = records
            .iter()
            .find(|r| r.job == job.name && r.state.active())
        {
            return Err(JobError::Busy(active.cid.clone()));
        }
        if records.iter().any(|r| r.cid == cid) {
            return Err(JobError::Denied("correlation id already used"));
        }
        let (commit, quota) = self.preflight(job, ref_name)?;
        let now = self.clock.now();
        let mut rec = Record {
            cid: cid.into(),
            job: job.name.clone(),
            repo: job.repo.clone(),
            workflow: job.workflow.clone(),
            ref_name: ref_name.into(),
            commit_sha: commit,
            workflow_sha256: job.workflow_sha256.clone(),
            inputs: inputs.clone(),
            state: State::Intent,
            created_at: rfc3339(now),
            updated_at: rfc3339(now),
            timeout_minutes: minutes,
            deadline_unix: now + minutes * 60,
            run_id: None,
            run_attempt: None,
            run_url: None,
            run_status: None,
            conclusion: None,
            run_started_at: None,
            run_updated_at: None,
            cancel_requested: false,
            timed_out: false,
            jobs_verified: None,
            detail: None,
            quota,
            events: vec![],
        };
        rec.note("intent persisted before dispatch", rfc3339(now));
        self.journal.save(&lock, &rec)?;

        let mut payload: BTreeMap<String, String> = inputs;
        payload.insert(job.correlation_input.clone(), cid.into());
        let body = serde_json::to_vec(&json!({"ref": ref_name, "inputs": payload}))
            .map_err(|_| JobError::Denied("payload encoding failed"))?;
        let path = format!(
            "/repos/{}/actions/workflows/{}/dispatches",
            job.repo,
            job.workflow_file()
        );
        let result = self.http.send(Method::Post, &path, Some(&body));
        let at = self.stamp();
        match result {
            Ok(r) if r.status == 204 || r.status == 200 => {
                rec.transition(State::Dispatched, "dispatch accepted", at);
            }
            Ok(r) if (400..500).contains(&r.status) && r.status != 408 && r.status != 429 => {
                rec.transition(
                    State::Rejected,
                    &format!("dispatch refused {}", http_detail(r.status)),
                    at,
                );
                self.journal.save(&lock, &rec)?;
                return Ok(rec);
            }
            Ok(r) => {
                rec.transition(
                    State::Unresolved,
                    &format!("dispatch ambiguous {}; not retried", http_detail(r.status)),
                    at,
                );
                self.journal.save(&lock, &rec)?;
                return Ok(rec);
            }
            Err(e) => {
                rec.transition(
                    State::Unresolved,
                    &format!("dispatch ambiguous {}; not retried", e.code()),
                    at,
                );
                self.journal.save(&lock, &rec)?;
                return Ok(rec);
            }
        }
        self.journal.save(&lock, &rec)?;
        self.discover(job, &lock, &mut rec, job.discovery_seconds)?;
        if watch && rec.state == State::Running {
            self.watch(job, &lock, &mut rec)?;
        }
        Ok(rec)
    }

    fn find_runs(&mut self, job: &Job, rec: &Record) -> Result<Vec<Value>, String> {
        let runs = self.get_json(&format!(
            "/repos/{}/actions/workflows/{}/runs?event=workflow_dispatch&per_page=50",
            job.repo,
            job.workflow_file()
        ))?;
        let list = runs["workflow_runs"]
            .as_array()
            .ok_or("response_malformed")?;
        Ok(list
            .iter()
            .filter(|r| {
                r["display_title"]
                    .as_str()
                    .is_some_and(|t| t.split_whitespace().any(|w| w == rec.cid))
            })
            .cloned()
            .collect())
    }

    fn apply_run(rec: &mut Record, run: &Value) {
        rec.run_id = run["id"].as_u64().or(rec.run_id);
        rec.run_attempt = run["run_attempt"].as_u64();
        rec.run_url = run["html_url"].as_str().map(str::to_string);
        rec.run_status = run["status"].as_str().map(str::to_string);
        rec.conclusion = run["conclusion"].as_str().map(str::to_string);
        rec.run_started_at = run["run_started_at"].as_str().map(str::to_string);
        rec.run_updated_at = run["updated_at"].as_str().map(str::to_string);
    }

    /// Searches for our run by correlation id for up to `wait_seconds`.
    fn discover(
        &mut self,
        job: &Job,
        lock: &LockGuard,
        rec: &mut Record,
        wait_seconds: u64,
    ) -> Result<(), JobError> {
        let deadline = self.clock.now() + wait_seconds;
        loop {
            match self.find_runs(job, rec) {
                Ok(found) if found.len() == 1 => {
                    let run = &found[0];
                    Self::apply_run(rec, run);
                    let provenance_ok = run["head_sha"].as_str() == Some(rec.commit_sha.as_str())
                        && run["head_branch"].as_str() == Some(rec.ref_name.as_str())
                        && run["event"] == "workflow_dispatch"
                        && run["path"].as_str().is_some_and(|p| {
                            p == job.workflow || p.starts_with(&format!("{}@", job.workflow))
                        })
                        && run["run_attempt"] == 1;
                    let at = self.stamp();
                    rec.transition(State::Running, "run identified by correlation id", at);
                    if !provenance_ok {
                        let at = self.stamp();
                        rec.note("provenance mismatch; cancelling own run", at);
                        self.journal.save(lock, rec)?;
                        self.request_cancel(job, lock, rec)?;
                    }
                    self.journal.save(lock, rec)?;
                    return Ok(());
                }
                Ok(found) if found.len() > 1 => {
                    let at = self.stamp();
                    rec.transition(
                        State::Unresolved,
                        "multiple runs share correlation id; manual review",
                        at,
                    );
                    self.journal.save(lock, rec)?;
                    return Ok(());
                }
                _ => {}
            }
            if self.clock.now() >= deadline {
                let at = self.stamp();
                rec.transition(
                    State::Unresolved,
                    "run not found by correlation id; not retried",
                    at,
                );
                self.journal.save(lock, rec)?;
                return Ok(());
            }
            self.clock.sleep(self.poll_seconds);
        }
    }

    fn request_cancel(
        &mut self,
        job: &Job,
        lock: &LockGuard,
        rec: &mut Record,
    ) -> Result<bool, JobError> {
        let Some(id) = rec.run_id else {
            return Ok(false);
        };
        let path = format!("/repos/{}/actions/runs/{id}/cancel", job.repo);
        let result = self.http.send(Method::Post, &path, Some(b"{}"));
        let at = self.stamp();
        let ok = match result {
            Ok(r) if r.status == 202 => {
                rec.cancel_requested = true;
                rec.note("cancel accepted for own run", at);
                true
            }
            Ok(r) if r.status == 409 => {
                rec.cancel_requested = true;
                rec.note("cancel conflict http_409 (run already finishing)", at);
                true
            }
            Ok(r) => {
                rec.note(&format!("cancel failed {}", http_detail(r.status)), at);
                false
            }
            Err(e) => {
                rec.note(&format!("cancel ambiguous {}", e.code()), at);
                false
            }
        };
        self.journal.save(lock, rec)?;
        Ok(ok)
    }

    fn verify_jobs(&mut self, job: &Job, rec: &mut Record) {
        let Some(id) = rec.run_id else { return };
        // Post-run cost evidence: billable milliseconds reported by GitHub.
        let billable = self
            .get_json(&format!("/repos/{}/actions/runs/{id}/timing", job.repo))
            .ok()
            .and_then(|t| {
                let all = t["billable"].as_object()?;
                all.values()
                    .map(|v| v["total_ms"].as_u64())
                    .sum::<Option<u64>>()
            });
        if rec.quota.is_object() {
            rec.quota["observed_billable_ms"] = billable.into();
        }
        let Ok(jobs) = self.get_json(&format!(
            "/repos/{}/actions/runs/{id}/jobs?per_page=50",
            job.repo
        )) else {
            return;
        };
        let mut names: Vec<String> = jobs["jobs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|j| j["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let mut expected = job.expected_jobs.clone();
        expected.sort();
        rec.jobs_verified = Some(names == expected);
    }

    /// Polls our run until completed; cancels it once the deadline passes.
    fn watch(&mut self, job: &Job, lock: &LockGuard, rec: &mut Record) -> Result<(), JobError> {
        let Some(id) = rec.run_id else {
            return Ok(());
        };
        let mut grace_until: Option<u64> = None;
        loop {
            if let Ok(run) = self.get_json(&format!("/repos/{}/actions/runs/{id}", job.repo)) {
                let before = rec.run_status.clone();
                Self::apply_run(rec, &run);
                if rec.run_status.as_deref() == Some("completed") {
                    self.verify_jobs(job, rec);
                    let at = self.stamp();
                    let detail = format!(
                        "run completed: {}",
                        rec.conclusion.as_deref().unwrap_or("unknown")
                    );
                    rec.transition(State::Completed, &detail, at);
                    self.journal.save(lock, rec)?;
                    return Ok(());
                }
                if before != rec.run_status {
                    let at = self.stamp();
                    let detail = format!(
                        "run status {}",
                        rec.run_status.as_deref().unwrap_or("unknown")
                    );
                    rec.note(&detail, at);
                    self.journal.save(lock, rec)?;
                }
            }
            let now = self.clock.now();
            if now >= rec.deadline_unix && !rec.timed_out && !rec.cancel_requested {
                rec.timed_out = true;
                let at = self.stamp();
                rec.note("deadline reached; cancelling own run", at);
                self.journal.save(lock, rec)?;
            }
            if now >= rec.deadline_unix || rec.cancel_requested {
                let until = *grace_until.get_or_insert(now + CANCEL_GRACE_SECONDS);
                if !rec.cancel_requested {
                    self.request_cancel(job, lock, rec)?;
                }
                if now >= until {
                    let at = self.stamp();
                    rec.note("cancel not confirmed within grace; record stays active", at);
                    self.journal.save(lock, rec)?;
                    return Ok(());
                }
            }
            self.clock.sleep(self.poll_seconds);
        }
    }

    /// Reconciles a record (read-only search by correlation id; never dispatches).
    pub fn status(&mut self, job: &Job, cid: &str, watch: bool) -> Result<Record, JobError> {
        let lock = self.journal.lock(cid)?;
        let mut rec = self.journal.load(cid)?;
        if rec.state == State::Intent {
            let at = self.stamp();
            rec.transition(
                State::Unresolved,
                "intent without dispatch receipt (interrupted); not retried",
                at,
            );
            self.journal.save(&lock, &rec)?;
        }
        if matches!(rec.state, State::Dispatched | State::Unresolved) && rec.run_id.is_none() {
            self.discover(job, &lock, &mut rec, 0)?;
        }
        if rec.state == State::Running {
            if watch {
                self.watch(job, &lock, &mut rec)?;
            } else if let Some(id) = rec.run_id
                && let Ok(run) = self.get_json(&format!("/repos/{}/actions/runs/{id}", job.repo))
            {
                Self::apply_run(&mut rec, &run);
                if rec.run_status.as_deref() == Some("completed") {
                    self.verify_jobs(job, &mut rec);
                    let at = self.stamp();
                    rec.transition(State::Completed, "run completed (reconciled)", at);
                }
                self.journal.save(&lock, &rec)?;
            }
        }
        Ok(rec)
    }

    /// Cancels our own run (looked up by correlation id), bounded wait.
    pub fn cancel(&mut self, job: &Job, cid: &str) -> Result<Record, JobError> {
        let lock = self.journal.lock(cid)?;
        let mut rec = self.journal.load(cid)?;
        if !rec.state.active() {
            return Err(JobError::Denied("record is not active"));
        }
        if rec.run_id.is_none() {
            self.discover(job, &lock, &mut rec, 0)?;
        }
        if rec.run_id.is_none() {
            return Err(JobError::Denied(
                "no run identified for this correlation id",
            ));
        }
        self.request_cancel(job, &lock, &mut rec)?;
        self.watch(job, &lock, &mut rec)?;
        Ok(rec)
    }

    /// Operator closes an unresolved record only after a fresh search finds no run.
    pub fn abandon(&mut self, job: &Job, cid: &str) -> Result<Record, JobError> {
        let lock = self.journal.lock(cid)?;
        let mut rec = self.journal.load(cid)?;
        if !matches!(
            rec.state,
            State::Intent | State::Unresolved | State::Dispatched
        ) || rec.run_id.is_some()
        {
            return Err(JobError::Denied("only unresolved records without a run"));
        }
        match self.find_runs(job, &rec) {
            Ok(found) if found.is_empty() => {
                let at = self.stamp();
                rec.transition(
                    State::Abandoned,
                    "operator confirmed: no run for correlation id",
                    at,
                );
                self.journal.save(&lock, &rec)?;
                Ok(rec)
            }
            Ok(_) => Err(JobError::Denied(
                "a run with this correlation id exists; use status",
            )),
            Err(_) => Err(JobError::Preflight("run search failed; nothing changed")),
        }
    }
}
