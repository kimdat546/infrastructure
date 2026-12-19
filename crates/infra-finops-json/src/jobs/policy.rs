//! Reviewed job allowlist (`policies/jobs.json`). Anything not listed is refused.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    version: u64,
    #[allow(dead_code)]
    description: String,
    jobs: BTreeMap<String, Job>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputSpec {
    Uint { max: u64 },
    Token { max_len: usize },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    #[serde(skip)]
    pub name: String,
    pub repo: String,
    pub workflow: String,
    pub workflow_sha256: String,
    pub allowed_refs: Vec<String>,
    pub correlation_input: String,
    pub inputs: BTreeMap<String, InputSpec>,
    pub expected_jobs: Vec<String>,
    pub require_public_repo: bool,
    pub max_minutes: u64,
    pub discovery_seconds: u64,
}

pub(crate) fn safe_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn input_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(crate) fn branch_name(s: &str) -> bool {
    s.len() <= 200
        && s.split('/')
            .all(|seg| safe_segment(seg) && !seg.starts_with('.') && !seg.ends_with(".lock"))
}

impl Job {
    pub fn workflow_file(&self) -> &str {
        self.workflow.rsplit('/').next().unwrap_or_default()
    }

    fn validate(&self) -> Result<(), &'static str> {
        let mut repo = self.repo.split('/');
        let ok_repo = matches!((repo.next(), repo.next(), repo.next()),
            (Some(o), Some(n), None) if safe_segment(o) && safe_segment(n));
        if !ok_repo {
            return Err("invalid repository");
        }
        let file = self
            .workflow
            .strip_prefix(".github/workflows/")
            .ok_or("workflow outside .github/workflows")?;
        if !safe_segment(file) || !(file.ends_with(".yml") || file.ends_with(".yaml")) {
            return Err("invalid workflow file");
        }
        if self.workflow_sha256.len() != 64
            || !self
                .workflow_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid workflow digest");
        }
        if self.allowed_refs.is_empty() || !self.allowed_refs.iter().all(|r| branch_name(r)) {
            return Err("invalid allowed refs");
        }
        if !input_name(&self.correlation_input)
            || self.inputs.contains_key(&self.correlation_input)
            || !self.inputs.keys().all(|k| input_name(k))
            || self.inputs.len() > 8
        {
            return Err("invalid inputs");
        }
        for spec in self.inputs.values() {
            match spec {
                InputSpec::Uint { max } if *max <= 999_999 => {}
                InputSpec::Token { max_len } if (1..=64).contains(max_len) => {}
                _ => return Err("invalid input bound"),
            }
        }
        if self.expected_jobs.is_empty() || !self.expected_jobs.iter().all(|j| safe_segment(j)) {
            return Err("invalid expected jobs");
        }
        // Quota evidence relies on standard runners being free for public
        // repositories; private-repository allowance is not verifiable here.
        if !self.require_public_repo {
            return Err("private repository quota is not verifiable");
        }
        if !(1..=30).contains(&self.max_minutes) || !(10..=600).contains(&self.discovery_seconds) {
            return Err("invalid time bounds");
        }
        Ok(())
    }

    /// Fail-closed check of caller-supplied ref and inputs. Returns the
    /// accepted inputs; the correlation input is reserved for the dispatcher.
    pub fn check_request(
        &self,
        ref_name: &str,
        inputs: &[(String, String)],
    ) -> Result<BTreeMap<String, String>, &'static str> {
        if !self.allowed_refs.iter().any(|r| r == ref_name) {
            return Err("ref not allowed for this job");
        }
        let mut accepted = BTreeMap::new();
        for (key, value) in inputs {
            if key == &self.correlation_input {
                return Err("correlation input is reserved");
            }
            let spec = self.inputs.get(key).ok_or("input not allowed")?;
            let ok = match spec {
                InputSpec::Uint { max } => {
                    !value.is_empty()
                        && value.len() <= 6
                        && value.bytes().all(|b| b.is_ascii_digit())
                        && value.parse::<u64>().is_ok_and(|v| v <= *max)
                }
                InputSpec::Token { max_len } => {
                    !value.is_empty()
                        && value.len() <= *max_len
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                }
            };
            if !ok {
                return Err("input value outside reviewed bound");
            }
            if accepted.insert(key.clone(), value.clone()).is_some() {
                return Err("duplicate input");
            }
        }
        Ok(accepted)
    }
}

/// Parses the policy and returns the named job, or refuses.
pub fn load(bytes: &[u8], name: &str) -> Result<Job, &'static str> {
    if bytes.len() > 64 * 1024 {
        return Err("job policy too large");
    }
    let file: PolicyFile = serde_json::from_slice(bytes).map_err(|_| "invalid job policy")?;
    if file.version != 1 {
        return Err("unsupported job policy version");
    }
    for (job_name, job) in &file.jobs {
        if !safe_segment(job_name) {
            return Err("invalid job name");
        }
        job.validate()?;
    }
    let mut job = file
        .jobs
        .get(name)
        .cloned()
        .ok_or("job not in reviewed list")?;
    job.name = name.into();
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: &[u8] = include_bytes!("../../../../policies/jobs.json");

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.into(), v.into())
    }

    #[test]
    fn repository_policy_loads_and_unknown_jobs_are_refused() {
        let job = load(POLICY, "m3-probe").unwrap();
        assert_eq!(job.workflow_file(), "m3-probe.yml");
        assert_eq!(load(POLICY, "deploy"), Err("job not in reviewed list"));
        assert_eq!(load(b"{}", "m3-probe"), Err("invalid job policy"));
    }

    #[test]
    fn refs_and_inputs_fail_closed() {
        let job = load(POLICY, "m3-probe").unwrap();
        assert!(job.check_request("main", &[]).is_ok());
        assert_eq!(
            job.check_request("feature/x", &[]),
            Err("ref not allowed for this job")
        );
        assert_eq!(
            job.check_request("main", &[pair("correlation_id", "x")]),
            Err("correlation input is reserved")
        );
        assert_eq!(
            job.check_request("main", &[pair("script", "rm")]),
            Err("input not allowed")
        );
        for bad in ["241", "-1", "1e3", "", "12 "] {
            assert_eq!(
                job.check_request("main", &[pair("sleep_seconds", bad)]),
                Err("input value outside reviewed bound")
            );
        }
        assert_eq!(
            job.check_request(
                "main",
                &[pair("sleep_seconds", "1"), pair("sleep_seconds", "2")]
            ),
            Err("duplicate input")
        );
        let ok = job
            .check_request("main", &[pair("sleep_seconds", "240")])
            .unwrap();
        assert_eq!(ok["sleep_seconds"], "240");
    }

    #[test]
    fn invalid_policies_are_rejected() {
        let base: serde_json::Value = serde_json::from_slice(POLICY).unwrap();
        let cases: [(&str, serde_json::Value); 6] = [
            ("workflow", "../evil.yml".into()),
            ("workflow_sha256", "abc".into()),
            ("require_public_repo", false.into()),
            ("max_minutes", 90.into()),
            ("allowed_refs", serde_json::json!(["../main"])),
            ("extra", true.into()),
        ];
        for (field, value) in cases {
            let mut policy = base.clone();
            policy["jobs"]["m3-probe"][field] = value;
            let bytes = serde_json::to_vec(&policy).unwrap();
            assert!(load(&bytes, "m3-probe").is_err(), "{field}");
        }
    }
}
