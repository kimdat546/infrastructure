use super::{Error, Result, process, source, store};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const XCODE: &str =
    "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr";
const SDK: &str = "/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk";
const DRIVER: &str = "lib/librustc_driver-451a19fa7a19fc36.dylib";
const BASE: &str = include_str!("base.sb");
const BUILD: &str = include_str!("build.sb");

pub fn verified_toolchain() -> Result<PathBuf> {
    let root = std::env::home_dir()
        .ok_or(Error::Toolchain)?
        .join(".rustup/toolchains/stable-aarch64-apple-darwin");
    for path in [
        "/usr/bin/sandbox-exec".into(),
        SDK.into(),
        format!("{XCODE}/bin/clang"),
        format!("{XCODE}/bin/ld"),
    ] {
        let meta = fs::symlink_metadata(&path)?;
        if meta.uid() != 0
            || meta.mode() & 0o022 != 0
            || Path::new(&path).canonicalize()? != Path::new(&path)
        {
            return Err(Error::Toolchain);
        }
    }
    let mut files = vec![
        root.join("bin/rustc"),
        root.join("lib/libLLVM.dylib"),
        root.join(DRIVER),
    ];
    for entry in fs::read_dir(root.join("lib/rustlib/aarch64-apple-darwin/lib"))? {
        files.push(entry?.path());
    }
    files.sort();
    let mut fingerprint = Sha256::new();
    for file in files {
        let meta = fs::symlink_metadata(&file)?;
        if !meta.is_file()
            || meta.uid() != process::uid()
            || meta.mode() & 0o022 != 0
            || file.canonicalize()? != file
            || meta.len() > 160 * 1024 * 1024
        {
            return Err(Error::Toolchain);
        }
        fingerprint.update(
            file.strip_prefix(&root)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes(),
        );
        fingerprint.update([0]);
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(file)?, &mut hash)?;
        fingerprint.update(hash.finalize());
    }
    if format!("{:x}", fingerprint.finalize()) != source::CURRENT.toolchain {
        return Err(Error::Toolchain);
    }
    Ok(root)
}

// Param values are data. No path or caller argument is parsed as profile text.
fn command(dir: &Path, tools: &Path, program: &Path, build: bool) -> Result<Command> {
    let work = dir.join("work");
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.env_clear().current_dir(&work);
    let mut params = vec![("WORK", work.clone()), ("PROGRAM", program.to_owned())];
    if build {
        params.extend([
            ("DRIVER", tools.join(DRIVER)),
            ("LLVM", tools.join("lib/libLLVM.dylib")),
            (
                "RUSTLIB",
                tools.join("lib/rustlib/aarch64-apple-darwin/lib"),
            ),
            ("SOURCE", dir.join("src")),
            ("CLANG", PathBuf::from(XCODE).join("bin/clang")),
            ("LD", PathBuf::from(XCODE).join("bin/ld")),
            ("XCODE", XCODE.into()),
            ("SDK", SDK.into()),
        ]);
        cmd.env("TMPDIR", work).env("SDKROOT", SDK);
    }
    for (key, path) in params {
        cmd.arg("-D")
            .arg(format!("{key}={}", path.to_str().ok_or(Error::Isolation)?));
    }
    cmd.arg("-p")
        .arg(if build {
            format!("{BASE}\n{BUILD}")
        } else {
            BASE.into()
        })
        .arg(program);
    Ok(cmd)
}

fn denied<T>(r: std::io::Result<T>) -> bool {
    matches!(r,Err(e) if e.kind()==std::io::ErrorKind::PermissionDenied)
}

// Same profile as the actual stage, with this binary as the sole main executable.
// Only synthetic files and a loopback connection attempt are used.
pub fn canary() -> Result<()> {
    let dir = std::env::current_dir()?;
    if !dir.ends_with(".local/m3-mac-probe/work") || !process::clean_descriptors() {
        return Err(Error::Isolation);
    }
    let build = std::env::var_os("SDKROOT").is_some();
    let clean = if build {
        std::env::vars_os().count() == 2
            && std::env::var_os("TMPDIR").as_deref() == Some(dir.as_os_str())
            && std::env::var_os("SDKROOT").as_deref() == Some(std::ffi::OsStr::new(SDK))
    } else {
        std::env::vars_os().next().is_none()
    };
    let outside = dir.parent().unwrap().join("outside");
    let write = |p: &Path| fs::OpenOptions::new().write(true).open(p);
    let inside = dir.join("inside");
    if !clean
        || fs::read(&inside)? != b"probe"
        || !(if build {
            write(&inside).is_ok()
        } else {
            denied(write(&inside))
        })
        || !denied(fs::File::open(&outside))
        || !denied(write(&outside))
        || !denied(std::net::TcpStream::connect_timeout(
            &([127, 0, 0, 1], 1).into(),
            Duration::from_millis(100),
        ))
        || !denied(Command::new("/usr/bin/true").env_clear().status())
    {
        return Err(Error::Isolation);
    }
    Ok(())
}

pub fn check(local: &Path, tools: &Path) -> Result<()> {
    let dir = local.join("m3-mac-probe");
    store::private_dir(&dir)?;
    store::private_dir(&dir.join("work"))?;
    for path in [dir.join("outside"), dir.join("work/inside")] {
        if !path.try_exists()? {
            store::create(&path, b"probe")?;
        }
        store::probe_file(&path)?;
    }
    for build in [false, true] {
        let mut cmd = command(&dir, tools, &std::env::current_exe()?, build)?;
        cmd.arg("_canary");
        let output = process::run(
            &mut cmd,
            Instant::now() + Duration::from_secs(5),
            512,
            || false,
        )
        .map_err(|_| Error::Isolation)?;
        if output != b"\"isolated\"\n" {
            return Err(Error::Isolation);
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub enum BuildStep {
    Library,
    Integration,
}

pub const BUILD_STEPS: [BuildStep; 2] = [BuildStep::Library, BuildStep::Integration];

impl BuildStep {
    pub fn product(self) -> &'static str {
        match self {
            Self::Library => "libinfra_core.rlib",
            Self::Integration => "core-tests",
        }
    }
}

fn recipe_arguments(cmd: &mut Command, step: BuildStep) {
    cmd.arg("--edition=2024");
    match step {
        BuildStep::Library => cmd.args([
            "--crate-type=rlib",
            "--crate-name",
            "infra_core",
            "../src/crates/infra-core/src/lib.rs",
        ]),
        BuildStep::Integration => cmd.args([
            "--test",
            "../src/crates/infra-core/tests/finops_parity.rs",
            "--extern",
            "infra_core=libinfra_core.rlib",
        ]),
    };
    cmd.args(["-o", step.product()]);
}

pub fn compiler(dir: &Path, tools: &Path, step: BuildStep) -> Result<Command> {
    let mut cmd = command(dir, tools, &tools.join("bin/rustc"), true)?;
    recipe_arguments(&mut cmd, step);
    cmd.arg("-C")
        .arg(format!("linker={XCODE}/bin/clang"))
        .arg("-C")
        .arg(format!("link-arg=--ld-path={XCODE}/bin/ld"))
        .arg("--sysroot")
        .arg(tools);
    Ok(cmd)
}

pub fn tests(dir: &Path, tools: &Path) -> Result<Command> {
    let mut cmd = command(dir, tools, &dir.join("work/core-tests"), false)?;
    cmd.args(["--test-threads=1", "--color=never"]);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Linux CI exercises the *payload*, not the Apple launcher. Only fixed
    // SHA-verified repository inputs enter the temporary tree. The operational
    // command path above always requires sandbox-exec on the designated Mac.
    #[cfg(target_os = "linux")]
    #[test]
    fn native_library_and_integration_recipe_matches_the_receipt() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let local = root.join(".local");
        fs::create_dir_all(&local).unwrap();
        let temp = local.join(format!("qa-mac-parity-{}", store::new_id().unwrap()));
        fs::create_dir(&temp).unwrap();
        let work = temp.join("work");
        fs::create_dir(&work).unwrap();
        for (path, digest) in source::FILES {
            let bytes = fs::read(root.join(path)).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            let copy = temp.join("src").join(path);
            fs::create_dir_all(copy.parent().unwrap()).unwrap();
            fs::write(copy, bytes).unwrap();
        }
        for step in [BuildStep::Library, BuildStep::Integration] {
            let mut cmd = Command::new("rustc");
            recipe_arguments(&mut cmd, step);
            assert!(
                cmd.env("TMPDIR", &work)
                    .current_dir(&work)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let output = Command::new(work.join("core-tests"))
            .args(["--test-threads=1", "--color=never"])
            .env_clear()
            .current_dir(&work)
            .output()
            .unwrap();
        assert!(output.status.success());
        super::super::evidence::verify(&output.stdout).unwrap();
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn both_profiles_deny_network_and_only_build_can_write_or_fork() {
        assert!(BASE.contains("(deny default"));
        assert!(BASE.contains("(deny network*"));
        assert!(!BASE.contains("file-write"));
        assert!(!BASE.contains("process-fork"));
        assert!(!BASE.contains("SOURCE"));
        for profile in [BASE, BUILD] {
            assert!(!profile.contains("allow network"));
            assert!(!profile.contains("allow mach-lookup"));
        }
        assert!(
            BUILD
                .contains("(allow file-write* (subpath (param \"WORK\")) (literal \"/dev/null\"))")
        );
        assert!(BUILD.contains("(allow file-read* (subpath (param \"SOURCE\")))"));
    }

    #[test]
    fn compiler_and_tests_have_fixed_arguments_and_distinct_environments() {
        let dir = Path::new("/project/.local/m3-mac");
        let tools = Path::new("/toolchain");
        let library = compiler(dir, tools, BuildStep::Library).unwrap();
        let compile = compiler(dir, tools, BuildStep::Integration).unwrap();
        let test = tests(dir, tools).unwrap();
        for cmd in [&library, &compile, &test] {
            assert_eq!(cmd.get_program(), "/usr/bin/sandbox-exec");
            assert_eq!(cmd.get_current_dir(), Some(dir.join("work").as_path()));
        }
        let args = |cmd: &Command| {
            cmd.get_args()
                .map(|a| a.to_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let c = args(&compile);
        let t = args(&test);
        let l = args(&library);
        assert_eq!(
            &l[l.len() - 14..l.len() - 6],
            [
                "/toolchain/bin/rustc",
                "--edition=2024",
                "--crate-type=rlib",
                "--crate-name",
                "infra_core",
                "../src/crates/infra-core/src/lib.rs",
                "-o",
                "libinfra_core.rlib"
            ]
        );
        assert_eq!(
            &c[c.len() - 14..c.len() - 6],
            [
                "/toolchain/bin/rustc",
                "--edition=2024",
                "--test",
                "../src/crates/infra-core/tests/finops_parity.rs",
                "--extern",
                "infra_core=libinfra_core.rlib",
                "-o",
                "core-tests",
            ]
        );
        assert!(c.contains(&format!("linker={XCODE}/bin/clang")));
        assert!(c.contains(&format!("link-arg=--ld-path={XCODE}/bin/ld")));
        assert_eq!(
            &t[t.len() - 3..],
            [
                "/project/.local/m3-mac/work/core-tests",
                "--test-threads=1",
                "--color=never"
            ]
        );
        assert_eq!(
            compile.get_envs().map(|(k, _)| k).collect::<Vec<_>>(),
            ["SDKROOT", "TMPDIR"]
        );
        assert_eq!(test.get_envs().count(), 0);
    }
}
