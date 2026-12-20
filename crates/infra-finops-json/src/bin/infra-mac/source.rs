use super::{Error, Result, process};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

// The earlier pin is only for reading the #36 receipt.
pub const LEGACY: &str = "9e24fcef89df0bb914ebfe2f2ea0f137faa256e6";

// Owner-confirmed main merge of #36, green push CI 50594357870.
// A later origin/main requires a fresh, reviewed pin.
pub const MAIN: &str = "a33c7d46f6fe4c2e3213b2c6f77626edcb93e670";
pub const FILES: [(&str, &str); 4] = [
    (
        "lib.rs",
        "4a4dadc1c0c6c582b03330ded672c33cf7721ea35a2228cf68a5dd8f25a60031",
    ),
    (
        "discovery.rs",
        "16f9dd63faa6cb02b7c034ee64dade012aa91ed61328ce009a8f4c8d4a1e5482",
    ),
    (
        "finops.rs",
        "3cbbe6ecd75c05331eeb80e8ff085214a8e71e3c10e70c8f3933db4af2b0cc18",
    ),
    (
        "finops_report.rs",
        "79aca164d7f1e0f4b114a71dae079bcdb6f2c2381023435ec8e0f4601ff38e43",
    ),
];

fn verify(data: &[u8], expected: &str) -> Result<()> {
    if format!("{:x}", Sha256::digest(data)) != expected {
        return Err(Error::Source);
    }
    Ok(())
}

pub fn verified(root: &Path) -> Result<Vec<Vec<u8>>> {
    let until = Instant::now() + Duration::from_secs(10);
    let git = |args: &[&str]| {
        let mut cmd = Command::new("/usr/bin/git");
        cmd.current_dir(root)
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args(["--no-replace-objects", "--no-lazy-fetch", "--no-pager"])
            .args(args);
        process::run(&mut cmd, until, 128 * 1024, || false).map_err(|_| Error::Source)
    };
    from_git(git)
}

fn from_git(git: impl Fn(&[&str]) -> Result<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let check = || {
        if git(&["rev-parse", "--verify", "refs/remotes/origin/main^{commit}"])?
            != format!("{MAIN}\n").as_bytes()
        {
            return Err(Error::Source);
        }
        Ok(())
    };
    check()?;
    let mut files = Vec::new();
    for (name, pin) in FILES {
        let data = git(&[
            "cat-file",
            "blob",
            &format!("{MAIN}:crates/infra-core/src/{name}"),
        ])?;
        verify(&data, pin)?;
        files.push(data);
    }
    check()?;
    Ok(files)
}

#[test]
fn refuses_changed_main_and_tampered_or_missing_blobs() {
    for mode in ["ok", "wrong_ref", "moved", "missing", "tampered"] {
        let reads = std::cell::Cell::new(0);
        let result = from_git(|args| {
            if args[0] == "rev-parse" {
                assert_eq!(args[2], "refs/remotes/origin/main^{commit}");
                if mode == "wrong_ref" || (mode == "moved" && reads.get() == 4) {
                    return Ok(b"other".to_vec());
                }
                return Ok(format!("{MAIN}\n").into_bytes());
            }
            let name = FILES[reads.get()].0;
            assert_eq!(
                args,
                [
                    "cat-file",
                    "blob",
                    &format!("{MAIN}:crates/infra-core/src/{name}")
                ]
            );
            reads.set(reads.get() + 1);
            if mode == "missing" {
                return Err(Error::Source);
            }
            let mut data = std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../infra-core/src")
                    .join(name),
            )?;
            if mode == "tampered" {
                data.push(0);
            }
            Ok(data)
        });
        if mode == "ok" {
            assert_eq!(result.unwrap().len(), 4)
        } else {
            assert_eq!(result, Err(Error::Source))
        }
    }
}
