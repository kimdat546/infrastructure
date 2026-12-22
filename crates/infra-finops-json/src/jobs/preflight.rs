//! GitHub reads only. Public standard compute is independent of monthly
//! allowances. That eligibility alone cannot satisfy the private-log gate.
use super::engine::{Clock, Engine, JobError, JobError::Preflight};
use super::journal::{Record, State};
use super::policy::Job;
use super::transport::Http;
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub(super) const OWNER: u64 = 71895607;
pub(super) const REPO: u64 = 1500336467;
pub(super) const WORKFLOW: u64 = 460229634;
const CI: u64 = 460112882;
const CI_JOBS: [(&str, &str); 4] = [
    ("rust", "ubuntu-24.04"),
    ("dashboard", "ubuntu-24.04"),
    ("edge", "ubuntu-24.04"),
    ("systemd-timers", "ubuntu-26.04"),
];
const PAGE: usize = 25;
const MAX_RUNS: usize = 1000;
pub(super) const FRESH_SECONDS: u64 = 60;
// All completed, attempt one at the reviewed cutover. Every later run must
// also have a local terminal receipt, including runs on other revisions.
pub(super) const HISTORICAL: [u64; 6] = [
    50472185323,
    50472252976,
    50472288987,
    50472503405,
    50472696156,
    50477245900,
];

pub(super) struct Assessment {
    pub commit: String,
    pub quota: Value,
    pub reviewed: bool,
    pub policies_match: bool,
    pub private_logs: bool,
    started: u64,
    reset: u64,
}

impl Assessment {
    pub fn admit(&self, now: u64) -> Result<(), JobError> {
        if !self.reviewed {
            return Err(Preflight("workflow digest differs from reviewed digest"));
        }
        if !self.policies_match {
            return Err(Preflight("main policies differ from review"));
        }
        if !self.private_logs {
            return Err(Preflight(
                "public Actions logs violate the private log requirement",
            ));
        }
        if !now
            .checked_sub(self.started)
            .is_some_and(|age| age <= FRESH_SECONDS)
            || self.reset <= now
        {
            return Err(Preflight("stale quota or identity evidence"));
        }
        Ok(())
    }
}

pub(super) fn valid_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Same paths and semantic checks for live preflight and an offline transcript.
pub(super) trait CiReads {
    fn read_ci(&mut self, path: &str) -> Result<Value, String>;

    fn main_head(&mut self, repo: &str) -> Result<String, JobError> {
        let git_ref = self
            .read_ci(&format!("/repos/{repo}/git/ref/heads/main"))
            .map_err(|_| Preflight("ref not found"))?;
        let sha = git_ref["object"]["sha"].as_str().unwrap_or_default();
        if git_ref["ref"] != "refs/heads/main"
            || git_ref["object"]["type"] != "commit"
            || !valid_sha(sha)
        {
            return Err(Preflight("ref is not a branch commit"));
        }
        Ok(sha.into())
    }

    fn digest_at(&mut self, repo: &str, path: &str, sha: &str) -> Result<String, JobError> {
        let content = self
            .read_ci(&format!("/repos/{repo}/contents/{path}?ref={sha}"))
            .map_err(|_| Preflight("reviewed file not found at commit"))?;
        if content["type"] != "file" || content["encoding"] != "base64" || content["path"] != path {
            return Err(Preflight("reviewed file unreadable"));
        }
        let encoded: String = content["content"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| Preflight("reviewed file unreadable"))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    fn ci_receipt(&mut self, repo: &str, sha: &str) -> Result<(u64, u64), JobError> {
        let path = ".github/workflows/ci.yml";
        if self.digest_at(repo, path, sha)? != crate::inventory::CI_WORKFLOW_SHA256 {
            return Err(Preflight("CI digest mismatch"));
        }
        let err = || Preflight("missing unique green main CI for commit");
        let path_runs = format!(
            "/repos/{repo}/actions/workflows/ci.yml/runs?head_sha={sha}&event=push&branch=main&per_page=2"
        );
        let ci = self.read_ci(&path_runs).map_err(|_| err())?;
        let run = &ci["workflow_runs"][0];
        if ci["total_count"] != 1
            || ci["workflow_runs"].as_array().map(Vec::len) != Some(1)
            || run["workflow_id"] != CI
            || run["repository"]["id"] != REPO
            || run["path"] != path
            || run["event"] != "push"
            || run["head_branch"] != "main"
            || run["head_sha"] != sha
            || run["status"] != "completed"
            || run["conclusion"] != "success"
        {
            return Err(err());
        }
        let id = run["id"].as_u64().filter(|id| *id > 0).ok_or_else(err)?;
        let attempt = run["run_attempt"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(err)?;
        let url = format!("/repos/{repo}/actions/runs/{id}/attempts/{attempt}/jobs?per_page=5");
        let jobs = self.read_ci(&url).map_err(|_| err())?;
        let rows = jobs["jobs"].as_array().ok_or_else(err)?;
        // Exact cardinality plus a match for every distinct name excludes
        // duplicates, substitutions and extra jobs regardless of API order.
        if jobs["total_count"].as_u64() != Some(CI_JOBS.len() as u64)
            || rows.len() != CI_JOBS.len()
            || !CI_JOBS.iter().all(|&(name, label)| {
                rows.iter().any(|j| {
                    j["name"] == name
                        && j["status"] == "completed"
                        && j["conclusion"] == "success"
                        && j["head_branch"] == "main"
                        && j["head_sha"] == sha
                        && j["labels"] == json!([label])
                        && j["run_attempt"] == attempt
                        && j["run_id"] == id
                })
            })
        {
            return Err(err());
        }
        Ok((id, attempt))
    }
}

impl<H: Http, C: Clock> CiReads for Engine<'_, H, C> {
    fn read_ci(&mut self, path: &str) -> Result<Value, String> {
        self.get_json(path)
    }
}

impl<H: Http, C: Clock> Engine<'_, H, C> {
    fn verify_history(&mut self, job: &Job, records: &[Record]) -> Result<usize, JobError> {
        let incomplete = || Preflight("workflow inventory incomplete or inconsistent");
        let mut seen = BTreeSet::new();
        let mut total = None;
        for page in 1..=MAX_RUNS / PAGE {
            let runs = self
                .get_json(&format!(
                    "/repos/{}/actions/workflows/{}/runs?per_page={PAGE}&page={page}",
                    job.repo,
                    job.workflow_file()
                ))
                .map_err(|_| incomplete())?;
            let count = runs["total_count"]
                .as_u64()
                .filter(|n| *n <= MAX_RUNS as u64)
                .ok_or_else(incomplete)? as usize;
            let list = runs["workflow_runs"].as_array().ok_or_else(incomplete)?;
            if *total.get_or_insert(count) != count
                || list.len() != PAGE.min(count.saturating_sub(seen.len()))
            {
                return Err(incomplete());
            }
            for run in list {
                let id = run["id"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or_else(incomplete)?;
                if !seen.insert(id)
                    || run["workflow_id"] != WORKFLOW
                    || run["repository"]["id"] != REPO
                    || run["path"] != job.workflow
                    || run["run_attempt"] != 1
                {
                    return Err(incomplete());
                }
                if run["status"] != "completed" {
                    return Err(Preflight("another run of this workflow is active"));
                }
                if !HISTORICAL.contains(&id)
                    && !records.iter().any(|r| {
                        r.run_id == Some(id)
                            && r.state == State::Completed
                            && r.commit_sha == run["head_sha"]
                            && r.conclusion.as_deref() == run["conclusion"].as_str()
                    })
                {
                    return Err(Preflight("run without a local terminal receipt"));
                }
            }
            if seen.len() == count {
                return Ok(count);
            }
        }
        Err(incomplete())
    }

    pub(super) fn preflight(
        &mut self,
        job: &Job,
        records: &[Record],
    ) -> Result<Assessment, JobError> {
        job.validate().map_err(JobError::Denied)?;
        let started = self.clock.now();
        let repo = self
            .get_json(&format!("/repos/{}", job.repo))
            .map_err(|_| Preflight("repository read failed"))?;
        if repo["full_name"] != job.repo
            || repo["id"] != REPO
            || repo["owner"]["id"] != OWNER
            || repo["default_branch"] != "main"
            || repo["permissions"]["push"] != true
        {
            return Err(Preflight("repository identity or access mismatch"));
        }
        if repo["visibility"] != "public" || repo["private"] != false {
            return Err(Preflight(
                "repository not public; Actions allowance unverified",
            ));
        }
        if repo["archived"] != false || repo["disabled"] != false {
            return Err(Preflight("repository archived or disabled"));
        }
        let user = self
            .get_json("/user")
            .map_err(|_| Preflight("token account unreadable"))?;
        if user["id"] != OWNER || user["login"] != "kimdat546" {
            return Err(Preflight("token account is not the repository owner"));
        }
        let commit = self.main_head(&job.repo)?;
        let reviewed = self.digest_at(&job.repo, &job.workflow, &commit)? == job.workflow_sha256;
        let policies_match = self.digest_at(&job.repo, "policies/jobs.json", &commit)?
            == format!(
                "{:x}",
                Sha256::digest(include_bytes!("../../../../policies/jobs.json"))
            )
            && self.digest_at(&job.repo, "policies/costs.json", &commit)?
                == format!(
                    "{:x}",
                    Sha256::digest(include_bytes!("../../../../policies/costs.json"))
                );
        let wf = self
            .get_json(&format!(
                "/repos/{}/actions/workflows/{}",
                job.repo,
                job.workflow_file()
            ))
            .map_err(|_| Preflight("workflow not registered"))?;
        if wf["id"] != WORKFLOW || wf["path"] != job.workflow || wf["state"] != "active" {
            return Err(Preflight("workflow not active"));
        }
        let (ci, _) = self.ci_receipt(&job.repo, &commit)?;
        let count = self.verify_history(job, records)?;
        // Headroom covers polling, cancellation, grace and terminal evidence.
        // This is API capacity only, never a proxy for paid Actions credits.
        let unknown = || Preflight("API quota unknown, stale or insufficient");
        let limits = self.get_json("/rate_limit").map_err(|_| unknown())?;
        let core = &limits["resources"]["core"];
        let limit = core["limit"].as_u64().ok_or_else(unknown)?;
        let remaining = core["remaining"].as_u64().ok_or_else(unknown)?;
        let reset = core["reset"].as_u64().ok_or_else(unknown)?;
        if self.main_head(&job.repo)? != commit {
            return Err(Preflight("main moved during preflight"));
        }
        let now = self.clock.now();
        if remaining < 128
            || remaining > limit
            || reset <= now
            || reset > now.saturating_add(3600)
            || !now
                .checked_sub(started)
                .is_some_and(|age| age <= FRESH_SECONDS)
        {
            return Err(unknown());
        }
        let private_logs = self.http.private_bounded_logs();
        let quota = json!({
            "checked_at":self.stamp(), "repository_id":REPO, "owner_id":OWNER,
            "workflow_id":WORKFLOW, "ci_run_id":ci,"workflow_runs_checked":count,
            "repository_visibility":"public", "runner":"ubuntu-24.04",
            "api_remaining":remaining, "api_reset_unix":reset, "api_minimum":128,
            "basis":"public standard hosted compute independent of monthly allowance",
            "monthly_allowance_remaining":Value::Null,
            "runner_minutes_cap":job.max_minutes,
            "incremental_cash_microusd":(reviewed && policies_match).then_some(0),
            "storage_bytes_requested":0, "private_bounded_logs":private_logs
        });
        Ok(Assessment {
            commit,
            quota,
            reviewed,
            policies_match,
            private_logs,
            started,
            reset,
        })
    }
}
