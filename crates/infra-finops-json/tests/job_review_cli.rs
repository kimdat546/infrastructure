use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct EmptyCwd(PathBuf);

impl EmptyCwd {
    fn new(case: &str) -> Self {
        let name = format!("infra-job-review-{}-{case}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_infra"))
            .env_clear()
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(fs::read_dir(&self.0).unwrap().next().is_none());
        output
    }
}

impl Drop for EmptyCwd {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn review_fixture_emits_only_synthetic_status_without_environment() {
    let cwd = EmptyCwd::new("fixture");
    let output = cwd.run(&["jobs", "review", "--fixture"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "infra-job-review-fixture-v1",
            "source": "synthetic_fixture",
            "execution": "disabled",
            "complete_evidence": {"decision": "review_ready", "reason": null},
            "missing_quota": {"decision": "blocked", "reason": "quota_missing"}
        })
    );
}

#[test]
fn review_has_no_live_or_action_mode() {
    let cwd = EmptyCwd::new("denials");
    for args in [
        &["jobs", "review", "--live"][..],
        &["jobs", "review", "--fixture", "--details"],
        &["jobs", "dispatch", "--fixture"],
    ] {
        let output = cwd.run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(
            output.stderr.as_slice(),
            b"No network requests made. Use infra --help.\n"
        );
    }
}
