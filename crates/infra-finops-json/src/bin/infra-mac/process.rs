//! Every child starts in a fresh process group. Only this foreground parent
//! can signal that group, while it still owns the unreaped leader.
use super::{Error, Result, recipe};
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub fn uid() -> u32 {
    // SAFETY: getuid takes no arguments and cannot fail.
    unsafe { libc::getuid() }
}

pub fn supervisor() -> Result<()> {
    // SAFETY: these only inspect the current process credentials.
    if uid() == 0
        || uid() != unsafe { libc::geteuid() }
        || unsafe { libc::getgid() != libc::getegid() }
    {
        return Err(Error::Isolation);
    }
    // SAFETY: single-threaded standalone CLI, before any spawn. Don't inherit
    // automatic reaping from a caller (the leader PID must remain reserved).
    if unsafe { libc::signal(libc::SIGCHLD, libc::SIG_DFL) } == libc::SIG_ERR {
        return Err(Error::Isolation);
    }
    Ok(())
}

pub fn clean_descriptors() -> bool {
    // SAFETY: F_GETFD only queries the descriptor table. The sandbox canary
    // runs immediately after exec, with only the three standard descriptors.
    (3..unsafe { libc::getdtablesize() }).all(|fd| unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1)
}

fn prepare(cmd: &mut Command) -> Result<()> {
    // Snapshot before fork. This CLI never opens other descriptors concurrently.
    let fds = std::fs::read_dir("/dev/fd")?
        .map(|entry| {
            entry?
                .file_name()
                .to_string_lossy()
                .parse::<i32>()
                .map_err(|_| io::Error::other("descriptor"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    cmd.process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: after fork use only async-signal-safe calls on local scalars.
    // Mark inherited descriptors close-on-exec, including any socket or key
    // agent handle. The enumeration descriptor may already have closed.
    unsafe {
        cmd.pre_exec(move || {
            libc::umask(0o077);
            for &fd in &fds {
                if fd >= 3 && libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) == -1 {
                    let err = io::Error::last_os_error();
                    if err.raw_os_error() != Some(libc::EBADF) {
                        return Err(err);
                    }
                }
            }
            for (resource, limit) in [
                (libc::RLIMIT_CORE, recipe::CORE_BYTES),
                (libc::RLIMIT_CPU, recipe::CPU_SECS),
                (libc::RLIMIT_FSIZE, recipe::FILE_BYTES),
            ] {
                let bound = libc::rlimit {
                    rlim_cur: limit.into(),
                    rlim_max: limit.into(),
                };
                if libc::setrlimit(resource, &bound) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            libc::alarm(recipe::WALL_SECS);
            Ok(())
        });
    }
    Ok(())
}

// A direct child exit alone cannot prove that its linker exited too.
// Query only the group we just waited for. Never send another signal.
fn confirm_empty(child: &Child) -> Result<()> {
    let group = i32::try_from(child.id()).map_err(|_| Error::Unconfirmed)?;
    if group <= 1 {
        return Err(Error::Unconfirmed);
    }
    for _ in 0..20 {
        // SAFETY: signal zero only probes group existence.
        if unsafe { libc::kill(-group, 0) } == -1 {
            return if io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
                Ok(())
            } else {
                Err(Error::Unconfirmed)
            };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(Error::Unconfirmed)
}

fn stop(child: &mut Child) -> Result<()> {
    let pid = i32::try_from(child.id()).map_err(|_| Error::Unconfirmed)?;
    // SAFETY: the leader was spawned with process_group(0) by this parent.
    // No persisted or caller-supplied PID is accepted. Never signal after wait.
    if pid <= 1 {
        return Err(Error::Unconfirmed);
    }
    if unsafe { libc::kill(-pid, libc::SIGKILL) } != 0 {
        // A short-lived producer may already have closed its group while
        // oversized output remains in the pipe. Require a confirmed exit.
        return match child.try_wait() {
            Ok(Some(_)) => confirm_empty(child),
            _ => Err(Error::Unconfirmed),
        };
    }
    child.wait().map_err(|_| Error::Unconfirmed)?;
    confirm_empty(child)
}

pub fn run(
    cmd: &mut Command,
    until: Instant,
    limit: usize,
    cancel: impl Fn() -> bool,
) -> Result<Vec<u8>> {
    use std::os::fd::AsRawFd;
    prepare(cmd)?;
    let interrupted = || {
        if Instant::now() >= until {
            Err(Error::TimedOut)
        } else if cancel() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    interrupted()?;
    let mut child = cmd.spawn().map_err(|_| Error::Spawn)?;
    let mut out = child.stdout.take().expect("piped stdout");
    // SAFETY: this is the parent's own read end, kept open for the loop.
    if unsafe { libc::fcntl(out.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } == -1 {
        stop(&mut child)?;
        return Err(Error::Io);
    }
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        if let Err(reason) = interrupted() {
            stop(&mut child)?;
            return Err(reason);
        }
        match out.read(&mut buf) {
            Ok(0) => match child.try_wait() {
                Ok(Some(code)) => {
                    confirm_empty(&child)?;
                    interrupted()?;
                    return if code.success() {
                        Ok(bytes)
                    } else {
                        Err(Error::Failed)
                    };
                }
                Ok(None) => {}
                Err(_) => return Err(Error::Unconfirmed),
            },
            Ok(n) if bytes.len() + n <= limit => {
                bytes.extend_from_slice(&buf[..n]);
                continue;
            }
            Ok(_) => {
                stop(&mut child)?;
                return Err(Error::OutputLimit);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => {
                stop(&mut child)?;
                return Err(Error::Io);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
