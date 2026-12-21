use super::delivery;
use ring::{
    rand::{SecureRandom, SystemRandom},
    signature::{ED25519, Ed25519KeyPair, UnparsedPublicKey},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const NODE: &str = "thinkpad-e480";
const BASE: &str = "https://telemetry.hypercoding.dev/v1";
const BOOT: &str = "/opt/infra-pilot/infra-agent";
const LIMIT: usize = 8 * 1024 * 1024;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
fn decode<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut a = [0; N];
    for (i, v) in a.iter_mut().enumerate() {
        *v = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?
    }
    Some(a)
}
fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
fn verified(raw: &str, key: &[u8; 32], time: Option<u64>) -> Option<(u32, String)> {
    let (body, sig) = raw.rsplit_once(' ')?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(body.as_bytes(), &decode::<64>(sig)?)
        .ok()?;
    let fields: Vec<_> = body.split(' ').collect();
    let ["infra-v1", NODE, build, expiry, digest] = fields.as_slice() else {
        return None;
    };
    let n = build.parse::<u32>().ok()?;
    let until = expiry.parse::<u64>().ok()?;
    if n == 0
        || n.to_string() != *build
        || expiry.len() != 10
        || time.is_some_and(|t| until <= t || until > t + 30 * 86400)
    {
        return None;
    }
    Some((n, hex(&decode::<32>(digest)?)))
}
fn atomic(dir: &Path, name: &str, data: &[u8], mode: u32) -> io::Result<()> {
    let tmp = dir.join(".new");
    if tmp.symlink_metadata().is_ok() {
        fs::remove_file(&tmp)?;
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&tmp)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, dir.join(name))?;
    File::open(dir)?.sync_all()
}
fn curl() -> Command {
    let mut c = Command::new("/usr/bin/curl");
    c.env_clear().args([
        "-q",
        "--silent",
        "--fail",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "4",
        "--max-time",
        "15",
    ]);
    c
}
fn get(url: &str, asset: bool) -> Option<Vec<u8>> {
    let mut c = curl();
    if asset {
        c.args([
            "--location",
            "--max-redirs",
            "3",
            "--max-filesize",
            "8388608",
        ]);
    } else {
        c.args(["--max-filesize", "512"]);
    }
    let mut out = c.args(["--write-out", "%{http_code}", url]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let status = out.stdout.split_off(out.stdout.len().checked_sub(3)?);
    match status.as_slice() {
        b"200" => Some(out.stdout),
        b"204" if !asset => Some(vec![]),
        _ => None,
    }
}
fn envelope(key: &Ed25519KeyPair, event: bool, value: &Value) -> String {
    let body = value.to_string();
    let domain = if event {
        "infra-audit-v1"
    } else {
        "infra-agent-v1"
    };
    let signature = hex(key.sign(format!("{domain}\n{body}").as_bytes()).as_ref());
    json!({"body":body,"signature":signature}).to_string()
}
fn post(key: &Ed25519KeyPair, event: bool, value: &Value) -> Result<(), delivery::Failure> {
    let endpoint = if event { "audit" } else { "samples" };
    let mut cmd = curl();
    cmd.args([
        "--max-filesize",
        "1024",
        "--output",
        "/dev/null",
        "--write-out",
        "%{http_code}",
        "--header",
        "Content-Type: application/json",
        "--data-binary",
        "@-",
        &format!("{BASE}/{endpoint}"),
    ]);
    delivery::send(&mut cmd, || envelope(key, event, value))
}
// Only fixed categories and OS status may reach the journal. Never log child output.
#[derive(Debug, PartialEq)]
enum ProbeError {
    SlotVerification,
    Staging(io::ErrorKind),
    Launch(io::ErrorKind),
    Exit(i32),
    Signal(i32),
    Oversize,
    InvalidJson,
    InvalidSample,
}

// StateDirectory may be noexec in the service namespace. Use only the bytes
// just authenticated, in the unit's PrivateTmp. Never change mount options.
fn sample_verified(bytes: &[u8], tmp: &Path) -> Result<Value, ProbeError> {
    let staging = |e: io::Error| ProbeError::Staging(e.kind());
    let mut nonce = [0; 16];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| ProbeError::Staging(io::ErrorKind::Other))?;
    let path = tmp.join(format!("infra-pilot-{}", hex(&nonce)));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o500)
        .open(&path)
        .map_err(staging)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file); // Close the writer before exec (ETXTBSY).
    let result = written.map_err(staging).and_then(|_| sample(&path));
    fs::remove_file(path).map_err(staging)?;
    result
}

fn sample(path: &Path) -> Result<Value, ProbeError> {
    let out = Command::new("/usr/bin/timeout")
        .env_clear()
        .args(["-k", "1", "6"])
        .arg(path)
        .args(["sample", NODE])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| ProbeError::Launch(e.kind()))?;
    if !out.status.success() {
        use std::os::unix::process::ExitStatusExt;
        return Err(match out.status.code() {
            Some(code) => ProbeError::Exit(code),
            None => ProbeError::Signal(out.status.signal().unwrap_or_default()),
        });
    }
    if out.stdout.len() > 1024 {
        return Err(ProbeError::Oversize);
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| ProbeError::InvalidJson)?;
    if !valid_sample(&v, now()) {
        return Err(ProbeError::InvalidSample);
    }
    Ok(v)
}
/// Mirrors the receiver's schema 1 and schema 2 rules so a candidate binary that emits a sample the
/// receiver would reject never passes the local probe.
fn valid_sample(v: &Value, now: u64) -> bool {
    let check = || -> Option<bool> {
        let schema = v["schema"].as_u64()?;
        let keys = match schema {
            1 => 8,
            2 => 15,
            _ => return None,
        };
        if v.as_object()?.len() != keys
            || v["node"] != NODE
            || v["observed"].as_u64()?.abs_diff(now) > 30
            || v["cpu_bp"].as_u64()? > 10000
            || v["uptime_s"].as_u64()? > now
        {
            return None;
        }
        let pair = |k: &str| -> Option<(u64, u64)> {
            let p = v.get(k)?.as_array()?;
            let (a, b) = (p.first()?.as_u64()?, p.get(1)?.as_u64()?);
            (p.len() == 2 && a.max(b) <= SAFE).then_some((a, b))
        };
        for k in ["memory_bytes", "root_bytes", "network_bps"] {
            if k == "network_bps" && v[k].is_null() {
                continue;
            }
            let (a, b) = pair(k)?;
            if k != "network_bps" && (a == 0 || b > a) {
                return None;
            }
        }
        if schema == 1 {
            return Some(true);
        }
        let null_or = |k: &str, ok: &dyn Fn(&Value) -> Option<bool>| {
            v[k].is_null() || ok(&v[k]) == Some(true)
        };
        let load = |x: &Value| {
            let a = x.as_array()?;
            Some(
                a.len() == 3
                    && a.iter()
                        .all(|n| n.as_u64().is_some_and(|n| n <= 100_000_000)),
            )
        };
        let swap = |_: &Value| pair("swap_bytes").map(|(used, total)| used <= total);
        let psi = |x: &Value| {
            let o = x.as_object()?;
            let list = |k: &str, n: usize| {
                let p = &o.get(k)?;
                if p.is_null() {
                    return Some(true);
                }
                let a = p.as_array()?;
                Some(a.len() == n && a.iter().all(|b| b.as_u64().is_some_and(|b| b <= 10000)))
            };
            Some(o.len() == 3 && list("cpu", 3)? && list("memory", 6)? && list("io", 6)?)
        };
        let temp = |x: &Value| x.as_i64().map(|t| (-400..=1500).contains(&t));
        let word = |options: &'static [&'static str]| {
            move |x: &Value| x.as_str().map(|s| options.contains(&s))
        };
        let limit = |x: &Value| x.as_u64().map(|n| n <= 100);
        Some(
            null_or("load_x100", &load)
                && null_or("swap_bytes", &swap)
                && null_or("psi_bp", &psi)
                && null_or("temp_dc", &temp)
                && null_or("mem_pressure", &word(&["normal", "warn", "critical"]))
                && null_or(
                    "thermal",
                    &word(&["nominal", "fair", "serious", "critical"]),
                )
                && null_or("cpu_limit_pct", &limit),
        )
    };
    check() == Some(true)
}
const SAFE: u64 = 9_007_199_254_740_991;
struct Pilot {
    dir: PathBuf,
    boot: PathBuf,
    key: [u8; 32],
    state: Value,
}
impl Pilot {
    fn open(dir: PathBuf, boot: PathBuf, key: [u8; 32]) -> io::Result<Self> {
        let state = match fs::read(dir.join("state.json")) {
            Ok(v) => serde_json::from_slice(&v)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                json!({"active":0,"previous":0,"high":0,"pending":0,"next":0,"outbox":[]})
            }
            Err(e) => return Err(e),
        };
        if ["active", "previous", "high", "pending", "next"]
            .iter()
            .any(|k| state[k].as_u64().is_none_or(|n| n > u32::MAX as u64))
            || !state["outbox"].is_array()
            || state["active"].as_u64() > state["high"].as_u64()
        {
            return Err(io::Error::other("invalid state"));
        }
        Ok(Self {
            dir,
            boot,
            key,
            state,
        })
    }
    fn save(&self) -> io::Result<()> {
        atomic(
            &self.dir,
            "state.json",
            self.state.to_string().as_bytes(),
            0o600,
        )
    }
    fn num(&self, k: &str) -> u64 {
        self.state[k].as_u64().unwrap()
    }
    fn event(&mut self, code: &str, from: u64, to: u64, start: Instant) -> io::Result<()> {
        let mut trace = [0u8; 16];
        SystemRandom::new()
            .fill(&mut trace)
            .map_err(|_| io::Error::other("rng"))?;
        let action = match code {
            "accepted" | "delivery" | "unavailable" => "sample",
            "recovered" => "rollback",
            _ => "update",
        };
        let row = json!({"node":NODE,"action":action,"trace":hex(&trace),"code":code,"version":from,"target":to,"observed":now(),"elapsed_ms":start.elapsed().as_millis().min(180000)});
        eprintln!("{row}");
        let q = self.state["outbox"].as_array_mut().unwrap();
        if q.len() >= 128 {
            q.remove(0);
            eprintln!("audit backlog exceeded");
        }
        q.push(row);
        self.save()
    }
    fn verified_slot(&self, n: u64) -> Option<Vec<u8>> {
        let raw = fs::read_to_string(self.dir.join(format!("{n}.manifest"))).ok()?;
        let (version, digest) = verified(&raw, &self.key, None)?;
        let path = self.dir.join(format!("{n}.bin"));
        if u64::from(version) != n || fs::metadata(&path).ok()?.len() > LIMIT as u64 {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        (bytes.len() <= LIMIT && hash(&bytes) == digest).then_some(bytes)
    }
    fn probe(&self, n: u64) -> Option<Value> {
        let result = if n == 0 {
            sample(&self.boot)
        } else {
            self.verified_slot(n)
                .ok_or(ProbeError::SlotVerification)
                .and_then(|bytes| sample_verified(&bytes, Path::new("/tmp")))
        };
        result
            .inspect_err(|err| eprintln!("probe build={n} reason={err:?}"))
            .ok()
    }
    fn recover(&mut self) -> io::Result<()> {
        let pending = self.num("pending");
        if pending != 0 {
            self.state["pending"] = json!(0);
            self.event("interrupted", self.num("active"), pending, Instant::now())?;
        }
        // Only remove our own unreferenced numeric slots after committing state.
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((prefix, "bin" | "manifest")) = name.to_str().and_then(|s| s.split_once('.'))
            else {
                continue;
            };
            if let Ok(n) = prefix.parse::<u32>() {
                if n.to_string() == prefix
                    && ![self.num("active"), self.num("previous")].contains(&u64::from(n))
                {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        Ok(())
    }
    fn update(
        &mut self,
        raw: &str,
        download: impl FnOnce(u64) -> Option<Vec<u8>>,
    ) -> io::Result<()> {
        let start = Instant::now();
        let active = self.num("active");
        let Some((version, digest)) = verified(raw, &self.key, Some(now())) else {
            return self.event("manifest", active, active, start);
        };
        let n = u64::from(version);
        if n <= self.num("high") {
            return Ok(());
        }
        let Some(bytes) = download(n) else {
            return self.event("download", active, n, start);
        };
        if bytes.is_empty() || bytes.len() > LIMIT || hash(&bytes) != digest {
            return self.event("digest", active, n, start);
        }
        atomic(&self.dir, &format!("{n}.bin"), &bytes, 0o700)?;
        atomic(&self.dir, &format!("{n}.manifest"), raw.as_bytes(), 0o600)?;
        self.state["high"] = json!(n);
        self.state["pending"] = json!(n);
        self.save()?;
        let ok = self.probe(n).is_some();
        self.state["pending"] = json!(0);
        if ok {
            self.state["previous"] = json!(active);
            self.state["active"] = json!(n);
        }
        self.event(if ok { "installed" } else { "unhealthy" }, active, n, start)
    }
    fn healthy(&mut self) -> io::Result<Option<Value>> {
        let active = self.num("active");
        let start = Instant::now();
        if let Some(v) = self.probe(active) {
            return Ok(Some(v));
        }
        for n in [self.num("previous"), 0] {
            if n != active {
                if let Some(v) = self.probe(n) {
                    self.state["active"] = json!(n);
                    self.state["previous"] = json!(0);
                    self.event("recovered", active, n, start)?;
                    return Ok(Some(v));
                }
            }
        }
        self.event("unavailable", active, active, start)?;
        Ok(None)
    }
    fn report_sample(
        &mut self,
        result: Result<(), delivery::Failure>,
        start: Instant,
        journal: impl Write,
    ) -> io::Result<()> {
        let age = now().saturating_sub(self.state["reported"].as_u64().unwrap_or(0));
        let previous = self.state["delivered"].as_bool();
        if let Some(code) = delivery::report(result, previous, age, journal) {
            let n = self.num("active");
            self.state["delivered"] = json!(result.is_ok());
            self.state["reported"] = json!(now());
            self.event(code, n, n, start)?;
        }
        Ok(())
    }
    fn tick(&mut self, key: &Ed25519KeyPair) -> io::Result<()> {
        self.recover()?;
        if now() >= self.num("next") && !Path::new("/etc/infra-pilot/pause").exists() {
            self.state["next"] = json!(now() + 3600);
            self.save()?;
            let check = Instant::now();
            match get(&format!("{BASE}/stable/{NODE}"), false) {
                None => self.event("check", self.num("active"), self.num("active"), check)?,
                Some(v) if !v.is_empty() => {
                    self.update(std::str::from_utf8(&v).unwrap_or(""), |n| {
                        let repo = "https://github.com/kimdat546/infrastructure";
                        get(
                            &format!("{repo}/releases/download/agent-{n}/infra-agent-linux-x86_64"),
                            true,
                        )
                    })?
                }
                _ => (),
            }
        }
        let start = Instant::now();
        if let Some(v) = self.healthy()? {
            self.report_sample(post(key, false, &v), start, io::stderr())?;
        }
        let q = self.state["outbox"].as_array_mut().unwrap();
        q.retain(|row| now().saturating_sub(row["observed"].as_u64().unwrap_or(0)) <= 604800);
        if let Some(mut row) = q.first().cloned() {
            row["sent"] = json!(now());
            if post(key, true, &row).is_ok() {
                q.remove(0);
            }
        }
        self.save()
    }
}
pub(super) fn run() -> io::Result<()> {
    let invalid = || io::Error::other("invalid pilot configuration");
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [cmd, public, manifest, path] if cmd == "verify" => {
            let key = decode::<32>(public).ok_or_else(invalid)?;
            let (build, expected) = verified(manifest, &key, Some(now())).ok_or_else(invalid)?;
            if fs::metadata(path)?.len() > LIMIT as u64 || hash(&fs::read(path)?) != expected {
                return Err(invalid());
            }
            println!("Authenticated ThinkPad build {build}");
            Ok(())
        }
        [cmd, path] if cmd == "probe" => {
            println!(
                "{}",
                sample(Path::new(path)).map_err(|err| {
                    eprintln!("probe reason={err:?}");
                    invalid()
                })?
            );
            Ok(())
        }
        [cmd] if cmd == "tick" && cfg!(target_arch = "x86_64") => {
            let dir = PathBuf::from("/var/lib/infra-pilot");
            let creds =
                PathBuf::from(std::env::var_os("CREDENTIALS_DIRECTORY").ok_or_else(invalid)?);
            let seed = decode::<32>(fs::read_to_string(creds.join("device"))?.trim())
                .ok_or_else(invalid)?;
            let key = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| invalid())?;
            let public = decode::<32>(fs::read_to_string("/etc/infra-pilot/release.pub")?.trim())
                .ok_or_else(invalid)?;
            Pilot::open(dir, BOOT.into(), public)?.tick(&key)
        }
        _ => Err(invalid()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;
    struct Fixture {
        p: Pilot,
        signer: Ed25519KeyPair,
        good: Vec<u8>,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.p.dir);
        }
    }
    impl Fixture {
        fn new() -> Self {
            let signer = Ed25519KeyPair::from_pkcs8(
                Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                    .unwrap()
                    .as_ref(),
            )
            .unwrap();
            let key = signer.public_key().as_ref().try_into().unwrap();
            let dir = std::env::temp_dir()
                .join(format!("infra-test-{}", hex(signer.public_key().as_ref())));
            fs::create_dir(&dir).unwrap();
            let boot = dir.join("bootstrap");
            let good=br#"#!/bin/sh
[ "$1" = sample ] && [ "$2" = thinkpad-e480 ] || exit 1
echo "{\"schema\":1,\"node\":\"thinkpad-e480\",\"observed\":$(/bin/date +%s),\"cpu_bp\":150,\"memory_bytes\":[10,5],\"root_bytes\":[10,8],\"network_bps\":null,\"uptime_s\":120}"
"#.to_vec();
            atomic(&dir, "bootstrap", &good, 0o700).unwrap();
            Self {
                p: Pilot::open(dir, boot, key).unwrap(),
                signer,
                good,
            }
        }
        fn signed(&self, node: &str, n: u32, until: u64, b: &[u8]) -> String {
            let body = format!("infra-v1 {node} {n} {until} {}", hash(b));
            format!("{body} {}", hex(self.signer.sign(body.as_bytes()).as_ref()))
        }
        fn install(&mut self, n: u32) {
            let m = self.signed(NODE, n, now() + 500, &self.good);
            self.p.update(&m, |_| Some(self.good.clone())).unwrap();
            assert_eq!(self.p.num("active"), u64::from(n));
        }
    }
    #[test]
    fn sample_post_diagnostics_do_not_enter_state_or_legacy_audit_rows() {
        let mut nonce = [0; 16];
        SystemRandom::new().fill(&mut nonce).unwrap();
        let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        fs::create_dir_all(&local).unwrap();
        let dir = local.join(format!("test-sample-report-{}", hex(&nonce)));
        fs::create_dir(&dir).unwrap();
        let mut p = Pilot::open(dir.clone(), dir.join("unused"), [0; 32]).unwrap();
        let mut log = Vec::new();
        let start = Instant::now();
        p.report_sample(Err(delivery::Failure::Dns), start, &mut log)
            .unwrap();
        p.report_sample(Err(delivery::Failure::Tls), start, &mut log)
            .unwrap();
        p.report_sample(Ok(()), start, &mut log).unwrap();
        assert_eq!(log, b"sample_post reason=dns\n");
        let saved = fs::read(dir.join("state.json")).unwrap();
        let state: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(state, p.state);
        let rows = state["outbox"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for (row, code) in rows.iter().zip(["delivery", "accepted"]) {
            assert_eq!(row.as_object().unwrap().len(), 8);
            assert_eq!(row["node"], NODE);
            assert_eq!(row["action"], "sample");
            assert_eq!(row["code"], code);
            assert_eq!(row["version"], 0);
            assert_eq!(row["target"], 0);
            assert!(decode::<16>(row["trace"].as_str().unwrap()).is_some());
            assert!(row["observed"].is_u64());
            assert!(row["elapsed_ms"].is_u64());
        }
        assert_eq!(state.as_object().unwrap().len(), 8);
        assert_eq!(state["delivered"].as_bool(), Some(true));
        assert!(state["reported"].is_u64());
        fs::remove_file(dir.join("state.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn probe_accepts_schema_one_and_two_only_when_well_formed() {
        let t = now();
        let v1 = json!({"schema":1,"node":NODE,"observed":t,"cpu_bp":150,"memory_bytes":[10,5],
            "root_bytes":[10,8],"network_bps":null,"uptime_s":120});
        assert!(valid_sample(&v1, t));
        let mut v2 = v1.clone();
        let extra = json!({"schema":2,"load_x100":[352,287,240],"swap_bytes":[1,2],
            "psi_bp":{"cpu":[1,2,3],"memory":[1,2,3,0,0,0],"io":null},"temp_dc":646,
            "mem_pressure":null,"thermal":null,"cpu_limit_pct":null});
        v2.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(valid_sample(&v2, t));
        let mut nulls = v2.clone();
        for k in ["load_x100", "swap_bytes", "psi_bp", "temp_dc"] {
            nulls[k] = Value::Null;
        }
        assert!(valid_sample(&nulls, t));
        for (k, bad) in [
            ("schema", json!(3)),
            ("swap_bytes", json!([3, 2])),
            ("load_x100", json!([1, 2])),
            ("psi_bp", json!({"cpu":[10001,0,0],"memory":null,"io":null})),
            ("psi_bp", json!({"cpu":null,"memory":[1,2,3],"io":null})),
            ("temp_dc", json!(2000)),
            ("thermal", json!("hot")),
            ("cpu_limit_pct", json!(101)),
        ] {
            let mut x = v2.clone();
            x[k] = bad;
            assert!(!valid_sample(&x, t), "{k}");
        }
        let mut v1_extra = v1.clone();
        v1_extra["temp_dc"] = json!(1);
        assert!(!valid_sample(&v1_extra, t));
        let mut v2_missing = v2.clone();
        v2_missing.as_object_mut().unwrap().remove("thermal");
        assert!(!valid_sample(&v2_missing, t));
    }
    #[test]
    fn bad_signature_target_expiry_and_forged_payload() {
        let mut f = Fixture::new();
        let msg = f.signed(NODE, 1, now() + 500, &f.good);
        for m in [
            msg.replace("infra-v1", "infra-v0"),
            f.signed("vps", 1, now() + 5, &f.good),
            f.signed(NODE, 1, now() - 1, &f.good),
            f.signed(NODE, 1, now() + 31 * 86400, &f.good),
        ] {
            f.p.update(&m, |_| panic!("must reject before download"))
                .unwrap();
        }
        f.p.update(&msg, |_| None).unwrap();
        f.p.update(&msg, |_| Some(b"changed".to_vec())).unwrap();
        assert!(!f.p.dir.join("1.bin").exists());
        assert_eq!(f.p.num("high"), 0);
        assert_eq!(f.p.state["outbox"][5]["code"], "digest");
    }
    #[test]
    fn probe_reports_failure_without_echoing_child_output() {
        let f = Fixture::new();
        let path = f.p.dir.join("candidate");
        for (script, expected) in [
            ("echo private-output", ProbeError::InvalidJson),
            ("echo '{}'", ProbeError::InvalidSample),
            ("printf '%1025s' x", ProbeError::Oversize),
        ] {
            atomic(
                &f.p.dir,
                "candidate",
                format!("#!/bin/sh\n{script}\n").as_bytes(),
                0o700,
            )
            .unwrap();
            assert_eq!(sample(&path), Err(expected));
        }
        atomic(&f.p.dir, "candidate", b"#!/bin/sh\nexit 9\n", 0o700).unwrap();
        assert_eq!(sample(&path), Err(ProbeError::Exit(9)));
    }
    #[test]
    fn install_restart_and_rollback_do_not_execute_state_paths() {
        use std::os::unix::fs::PermissionsExt;

        let mut f = Fixture::new();
        // Simulate a noexec state mount even on CI hosts that allow exec.
        let guard = b"#!/bin/sh\ncase \"$0\" in *.bin) exit 126;; esac\n";
        f.good = [guard.as_slice(), &f.good].concat();
        f.install(1);
        let first = f.p.dir.join("1.bin");
        assert_eq!(sample(&first), Err(ProbeError::Exit(126)));
        fs::set_permissions(&first, fs::Permissions::from_mode(0o600)).unwrap();
        f.p = Pilot::open(f.p.dir.clone(), f.p.boot.clone(), f.p.key).unwrap();
        f.p.recover().unwrap();
        assert!(f.p.healthy().unwrap().is_some());
        assert_eq!(f.p.num("active"), 1);
        f.install(2);
        fs::write(f.p.dir.join("2.manifest"), b"invalid").unwrap();
        assert!(f.p.healthy().unwrap().is_some());
        assert_eq!(f.p.num("active"), 1);
        assert_eq!(f.p.num("high"), 2);
        assert_eq!(
            fs::metadata(first).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    #[test]
    fn staging_cleans_up_on_success_and_failure_and_fails_closed() {
        let f = Fixture::new();
        let tmp = f.p.dir.join("scratch");
        assert_eq!(
            sample_verified(&f.good, &tmp),
            Err(ProbeError::Staging(io::ErrorKind::NotFound))
        );
        fs::create_dir(&tmp).unwrap();
        assert!(sample_verified(&f.good, &tmp).is_ok());
        assert_eq!(
            sample_verified(b"#!/bin/sh\nexit 9\n", &tmp),
            Err(ProbeError::Exit(9))
        );
        assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
    }
    #[test]
    fn failed_probe_quarantines_and_runtime_failure_rolls_back() {
        let mut f = Fixture::new();
        f.install(1);
        let bad = b"#!/bin/sh\nexit 9\n";
        let m = f.signed(NODE, 2, now() + 500, bad);
        f.p.update(&m, |_| Some(bad.to_vec())).unwrap();
        assert_eq!(f.p.num("active"), 1);
        assert_eq!(f.p.state["outbox"][1]["code"], "unhealthy");
        f.p = Pilot::open(f.p.dir.clone(), f.p.boot.clone(), f.p.key).unwrap();
        f.p.recover().unwrap();
        assert!(!f.p.dir.join("2.bin").exists());
        assert_eq!(f.p.num("high"), 2);
        f.p.update(&m, |_| panic!()).unwrap();
        f.install(3);
        fs::write(f.p.dir.join("3.bin"), b"corrupt").unwrap();
        assert!(f.p.healthy().unwrap().is_some());
        assert_eq!(f.p.num("active"), 1);
        assert_eq!(f.p.num("high"), 3);
        assert_eq!(f.p.state["outbox"][3]["code"], "recovered");
        f.p.recover().unwrap();
        assert!(!f.p.dir.join("3.bin").exists());
        assert!(f.p.probe(1).is_some());
    }
    #[test]
    fn restart_after_interrupted_activation() {
        let mut f = Fixture::new();
        f.install(1);
        f.p.state["pending"] = json!(4);
        f.p.state["high"] = json!(4);
        f.p.save().unwrap();
        let mut p = Pilot::open(f.p.dir.clone(), f.p.boot.clone(), f.p.key).unwrap();
        p.recover().unwrap();
        assert_eq!(p.num("pending"), 0);
        assert_eq!(p.state["outbox"][1]["code"], "interrupted");
        let old = f.signed(NODE, 3, now() + 500, &f.good);
        p.update(&old, |_| panic!()).unwrap();
        assert_eq!(p.num("active"), 1);
        assert!(p.healthy().unwrap().is_some());
    }
}
