//! Offline inventory consistency checks. Not current provider evidence or authorization.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;

const MAX_FILE: u64 = 1024 * 1024;
const RELEASE_WORKFLOW: &str = "agent-release.yml";
const CI_WORKFLOW: &str = "ci.yml";
const MAX_REVIEWED_WORKFLOW: u64 = 16 * 1024;
// Owner-dispatched, main-only release from 535d86f. A digest is an
// offline inventory exception, never permission to run the workflow.
const RELEASE_WORKFLOW_SHA256: &str =
    "cb20f128db875a4f58063f28df57ba0c3c2403ee512ae1155ebddc81e080321b";
// Secret-free offline PR/push checks (read-only token, no deploy). Editing
// ci.yml requires updating this digest; unknown workflows stay rejected.
pub(crate) const CI_WORKFLOW_SHA256: &str =
    "68555306a303bac7af5be768a8289057130cc00db88bd860778381a6bb9ec301";
// Paused M3 probe and pinned infra-core unit tests (workflow_dispatch only, permissions {}).
// Must equal workflow_sha256 in policies/jobs.json; editing either needs both.
const M3_PROBE_WORKFLOW: &str = "m3-probe.yml";
pub(crate) const M3_PROBE_WORKFLOW_SHA256: &str =
    "c24d062c5daac7d76e6f7dd71a2f46d1fe672a89f325116ca198725154ed9099";
const FILES: [&str; 8] = [
    "inventory/cloud.json",
    "inventory/projects.json",
    "inventory/servers.json",
    "policies/costs.json",
    "policies/compute.json",
    "policies/deployment.json",
    "policies/security.json",
    "inventory/connections.json",
];

fn integer(v: &Value) -> Result<u64, &'static str> {
    v.as_u64().ok_or("invalid count")
}

fn check(ok: bool, message: &'static str) -> Result<(), &'static str> {
    if ok { Ok(()) } else { Err(message) }
}

fn validate(values: &[Value; 8]) -> Result<(), &'static str> {
    let [
        cloud,
        projects,
        servers,
        cost,
        compute,
        deployment,
        security,
        _,
    ] = values;
    let g = &cloud["github"];
    check(
        integer(&g["public"])?.checked_add(integer(&g["private"])?)
            == Some(integer(&g["accessible_repositories"])?),
        "github inventory count mismatch",
    )?;
    check(
        projects["vercel"]
            .as_array()
            .ok_or("invalid project list")?
            .len() as u64
            == integer(&cloud["vercel"]["projects"])?,
        "vercel inventory count mismatch",
    )?;
    let mut hosts = servers["servers"]
        .as_array()
        .ok_or("invalid host list")?
        .iter()
        .filter(|s| s["id"] == "thinkpad-e480");
    let host = hosts.next().ok_or("missing private host")?;
    check(hosts.next().is_none(), "duplicate private host")?;
    let names = host["container_names"]
        .as_array()
        .ok_or("invalid container list")?;
    let unique: BTreeSet<_> = names
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|s| !s.is_empty())
                .ok_or("invalid container name")
        })
        .collect::<Result<_, _>>()?;
    check(
        unique.len() == names.len() && unique.len() as u64 == integer(&host["running_containers"])?,
        "container count mismatch",
    )?;
    check(
        cost["monthly_incremental_cash_budget"].as_f64() == Some(0.0)
            && cost["allow_paid_overage"] == false
            && cost["usage_unknown_is_zero"] == false,
        "cost guard disabled or unknown",
    )?;
    check(
        compute["docker_sandbox"]["enabled"] == false,
        "docker execution not locked",
    )?;
    check(deployment["enabled"] == false, "deployment not locked")?;
    check(
        security["public_admin_ports"] == false,
        "public admin ports not locked",
    )
}

fn reviewed_workflow(path: &Path) -> Result<bool, &'static str> {
    let expected = match path.file_name().and_then(|name| name.to_str()) {
        Some(RELEASE_WORKFLOW) => RELEASE_WORKFLOW_SHA256,
        Some(CI_WORKFLOW) => CI_WORKFLOW_SHA256,
        Some(M3_PROBE_WORKFLOW) => M3_PROBE_WORKFLOW_SHA256,
        _ => return Ok(false),
    };
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| "cannot read reviewed workflow")?
        .take(MAX_REVIEWED_WORKFLOW + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read reviewed workflow")?;
    Ok(bytes.len() as u64 <= MAX_REVIEWED_WORKFLOW
        && format!("{:x}", Sha256::digest(&bytes)) == expected)
}

fn validate_workflow_entries(path: &Path, top_level: bool) -> Result<(), &'static str> {
    let entries = fs::read_dir(path).map_err(|_| "cannot inspect workflow directory")?;
    for entry in entries {
        let entry = entry.map_err(|_| "cannot inspect workflow entry")?;
        let kind = entry
            .file_type()
            .map_err(|_| "cannot inspect workflow type")?;
        if kind.is_symlink() {
            return Err("workflow symlink not allowed");
        }
        let path = entry.path();
        if kind.is_dir() {
            validate_workflow_entries(&path, false)?;
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"))
            && !(top_level && kind.is_file() && reviewed_workflow(&path)?)
        {
            return Err("active workflow present");
        }
    }
    Ok(())
}

fn validate_workflows(root: &Path) -> Result<(), &'static str> {
    let path = root.join(".github/workflows");
    for dir in [root.join(".github"), path.clone()] {
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err("workflow symlink not allowed");
            }
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err("cannot inspect workflow directory"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err("cannot inspect workflow directory"),
        }
    }
    validate_workflow_entries(&path, true)
}

/// Checks a local checkout only. Never emits file contents or raw parser errors.
pub fn validate_checkout(root: &Path) -> Result<(), &'static str> {
    let mut values = Vec::with_capacity(FILES.len());
    for file in FILES {
        let mut bytes = Vec::new();
        fs::File::open(root.join(file))
            .map_err(|_| "cannot read inventory or policy")?
            .take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "cannot read inventory or policy")?;
        check(
            bytes.len() as u64 <= MAX_FILE,
            "inventory or policy exceeds limit",
        )?;
        values
            .push(serde_json::from_slice(&bytes).map_err(|_| "invalid inventory or policy JSON")?);
    }
    let values = values.try_into().map_err(|_| "invalid inventory set")?;
    validate(&values)?;
    validate_workflows(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> [Value; 8] {
        [
            json!({"github":{"public":1,"private":2,"accessible_repositories":3},"vercel":{"projects":1}}),
            json!({"vercel":[{}]}),
            json!({"servers":[{"id":"thinkpad-e480","container_names":["fixture"],"running_containers":1}]}),
            json!({"monthly_incremental_cash_budget":0,"allow_paid_overage":false,"usage_unknown_is_zero":false}),
            json!({"docker_sandbox":{"enabled":false}}),
            json!({"enabled":false}),
            json!({"public_admin_ports":false}),
            json!({}),
        ]
    }

    #[test]
    fn valid_inventory_and_policy() {
        assert_eq!(validate(&fixture()), Ok(()));
    }

    #[test]
    fn rejects_missing_counts_and_duplicate_names() {
        for (index, key, value) in [
            (0, "/github/public", json!(null)),
            (0, "/github/private", json!(3)),
            (1, "/vercel", json!([])),
            (
                2,
                "/servers/0/container_names",
                json!(["fixture", "fixture"]),
            ),
        ] {
            let mut data = fixture();
            *data[index].pointer_mut(key).unwrap() = value;
            assert!(validate(&data).is_err());
        }
    }

    #[test]
    fn safety_flags_fail_closed() {
        for (index, key) in [
            (3, "/allow_paid_overage"),
            (3, "/usage_unknown_is_zero"),
            (4, "/docker_sandbox/enabled"),
            (5, "/enabled"),
            (6, "/public_admin_ports"),
        ] {
            for value in [json!(true), json!(null), json!("false")] {
                let mut data = fixture();
                *data[index].pointer_mut(key).unwrap() = value;
                assert!(validate(&data).is_err());
            }
        }
        let mut data = fixture();
        data[3]["monthly_incremental_cash_budget"] = json!(1);
        assert!(validate(&data).is_err());
    }

    const RELEASE_BYTES: &[u8] = include_bytes!("../../../.github/workflows/agent-release.yml");
    const CI_BYTES: &[u8] = include_bytes!("../../../.github/workflows/ci.yml");
    const PROBE_BYTES: &[u8] = include_bytes!("../../../.github/workflows/m3-probe.yml");
    const JOBS_POLICY: &[u8] = include_bytes!("../../../policies/jobs.json");

    struct TempCheckout(std::path::PathBuf);

    impl TempCheckout {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            use std::time::{SystemTime, UNIX_EPOCH};
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "infra-inventory-{}-{now}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn workflow(&self, relative: &str, bytes: &[u8]) {
            let path = self.0.join(".github/workflows").join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }

    impl Drop for TempCheckout {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_exact_reviewed_workflows_pass() {
        let checkout = TempCheckout::new();
        assert_eq!(validate_workflows(&checkout.0), Ok(()));
        checkout.workflow(RELEASE_WORKFLOW, RELEASE_BYTES);
        assert_eq!(validate_workflows(&checkout.0), Ok(()));
        checkout.workflow(CI_WORKFLOW, CI_BYTES);
        assert_eq!(validate_workflows(&checkout.0), Ok(()));
        checkout.workflow(M3_PROBE_WORKFLOW, PROBE_BYTES);
        assert_eq!(validate_workflows(&checkout.0), Ok(()));
        checkout.workflow("finops-sync.yaml", b"on: [schedule]");
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("active workflow present")
        );
    }

    #[test]
    fn rejects_modified_renamed_nested_or_oversize_release_workflows() {
        for name in [
            "agent-release.yaml",
            "nested/agent-release.yml",
            "other.YML",
        ] {
            let checkout = TempCheckout::new();
            checkout.workflow(name, RELEASE_BYTES);
            assert_eq!(
                validate_workflows(&checkout.0),
                Err("active workflow present"),
                "{name}"
            );
        }

        let checkout = TempCheckout::new();
        let mut modified = RELEASE_BYTES.to_vec();
        modified.extend_from_slice(b"\n# changed even without a new trigger\n");
        checkout.workflow(RELEASE_WORKFLOW, &modified);
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("active workflow present")
        );
        let oversized = vec![b' '; MAX_REVIEWED_WORKFLOW as usize + 1];
        checkout.workflow(RELEASE_WORKFLOW, &oversized);
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("active workflow present")
        );
    }

    #[test]
    fn rejects_changed_relocated_or_swapped_ci_workflow() {
        for (name, bytes) in [
            (CI_WORKFLOW, RELEASE_BYTES),
            (RELEASE_WORKFLOW, CI_BYTES),
            ("nested/ci.yml", CI_BYTES),
            ("ci.yaml", CI_BYTES),
            ("billing-read-once.yml", b"on: [push]".as_slice()),
        ] {
            let checkout = TempCheckout::new();
            checkout.workflow(name, bytes);
            assert_eq!(
                validate_workflows(&checkout.0),
                Err("active workflow present"),
                "{name}"
            );
        }
        let checkout = TempCheckout::new();
        let mut changed = CI_BYTES.to_vec();
        changed.push(b' ');
        checkout.workflow(CI_WORKFLOW, &changed);
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("active workflow present")
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_reviewed_workflow_and_directory_symlinks() {
        use std::os::unix::fs::symlink;
        let checkout = TempCheckout::new();
        let workflows = checkout.0.join(".github/workflows");
        fs::create_dir_all(&workflows).unwrap();
        let file = checkout.0.join("known-bytes");
        fs::write(&file, RELEASE_BYTES).unwrap();
        symlink(&file, workflows.join(RELEASE_WORKFLOW)).unwrap();
        symlink(file, workflows.join(CI_WORKFLOW)).unwrap();
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("workflow symlink not allowed")
        );

        let checkout = TempCheckout::new();
        let relocated = checkout.0.join("relocated");
        fs::create_dir_all(relocated.join("workflows")).unwrap();
        fs::write(
            relocated.join("workflows").join(RELEASE_WORKFLOW),
            RELEASE_BYTES,
        )
        .unwrap();
        symlink(relocated, checkout.0.join(".github")).unwrap();
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("workflow symlink not allowed")
        );

        let checkout = TempCheckout::new();
        fs::create_dir(checkout.0.join(".github")).unwrap();
        symlink("missing", checkout.0.join(".github/workflows")).unwrap();
        assert_eq!(
            validate_workflows(&checkout.0),
            Err("workflow symlink not allowed")
        );
    }

    #[test]
    fn pinned_ci_workflow_stays_secret_free_and_read_only() {
        let text = std::str::from_utf8(CI_BYTES).unwrap();
        for banned in [
            "secrets.",
            "pull_request_target",
            "workflow_run",
            "write",
            "id-token",
        ] {
            assert!(!text.contains(banned), "{banned}");
        }
        assert!(text.contains("permissions:\n  contents: read\n"));
    }

    #[test]
    fn m3_both_tasks_are_blocked_before_runner_allocation() {
        let text = std::str::from_utf8(PROBE_BYTES).unwrap();
        // Both tasks share the only job. Check its entire condition, so
        // neither an extra job nor an input-dependent OR can bypass it.
        let jobs = text.split_once("\njobs:\n").unwrap().1;
        let keys: Vec<_> = jobs
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with("    "))
            .collect();
        assert_eq!(keys, ["  probe:"]);
        let (guard, _) = jobs.split_once("\n    name:").unwrap();
        assert_eq!(
            guard,
            "  probe:
    if: >-
      false &&
      github.repository_id == '1500336467' && github.actor_id == '71895607' &&
      github.ref == 'refs/heads/main' && github.run_attempt == '1' &&
      github.sha == inputs.expected_sha && github.event.repository.visibility == 'public'"
        );
        assert_eq!(jobs.matches("\n    if:").count(), 1);
        assert_eq!(jobs.matches("\n    runs-on:").count(), 1);
        assert!(text.contains("        options: [probe, core-test]\n"));
    }

    #[test]
    fn m3_probe_is_pinned_harmless_and_matches_job_policy() {
        assert_eq!(
            format!("{:x}", Sha256::digest(PROBE_BYTES)),
            M3_PROBE_WORKFLOW_SHA256
        );
        let policy: Value = serde_json::from_slice(JOBS_POLICY).unwrap();
        assert_eq!(
            policy["jobs"]["m3-probe"]["workflow_sha256"],
            M3_PROBE_WORKFLOW_SHA256
        );
        assert_eq!(
            policy["jobs"]["m3-core-test"]["workflow_sha256"],
            M3_PROBE_WORKFLOW_SHA256
        );
        let text = std::str::from_utf8(PROBE_BYTES).unwrap();
        for guard in [
            "runs-on: ubuntu-24.04",
            "rustc --edition=2024 --test lib.rs -o core-tests",
            "timeout 60s env -i ./core-tests --test-threads=1",
        ] {
            assert!(text.contains(guard), "{guard}");
        }
        for name in ["lib.rs", "discovery.rs", "finops.rs", "finops_report.rs"] {
            let bytes = fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../infra-core/src")
                    .join(name),
            )
            .unwrap();
            assert!(
                text.contains(&format!("{:x}  {name}", Sha256::digest(bytes))),
                "review source pin for {name}"
            );
        }
        for banned in [
            "secrets.",
            "pull_request",
            "push:",
            "schedule",
            "workflow_run",
            "self-hosted",
            "actions/checkout",
            "uses:",
            "write",
        ] {
            assert!(!text.contains(banned), "{banned}");
        }
        assert!(text.contains("on:\n  workflow_dispatch:\n"));
        assert!(text.contains("permissions: {}\n"));
        assert!(text.contains("timeout-minutes: 5\n"));
    }

    #[test]
    fn checked_in_checkout_passes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(validate_checkout(&root), Ok(()));
    }
}
