//! Native side of `infra release`: Cloudflare API and HTTP probes through the
//! OS curl (no shell), the reproducible build script, git pinning and local
//! evidence files under `.local/release/` (gitignored, mode 0600).
//!
//! Credential handling: the token comes from `CLOUDFLARE_API_TOKEN` (CI) or
//! from the operator's existing wrangler login (`wrangler auth token --json`).
//! It is kept in memory, written only to curl's stdin as a config line (never
//! argv or environment of a child), never logged, and never part of an error.
use crate::release::{self, Api, Artifact, Binding, Check, Probe, Reply, Target, VersionInfo};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const API: &str = "https://api.cloudflare.com/client/v4";
const MAX_BODY: u64 = 16 * 1024 * 1024;
const MAX_PROBE_BODY: u64 = 64 * 1024;

/// Bearer token; deliberately no Debug/Display/Clone.
pub struct Token(String);

impl Token {
    fn new(raw: &str) -> Result<Self, String> {
        let t = raw.trim();
        if t.len() < 20
            || t.len() > 4096
            || !t
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~+/=".contains(&b))
        {
            return Err("credential has an unexpected shape".into());
        }
        Ok(Self(t.to_string()))
    }

    /// CI token from the environment, else the operator's wrangler OAuth login.
    pub fn discover() -> Result<Self, String> {
        if let Ok(t) = std::env::var("CLOUDFLARE_API_TOKEN")
            && !t.is_empty()
        {
            return Self::new(&t);
        }
        let (program, prefix): (String, Vec<&str>) = match std::env::var("INFRA_WRANGLER") {
            Ok(p) if !p.is_empty() => (p, vec![]),
            _ => ("npx".into(), vec!["--no-install", "wrangler"]),
        };
        let out = Command::new(program)
            .args(prefix)
            .args(["auth", "token", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "cannot run wrangler to obtain the login token".to_string())?;
        if !out.status.success() {
            return Err("wrangler is not logged in (run `wrangler login` as the owner)".into());
        }
        let v: Value = serde_json::from_slice(&out.stdout)
            .map_err(|_| "unexpected wrangler token output".to_string())?;
        Self::new(
            v["token"]
                .as_str()
                .ok_or("unexpected wrangler token output")?,
        )
    }
}

pub struct CloudflareApi {
    token: Token,
    account: String,
    work: PathBuf,
    seq: u32,
    publication_attempted: bool,
    probe_worker: Option<String>,
    last_deploy_request: Option<String>,
}

struct Raw {
    status: u16,
    body: Vec<u8>,
}

impl CloudflareApi {
    pub fn new(token: Token, account: &str, work: &Path) -> Result<Self, String> {
        if account.len() != 32 || !account.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("account id must be 32 hex characters".into());
        }
        Ok(Self {
            token,
            account: account.into(),
            work: work.into(),
            seq: 0,
            publication_attempted: false,
            probe_worker: None,
            last_deploy_request: None,
        })
    }

    fn tmp(&mut self, ext: &str) -> PathBuf {
        self.seq += 1;
        self.work.join(format!("api-{}.{}", self.seq, ext))
    }

    /// One HTTPS call. `extra` are fixed, tool-built curl arguments.
    fn call(&mut self, method: &str, path: &str, extra: &[String]) -> Result<Raw, String> {
        let out = self.tmp("body");
        let mut child = Command::new("/usr/bin/curl")
            .env_clear()
            .args([
                "--disable",
                "-sS",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--max-time",
                "120",
            ])
            .args(["-K", "-", "-X", method, "-o"])
            .arg(&out)
            .args(["-w", "%{http_code}"])
            .args(extra)
            .arg(format!("{API}/accounts/{}{path}", self.account))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "cannot run curl".to_string())?;
        {
            let mut stdin = child.stdin.take().ok_or("curl stdin unavailable")?;
            let line = format!("header = \"Authorization: Bearer {}\"\n", self.token.0);
            stdin
                .write_all(line.as_bytes())
                .map_err(|_| "cannot pass credential to curl".to_string())?;
        }
        let output = child
            .wait_with_output()
            .map_err(|_| "curl failed".to_string())?;
        let meta = String::from_utf8_lossy(&output.stdout).to_string();
        let body = read_capped(&out, MAX_BODY);
        let _ = std::fs::remove_file(&out);
        if !output.status.success() {
            return Err(format!(
                "network error calling Cloudflare {method} (curl exit {:?})",
                output.status.code()
            ));
        }
        let status = meta
            .trim()
            .parse()
            .map_err(|_| "unexpected curl output".to_string())?;
        Ok(Raw {
            status,
            body: body?,
        })
    }

    /// JSON envelope call; maps failures to fixed messages with status only.
    fn json(
        &mut self,
        method: &str,
        path: &str,
        extra: &[String],
        what: &str,
    ) -> Result<Value, String> {
        let raw = self.call(method, path, extra)?;
        let v: Value = serde_json::from_slice(&raw.body).unwrap_or(Value::Null);
        if raw.status / 100 != 2 || v["success"] != true {
            let codes: Vec<i64> = v["errors"]
                .as_array()
                .map(|e| {
                    e.iter()
                        .filter_map(|x| x["code"].as_i64())
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            return Err(format!(
                "Cloudflare {what} failed: HTTP {} codes {codes:?}",
                raw.status
            ));
        }
        Ok(v["result"].clone())
    }

    fn json_body(&mut self, value: &Value) -> Result<Vec<String>, String> {
        let p = self.tmp("json");
        write_private(&p, value.to_string().as_bytes())?;
        Ok(vec![
            "-H".into(),
            "content-type: application/json".into(),
            "--data-binary".into(),
            format!("@{}", p.display()),
        ])
    }

    fn multipart(&mut self, metadata: &Value, modules: &[Artifact]) -> Result<Vec<String>, String> {
        let meta = self.tmp("json");
        write_private(&meta, metadata.to_string().as_bytes())?;
        let mut args = vec![
            "-F".into(),
            format!("metadata=@{};type=application/json", meta.display()),
        ];
        for m in modules {
            let p = self.work.join(format!("upload-{}", m.name));
            write_private(&p, &m.bytes)?;
            let path = p.display().to_string();
            if path.contains([';', ',', '"']) {
                return Err("unsafe upload path".into());
            }
            args.push("-F".into());
            args.push(format!(
                "{}=@{path};type={};filename={}",
                m.name, m.content_type, m.name
            ));
        }
        Ok(args)
    }
}

fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    match std::fs::File::open(path) {
        Ok(f) => {
            f.take(cap + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "cannot read response".to_string())?;
        }
        Err(_) => return Ok(bytes),
    }
    if bytes.len() as u64 > cap {
        return Err("response too large".into());
    }
    Ok(bytes)
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| format!("cannot write {}", path.display()))?;
    f.write_all(bytes)
        .map_err(|_| format!("cannot write {}", path.display()))
}

fn script_path(script: &str) -> Result<String, String> {
    if script.is_empty()
        || !script
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("invalid script name".into());
    }
    Ok(format!("/workers/scripts/{script}"))
}

fn version_id(id: &str) -> Result<&str, String> {
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
    {
        return Err("invalid version id".into());
    }
    Ok(id)
}

/// Decode `modules[].{name, content_base64}` from a version read.
pub fn version_modules(result: &Value) -> Result<Vec<(String, Vec<u8>)>, String> {
    use base64::Engine;
    let modules = result["modules"]
        .as_array()
        .ok_or("version has no modules")?;
    if modules.is_empty() || modules.len() > 32 {
        return Err("unexpected module count".into());
    }
    modules
        .iter()
        .map(|m| {
            let name = m["name"].as_str().ok_or("module without name")?;
            let b64 = m["content_base64"]
                .as_str()
                .ok_or("module without content")?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|_| "module content is not base64".to_string())?;
            Ok((name.to_string(), bytes))
        })
        .collect()
}

fn bindings_of(v: &Value) -> Result<Vec<Binding>, String> {
    let entries = v.as_array().ok_or("missing or invalid binding list")?;
    let mut rows = Vec::new();
    for entry in entries {
        // Provider descriptors may contain other fields. Project only the
        // two required strings; never serialize a full entry in an error.
        let name = entry["name"].as_str().ok_or("invalid binding name")?;
        let kind = entry["type"].as_str().ok_or("invalid binding type")?;
        rows.push(Binding {
            name: name.into(),
            kind: kind.into(),
        });
    }
    release::checked_bindings(rows)
}

// Fixed UTC calendar seconds and nanoseconds compare chronologically even
// when two API rows use different fractional precision or no fraction at all.
fn utc_key(raw: &str) -> Option<(&str, u32)> {
    let time = raw.strip_suffix('Z')?;
    let (second, fraction) = match time.split_once('.') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (time, ""),
    };
    if second.len() != 19
        || !second.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            _ => b.is_ascii_digit(),
        })
        || fraction.len() > 9
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let nanos = fraction
        .bytes()
        .fold(0, |n, b| n * 10 + u32::from(b - b'0'));
    Some((second, nanos * 10u32.pow(9 - fraction.len() as u32)))
}

// Read version and deployment generation from the same response. Accept only
// the single 100% deployment used by this tool; never round traffic.
fn deployment_head(r: &Value) -> Result<release::Deployment, String> {
    let deployments = r["deployments"]
        .as_array()
        .ok_or("deployment list malformed")?;
    let mut latest = None;
    let mut stamps = std::collections::BTreeSet::new();
    for d in deployments {
        let ts = d["created_on"]
            .as_str()
            .and_then(utc_key)
            .ok_or("missing or invalid deployment timestamp")?;
        if !stamps.insert(ts) {
            return Err("ambiguous deployment timestamp".into());
        }
        if latest.is_none_or(|(last, _)| ts > last) {
            latest = Some((ts, d));
        }
    }
    let (_, d) = latest.ok_or("no deployment")?;
    let id = version_id(d["id"].as_str().ok_or("missing deployment id")?)?;
    let versions = d["versions"].as_array().ok_or("deployment malformed")?;
    let [v] = versions.as_slice() else {
        return Err("expected exactly one version at 100%".into());
    };
    if v["percentage"].as_f64() != Some(100.0) {
        return Err("expected exactly one version at 100%".into());
    }
    let vid = version_id(v["version_id"].as_str().ok_or("missing active version")?)?;
    Ok((id.into(), vec![(vid.into(), 100)]))
}

impl Api for CloudflareApi {
    /// Proves the credential can act on exactly this account's Workers without
    /// needing Account Settings permission (the account id is in the URL).
    fn account_matches(&mut self) -> Result<bool, String> {
        let r = self.json("GET", "/workers/subdomain", &[], "account Workers read")?;
        Ok(r["subdomain"].is_string())
    }

    fn script_exists(&mut self, script: &str) -> Result<bool, String> {
        let r = self.json("GET", "/workers/scripts", &[], "script list")?;
        let list = r.as_array().ok_or("script list malformed")?;
        Ok(list.iter().any(|s| s["id"].as_str() == Some(script)))
    }

    fn active(&mut self, script: &str) -> Result<release::Deployment, String> {
        let p = format!("{}/deployments", script_path(script)?);
        let r = self.json("GET", &p, &[], "deployment list")?;
        deployment_head(&r)
    }

    fn version(&mut self, script: &str, id: &str) -> Result<VersionInfo, String> {
        let p = format!("{}/versions/{}", script_path(script)?, version_id(id)?);
        let r = self.json("GET", &p, &[], "version read")?;
        let rt = &r["resources"]["script_runtime"];
        Ok(VersionInfo {
            id: r["id"].as_str().ok_or("version malformed")?.to_string(),
            number: r["number"].as_u64().unwrap_or_default(),
            bindings: bindings_of(&r["resources"]["bindings"])?,
            compatibility_date: rt["compatibility_date"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            compatibility_flags: rt["compatibility_flags"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|f| f.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            usage_model: rt["usage_model"].as_str().map(String::from),
        })
    }

    /// Per-version module bytes. Do NOT use `scripts/{name}/content/v2?version=`:
    /// observed 2026-12-19 on staging, it ignores `version` and returns the most
    /// recently uploaded version, which made a rollback look like a digest drift.
    fn content(&mut self, script: &str, id: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
        script_path(script)?;
        let p = format!(
            "/workers/workers/{script}/versions/{}?include=modules",
            version_id(id)?
        );
        let r = self.json("GET", &p, &[], "version modules read")?;
        if r["id"].as_str() != Some(id) {
            return Err("version modules read returned another version".into());
        }
        version_modules(&r)
    }

    fn workers_dev(&mut self, script: &str) -> Result<(bool, bool), String> {
        let p = format!("{}/subdomain", script_path(script)?);
        let r = self.json("GET", &p, &[], "workers.dev status")?;
        Ok((
            r["enabled"].as_bool().ok_or("missing workers.dev status")?,
            r["previews_enabled"]
                .as_bool()
                .ok_or("missing previews status")?,
        ))
    }

    fn set_workers_dev(&mut self, script: &str, enabled: bool) -> Result<(), String> {
        let p = format!("{}/subdomain", script_path(script)?);
        let body = self.json_body(&json!({"enabled": enabled, "previews_enabled": false}))?;
        if enabled {
            self.probe_worker = Some(script.into());
        }
        self.json("POST", &p, &body, "workers.dev update")
            .map(|_| ())
    }

    fn workers_dev_base(&mut self, script: &str) -> Result<String, String> {
        let r = self.json("GET", "/workers/subdomain", &[], "account subdomain")?;
        let sub = r["subdomain"].as_str().ok_or("account subdomain missing")?;
        if sub.is_empty() || !sub.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("account subdomain malformed".into());
        }
        Ok(format!("https://{script}.{sub}.workers.dev"))
    }

    fn upload_version(
        &mut self,
        script: &str,
        metadata: &Value,
        modules: &[Artifact],
    ) -> Result<String, String> {
        let p = format!("{}/versions", script_path(script)?);
        let form = self.multipart(metadata, modules)?;
        self.publication_attempted = true;
        let r = self.json("POST", &p, &form, "version upload")?;
        Ok(version_id(r["id"].as_str().ok_or("upload result malformed")?)?.to_string())
    }

    fn create_script(
        &mut self,
        script: &str,
        metadata: &Value,
        modules: &[Artifact],
    ) -> Result<(), String> {
        let p = script_path(script)?;
        let form = self.multipart(metadata, modules)?;
        self.publication_attempted = true;
        self.json("PUT", &p, &form, "script create").map(|_| ())
    }

    fn deploy(&mut self, script: &str, version: &str, message: &str) -> Result<String, String> {
        let p = format!("{}/deployments", script_path(script)?);
        let body = self.json_body(&json!({
            "strategy": "percentage",
            "versions": [{"version_id": version_id(version)?, "percentage": 100}],
            "annotations": {"workers/message": message},
        }))?;
        self.publication_attempted = true;
        self.last_deploy_request = Some(version.into());
        let r = self.json("POST", &p, &body, "deployment")?;
        Ok(version_id(r["id"].as_str().ok_or("missing deployment confirmation")?)?.into())
    }
}

/// Unauthenticated HTTPS probes; never follows redirects, never sends credentials.
pub struct CurlProbe {
    work: PathBuf,
    seq: u32,
}

impl CurlProbe {
    pub fn new(work: &Path) -> Self {
        Self {
            work: work.into(),
            seq: 0,
        }
    }
}

fn header_value(headers: &str, name: &str) -> Option<String> {
    // Last response block only (curl -D writes one block per response).
    let block = headers
        .trim_end()
        .rsplit("\r\n\r\n")
        .next()
        .unwrap_or_default();
    block.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| v.trim().to_string())
    })
}

impl Probe for CurlProbe {
    fn send(&mut self, base: &str, check: &Check) -> Result<Reply, String> {
        self.seq += 1;
        let body_file = self.work.join(format!("probe-{}.body", self.seq));
        let head_file = self.work.join(format!("probe-{}.head", self.seq));
        let mut cmd = Command::new("/usr/bin/curl");
        cmd.env_clear()
            .args([
                "--disable",
                "-sS",
                "--proto",
                "=https",
                "--max-time",
                "20",
                "-X",
                &check.method,
            ])
            .args(["-H", "user-agent: infra-release-postcheck/1"])
            .arg("-o")
            .arg(&body_file)
            .arg("-D")
            .arg(&head_file)
            .args(["-w", "%{http_code}"]);
        for (k, v) in &check.headers {
            cmd.args(["-H", &format!("{k}: {v}")]);
        }
        if let Some(b) = &check.body {
            let p = self.work.join(format!("probe-{}.req", self.seq));
            write_private(&p, b.as_bytes())?;
            cmd.arg("--data-binary").arg(format!("@{}", p.display()));
        }
        let out = cmd
            .arg(format!("{base}{}", check.path))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "cannot run curl".to_string())?;
        let body = read_capped(&body_file, MAX_PROBE_BODY).unwrap_or_default();
        let head =
            String::from_utf8_lossy(&read_capped(&head_file, MAX_PROBE_BODY).unwrap_or_default())
                .to_string();
        let _ = std::fs::remove_file(&body_file);
        let _ = std::fs::remove_file(&head_file);
        if !out.status.success() {
            return Err(format!(
                "{}: network error (curl exit {:?})",
                check.name,
                out.status.code()
            ));
        }
        Ok(Reply {
            status: String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .unwrap_or(0),
            location: header_value(&head, "location"),
            cache_control: header_value(&head, "cache-control"),
            body,
        })
    }

    fn sleep(&mut self, seconds: u64) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "cannot run git".to_string())?;
    if !out.status.success() {
        return Err("git command failed".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// HEAD must be the pinned commit and the tree must be clean.
fn pin(root: &Path, commit: &str) -> Result<(), String> {
    if git(root, &["rev-parse", "HEAD"])? != commit {
        return Err("HEAD is not the pinned commit; check out the exact commit first".into());
    }
    if !git(root, &["status", "--porcelain", "--untracked-files=all"])?.is_empty() {
        return Err("working tree is not clean".into());
    }
    Ok(())
}

/// Run the reproducible build and read the target's modules.
fn build(root: &Path, target: &Target, work: &Path) -> Result<Vec<Artifact>, String> {
    let log =
        std::fs::File::create(work.join("build.log")).map_err(|_| "cannot create build log")?;
    let status = Command::new("bash")
        .current_dir(root)
        .args(["scripts/release_build.sh", &target.build])
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|_| "cannot create build log")?)
        .stderr(log)
        .status()
        .map_err(|_| "cannot run the build script".to_string())?;
    if !status.success() {
        return Err(format!("build failed (see {}/build.log)", work.display()));
    }
    target
        .modules
        .iter()
        .map(|m| {
            let bytes = read_capped(&root.join(&m.source), 10 * 1024 * 1024)?;
            Ok(Artifact {
                name: m.name.clone(),
                content_type: m.content_type.clone(),
                bytes,
            })
        })
        .collect()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn journal(root: &Path) -> PathBuf {
    root.join(".local/release")
}

fn directory(path: &Path) -> Result<(), String> {
    if !path.exists() {
        match std::fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("cannot create private release directory".into()),
        }
    }
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err("release directory is not an ordinary directory".into());
    }
    Ok(())
}

fn save(root: &Path, target: &str, command: &str, doc: &Value) -> Result<PathBuf, String> {
    save_at(root, target, command, doc, now())
}

fn save_at(
    root: &Path,
    target: &str,
    command: &str,
    doc: &Value,
    stamp: u64,
) -> Result<PathBuf, String> {
    let dir = journal(root).join(target);
    directory(&dir)?;
    let bytes = serde_json::to_vec_pretty(doc).map_err(|_| "cannot encode evidence")?;
    let digest = release::sha256_hex(&bytes);
    for slot in 0..4096 {
        let path = dir.join(format!("{stamp}-{command}-{slot}-{digest}.json"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(&bytes)
                    .and_then(|()| file.sync_all())
                    .map_err(|_| "cannot persist release record")?;
                std::fs::File::open(&dir)
                    .and_then(|f| f.sync_all())
                    .map_err(|_| "cannot persist release directory")?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("cannot create private release record".into()),
        }
    }
    Err("release record slots exhausted; no overwrite".into())
}

// Do not open arbitrary files from argv. Only mode-private records directly
// below a reviewed target in this checkout can be used by a new command.
fn load(root: &Path, path: &str, targets: &[Target]) -> Result<Value, String> {
    let path = root.join(path);
    let rel = path
        .strip_prefix(journal(root))
        .map_err(|_| "record outside journal")?;
    let mut parts = rel.iter();
    let name = parts
        .next()
        .and_then(|v| v.to_str())
        .ok_or("invalid target")?;
    let file = parts
        .next()
        .and_then(|v| v.to_str())
        .ok_or("invalid record")?;
    if parts.next().is_some() || !targets.iter().any(|t| t.name == name) {
        return Err("unexpected release record location".into());
    }
    let hash = file
        .strip_suffix(".json")
        .and_then(|s| s.rsplit('-').next());
    let hash = hash
        .filter(|s| s.len() == 64)
        .ok_or("unbound historical record")?;
    let dir = journal(root).join(name);
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Err("invalid release record directory".into());
    }
    let meta = std::fs::symlink_metadata(&path).map_err(|_| "release record missing")?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err("release record must be a private regular file".into());
    }
    let bytes = read_capped(&path, 4 * 1024 * 1024)?;
    if release::sha256_hex(&bytes) != hash {
        return Err("incomplete or changed release record".into());
    }
    let doc: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid release record")?;
    if doc["target"] != name {
        return Err("record belongs to a different target".into());
    }
    Ok(doc)
}

struct Args {
    target: Option<String>,
    commit: Option<String>,
    plan: Option<String>,
    staging: Option<String>,
    evidence: Option<String>,
    drill: Option<String>,
    allow_production: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        target: None,
        commit: None,
        plan: None,
        staging: None,
        evidence: None,
        drill: None,
        allow_production: false,
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--target" => a.target = Some(val()?),
            "--commit" => a.commit = Some(val()?),
            "--plan" => a.plan = Some(val()?),
            "--staging-evidence" => a.staging = Some(val()?),
            "--evidence" => a.evidence = Some(val()?),
            "--drill" => a.drill = Some(val()?),
            "--allow-production" => a.allow_production = true,
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

pub const HELP: &str = "infra release plan --target NAME --commit SHA [--drill broken-candidate] [--staging-evidence FILE] [--allow-production]
infra release apply --plan FILE [--allow-production]
infra release verify --evidence FILE
infra release rollback --evidence FILE [--allow-production]
Env: INFRA_CF_ACCOUNT_ID (required), CLOUDFLARE_API_TOKEN (optional; else wrangler login),
INFRA_WRANGLER (optional wrangler path). Evidence: .local/release/ (gitignored). See runbooks/RELEASE.md.";

fn outcome(doc: &Value) -> &str {
    doc["outcome"]
        .as_str()
        .unwrap_or(if doc["ok"] == false { "failed" } else { "ok" })
}

fn exit_status(doc: &Value) -> u8 {
    match outcome(doc) {
        "ok" | "released" | "restored" => 0,
        "rolled_back" => 3,
        "rollback_failed"
        | "publication_unconfirmed"
        | "restore_failed"
        | "failed_no_rollback_target"
        | "released_window_open"
        | release::WINDOW_INCIDENT => 4,
        _ => 1,
    }
}

#[derive(Debug)]
struct Failure {
    code: u8,
    detail: String,
}

impl From<String> for Failure {
    fn from(detail: String) -> Self {
        Self { code: 1, detail }
    }
}

impl From<&str> for Failure {
    fn from(detail: &str) -> Self {
        detail.to_owned().into()
    }
}

struct Completion<'a> {
    target: &'a Target,
    command: &'a str,
    commit: Option<&'a str>,
    source: Option<&'a Value>,
    publication: bool,
    probe_worker: Option<&'a str>,
    last_deploy_request: Option<&'a str>,
}

impl Completion<'_> {
    fn finish(
        &self,
        result: Result<Value, String>,
        persist: impl FnOnce(&Value) -> Result<PathBuf, String>,
    ) -> Result<(PathBuf, Value), Failure> {
        let source = self.source.unwrap_or(&Value::Null);
        let commit = self.commit.or_else(|| source["commit"].as_str());
        let doc = match result {
            Ok(doc) => doc,
            Err(e) if e == release::CLOSE_UNCONFIRMED || self.publication => {
                let status = if e == release::CLOSE_UNCONFIRMED {
                    release::WINDOW_INCIDENT
                } else {
                    "publication_unconfirmed"
                };
                // Never an actionable plan or recovery receipt. A plan may
                // have opened staging before producing any source document.
                json!({"schema":"infra-release-incident-v1","command":self.command,
                    "target":self.target.name,"scope":release::scope(self.target),
                    "window_worker":self.probe_worker,"commit":commit,
                    "source_sha256":source["record_sha256"],"previous":source["previous"]["version_id"],
                    "previous_deployment":source["previous"]["deployment"],
                    "last_deploy_request":self.last_deploy_request,
                    "outcome":status,"ok":false,
                    "failure":if e == release::CLOSE_UNCONFIRMED { release::CLOSE_UNCONFIRMED }
                        else { "publication or subsequent verification unconfirmed" }})
            }
            Err(e) => return Err(e.into()),
        };
        let path = match persist(&doc) {
            Ok(path) => path,
            Err(_) if self.publication || exit_status(&doc) == 4 => {
                // No raw IO error, token, URLs, bindings, HTTP body, full
                // evidence or fabricated version. Do not repeat publication.
                let id = |v: Option<&str>| {
                    v.and_then(|s| version_id(s).ok())
                        .unwrap_or("unknown")
                        .to_owned()
                };
                let candidate = id(doc["candidate"].as_str().or(source["candidate"].as_str()));
                let previous = id(doc["previous"]["version_id"]
                    .as_str()
                    .or(source["previous"]["version_id"].as_str()));
                let prior_head = id(doc["previous"]["deployment"]
                    .as_str()
                    .or(source["previous"]["deployment"].as_str()));
                let last = id(self.last_deploy_request);
                let commit = commit
                    .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .unwrap_or("unknown");
                let window = if outcome(&doc) == release::WINDOW_INCIDENT {
                    self.probe_worker.unwrap_or("unknown")
                } else {
                    "not-reported"
                };
                return Err(Failure {
                    code: 4,
                    detail: format!(
                        "evidence NOT saved durably; stop, inspect live state, do not republish; \
                         {} {} worker={} commit={commit} window={window} candidate={candidate} \
                         previous={previous} previous_deployment={prior_head} last_deploy_request={last}",
                        self.command, self.target.name, self.target.script
                    ),
                });
            }
            Err(e) => return Err(e.into()),
        };
        Ok((path, doc))
    }
}

/// Entry point for `infra release ...`: unconfirmed closure, publication or
/// journal durability after a possible change requires human intervention.
pub fn main(root: &Path, args: &[String]) -> ExitCode {
    match run(root, args) {
        Ok((path, doc)) => {
            println!(
                "{} {}: evidence {}",
                doc["command"].as_str().unwrap_or("plan"),
                outcome(&doc),
                path.display()
            );
            ExitCode::from(exit_status(&doc))
        }
        Err(e) => {
            let label = if e.code == 4 { "INCIDENT" } else { "refused" };
            eprintln!("infra release {label}: {}", e.detail);
            ExitCode::from(e.code)
        }
    }
}

fn run(root: &Path, args: &[String]) -> Result<(PathBuf, Value), Failure> {
    run_with_token(root, args, Token::discover)
}

fn run_with_token(
    root: &Path,
    args: &[String],
    discover: impl FnOnce() -> Result<Token, String>,
) -> Result<(PathBuf, Value), Failure> {
    let (cmd, rest) = args.split_first().ok_or(HELP)?;
    let a = parse_args(rest)?;
    const MANIFEST: &[u8] = include_bytes!("../../../deploy/release/targets.json");
    if read_capped(&root.join("deploy/release/targets.json"), 1 << 20)? != MANIFEST {
        return Err("checkout release targets differ from this binary".into());
    }
    let targets = release::parse_targets(MANIFEST)?;
    directory(&root.join(".local"))?;
    directory(&journal(root))?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(journal(root).join("publisher.lock"))
        .map_err(|_| "cannot open local publisher lock")?;
    lock.try_lock()
        .map_err(|_| "another release command is active")?;
    if (cmd != "apply" && a.plan.is_some())
        || (!matches!(cmd.as_str(), "verify" | "rollback") && a.evidence.is_some())
    {
        return Err("unexpected release input role".into());
    }
    let source_doc = match cmd.as_str() {
        "plan" => None,
        "apply" => Some(load(
            root,
            a.plan.as_deref().ok_or("--plan is required")?,
            &targets,
        )?),
        "verify" | "rollback" => Some(load(
            root,
            a.evidence.as_deref().ok_or("--evidence is required")?,
            &targets,
        )?),
        _ => return Err(HELP.into()),
    };
    let target_name = match &source_doc {
        Some(d) => d["target"]
            .as_str()
            .ok_or("document has no target")?
            .to_string(),
        None => a.target.clone().ok_or("--target is required")?,
    };
    if a.target.as_ref().is_some_and(|n| n != &target_name)
        || (cmd != "plan" && (a.commit.is_some() || a.drill.is_some() || a.staging.is_some()))
    {
        return Err("command scope conflicts with recorded input".into());
    }
    let target = targets
        .iter()
        .find(|t| t.name == target_name)
        .ok_or("unknown target")?;
    release::rollout_lane(cmd, target)?;
    let supplied = a
        .staging
        .as_deref()
        .map(|p| load(root, p, &targets))
        .transpose()?;
    let staged = supplied.as_ref().or_else(|| {
        source_doc
            .as_ref()
            .and_then(|p| p.get("staging"))
            .filter(|v| !v.is_null())
    });
    let staging = match (cmd.as_str(), target.kind, staged) {
        ("plan" | "apply", release::Kind::Production, proof) => {
            let (name, script) =
                release::staging_pair(target).ok_or("no approved staging target")?;
            let proof = proof
                .filter(|d| d["target"] == name)
                .ok_or("missing or mismatched staging apply evidence")?;
            let stage = targets
                .iter()
                .find(|t| t.name == name && t.script == script)
                .ok_or("no approved staging target")?;
            Some((stage, proof))
        }
        (_, _, None) => None,
        _ => return Err("unexpected staging evidence".into()),
    };
    let account =
        std::env::var("INFRA_CF_ACCOUNT_ID").map_err(|_| "INFRA_CF_ACCOUNT_ID is required")?;
    if !release::account_hash_ok(target, &account) {
        return Err("INFRA_CF_ACCOUNT_ID does not match the target".into());
    }
    if let Some(doc) = &source_doc {
        let schema = if cmd == "apply" {
            release::PLAN_SCHEMA
        } else {
            release::EVIDENCE_SCHEMA
        };
        release::validate_record(target, doc, schema)?;
        if !matches!(
            (cmd.as_str(), doc["command"].as_str()),
            ("apply", None) | ("verify" | "rollback", Some("apply")) | ("verify", Some("rollback"))
        ) {
            return Err("unexpected release record role".into());
        }
        pin(
            root,
            doc["commit"].as_str().ok_or("missing source revision")?,
        )?;
    }
    let work_root = journal(root).join("work");
    directory(&work_root)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "invalid work clock")?
        .as_nanos();
    let pid = std::process::id();
    let work = work_root.join(format!("{}-{stamp}-{pid}-{cmd}", target.name));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&work)
        .map_err(|_| "cannot reserve fresh work directory")?;
    let mut api = CloudflareApi::new(discover()?, &account, &work)?;
    let mut probe = CurlProbe::new(&work);
    let result = match cmd.as_str() {
        "plan" | "apply" => {
            let (commit, drill) = match &source_doc {
                Some(p) => (
                    p["commit"]
                        .as_str()
                        .ok_or("plan has no commit")?
                        .to_string(),
                    p["drill"].as_str().map(String::from),
                ),
                None => (
                    a.commit.clone().ok_or("--commit is required")?,
                    a.drill.clone(),
                ),
            };
            pin(root, &commit)?;
            let mut modules = build(root, target, &work)?;
            if drill.is_some() {
                release::apply_drill(target, &mut modules)?;
            }
            let inputs = release::Inputs {
                target,
                account_id: &account,
                commit: &commit,
                modules: &modules,
                drill: drill.as_deref(),
                allow_production: a.allow_production,
                staging,
            };
            match &source_doc {
                None => release::plan(&inputs, &mut api, &mut probe),
                Some(p) => release::apply(&inputs, p, &mut api, &mut probe),
            }
        }
        "verify" => release::verify(
            target,
            &account,
            source_doc.as_ref().ok_or("missing")?,
            &mut api,
            &mut probe,
        ),
        _ => release::rollback(
            target,
            &account,
            source_doc.as_ref().ok_or("missing")?,
            a.allow_production,
            &mut api,
            &mut probe,
        ),
    };
    Completion {
        target,
        command: cmd,
        commit: a.commit.as_deref(),
        source: source_doc.as_ref(),
        publication: api.publication_attempted,
        probe_worker: api.probe_worker.as_deref(),
        last_deploy_request: api.last_deploy_request.as_deref(),
    }
    .finish(result, |doc| save(root, &target.name, cmd, doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root(tag: &str) -> PathBuf {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let local = repo.join(".local");
        directory(&local).unwrap();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = local.join(format!("m5-{tag}-{stamp}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        directory(&root.join(".local")).unwrap();
        directory(&journal(&root)).unwrap();
        root
    }

    #[test]
    fn save_collision_does_not_replace_or_truncate_either_record() {
        let root = fixture_root("journal");
        let doc = json!({"target":"dashboard-staging","synthetic":true});
        let save = || save_at(&root, "dashboard-staging", "apply", &doc, 123).unwrap();
        let first = save();
        let before = std::fs::read(&first).unwrap();
        let second = save();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), before);
        assert_eq!(std::fs::read(&second).unwrap(), before);
        let mode = std::fs::metadata(&second).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let bytes = include_bytes!("../../../deploy/release/targets.json");
        let targets = release::parse_targets(bytes).unwrap();
        assert_eq!(load(&root, first.to_str().unwrap(), &targets).unwrap(), doc);
        let legacy = journal(&root).join("dashboard-staging/123-apply.json");
        assert!(load(&root, legacy.to_str().unwrap(), &targets).is_err());
        assert!(load(&root, "other/example", &targets).is_err());
    }

    const TARGETS: &[u8] = include_bytes!("../../../deploy/release/targets.json");
    const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn target(name: &str) -> Target {
        release::parse_targets(TARGETS)
            .unwrap()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap()
    }

    #[test]
    fn telemetry_missing_or_cross_lane_proof_refused_before_credentials_build_or_probes() {
        let root = fixture_root("telemetry");
        let dir = root.join("deploy/release");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("targets.json"), TARGETS).unwrap();
        let unrelated = json!({"target":"dashboard-staging","synthetic":true});
        let proof = save_at(&root, "dashboard-staging", "apply", &unrelated, 7).unwrap();
        let run = |args: Vec<String>| {
            let err = run_with_token(&root, &args, || panic!("unexpected token discovery"));
            assert_eq!(
                err.unwrap_err().detail,
                "missing or mismatched staging apply evidence"
            );
            assert!(!journal(&root).join("work").exists());
        };
        for with_proof in [false, true] {
            let mut args = vec![
                "plan".into(),
                "--target".into(),
                "telemetry".into(),
                "--commit".into(),
                PIN.into(),
                "--allow-production".into(),
            ];
            if with_proof {
                args.push("--staging-evidence".into());
                args.push(proof.to_str().unwrap().into());
            }
            run(args);
            let staged = with_proof.then_some(&unrelated);
            let input = json!({"target":"telemetry","staging":staged,"commit":PIN});
            let path = save_at(&root, "telemetry", "plan", &input, 7).unwrap();
            run(vec![
                "apply".into(),
                "--plan".into(),
                path.to_str().unwrap().into(),
                "--allow-production".into(),
            ]);
        }
        // This static prohibition is not imposed on target-bound recovery.
        for cmd in ["verify", "rollback"] {
            assert!(release::rollout_lane(cmd, &target("telemetry")).is_ok());
        }
    }

    #[test]
    fn cli_completion_persists_exit_four_for_nested_plan_window_without_source() {
        let t = target("dashboard");
        let c = Completion {
            target: &t,
            command: "plan",
            commit: Some(PIN),
            source: None,
            publication: false,
            probe_worker: Some("infra-dashboard-staging"),
            last_deploy_request: None,
        };
        let result = Err(release::CLOSE_UNCONFIRMED.into());
        let (_, doc) = c
            .finish(result, |doc| {
                assert_eq!(doc["schema"], "infra-release-incident-v1");
                assert!(doc["source_sha256"].is_null());
                assert_eq!(doc["target"], "dashboard");
                assert_eq!(doc["window_worker"], "infra-dashboard-staging");
                assert_eq!(doc["commit"], PIN);
                Ok("synthetic".into())
            })
            .unwrap();
        assert_eq!(exit_status(&doc), 4);
        assert_eq!(exit_status(&json!({"ok":false})), 1);
        let not_saved = c
            .finish(Err(release::CLOSE_UNCONFIRMED.into()), |_| Err("io".into()))
            .unwrap_err();
        assert_eq!(not_saved.code, 4);
        assert!(not_saved.detail.contains("evidence NOT saved durably"));
        assert!(not_saved.detail.contains("window=infra-dashboard-staging"));
    }

    #[test]
    fn journal_io_failure_after_possible_publication_is_an_unsaved_incident() {
        let t = target("dashboard");
        let prev = "a675f850-06e3-4e24-b21b-717cdd38506c";
        let next = "f675f850-06e3-4e24-b21b-717cdd38506c";
        let src = json!({"commit":PIN,"previous":{"version_id":prev}});
        let c = Completion {
            target: &t,
            command: "apply",
            commit: None,
            source: Some(&src),
            publication: true,
            probe_worker: None,
            last_deploy_request: Some(next),
        };
        let released = json!({"outcome":"released","candidate":next});
        for result in [Ok(released), Err("synthetic lost response".into())] {
            for phase in ["create", "write", "file sync", "directory sync"] {
                let err = c
                    .finish(result.clone(), |_| {
                        Err(std::io::Error::other(format!("private {phase}")).to_string())
                    })
                    .unwrap_err();
                assert_eq!(err.code, 4);
                for text in ["evidence NOT saved", "do not republish", PIN, prev, next] {
                    assert!(err.detail.contains(text));
                }
                assert!(!err.detail.contains("private"));
                assert!(!err.detail.contains("synthetic lost response"));
            }
        }
        let untouched = Completion {
            publication: false,
            ..c
        };
        let err = untouched
            .finish(Err("ordinary hold".into()), |_| panic!("unexpected save"))
            .unwrap_err();
        assert_eq!(err.code, 1);
    }

    #[test]
    fn deployment_confirmation_refuses_split_malformed_or_ambiguous_traffic() {
        let id = "f675f850-06e3-4e24-b21b-717cdd38506c";
        let row = json!({"created_on":"2026-12-19T03:04:00Z","id":id,
            "versions":[{"version_id":id,"percentage":100}]});
        let mut newer = row.clone();
        newer["created_on"] = json!("2026-12-19T03:04:00.001Z");
        let next = "a675f850-06e3-4e24-b21b-717cdd38506c";
        newer["id"] = json!(next);
        let head = deployment_head(&json!({"deployments":[row,newer]})).unwrap();
        assert_eq!(head.0, next);
        assert!(deployment_head(&json!({"deployments":[row,row]})).is_err());
        for bad in [json!(99.9), json!(100.5), json!(null)] {
            let mut altered = row.clone();
            altered["versions"][0]["percentage"] = bad;
            assert!(deployment_head(&json!({"deployments":[altered]})).is_err());
        }
    }

    #[test]
    fn binding_metadata_is_all_or_nothing_and_never_returns_provider_values() {
        let opaque = "private-synthetic-value";
        let a = json!({"name":"A","type":"secret_text","value":opaque});
        let b = json!({"name":"B","type":"d1","id":opaque});
        assert!(bindings_of(&json!([])).unwrap().is_empty());
        let good = bindings_of(&json!([b, a])).unwrap();
        let projected = json!([{"name":"B","type":"d1"},{"name":"A","type":"secret_text"}]);
        assert_eq!(serde_json::to_value(good).unwrap(), projected);
        for bad in [
            Value::Null,
            json!({}),
            json!([null]),
            json!([a,{"type":"d1","value":opaque}]),
            json!([a,{"name":"B","value":opaque}]),
            json!([{"name":5,"type":"d1"}]),
            json!([{"name":"B","type":""}]),
            json!([a, a]),
            json!([a,{"name":"A","type":"d1"}]),
        ] {
            assert!(!bindings_of(&bad).unwrap_err().contains(opaque));
        }
    }

    #[test]
    fn version_modules_decodes_each_module() {
        let r = json!({"id":"v","modules":[
            {"name":"worker.js","content_type":"application/javascript+module","content_base64":"ZXhwb3J0IGRlZmF1bHQge30="},
            {"name":"api.wasm","content_type":"application/wasm","content_base64":"AGFzbQ=="}]});
        let m = version_modules(&r).unwrap();
        assert_eq!(
            m[0],
            ("worker.js".to_string(), b"export default {}".to_vec())
        );
        assert_eq!(m[1], ("api.wasm".to_string(), b"\0asm".to_vec()));
        assert!(version_modules(&json!({"modules":[]})).is_err());
        assert!(version_modules(&json!({"modules":[{"name":"a","content_base64":"%%"}]})).is_err());
    }

    #[test]
    fn token_shape_is_checked_and_never_printable() {
        assert!(Token::new("short").is_err());
        assert!(Token::new("abc\"def\nheader = \"x\"0123456789").is_err());
        assert!(Token::new("abcdefghijklmnopqrstuvwxyz0123456789").is_ok());
    }

    #[test]
    fn last_header_block_wins() {
        let h = "HTTP/1.1 100 Continue\r\n\r\nHTTP/2 302\r\nLocation: https://a.example/x\r\nCache-Control: private, no-store\r\n\r\n";
        assert_eq!(
            header_value(h, "location").as_deref(),
            Some("https://a.example/x")
        );
        assert_eq!(
            header_value(h, "cache-control").as_deref(),
            Some("private, no-store")
        );
        assert_eq!(header_value(h, "set-cookie"), None);
    }

    #[test]
    fn ids_and_paths_are_validated_before_use() {
        assert!(version_id("f675f850-06e3-4e24-b21b-717cdd38506c").is_ok());
        assert!(version_id("../../x").is_err());
        assert!(script_path("infra-dashboard-staging").is_ok());
        assert!(script_path("a/b").is_err());
    }
}
