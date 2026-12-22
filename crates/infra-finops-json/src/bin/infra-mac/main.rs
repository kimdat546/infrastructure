#![deny(unsafe_code)]
//! Foreground, offline infra-core tests on an approved Mac snapshot.
#[cfg(unix)]
mod evidence;
#[cfg(unix)]
#[allow(unsafe_code)]
mod process;
#[cfg(unix)]
mod recipe;
#[cfg(unix)]
mod sandbox;
#[cfg(unix)]
mod source;
#[cfg(unix)]
mod store;

use serde::{Deserialize, Serialize};
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Error {
    Unsupported,
    Usage,
    Source,
    Toolchain,
    Isolation,
    Io,
    Spawn,
    Failed,
    Unconfirmed,
    OutputLimit,
    TimedOut,
    Cancelled,
    Reserved,
    Busy,
    Capacity,
    Evidence,
    Identity,
}
type Result<T> = std::result::Result<T, Error>;
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

#[cfg(unix)]
fn preflight(
    root: &std::path::Path,
    local: &std::path::Path,
) -> Result<(std::path::PathBuf, source::Verified)> {
    // Notice a changed recipe before even launching the existing canaries.
    recipe::manifest()?;
    let tools = sandbox::verified_toolchain()?;
    sandbox::check(local, &tools)?;
    Ok((tools, source::verified(root)?))
}

#[cfg(unix)]
fn check_report(verified: &source::Verified, requests: usize) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "isolation":"verified", "recipe":recipe::NAME, "binding":recipe::approved(),
        "manifest":recipe::manifest()?, "source":source::CURRENT.source,
        "observed_main":verified.observed_main, "files":verified.files.len(),
        "toolchain":source::CURRENT.toolchain, "incremental_provider_usd":0,
        "requests":requests, "reserved":false
    }))
}

#[cfg(unix)]
fn compare_check(
    mut report: serde_json::Value,
    bytes: &[u8],
    now: u64,
) -> Result<serde_json::Value> {
    // report is produced by the completed local check, never deserialized from stdin.
    let observed = report["observed_main"].as_str().ok_or(Error::Evidence)?;
    let comparison = infra_finops_json::jobs::compare_mac_ci(observed, bytes, now);
    let ci = comparison.ok_or(Error::Evidence)?;
    report["ci_comparison"] = ci;
    report["execution_authorized"] = false.into();
    Ok(report)
}

#[cfg(unix)]
fn execute(args: &[String]) -> Result<serde_json::Value> {
    use serde_json::json;
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err(Error::Unsupported);
    }
    if args == ["_canary"] {
        sandbox::canary()?;
        return Ok(json!("isolated"));
    }
    process::supervisor()?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let local = store::local(&root)?;
    match args {
        [cmd] if cmd == "new-id" => Ok(json!({"id": store::new_id()?})),
        [cmd, opts @ ..] if cmd == "check" && (opts.is_empty() || opts == ["--ci-stdin"]) => {
            use infra_finops_json::jobs::MAX_CI_PACKET;
            use std::io::Read;
            use std::time::{SystemTime, UNIX_EPOCH};
            let mut bytes = Vec::new();
            if !opts.is_empty() {
                std::io::stdin()
                    .lock()
                    .take(MAX_CI_PACKET as u64 + 1)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > MAX_CI_PACKET {
                    return Err(Error::Evidence);
                }
            }
            let history = store::History::open(&local, false)?;
            history.available(None)?;
            let (_, verified) = preflight(&root, &local)?;
            let report = check_report(&verified, history.count())?;
            if !opts.is_empty() {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| Error::Evidence)?
                    .as_secs();
                return compare_check(report, &bytes, now);
            }
            Ok(report)
        }
        [cmd, id] if cmd == "run" => {
            let history = store::History::open(&local, true)?;
            history.available(Some(id))?;
            let (tools, verified) = preflight(&root, &local)?;
            history.reserve(id, verified)?.run(&tools)
        }
        [cmd] if cmd == "status" => store::status(&local, None, false),
        [cmd, id] if cmd == "status" || cmd == "cancel" => {
            store::status(&local, Some(id), cmd == "cancel")
        }
        _ => Err(Error::Usage),
    }
}

fn main() -> ExitCode {
    #[cfg(unix)]
    let result = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|_| Error::Usage))
        .collect::<Result<Vec<_>>>()
        .and_then(|args| execute(&args));
    #[cfg(not(unix))]
    let result: Result<serde_json::Value> = Err(Error::Unsupported);
    let (report, exit) = match result {
        Ok(v) => {
            let code = match v["state"].as_str() {
                Some("active" | "interrupted" | "cancel_requested") => 3,
                Some("failed") => 1,
                Some("timed_out" | "cancelled") => 4,
                _ => 0,
            };
            (v, code)
        }
        Err(e) => (serde_json::json!({"error":e}), 2),
    };
    println!("{report}");
    ExitCode::from(exit)
}
