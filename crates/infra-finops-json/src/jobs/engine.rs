//! Bounded job lifecycle: preflight → durable intent → single dispatch →
//! bound run receipt → watch to conclusion → cancel own run on
//! deadline. Ambiguous outcomes are recorded as `unresolved` and never retried.
use super::journal::{self, Journal, LockGuard, Record, State, valid_cid};
use super::policy::Job;
use super::preflight::{HISTORICAL, OWNER, REPO, WORKFLOW, valid_sha};
use super::time::rfc3339;
use super::transport::{Http, Method};
use serde_json::{Value, json};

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
    Unconfirmed(String, String),
    Journal(journal::Error),
}

impl JobError {
    pub fn code(&self) -> String {
        match self {
            Self::Denied(m) => format!("denied: {m}"),
            Self::Preflight(m) => format!("preflight_failed: {m}"),
            Self::Unconfirmed(cid, cause) => format!("unconfirmed mutation {cid} ({cause})"),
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
}

fn http_detail(status: u16) -> String {
    format!("http_{status}")
}

impl<H: Http, C: Clock> Engine<'_, H, C> {
    pub(super) fn stamp(&self) -> String {
        rfc3339(self.clock.now())
    }

    pub(super) fn get_json(&mut self, path: &str) -> Result<Value, String> {
        let r = self
            .http
            .send(Method::Get, path, None)
            .map_err(|e| e.code().to_string())?;
        if r.status != 200 {
            return Err(http_detail(r.status));
        }
        serde_json::from_slice(&r.body).map_err(|_| "response_malformed".into())
    }

    /// The lock covers the reservation and the single POST. Release it
    /// between polls so a second process can cancel a watched run.
    pub fn dispatch(
        &mut self,
        job: &Job,
        ref_name: &str,
        inputs: &[(String, String)],
        timeout_minutes: Option<u64>,
        cid: &str,
        watch: bool,
    ) -> Result<Record, JobError> {
        let mut inputs = job
            .check_request(ref_name, inputs)
            .map_err(JobError::Denied)?;
        if !job.execution_enabled {
            return Err(JobError::Denied("workflow execution paused"));
        }
        let minutes = timeout_minutes.unwrap_or(job.max_minutes);
        if minutes == 0 || minutes > job.max_minutes {
            return Err(JobError::Denied("timeout outside reviewed bound"));
        }
        if !valid_cid(cid) {
            return Err(JobError::Denied("invalid correlation id"));
        }
        let lock = self.journal.lock()?;
        let records = self.journal.list()?;
        if let Some(active) = records.iter().find(|r| r.state.active()) {
            return Err(JobError::Busy(active.cid.clone()));
        }
        if records.iter().any(|r| r.cid == cid) {
            return Err(JobError::Denied("correlation id already used"));
        }
        let proof = self.preflight(job, &records)?;
        let now = self.clock.now();
        proof.admit(now)?;
        let mut rec = Record {
            cid: cid.into(),
            job: job.name.clone(),
            repo: job.repo.clone(),
            workflow: job.workflow.clone(),
            ref_name: ref_name.into(),
            commit_sha: proof.commit.clone(),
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
            cancel_deadline_unix: None,
            job_id: None,
            artifacts_verified: false,
            cancel_requested: false,
            timed_out: false,
            jobs_verified: None,
            detail: None,
            quota: proof.quota.clone(),
            events: vec![],
        };
        rec.quota["reserved_runner_minutes"] = job.max_minutes.into();
        inputs.insert(job.correlation_input.clone(), cid.into());
        inputs.insert("task".into(), job.task.clone());
        inputs.insert("expected_sha".into(), proof.commit.clone());
        let body = serde_json::to_vec(&json!({"ref":ref_name,"inputs":inputs}))
            .map_err(|_| JobError::Denied("payload encoding failed"))?;
        let path = format!(
            "/repos/{}/actions/workflows/{}/dispatches",
            job.repo,
            job.workflow_file()
        );
        rec.note("exclusive reservation before dispatch", self.stamp());
        self.journal.reserve(&lock, &rec)?;
        self.journal.check_lock(&lock)?;
        if proof.admit(self.clock.now()).is_err() || self.clock.now() >= rec.deadline_unix {
            rec.transition(
                State::Rejected,
                "evidence expired before POST",
                self.stamp(),
            );
        } else {
            let result = self.http.send(Method::Post, &path, Some(&body));
            let at = self.stamp();
            match result {
                Ok(r) if r.status == 200 => {
                    let receipt = serde_json::from_slice::<Value>(&r.body).ok();
                    let id = receipt
                        .as_ref()
                        .and_then(|v| v["workflow_run_id"].as_u64())
                        .filter(|id| {
                            *id > 0
                                && !HISTORICAL.contains(id)
                                && !records.iter().any(|old| old.run_id == Some(*id))
                        });
                    if let Some(id) = id {
                        rec.run_id = Some(id);
                        rec.run_url =
                            Some(format!("https://github.com/{}/actions/runs/{id}", job.repo));
                        rec.transition(State::Running, "dispatch receipt saved", at);
                    } else {
                        rec.transition(State::Unresolved, "missing or reused dispatch receipt", at);
                    }
                }
                Ok(r) if matches!(r.status, 400 | 401 | 403 | 404 | 422) => {
                    rec.transition(
                        State::Rejected,
                        &format!("dispatch refused {}", http_detail(r.status)),
                        at,
                    );
                }
                Ok(r) => rec.transition(
                    State::Unresolved,
                    &format!("dispatch ambiguous {}", http_detail(r.status)),
                    at,
                ),
                Err(e) => rec.transition(
                    State::Unresolved,
                    &format!("dispatch ambiguous {}", e.code()),
                    at,
                ),
            }
        }
        self.journal
            .save(&lock, &rec)
            .map_err(|e| JobError::Unconfirmed(cid.into(), e.code().into()))?;
        drop(lock);
        if watch && rec.state == State::Running {
            return self
                .status(job, cid, true)
                .map_err(|e| JobError::Unconfirmed(cid.into(), e.code()));
        }
        Ok(rec)
    }

    fn owned_run(&mut self, rec: &Record, id: u64) -> Result<Value, &'static str> {
        let run = self
            .get_json(&format!("/repos/{}/actions/runs/{id}", rec.repo))
            .map_err(|_| "run unavailable")?;
        if run["id"] != id
            || run["workflow_id"] != WORKFLOW
            || run["repository"]["id"] != REPO
            || run["head_repository"]["id"] != REPO
            || run["actor"]["id"] != OWNER
            || run["triggering_actor"]["id"] != OWNER
            || run["head_sha"] != rec.commit_sha
            || run["head_branch"] != "main"
            || run["event"] != "workflow_dispatch"
            || run["path"] != rec.workflow
            || run["run_attempt"] != 1
            || run["display_title"] != format!("{} {}", rec.job, rec.cid)
        {
            return Err("run identity mismatch");
        }
        match (run["status"].as_str(), run["conclusion"].as_str()) {
            (Some("queued" | "pending" | "requested" | "waiting" | "in_progress"), None)
                if run.get("conclusion") == Some(&Value::Null) => {}
            (
                Some("completed"),
                Some(
                    "success" | "failure" | "cancelled" | "timed_out" | "neutral" | "skipped"
                    | "action_required" | "stale" | "startup_failure",
                ),
            ) => {}
            _ => return Err("invalid provider state"),
        }
        Ok(run)
    }

    fn verify_terminal(
        &mut self,
        job: &Job,
        rec: &mut Record,
        id: u64,
    ) -> Result<(), &'static str> {
        let path = format!("/repos/{}/actions/runs/{id}", job.repo);
        if rec.quota["observed_billable_ms"]
            .as_u64()
            .is_some_and(|ms| ms != 0)
        {
            return Err("previous nonzero billable time, stop and review");
        }
        rec.jobs_verified = Some(false);
        rec.artifacts_verified = false;
        rec.quota["observed_billable_ms"] = Value::Null;
        if rec.conclusion.as_deref() == Some("skipped") {
            return Err("workflow skipped, no verified execution");
        }
        let jobs = self
            .get_json(&format!("{path}/attempts/1/jobs?per_page=2"))
            .map_err(|_| "job evidence unavailable")?;
        if jobs["total_count"] == 0 {
            return Err("no job execution reported");
        }
        let j = &jobs["jobs"][0];
        let jid = j["id"]
            .as_u64()
            .filter(|id| *id > 0)
            .ok_or("missing job id")?;
        if jobs["total_count"] != 1
            || jobs["jobs"].as_array().map(Vec::len) != Some(1)
            || j["run_id"] != id
            || j["run_attempt"] != 1
            || j["head_sha"] != rec.commit_sha
            || j["head_branch"] != "main"
            || j["status"] != "completed"
            || j["name"] != job.task
            || rec.job_id.is_some_and(|prior| prior != jid)
        {
            return Err("job identity mismatch");
        }
        // A workflow-level success does not prove its guarded job ran.
        if j["conclusion"] == "skipped" {
            return Err("job skipped, no verified execution");
        }
        if j["labels"] != json!(["ubuntu-24.04"])
            || j["conclusion"].as_str() != rec.conclusion.as_deref()
        {
            return Err("job runner or result mismatch");
        }
        if j["conclusion"] == "success" {
            let steps = j["steps"].as_array().ok_or("missing step evidence")?;
            let expected = if job.task == "core-test" {
                "Test reviewed infra-core"
            } else {
                "Bounded probe"
            };
            for name in ["Validate request", expected] {
                if !steps.iter().any(|s| {
                    s["name"] == name && s["status"] == "completed" && s["conclusion"] == "success"
                }) {
                    return Err("expected step did not succeed");
                }
            }
        }
        rec.job_id = Some(jid);
        rec.jobs_verified = Some(true);
        let artifacts = self
            .get_json(&format!("{path}/artifacts?per_page=1"))
            .map_err(|_| "artifact evidence unavailable")?;
        if artifacts["total_count"] != 0 || artifacts["artifacts"] != json!([]) {
            return Err("unexpected artifacts");
        }
        rec.artifacts_verified = true;
        let timing = self
            .get_json(&format!("{path}/timing"))
            .map_err(|_| "timing unavailable")?;
        let billable = &timing["billable"];
        let linux = &billable["UBUNTU"];
        let ms = linux["total_ms"].as_u64().ok_or("missing timing")?;
        if billable.as_object().map(|v| v.len()) != Some(1)
            || linux["jobs"] != 1
            || linux["job_runs"].as_array().map(Vec::len) != Some(1)
            || linux["job_runs"][0]["job_id"] != jid
            || linux["job_runs"][0]["duration_ms"] != ms
        {
            return Err("incomplete timing evidence");
        }
        rec.quota["observed_billable_ms"] = ms.into();
        if ms != 0 {
            return Err("nonzero billable time, stop and review");
        }
        // Re-read after collecting evidence to catch reruns during reconciliation.
        let latest = self.owned_run(rec, id)?;
        if latest["status"] != "completed"
            || latest["conclusion"].as_str() != rec.conclusion.as_deref()
        {
            return Err("terminal result changed");
        }
        Ok(())
    }

    fn finish(
        &mut self,
        job: &Job,
        lock: &LockGuard,
        mut rec: Record,
        id: u64,
        run: &Value,
    ) -> Result<Record, JobError> {
        rec.run_status = Some("completed".into());
        rec.conclusion = run["conclusion"].as_str().map(String::from);
        if run["conclusion"] == "timed_out" && !rec.timed_out {
            rec.timed_out = true;
            rec.note("provider reported timeout", self.stamp());
            self.journal.save(lock, &rec)?;
        }
        match self.verify_terminal(job, &mut rec, id) {
            Ok(()) => rec.transition(State::Completed, "terminal evidence verified", self.stamp()),
            Err(reason) => rec.transition(State::Unresolved, reason, self.stamp()),
        }
        self.journal.save(lock, &rec)?;
        Ok(rec)
    }

    fn request_cancel(
        &mut self,
        lock: &LockGuard,
        rec: &mut Record,
        id: u64,
    ) -> Result<(), JobError> {
        rec.cancel_requested = true;
        rec.cancel_deadline_unix = Some(self.clock.now() + CANCEL_GRACE_SECONDS);
        rec.note("cancel intent persisted", self.stamp());
        self.journal.save(lock, rec)?;
        self.journal.check_lock(lock)?;
        let path = format!("/repos/{}/actions/runs/{id}/cancel", rec.repo);
        let detail = match self.http.send(Method::Post, &path, Some(b"{}")) {
            Ok(r) if r.status == 202 => "cancel accepted, awaiting completion".into(),
            Ok(r) if r.status == 409 => "cancel conflict, awaiting completion".into(),
            Ok(r) => format!("cancel unconfirmed {}", http_detail(r.status)),
            Err(e) => format!("cancel unconfirmed {}", e.code()),
        };
        rec.note(&detail, self.stamp());
        self.journal
            .save(lock, rec)
            .map_err(|e| JobError::Unconfirmed(rec.cid.clone(), e.code().into()))?;
        Ok(())
    }

    fn reconcile(
        &mut self,
        job: &Job,
        cid: &str,
        watch: bool,
        mut cancel: bool,
    ) -> Result<Record, JobError> {
        let started = self.clock.now();
        // An independent iteration cap also bounds a stalled or regressing wall clock.
        for _ in 0..=60 {
            let lock = self.journal.lock()?;
            let mut rec = self
                .journal
                .list()?
                .into_iter()
                .find(|r| r.cid == cid)
                .ok_or(journal::Error::NotFound)?;
            let inputs: Vec<_> = rec.inputs.clone().into_iter().collect();
            job.check_request(&rec.ref_name, &inputs)
                .map_err(JobError::Denied)?;
            if rec.job != job.name
                || rec.workflow != job.workflow
                || rec.workflow_sha256 != job.workflow_sha256
                || rec.repo != job.repo
                || !valid_sha(&rec.commit_sha)
                || rec.timeout_minutes == 0
                || rec.timeout_minutes > job.max_minutes
                || rec.quota["owner_id"] != OWNER
                || rec.quota["repository_id"] != REPO
                || rec.quota["workflow_id"] != WORKFLOW
            {
                return Err(JobError::Denied("reservation does not match reviewed job"));
            }
            if !rec.state.active() {
                return if cancel {
                    Err(JobError::Denied("record is not active"))
                } else {
                    Ok(rec)
                };
            }
            let Some(id) = rec.run_id else {
                if rec.state == State::Intent {
                    rec.transition(
                        State::Unresolved,
                        "interrupted dispatch without receipt",
                        self.stamp(),
                    );
                    self.journal.save(&lock, &rec)?;
                }
                return if cancel {
                    Err(JobError::Denied("no dispatch receipt"))
                } else {
                    Ok(rec)
                };
            };
            let run = match self.owned_run(&rec, id) {
                Ok(run) => run,
                Err(reason) => {
                    rec.transition(State::Unresolved, reason, self.stamp());
                    self.journal.save(&lock, &rec)?;
                    return Ok(rec);
                }
            };
            rec.run_attempt = Some(1);
            if run["status"] == "completed" {
                return self.finish(job, &lock, rec, id, &run);
            }

            // Once a verified run is still active at the deadline, persist
            // that fact before any more I/O with GitHub, even on a single poll.
            let expired = !rec.timed_out && self.clock.now() >= rec.deadline_unix;
            if expired
                || rec.state != State::Running
                || rec.run_status.as_deref() != run["status"].as_str()
            {
                rec.run_status = run["status"].as_str().map(String::from);
                rec.conclusion = None;
                rec.timed_out |= expired;
                let detail = if expired {
                    "deadline reached with active run"
                } else {
                    "active run verified"
                };
                rec.transition(State::Running, detail, self.stamp());
                self.journal.save(&lock, &rec)?;
            }
            if !rec.cancel_requested && (cancel || (watch && rec.timed_out)) {
                let account = self.get_json("/user");
                if !account.is_ok_and(|a| a["id"] == OWNER && a["login"] == "kimdat546") {
                    rec.transition(
                        State::Unresolved,
                        "cannot verify cancelling account",
                        self.stamp(),
                    );
                    self.journal.save(&lock, &rec)?;
                    return Ok(rec);
                }
                // A restarted CLI may have different credentials. Re-read the
                // attempt after that check and before committing the cancel.
                match self.owned_run(&rec, id) {
                    Ok(current) if current["status"] == "completed" => {
                        return self.finish(job, &lock, rec, id, &current);
                    }
                    Ok(_) => {}
                    Err(reason) => {
                        rec.transition(State::Unresolved, reason, self.stamp());
                        self.journal.save(&lock, &rec)?;
                        return Ok(rec);
                    }
                }
                rec.timed_out |= self.clock.now() >= rec.deadline_unix;
                self.request_cancel(&lock, &mut rec, id)?;
            }
            cancel = false;
            if !watch {
                return Ok(rec);
            }
            let now = self.clock.now();
            if now < started || rec.cancel_deadline_unix.is_some_and(|d| now >= d) {
                rec.note("watch stopped without terminal confirmation", self.stamp());
                self.journal.save(&lock, &rec)?;
                return Ok(rec);
            }
            let until = rec.cancel_deadline_unix.unwrap_or(rec.deadline_unix);
            drop(lock);
            self.clock.sleep(10.min(until.saturating_sub(now)));
        }
        Err(JobError::Denied(
            "watch limit reached, reservation remains active",
        ))
    }

    pub fn status(&mut self, job: &Job, cid: &str, watch: bool) -> Result<Record, JobError> {
        self.reconcile(job, cid, watch, false)
    }
    pub fn cancel(&mut self, job: &Job, cid: &str) -> Result<Record, JobError> {
        self.reconcile(job, cid, true, true)
    }
}
