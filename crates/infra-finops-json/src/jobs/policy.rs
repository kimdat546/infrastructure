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
    pub execution_enabled: bool,
    pub max_minutes: u64,
    pub task: String,
}

impl Job {
    pub fn workflow_file(&self) -> &str {
        self.workflow.rsplit('/').next().unwrap_or_default()
    }

    // The file describes the tasks. It cannot expand the compiled authority.
    pub fn validate(&self) -> Result<(), &'static str> {
        let inputs = match self.name.as_str() {
            "m3-probe" if self.task == "probe" => {
                BTreeMap::from([("sleep_seconds".to_string(), InputSpec::Uint { max: 240 })])
            }
            "m3-core-test" if self.task == "core-test" => BTreeMap::new(),
            _ => return Err("job not in reviewed list"),
        };
        if self.repo != "kimdat546/infrastructure"
            || self.workflow != ".github/workflows/m3-probe.yml"
            || self.workflow_sha256 != crate::inventory::M3_PROBE_WORKFLOW_SHA256
            || self.allowed_refs != ["main"]
            || self.correlation_input != "correlation_id"
            || self.inputs != inputs
            || self.expected_jobs != [self.task.as_str()]
            || !self.require_public_repo
            || self.max_minutes != 5
        {
            return Err("job differs from reviewed policy");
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
        self.validate()?;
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
                        && value.len() <= 3
                        && (value == "0" || !value.starts_with('0'))
                        && value.bytes().all(|b| b.is_ascii_digit())
                        && value.parse::<u64>().is_ok_and(|v| v <= *max)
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
    let mut file: PolicyFile = serde_json::from_slice(bytes).map_err(|_| "invalid job policy")?;
    if file.version != 2 || file.jobs.len() != 2 {
        return Err("unsupported job policy version");
    }
    for (job_name, job) in &mut file.jobs {
        // Enabling execution requires a reviewed change to the workflow and CLI.
        if job.execution_enabled {
            return Err("workflow execution must stay paused");
        }
        job.name = job_name.clone();
        job.validate()?;
    }
    file.jobs.remove(name).ok_or("job not in reviewed list")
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
        for bad in ["241", "-1", "1e3", "", "12 ", "01", "0000"] {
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
        let cases: [(&str, serde_json::Value); 12] = [
            ("workflow", "../evil.yml".into()),
            ("workflow_sha256", "abc".into()),
            ("require_public_repo", false.into()),
            ("max_minutes", 90.into()),
            ("allowed_refs", serde_json::json!(["../main"])),
            ("extra", true.into()),
            ("allowed_refs", serde_json::json!(["main", "evil"])),
            ("workflow_sha256", "b".repeat(64).into()),
            ("repo", "evil/other".into()),
            ("task", "sh".into()),
            ("expected_jobs", serde_json::json!(["anything"])),
            ("inputs", serde_json::json!({"cmd":{"kind":"uint","max":3}})),
        ];
        for (field, value) in cases {
            let mut policy = base.clone();
            policy["jobs"]["m3-probe"][field] = value;
            let bytes = serde_json::to_vec(&policy).unwrap();
            assert!(load(&bytes, "m3-probe").is_err(), "{field}");
        }
    }
}
