#![deny(unsafe_code)]
//! A foreground, offline acceptance experiment for exactly one approved Mac build.
#[cfg(unix)]
mod evidence;
#[cfg(unix)]
#[allow(unsafe_code)]
mod process;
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
        [cmd] if cmd == "check" || cmd == "run" => {
            if cmd == "run" && store::reserved(&local)? {
                return Err(Error::Reserved);
            }
            let toolchain = sandbox::verified_toolchain()?;
            sandbox::check(&local, &toolchain)?;
            let sources = source::verified(&root)?;
            if cmd == "check" {
                return Ok(
                    json!({"isolation":"verified","source":source::MAIN,"files":sources.len(),
                    "toolchain":sandbox::TOOLCHAIN,"incremental_provider_usd":0,"reserved":store::reserved(&local)?}),
                );
            }
            store::run(&local, &sources, &toolchain)
        }
        [cmd] if cmd == "status" => store::status(&local, None),
        [cmd, id] if cmd == "cancel" => store::status(&local, Some(id)),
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
