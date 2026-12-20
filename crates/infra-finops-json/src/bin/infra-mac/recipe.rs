//! A single compiled recipe, not a caller-supplied job specification.
use super::{Error, Result, evidence, sandbox, source};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, process::Command};

const PROJECT: &str = "kimdat546/infrastructure";
pub const NAME: &str = "infra-core-finops-parity";
const VERSION: u32 = 1;
const SLOT: &str = "mac-foreground-1";
const V1_SHA256: &str = "68735180a5450cd89dfe9108f28d771fff1772cfe94d98a1ea52beb6e5dcd069";
pub const WALL_SECS: u32 = 60;
pub const CPU_SECS: u32 = 45;
pub const FILE_BYTES: u32 = 32 * 1024 * 1024;
pub const CORE_BYTES: u32 = 0;
pub const STDOUT_BYTES: usize = 8192;

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// Compact, explicit identity in both private records, not merely a test count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub project: String,
    pub recipe: String,
    pub version: u32,
    pub slot: String,
    pub sha256: String,
}

pub fn approved() -> Binding {
    Binding {
        project: PROJECT.into(),
        recipe: NAME.into(),
        version: VERSION,
        slot: SLOT.into(),
        sha256: V1_SHA256.into(),
    }
}

// Inspect, do not start, the executor's actual constructed commands. Paths
// are stable symbolic roots, never the operator's install or request paths.
fn command(cmd: Command) -> Result<Value> {
    let args = cmd
        .get_args()
        .map(|a| a.to_str().ok_or(Error::Identity))
        .collect::<Result<Vec<_>>>()?;
    let profile_at = args
        .iter()
        .position(|a| *a == "-p")
        .ok_or(Error::Identity)?;
    let (params, rest) = args.split_at(profile_at);
    let ["-p", profile, argv @ ..] = rest else {
        return Err(Error::Identity);
    };
    let env = cmd
        .get_envs()
        .map(|(k, v)| {
            Ok((
                k.to_str().ok_or(Error::Identity)?,
                v.and_then(|s| s.to_str()).ok_or(Error::Identity)?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    Ok(json!({
        "launcher": cmd.get_program().to_str().ok_or(Error::Identity)?,
        "sandbox_params": params, "sandbox_profile_sha256": digest(profile.as_bytes()),
        "argv": argv, "cwd": cmd.get_current_dir().and_then(Path::to_str).ok_or(Error::Identity)?,
        "env": env
    }))
}

pub fn manifest() -> Result<Value> {
    let dir = Path::new("$REQUEST");
    let tools = Path::new("$TOOLCHAIN");
    let mut stages = Vec::new();
    for step in sandbox::BUILD_STEPS {
        stages.push(command(sandbox::compiler(dir, tools, step)?)?);
    }
    stages.push(command(sandbox::tests(dir, tools)?)?);
    let value = json!({
        "project": PROJECT, "recipe": NAME, "version": VERSION, "slot": SLOT,
        "source": source::CURRENT.source, "toolchain_sha256": source::CURRENT.toolchain,
        "inputs": source::FILES.map(|(path, sha256)| json!({"path":path,"sha256":sha256})),
        "stages": stages, "products": sandbox::BUILD_STEPS.map(|s| s.product()),
        "expected_tests": evidence::NAMES, "libtest_header": evidence::HEADER,
        "libtest_summary_prefix": evidence::SUMMARY,
        "limits": {"wall_seconds": WALL_SECS, "child_alarm_seconds": WALL_SECS,
            "child_cpu_seconds": CPU_SECS, "child_file_bytes": FILE_BYTES,
            "child_core_bytes": CORE_BYTES, "stdout_bytes_per_stage": STDOUT_BYTES}
    });
    if digest(&serde_json::to_vec(&value).map_err(|_| Error::Evidence)?) != V1_SHA256 {
        return Err(Error::Identity);
    }
    Ok(value)
}
