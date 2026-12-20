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
        [cmd] if cmd == "check" => {
            let history = store::History::open(&local, false)?;
            history.available(None)?;
            let (_, verified) = preflight(&root, &local)?;
            check_report(&verified, history.count())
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
