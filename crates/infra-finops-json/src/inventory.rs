//! Offline inventory consistency checks. Not current provider evidence or authorization.
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;

const MAX_FILE: u64 = 1024 * 1024;
const FILES: [&str; 9] = [
    "inventory/cloud.json",
    "inventory/projects.json",
    "inventory/servers.json",
    "inventory/docker-sandbox.json",
    "policies/costs.json",
    "policies/compute.json",
    "policies/deployment.json",
    "policies/security.json",
    "inventory/connections.json",
];

fn number(v: &Value) -> Result<f64, &'static str> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or("invalid nonnegative amount")
}

fn integer(v: &Value) -> Result<u64, &'static str> {
    v.as_u64().ok_or("invalid count")
}

fn check(ok: bool, message: &'static str) -> Result<(), &'static str> {
    if ok { Ok(()) } else { Err(message) }
}

fn validate(values: &[Value; 9]) -> Result<(), &'static str> {
    let [
        cloud,
        projects,
        servers,
        docker,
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
    let accrued = number(&docker["accrued_compute"])?;
    check(
        (number(&docker["settled_balance"])? - accrued - number(&docker["available_to_spend"])?)
            .abs()
            < 0.011,
        "docker balance mismatch",
    )?;
    let sum = docker["current_period_compute_by_size"]
        .as_object()
        .ok_or("invalid compute breakdown")?
        .values()
        .try_fold(0.0, |sum, v| Ok::<_, &'static str>(sum + number(v)?))?;
    check((sum - accrued).abs() < 0.011, "docker compute mismatch")?;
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

fn no_active_workflows(path: &Path) -> Result<(), &'static str> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("cannot inspect workflow directory"),
    };
    for entry in entries {
        let entry = entry.map_err(|_| "cannot inspect workflow entry")?;
        let kind = entry
            .file_type()
            .map_err(|_| "cannot inspect workflow type")?;
        if kind.is_symlink() {
            return Err("workflow symlink not allowed");
        }
        if kind.is_dir() {
            no_active_workflows(&entry.path())?;
        } else if entry
            .path()
            .extension()
            .is_some_and(|e| e == "yaml" || e == "yml")
        {
            return Err("active workflow present");
        }
    }
    Ok(())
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
    no_active_workflows(&root.join(".github/workflows"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> [Value; 9] {
        [
            json!({"github":{"public":1,"private":2,"accessible_repositories":3},"vercel":{"projects":1}}),
            json!({"vercel":[{}]}),
            json!({"servers":[{"id":"thinkpad-e480","container_names":["fixture"],"running_containers":1}]}),
            json!({"settled_balance":5,"accrued_compute":1,"available_to_spend":4,"current_period_compute_by_size":{"large":1}}),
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
    fn rejects_missing_counts_duplicate_names_and_balance_errors() {
        for (index, key, value) in [
            (0, "/github/public", json!(null)),
            (0, "/github/private", json!(3)),
            (1, "/vercel", json!([])),
            (
                2,
                "/servers/0/container_names",
                json!(["fixture", "fixture"]),
            ),
            (3, "/available_to_spend", json!(5)),
            (3, "/current_period_compute_by_size/large", json!(2)),
        ] {
            let mut data = fixture();
            *data[index].pointer_mut(key).unwrap() = value;
            assert!(validate(&data).is_err());
        }
    }

    #[test]
    fn safety_flags_fail_closed() {
        for (index, key) in [
            (4, "/allow_paid_overage"),
            (4, "/usage_unknown_is_zero"),
            (5, "/docker_sandbox/enabled"),
            (6, "/enabled"),
            (7, "/public_admin_ports"),
        ] {
            for value in [json!(true), json!(null), json!("false")] {
                let mut data = fixture();
                *data[index].pointer_mut(key).unwrap() = value;
                assert!(validate(&data).is_err());
            }
        }
        let mut data = fixture();
        data[4]["monthly_incremental_cash_budget"] = json!(1);
        assert!(validate(&data).is_err());
    }

    #[test]
    fn checked_in_checkout_passes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(validate_checkout(&root), Ok(()));
    }
}
