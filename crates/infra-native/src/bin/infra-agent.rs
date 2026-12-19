//! One bounded, unprivileged observation. No daemon, shell, socket listener or Docker access.
#![forbid(unsafe_code)]
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const MAX: u64 = 65536;
const NODES: [&str; 3] = ["vps", "thinkpad-e480", "mac"];
fn command(path: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(path)
        .env_clear()
        .env("LC_ALL", "C")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() > MAX as usize {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}
fn disk(s: &str) -> Option<(u64, u64)> {
    let mut numbers = s
        .lines()
        .nth(1)?
        .split_whitespace()
        .skip(1)
        .take(3)
        .map(|x| x.parse::<u64>().ok()?.checked_mul(1024));
    let total = numbers.next()??;
    let used = numbers.next()??;
    let free = numbers.next()??;
    (total > 0 && used.checked_add(free)? <= total).then_some((total, free))
}
#[cfg(any(target_os = "linux", test))]
fn percentage(used: u64, total: u64) -> Option<u64> {
    if used > total || total == 0 {
        return None;
    }
    Some((u128::from(used) * 10000 / u128::from(total)) as u64)
}
fn delta(prev: (u64, u64), next: (u64, u64)) -> Option<(u64, u64)> {
    Some((next.0.checked_sub(prev.0)?, next.1.checked_sub(prev.1)?))
}
fn rates(before: (u64, u64), after: (u64, u64), elapsed: Duration) -> Option<(u64, u64)> {
    let (rx, tx) = delta(before, after)?;
    let rate = |n| u64::try_from((u128::from(n) * 1000).checked_div(elapsed.as_millis())?).ok();
    Some((rate(rx)?, rate(tx)?))
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    #[cfg(target_os = "linux")]
    use super::*;
    pub fn memory(s: &str) -> Option<(u64, u64)> {
        let read = |key| {
            s.lines().find_map(|l| {
                let mut f = l.split_whitespace();
                if f.next()? != key {
                    return None;
                }
                let v = f.next()?.parse::<u64>().ok()?;
                if f.next()? != "kB" {
                    return None;
                }
                v.checked_mul(1024)
            })
        };
        let total = read("MemTotal:")?;
        let free = read("MemAvailable:")?;
        (total > 0 && free <= total).then_some((total, free))
    }
    pub fn cpu(s: &str) -> Option<(u64, u64)> {
        // Guest time is already included in user/nice. I/O wait is separate from busy.
        let mut f = s.lines().next()?.split_whitespace();
        if f.next()? != "cpu" {
            return None;
        }
        let values = f
            .take(8)
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if values.len() != 8 {
            return None;
        }
        let total = values.iter().try_fold(0u64, |a, &b| a.checked_add(b))?;
        Some((total - values[3] - values[4], total))
    }
    pub fn net(s: &str) -> Option<Vec<(String, u64, u64)>> {
        let mut rows = Vec::new();
        for line in s.lines().skip(2) {
            let (name, rest) = line.split_once(':')?;
            if name.trim() == "lo" {
                continue;
            }
            let mut f = rest.split_whitespace();
            rows.push((
                name.trim().to_owned(),
                f.next()?.parse().ok()?,
                f.nth(7)?.parse().ok()?,
            ));
        }
        rows.sort();
        (!rows.is_empty()).then_some(rows)
    }
    pub fn counters(
        a: &[(String, u64, u64)],
        b: &[(String, u64, u64)],
    ) -> Option<((u64, u64), (u64, u64))> {
        if a.len() != b.len()
            || a.iter()
                .zip(b)
                .any(|(x, y)| x.0 != y.0 || x.1 > y.1 || x.2 > y.2)
        {
            return None;
        }
        let sum = |v: &[(String, u64, u64)]| {
            v.iter().try_fold((0u64, 0u64), |(r, t), x| {
                Some((r.checked_add(x.1)?, t.checked_add(x.2)?))
            })
        };
        Some((sum(a)?, sum(b)?))
    }
    #[cfg(target_os = "linux")]
    fn proc(path: &str) -> Option<String> {
        let mut s = String::new();
        std::fs::File::open(path)
            .ok()?
            .take(MAX + 1)
            .read_to_string(&mut s)
            .ok()?;
        (s.len() <= MAX as usize).then_some(s)
    }
    #[cfg(target_os = "linux")]
    pub fn sample() -> Sample {
        let cpu_now = || cpu(&proc("/proc/stat")?);
        let net_now = || net(&proc("/proc/net/dev")?);
        let first = cpu_now();
        let a = net_now();
        let clock = Instant::now();
        std::thread::sleep(Duration::from_secs(1));
        let b = net_now();
        let elapsed = clock.elapsed();
        let cpu = first
            .zip(cpu_now())
            .and_then(|(x, y)| delta(x, y))
            .and_then(|(busy, total)| percentage(busy, total));
        let network = a
            .zip(b)
            .and_then(|(x, y)| counters(&x, &y))
            .and_then(|(x, y)| rates(x, y, elapsed));
        let uptime = proc("/proc/uptime").and_then(|s| s.split('.').next()?.parse().ok());
        Sample {
            cpu,
            network,
            uptime,
            memory: proc("/proc/meminfo").and_then(|s| memory(&s)),
        }
    }
}

#[cfg(any(target_os = "macos", test))]
mod mac {
    #[cfg(target_os = "macos")]
    use super::*;
    pub fn cpu(s: &str) -> Option<u64> {
        let text = s.lines().rev().find(|x| x.starts_with("CPU usage:"))?;
        let idle = text
            .split(',')
            .next_back()?
            .trim()
            .strip_suffix("% idle")?
            .parse::<f64>()
            .ok()?;
        (0.0..=100.0)
            .contains(&idle)
            .then(|| ((100.0 - idle) * 100.0).round() as u64)
    }
    pub fn memory(s: &str, total: u64) -> Option<(u64, u64)> {
        let size = s
            .lines()
            .next()?
            .split("page size of ")
            .nth(1)?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?;
        let pages = |name: &str| {
            s.lines().find_map(|line| {
                line.strip_prefix(name)?
                    .trim()
                    .trim_end_matches('.')
                    .parse::<u64>()
                    .ok()
            })
        };
        let free = pages("Pages free:")?
            .checked_add(pages("Pages inactive:")?)?
            .checked_mul(size)?;
        (size > 0 && total > 0 && free <= total).then_some((total, free))
    }
    pub fn net(s: &str) -> Option<(u64, u64)> {
        let mut lines = s.lines();
        let header = lines.next()?;
        let column = |key| header.split_whitespace().position(|x| x == key);
        let (rx, tx) = (column("Ibytes")?, column("Obytes")?);
        let mut seen = false;
        let (mut r, mut t) = (0u64, 0u64);
        for line in lines {
            let f: Vec<_> = line.split_whitespace().collect();
            if !f.first()?.starts_with("en") || !f.get(2)?.starts_with("<Link#") {
                continue;
            }
            // A link row with no address has one fewer column. Skip ambiguous rows.
            if f.len() != header.split_whitespace().count() {
                return None;
            }
            r = r.checked_add(f.get(rx)?.parse().ok()?)?;
            t = t.checked_add(f.get(tx)?.parse().ok()?)?;
            seen = true;
        }
        seen.then_some((r, t))
    }
    #[cfg(target_os = "macos")]
    pub fn sample() -> Sample {
        let cmd = |name| command("/usr/sbin/sysctl", &["-n", name]);
        let total = cmd("hw.memsize").and_then(|v| v.trim().parse().ok());
        let memory = total.and_then(|n| memory(&command("/usr/bin/vm_stat", &[])?, n));
        let boot = cmd("kern.boottime").and_then(|s| {
            s.split("sec = ")
                .nth(1)?
                .split(',')
                .next()?
                .trim()
                .parse()
                .ok()
        });
        let uptime = boot.and_then(|t| now()?.checked_sub(t));
        let counters = || net(&command("/usr/sbin/netstat", &["-ibn"])?);
        let a = counters();
        let start = Instant::now();
        let cpu = command("/usr/bin/top", &["-l", "2", "-s", "1", "-n", "0"]).and_then(|s| cpu(&s));
        let network = a
            .zip(counters())
            .and_then(|(x, y)| rates(x, y, start.elapsed()));
        Sample {
            cpu,
            network,
            uptime,
            memory,
        }
    }
}

struct Sample {
    cpu: Option<u64>,
    memory: Option<(u64, u64)>,
    uptime: Option<u64>,
    network: Option<(u64, u64)>,
}
fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}
fn observe(node: &str) -> Option<Value> {
    if !NODES.contains(&node) && node != "lab" {
        return None;
    }
    if node != "lab" && (node == "mac") != cfg!(target_os = "macos") {
        return None;
    }
    #[cfg(target_os = "linux")]
    let s = linux::sample();
    #[cfg(target_os = "macos")]
    let s = mac::sample();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let s = Sample {
        cpu: None,
        memory: None,
        uptime: None,
        network: None,
    };
    let root = command("/bin/df", &["-Pk", "/"]).and_then(|s| disk(&s));
    if s.memory.is_none() && s.cpu.is_none() && s.uptime.is_none() {
        return None;
    }
    Some(
        json!({"schema":1,"node":node,"observed":now()?,"cpu_bp":s.cpu,
        "memory_bytes":s.memory,"root_bytes":root,"uptime_s":s.uptime,"network_bps":s.network}),
    )
}
fn keypair() -> Option<ring::signature::Ed25519KeyPair> {
    let mut input = String::new();
    std::io::stdin().take(67).read_to_string(&mut input).ok()?;
    let key = input.trim_end_matches(['\n', '\r']);
    if key.len() != 64 || input.len() > 66 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut seed = [0u8; 32];
    for (i, v) in seed.iter_mut().enumerate() {
        *v = u8::from_str_radix(&key[2 * i..2 * i + 2], 16).ok()?;
    }
    ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).ok()
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(&mut s, "{b:02x}").unwrap();
        s
    })
}
fn envelope(value: &Value) -> Option<Value> {
    if !NODES.contains(&value["node"].as_str()?) {
        return None;
    }
    let body = value.to_string();
    let sig = keypair()?.sign(format!("infra-agent-v1\n{body}").as_bytes());
    Some(json!({"body":body,"signature":hex(sig.as_ref())}))
}
fn push(value: &Value) -> Option<()> {
    const URL: &str = "https://telemetry.hypercoding.dev/v1/samples";
    if std::env::var("INFRA_TELEMETRY_URL").ok()?.as_str() != URL {
        return None;
    }
    let body = serde_json::to_string(&envelope(value)?.to_string()).ok()?;
    let config = format!("data-binary = {body}\n");
    let mut child = Command::new("/usr/bin/curl")
        .env_clear()
        .args([
            "-q",
            "--proto",
            "=https",
            "--silent",
            "--max-time",
            "8",
            "--connect-timeout",
            "4",
            "--max-filesize",
            "1024",
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}",
            "--header",
            "Content-Type: application/json",
            "--config",
            "-",
            URL,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sent = child.stdin.take()?.write_all(config.as_bytes());
    let out = child.wait_with_output().ok()?;
    (sent.is_ok() && out.status.success() && out.stdout == b"204").then_some(())
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    use ring::signature::KeyPair;
    let ok = match args.as_slice() {
        [mode] if mode == "public-key" => {
            keypair().map(|k| println!("{}", hex(k.public_key().as_ref())))
        }
        [mode, node] if mode == "signed-sample" => observe(node)
            .and_then(|v| envelope(&v))
            .map(|v| println!("{v}")),
        [mode, node] if mode == "sample" => observe(node).map(|v| println!("{v}")),
        [mode, node] if mode == "push" && NODES.contains(&node.as_str()) => {
            observe(node).and_then(|v| push(&v))
        }
        _ => None,
    };
    if ok.is_none() {
        eprintln!(
            "No accepted sample. Usage: infra-agent sample <vps|thinkpad-e480|mac|lab> or push <node> with device key on stdin."
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mac_fixtures() {
        assert_eq!(
            mac::cpu("CPU usage: 11.4% user, 3.1% sys, 85.5% idle"),
            Some(1450)
        );
        assert_eq!(
            mac::memory(
                "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free: 1.\nPages inactive: 2.",
                65536
            ),
            Some((65536, 49152))
        );
        assert_eq!(
            mac::net(
                "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nen0 1500 <Link#1> fixed 4 0 240 5 0 360 0"
            ),
            Some((240, 360))
        );
    }
    #[test]
    fn cpu_excludes_guest_and_wait() {
        let a = linux::cpu("cpu 1 2 3 4 5 6 7 8 999 999").unwrap();
        assert_eq!(a, (27, 36));
        assert_eq!(percentage(27, 36), Some(7500));
        assert_eq!(percentage(0, 0), None);
        assert_eq!(linux::cpu("cpu0 1 2"), None);
    }
    #[test]
    fn missing_is_not_zero() {
        assert_eq!(linux::memory("MemTotal: 22 kB"), None);
        assert_eq!(linux::memory("MemTotal: 22 kB\nMemAvailable: 23 kB"), None);
        assert_eq!(
            linux::memory("MemTotal: 22 kB\nMemAvailable: 0 kB"),
            Some((22528, 0))
        );
        assert_eq!(
            disk("header\n/dev/root 100 50 49 51% /"),
            Some((102400, 50176))
        );
        assert_eq!(disk("header\n/dev/root 100 60 49 51% /"), None);
    }
    #[test]
    fn network_checks_resets() {
        let a = linux::net("x\ny\n lo: 9\n eth1: 10 0 0 0 0 0 0 0 8").unwrap();
        let b = linux::net("x\ny\n eth1: 20 0 0 0 0 0 0 0 10").unwrap();
        assert_eq!(linux::counters(&a, &b), Some(((10, 8), (20, 10))));
        assert!(linux::counters(&b, &a).is_none());
        assert!(linux::counters(&a, &[]).is_none());
        assert_eq!(
            rates((10, 8), (20, 10), Duration::from_millis(500)),
            Some((20, 4))
        );
        assert!(rates((20, 10), (10, 8), Duration::from_secs(1)).is_none());
    }
    #[test]
    fn no_arbitrary_name_or_lab_push() {
        assert!(observe("arbitrary-host").is_none());
        assert!(push(&json!({"node":"lab"})).is_none());
    }
}
