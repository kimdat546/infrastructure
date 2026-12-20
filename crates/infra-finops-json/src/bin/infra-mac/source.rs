use super::{Error, Result, process};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Version {
    pub source: &'static str,
    pub toolchain: &'static str,
}

const RUST_1_99_1: &str = "8a3c5d864b687ed9fc2c50cf64cf3b8f0469b389896ea8340d421aef745c6f5c";
// Only the original #36 record can use this pair.
pub const LEGACY: Version = Version {
    source: "9e24fcef89df0bb914ebfe2f2ea0f137faa256e6",
    toolchain: RUST_1_99_1,
};

// Append approved pairs on review. Only the last one supplies new builds.
// #37 used the owner-confirmed merge of #36, green push CI 50594357870.
pub const PARITY_SOURCE: &str = "1f8d2a31c041dda4485206cd114a1bee893ea35c";
pub const REQUEST_VERSIONS: &[Version] = &[
    Version {
        source: "a33c7d46f6fe4c2e3213b2c6f77626edcb93e670",
        toolchain: RUST_1_99_1,
    },
    Version {
        source: PARITY_SOURCE,
        toolchain: RUST_1_99_1,
    },
];
pub const CURRENT: Version = REQUEST_VERSIONS[REQUEST_VERSIONS.len() - 1];
pub const FILES: [(&str, &str); 6] = [
    (
        "crates/infra-core/src/lib.rs",
        "4a4dadc1c0c6c582b03330ded672c33cf7721ea35a2228cf68a5dd8f25a60031",
    ),
    (
        "crates/infra-core/src/discovery.rs",
        "16f9dd63faa6cb02b7c034ee64dade012aa91ed61328ce009a8f4c8d4a1e5482",
    ),
    (
        "crates/infra-core/src/finops.rs",
        "3cbbe6ecd75c05331eeb80e8ff085214a8e71e3c10e70c8f3933db4af2b0cc18",
    ),
    (
        "crates/infra-core/src/finops_report.rs",
        "79aca164d7f1e0f4b114a71dae079bcdb6f2c2381023435ec8e0f4601ff38e43",
    ),
    (
        "crates/infra-core/tests/finops_parity.rs",
        "19310befee099f145ef0323b34d19390a4b595ce3862b12a429c01c95bc2c8ed",
    ),
    (
        "fixtures/migration/finops-parity.tsv",
        "0750c2d9aeeea8bc6cecc8e3090447d8803f80708b737d81811cf96a1fa7a47d",
    ),
];

fn verify(data: &[u8], expected: &str) -> Result<()> {
    if format!("{:x}", Sha256::digest(data)) != expected {
        return Err(Error::Source);
    }
    Ok(())
}

pub fn commit_oid(bytes: &[u8]) -> bool {
    bytes.len() == 40 && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Debug)]
pub struct Verified {
    pub observed_main: String,
    pub files: Vec<Vec<u8>>,
}

pub fn verified(root: &Path) -> Result<Verified> {
    let until = Instant::now() + Duration::from_secs(10);
    let git = |args: &[&str]| {
        let mut cmd = Command::new("/usr/bin/git");
        cmd.current_dir(root)
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_GRAFT_FILE", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args(["--no-replace-objects", "--no-lazy-fetch", "--no-pager"])
            .args(args);
        process::run(&mut cmd, until, 128 * 1024, || false).map_err(|_| Error::Source)
    };
    from_git(git)
}

fn from_git(git: impl Fn(&[&str]) -> Result<Vec<u8>>) -> Result<Verified> {
    let tip = || {
        let raw = git(&["show-ref", "--verify", "--hash", "refs/remotes/origin/main"])?;
        let oid = raw.strip_suffix(b"\n").ok_or(Error::Source)?;
        if !commit_oid(oid) {
            return Err(Error::Source);
        }
        String::from_utf8(oid.to_vec()).map_err(|_| Error::Source)
    };
    let observed_main = tip()?;
    let pinned = CURRENT.source;
    if git(&["cat-file", "-t", &observed_main])? != b"commit\n" {
        return Err(Error::Source);
    }
    git(&["merge-base", "--is-ancestor", pinned, &observed_main])?;

    // Compare exact paths, modes, types and blob IDs. Reading a blob from the
    // pin below verifies the shared object against its reviewed SHA-256.
    let paths = FILES.map(|(name, _)| name);
    let tree = |rev: &str| {
        let mut args = vec!["ls-tree", "-z", "--full-tree", rev, "--"];
        args.extend(paths);
        git(&args)
    };
    let approved = tree(pinned)?;
    if approved.iter().filter(|&&b| b == 0).count() != FILES.len()
        || tree(&observed_main)? != approved
    {
        return Err(Error::Source);
    }
    let mut files = Vec::new();
    for (path, (_, digest)) in paths.iter().zip(FILES) {
        let data = git(&["cat-file", "blob", &format!("{pinned}:{path}")])?;
        verify(&data, digest)?;
        files.push(data);
    }
    if tip()? != observed_main {
        return Err(Error::Source);
    }
    Ok(Verified {
        observed_main,
        files,
    })
}

#[test]
fn only_stable_descendants_with_identical_inputs_can_use_the_pinned_blobs() {
    const DESCENDANT: &str = "1111111111111111111111111111111111111111";
    let pinned = CURRENT.source;
    for mode in [
        "same",
        "advanced",
        "malformed",
        "tag",
        "unrelated",
        "moved",
        "missing",
        "changed",
        "mode_change",
        "missing_blob",
        "tampered",
    ] {
        let tip = if mode == "same" { pinned } else { DESCENDANT };
        let reads = std::cell::Cell::new(0);
        let result = from_git(|args| match args {
            ["show-ref", "--verify", "--hash", "refs/remotes/origin/main"] => {
                if mode == "malformed" {
                    return Ok(b"other\n".to_vec());
                }
                if mode == "moved" && reads.get() == FILES.len() {
                    return Ok(format!("{pinned}\n").into_bytes());
                }
                Ok(format!("{tip}\n").into_bytes())
            }
            ["cat-file", "-t", rev] if *rev == tip => Ok(if mode == "tag" {
                b"tag\n".to_vec()
            } else {
                b"commit\n".to_vec()
            }),
            ["merge-base", "--is-ancestor", base, head] if *base == pinned && *head == tip => {
                if mode == "unrelated" {
                    Err(Error::Source)
                } else {
                    Ok(vec![])
                }
            }
            ["ls-tree", "-z", "--full-tree", rev, "--", paths @ ..] => {
                assert!(*rev == pinned || *rev == tip);
                assert_eq!(paths, FILES.map(|(n, _)| n));
                let mut out = String::new();
                for (i, path) in paths.iter().enumerate() {
                    let last = *rev == tip && i + 1 == FILES.len();
                    if last && mode == "missing" {
                        break;
                    }
                    let bits = if last && mode == "mode_change" {
                        "120000"
                    } else {
                        "100644"
                    };
                    let id = if last && mode == "changed" { 9 } else { i };
                    out.push_str(&format!("{bits} blob {id:040x}\t{path}\0"));
                }
                Ok(out.into_bytes())
            }
            ["cat-file", "blob", spec] => {
                let name = FILES[reads.get()].0;
                assert_eq!(*spec, format!("{pinned}:{name}"));
                reads.set(reads.get() + 1);
                if mode == "missing_blob" {
                    return Err(Error::Source);
                }
                let mut data = std::fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../..")
                        .join(name),
                )?;
                if mode == "tampered" {
                    data.push(0);
                }
                Ok(data)
            }
            _ => panic!("unexpected git operation {args:?}"),
        });
        if matches!(mode, "same" | "advanced") {
            let verified = result.unwrap();
            assert_eq!(verified.observed_main, tip);
            assert_eq!(verified.files.len(), FILES.len());
        } else {
            assert_eq!(result.unwrap_err(), Error::Source, "{mode}");
        }
    }
}
