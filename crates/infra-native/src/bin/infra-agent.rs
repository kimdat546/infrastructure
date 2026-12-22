//! One bounded, unprivileged observation. No daemon, shell, socket listener or Docker access.
#![forbid(unsafe_code)]
use serde_json::{Value, json};
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[path = "infra-agent/post.rs"]
mod post;
use post::Failure;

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

/// Decimal text such as `3.57` as hundredths, bounded so a hostile value cannot overflow the payload.
fn centi(s: &str) -> Option<u64> {
    let x = s.trim().parse::<f64>().ok()?;
    (x.is_finite() && (0.0..=1_000_000.0).contains(&x)).then(|| (x * 100.0).round() as u64)
}
/// Three load averages (1, 5, 15 minutes) in hundredths. Linux `/proc/loadavg`, macOS `vm.loadavg`.
fn loads(s: &str) -> Option<[u64; 3]> {
    let mut f = s
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .split_whitespace();
    let mut out = [0u64; 3];
    for v in &mut out {
        *v = centi(f.next()?)?;
    }
    Some(out)
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    #[cfg(target_os = "linux")]
    use super::*;
    fn kib(s: &str, key: &str) -> Option<u64> {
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
    }
    pub fn memory(s: &str) -> Option<(u64, u64)> {
        let total = kib(s, "MemTotal:")?;
        let free = kib(s, "MemAvailable:")?;
        (total > 0 && free <= total).then_some((total, free))
    }
    /// Swap as `[used, total]` bytes. A host without swap reports `[0, 0]`.
    pub fn swap(s: &str) -> Option<(u64, u64)> {
        let total = kib(s, "SwapTotal:")?;
        let free = kib(s, "SwapFree:")?;
        Some((total.checked_sub(free)?, total))
    }
    /// Pressure stall information: `some` avg10/avg60/avg300 and, when asked, `full` too, in basis points.
    pub fn psi(s: &str, full: bool) -> Option<Vec<u64>> {
        let line = |kind: &str| -> Option<[u64; 3]> {
            let mut f = s
                .lines()
                .find(|l| l.split_whitespace().next() == Some(kind))?
                .split_whitespace()
                .skip(1);
            let mut out = [0u64; 3];
            for (v, key) in out.iter_mut().zip(["avg10=", "avg60=", "avg300="]) {
                let x = f.next()?.strip_prefix(key)?.parse::<f64>().ok()?;
                if !(0.0..=100.0).contains(&x) {
                    return None;
                }
                *v = (x * 100.0).round() as u64;
            }
            Some(out)
        };
        let mut v = line("some")?.to_vec();
        if full {
            v.extend(line("full")?);
        }
        Some(v)
    }
    /// Sensors that describe the CPU package or cores. Board, battery and NVMe sensors are ignored.
    pub fn cpu_sensor(label: &str) -> bool {
        let label = label.to_ascii_lowercase();
        match label.split_once(':') {
            Some(("hwmon", name)) => matches!(
                name,
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "cpu-thermal" | "soc_thermal"
            ),
            Some(("zone", kind)) => {
                kind.starts_with("x86_pkg_temp") || kind.contains("cpu") || kind.contains("soc")
            }
            _ => false,
        }
    }
    /// Highest plausible CPU reading in tenths of a degree Celsius from (label, millidegree text) pairs.
    pub fn temperature(readings: &[(String, String)]) -> Option<i64> {
        readings
            .iter()
            .filter(|(label, _)| cpu_sensor(label))
            .filter_map(|(_, v)| v.trim().parse::<i64>().ok())
            .filter(|m| (-40_000..=150_000).contains(m))
            .max()
            .map(|m| (m + 50).div_euclid(100))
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
    fn proc(path: impl AsRef<std::path::Path>) -> Option<String> {
        let mut s = String::new();
        std::fs::File::open(path)
            .ok()?
            .take(MAX + 1)
            .read_to_string(&mut s)
            .ok()?;
        (s.len() <= MAX as usize).then_some(s)
    }
    /// Bounded, unprivileged sysfs walk. Missing directories (containers, VMs) give no readings.
    #[cfg(target_os = "linux")]
    fn sensors() -> Vec<(String, String)> {
        let dir = |p: &str| {
            std::fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .take(64)
                .map(|e| e.path())
        };
        let mut out = Vec::new();
        for d in dir("/sys/class/hwmon") {
            let Some(name) = proc(d.join("name")) else {
                continue;
            };
            let label = format!("hwmon:{}", name.trim());
            if !cpu_sensor(&label) {
                continue;
            }
            for i in 1..=32 {
                if let Some(v) = proc(d.join(format!("temp{i}_input"))) {
                    out.push((label.clone(), v));
                }
            }
        }
        for d in dir("/sys/class/thermal") {
            if !d
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("thermal_zone"))
            {
                continue;
            }
            if let (Some(kind), Some(v)) = (proc(d.join("type")), proc(d.join("temp"))) {
                out.push((format!("zone:{}", kind.trim()), v));
            }
        }
        out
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
        let meminfo = proc("/proc/meminfo");
        let pressure = |name: &str, full: bool| {
            proc(format!("/proc/pressure/{name}")).and_then(|s| psi(&s, full))
        };
        let (c, m, i) = (
            pressure("cpu", false),
            pressure("memory", true),
            pressure("io", true),
        );
        let psi = if c.is_none() && m.is_none() && i.is_none() {
            Value::Null
        } else {
            json!({"cpu":c,"memory":m,"io":i})
        };
        Sample {
            cpu,
            network,
            uptime,
            memory: meminfo.as_deref().and_then(memory),
            swap: meminfo.as_deref().and_then(swap),
            load: proc("/proc/loadavg").and_then(|s| loads(&s)),
            psi,
            temp: temperature(&sensors()),
            ..Sample::default()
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
    /// Available approximates free + inactive + speculative pages; all are reclaimable without swapping.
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
            .checked_add(pages("Pages speculative:").unwrap_or(0))?
            .checked_mul(size)?;
        (size > 0 && total > 0 && free <= total).then_some((total, free))
    }
    /// Sum of `en*` link-row byte counters. Counters are read from the end of the row because a
    /// link row without a hardware address has one column fewer than the header.
    pub fn net(s: &str) -> Option<(u64, u64)> {
        let mut lines = s.lines();
        let header: Vec<_> = lines.next()?.split_whitespace().collect();
        let tail = |key| Some(header.len() - header.iter().position(|x| *x == key)?);
        let (rx, tx) = (tail("Ibytes")?, tail("Obytes")?);
        let mut seen = false;
        let (mut r, mut t) = (0u64, 0u64);
        for line in lines {
            let f: Vec<_> = line.split_whitespace().collect();
            if !f.first()?.starts_with("en") || !f.get(2)?.starts_with("<Link#") {
                continue;
            }
            if f.len() + 1 < header.len() || f.len() > header.len() {
                return None;
            }
            r = r.checked_add(f.get(f.len() - rx)?.parse().ok()?)?;
            t = t.checked_add(f.get(f.len() - tx)?.parse().ok()?)?;
            seen = true;
        }
        seen.then_some((r, t))
    }
    /// `vm.swapusage` as `[used, total]` bytes, e.g. `total = 2048.00M  used = 1024.50M  free = ...`.
    pub fn swap(s: &str) -> Option<(u64, u64)> {
        let field = |name: &str| -> Option<u64> {
            let v = s
                .split(&format!("{name} = "))
                .nth(1)?
                .split_whitespace()
                .next()?;
            let unit = match v.chars().last()? {
                'K' => 1024.0,
                'M' => 1_048_576.0,
                'G' => 1_073_741_824.0,
                _ => return None,
            };
            let x = v[..v.len() - 1].parse::<f64>().ok()?;
            (x.is_finite() && (0.0..1e9).contains(&x)).then(|| (x * unit).round() as u64)
        };
        let (total, used) = (field("total")?, field("used")?);
        (used <= total).then_some((used, total))
    }
    /// `kern.memorystatus_vm_pressure_level`: 1 normal, 2 warn, 4 critical (the Activity Monitor colors).
    pub fn pressure(s: &str) -> Option<&'static str> {
        match s.trim() {
            "1" => Some("normal"),
            "2" => Some("warn"),
            "4" => Some("critical"),
            _ => None,
        }
    }
    /// `NSProcessInfo.thermalState` raw value.
    pub fn thermal(s: &str) -> Option<&'static str> {
        match s.trim() {
            "0" => Some("nominal"),
            "1" => Some("fair"),
            "2" => Some("serious"),
            "3" => Some("critical"),
            _ => None,
        }
    }
    /// `pmset -g therm` reports `CPU_Speed_Limit = N` only after a thermal or power event.
    pub fn speed_limit(s: &str) -> Option<u64> {
        let v = s.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == "CPU_Speed_Limit").then(|| v.trim().parse::<u64>().ok())?
        })?;
        (v <= 100).then_some(v)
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
        // JavaScript for Automation reads Foundation without privileges or unsafe FFI in this crate.
        let thermal_state = command(
            "/usr/bin/osascript",
            &[
                "-l",
                "JavaScript",
                "-e",
                "ObjC.import('Foundation'); $.NSProcessInfo.processInfo.thermalState",
            ],
        );
        Sample {
            cpu,
            network,
            uptime,
            memory,
            load: cmd("vm.loadavg").and_then(|s| loads(&s)),
            swap: cmd("vm.swapusage").and_then(|s| swap(&s)),
            mem_pressure: cmd("kern.memorystatus_vm_pressure_level").and_then(|s| pressure(&s)),
            thermal: thermal_state.and_then(|s| thermal(&s)),
            cpu_limit: command("/usr/bin/pmset", &["-g", "therm"]).and_then(|s| speed_limit(&s)),
            ..Sample::default()
        }
    }
}

#[derive(Default)]
struct Sample {
    cpu: Option<u64>,
    memory: Option<(u64, u64)>,
    uptime: Option<u64>,
    network: Option<(u64, u64)>,
    load: Option<[u64; 3]>,
    swap: Option<(u64, u64)>,
    psi: Value,
    temp: Option<i64>,
    mem_pressure: Option<&'static str>,
    thermal: Option<&'static str>,
    cpu_limit: Option<u64>,
}
/// Body cap shared with the receiver (`parseSample`) and the D1 `machine_status` CHECK.
const BODY_MAX: usize = 1024;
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
    let s = Sample::default();
    let root = command("/bin/df", &["-Pk", "/"]).and_then(|s| disk(&s));
    if s.memory.is_none() && s.cpu.is_none() && s.uptime.is_none() {
        return None;
    }
    let v = json!({"schema":2,"node":node,"observed":now()?,"cpu_bp":s.cpu,
        "memory_bytes":s.memory,"root_bytes":root,"uptime_s":s.uptime,"network_bps":s.network,
        "load_x100":s.load,"swap_bytes":s.swap,"psi_bp":s.psi,"temp_dc":s.temp,
        "mem_pressure":s.mem_pressure,"thermal":s.thermal,"cpu_limit_pct":s.cpu_limit});
    (v.to_string().len() <= BODY_MAX).then_some(v)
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
fn push(value: &Value) -> Result<(), Failure> {
    const URL: &str = "https://telemetry.hypercoding.dev/v1/samples";
    if std::env::var("INFRA_TELEMETRY_URL").as_deref() != Ok(URL) {
        return Err(Failure::Unknown);
    }
    let signed = envelope(value).ok_or(Failure::Unknown)?;
    let body = serde_json::to_string(&signed.to_string()).map_err(|_| Failure::Unknown)?;
    let config = format!("data-binary = {body}\n");
    let mut curl = Command::new("/usr/bin/curl");
    post::send(
        curl.env_clear().args([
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
        ]),
        config.as_bytes(),
    )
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
            let observation = observe(node).ok_or(Failure::Unknown);
            let result = observation.and_then(|v| push(&v));
            if let ("mac", Err(reason)) = (node.as_str(), &result) {
                reason.log(now(), std::io::stderr().lock());
                std::process::exit(1);
            }
            result.ok()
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
    macro_rules! mac_fixture {
        ($name:literal) => {
            include_str!(concat!("../../tests/fixtures/macos/", $name))
        };
    }
    macro_rules! linux_fixture {
        ($name:literal) => {
            include_str!(concat!("../../tests/fixtures/linux/", $name))
        };
    }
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
        // A link row with no hardware address has one fewer column and is still counted.
        assert_eq!(
            mac::net(
                "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nen0 1500 <Link#1> fixed 4 0 240 5 0 360 0\nen9 1500 <Link#9> 1 0 10 1 0 20 0"
            ),
            Some((250, 380))
        );
        assert_eq!(
            mac::net(
                "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nen0 1500 <Link#1> 1 0"
            ),
            None
        );
    }
    /// Captured on the owner's Apple Silicon Mac (macOS 26, 2026-12-19). Hardware and IP addresses
    /// in the netstat capture are replaced with documentation values; no host names or serials.
    #[test]
    fn mac_real_captures() {
        let total: u64 = mac_fixture!("sysctl-hw.memsize.txt")
            .trim()
            .parse()
            .unwrap();
        assert_eq!(total, 25_769_803_776);
        let (t, free) = mac::memory(mac_fixture!("vm_stat.txt"), total).unwrap();
        assert_eq!(t, total);
        assert_eq!(free, (4118 + 464_504 + 7841) * 16384);
        assert_eq!(mac::cpu(mac_fixture!("top.txt")), Some(1580));
        assert_eq!(
            mac::net(mac_fixture!("netstat-ibn.txt")),
            Some((7_067_493_812, 1_361_163_765))
        );
        assert_eq!(
            loads(mac_fixture!("sysctl-vm.loadavg.txt")),
            Some([350, 370, 364])
        );
        assert_eq!(
            mac::swap(mac_fixture!("sysctl-vm.swapusage.txt")),
            Some((0, 0))
        );
        assert_eq!(
            mac::pressure(mac_fixture!("sysctl-pressure-level.txt")),
            Some("normal")
        );
        assert_eq!(
            mac::thermal(mac_fixture!("thermal-state.txt")),
            Some("nominal")
        );
        assert_eq!(mac::speed_limit(mac_fixture!("pmset-therm.txt")), None);
        assert_eq!(
            disk(mac_fixture!("df.txt")),
            Some((239_362_496 * 1024, 41_354_056 * 1024))
        );
    }
    #[test]
    fn mac_overload_values() {
        assert_eq!(
            mac::swap("total = 2048.00M  used = 1035.25M  free = 1012.75M  (encrypted)"),
            Some((1_085_538_304, 2_147_483_648))
        );
        assert_eq!(
            mac::swap("total = 3.00G  used = 1.50G  free = 1.50G  (encrypted)"),
            Some((1_610_612_736, 3_221_225_472))
        );
        assert_eq!(mac::swap("total = 1.00M  used = 2.00M  free = 0.00M"), None);
        assert_eq!(mac::swap("total = 1.00X  used = 0.00M"), None);
        assert_eq!(mac::pressure("2\n"), Some("warn"));
        assert_eq!(mac::pressure("4"), Some("critical"));
        assert_eq!(mac::pressure("3"), None);
        for (raw, state) in [("1", "fair"), ("2", "serious"), ("3", "critical")] {
            assert_eq!(mac::thermal(raw), Some(state));
        }
        assert_eq!(mac::thermal("4"), None);
        assert_eq!(
            mac::speed_limit(mac_fixture!("pmset-therm-limited.txt")),
            Some(70)
        );
        assert_eq!(mac::speed_limit("CPU_Speed_Limit \t= 101"), None);
    }
    #[test]
    fn linux_pressure_load_swap_and_temperature() {
        assert_eq!(
            linux::psi(linux_fixture!("pressure-cpu.txt"), false),
            Some(vec![1234, 875, 512])
        );
        assert_eq!(
            linux::psi(linux_fixture!("pressure-memory.txt"), true),
            Some(vec![4210, 3001, 1500, 1050, 700, 325])
        );
        assert_eq!(
            linux::psi(linux_fixture!("pressure-io.txt"), true),
            Some(vec![0, 12, 30, 0, 5, 10])
        );
        assert_eq!(
            linux::psi("full avg10=0.00 avg60=0.00 avg300=0.00 total=0", false),
            None
        );
        assert_eq!(
            linux::psi("some avg10=101.00 avg60=0.00 avg300=0.00 total=0", false),
            None
        );
        assert_eq!(
            linux::psi("some avg10=1.00 avg60=0.00 avg300=0.00 total=0", true),
            None
        );
        assert_eq!(loads(linux_fixture!("loadavg.txt")), Some([352, 287, 240]));
        assert_eq!(loads("1.0 2.0"), None);
        assert_eq!(loads("-1 0 0"), None);
        let meminfo = linux_fixture!("meminfo.txt");
        assert_eq!(
            linux::memory(meminfo),
            Some((8_003_584 * 1024, 2_097_152 * 1024))
        );
        assert_eq!(
            linux::swap(meminfo),
            Some((1_048_576 * 1024, 2_097_148 * 1024))
        );
        assert_eq!(linux::swap("SwapTotal: 0 kB\nSwapFree: 0 kB"), Some((0, 0)));
        assert_eq!(linux::swap("SwapTotal: 1 kB\nSwapFree: 2 kB"), None);
        let readings: Vec<(String, String)> = linux_fixture!("thermal.txt")
            .lines()
            .filter_map(|l| {
                let (label, v) = l.rsplit_once(' ')?;
                Some((label.to_owned(), v.to_owned()))
            })
            .collect();
        // x86_pkg_temp 61.0 °C and coretemp 64.55 °C count; acpitz, NVMe and battery do not.
        assert_eq!(linux::temperature(&readings), Some(646));
        assert!(linux::cpu_sensor("zone:x86_pkg_temp"));
        assert!(linux::cpu_sensor("hwmon:k10temp"));
        assert!(linux::cpu_sensor("zone:cpu-thermal"));
        assert!(!linux::cpu_sensor("zone:acpitz"));
        assert!(!linux::cpu_sensor("hwmon:nvme"));
        assert_eq!(linux::temperature(&[]), None);
        assert_eq!(
            linux::temperature(&[("hwmon:coretemp".into(), "200000".into())]),
            None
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
        assert!(push(&json!({"node":"lab"})).is_err());
    }
}
