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
use std::os::unix::fs::OpenOptionsExt;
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
}

struct Raw {
    status: u16,
    content_type: String,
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
            .args(["-w", "%{http_code} %{content_type}"])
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
        let (code, ctype) = meta.split_once(' ').unwrap_or((meta.as_str(), ""));
        let status = code
            .parse()
            .map_err(|_| "unexpected curl output".to_string())?;
        Ok(Raw {
            status,
            content_type: ctype.to_string(),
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
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("invalid version id".into());
    }
    Ok(id)
}

/// Parse a `multipart/form-data` body into (part name, bytes).
pub fn parse_multipart(content_type: &str, body: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let boundary = content_type
        .split(';')
        .map(str::trim)
        .find_map(|p| p.strip_prefix("boundary="))
        .map(|b| b.trim_matches('"'))
        .filter(|b| !b.is_empty() && b.len() <= 200)
        .ok_or("content is not multipart")?;
    let delim = format!("--{boundary}");
    let find = |hay: &[u8], needle: &[u8], from: usize| {
        hay.get(from..)?
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|p| p + from)
    };
    let mut parts = vec![];
    let mut pos = find(body, delim.as_bytes(), 0).ok_or("multipart start missing")? + delim.len();
    loop {
        if body.get(pos..pos + 2) == Some(b"--") {
            return Ok(parts);
        }
        if body.get(pos..pos + 2) != Some(b"\r\n") {
            return Err("malformed multipart".into());
        }
        pos += 2;
        let head_end = find(body, b"\r\n\r\n", pos).ok_or("malformed multipart headers")?;
        let head = std::str::from_utf8(&body[pos..head_end]).map_err(|_| "malformed headers")?;
        let name = head
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("content-disposition:"))
            .and_then(|l| {
                l.split(';')
                    .map(str::trim)
                    .find_map(|p| p.strip_prefix("name="))
            })
            .map(|n| n.trim_matches('"').to_string())
            .ok_or("multipart part without name")?;
        let start = head_end + 4;
        let end =
            find(body, format!("\r\n{delim}").as_bytes(), start).ok_or("multipart end missing")?;
        parts.push((name, body[start..end].to_vec()));
        if parts.len() > 32 {
            return Err("too many parts".into());
        }
        pos = end + 2 + delim.len();
    }
}

fn bindings_of(v: &Value) -> Vec<Binding> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| {
                    Some(Binding {
                        name: b["name"].as_str()?.to_string(),
                        kind: b["type"].as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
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

    fn active(&mut self, script: &str) -> Result<Vec<(String, u32)>, String> {
        let p = format!("{}/deployments", script_path(script)?);
        let r = self.json("GET", &p, &[], "deployment list")?;
        let deployments = r["deployments"]
            .as_array()
            .ok_or("deployment list malformed")?;
        let latest = deployments
            .iter()
            .max_by_key(|d| d["created_on"].as_str().unwrap_or_default().to_string())
            .ok_or("no deployment")?;
        latest["versions"]
            .as_array()
            .ok_or("deployment malformed")?
            .iter()
            .map(|v| {
                Ok((
                    v["version_id"]
                        .as_str()
                        .ok_or("deployment malformed")?
                        .to_string(),
                    v["percentage"].as_f64().ok_or("deployment malformed")? as u32,
                ))
            })
            .collect()
    }

    fn version(&mut self, script: &str, id: &str) -> Result<VersionInfo, String> {
        let p = format!("{}/versions/{}", script_path(script)?, version_id(id)?);
        let r = self.json("GET", &p, &[], "version read")?;
        let rt = &r["resources"]["script_runtime"];
        Ok(VersionInfo {
            id: r["id"].as_str().ok_or("version malformed")?.to_string(),
            number: r["number"].as_u64().unwrap_or_default(),
            bindings: bindings_of(&r["resources"]["bindings"]),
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

    fn content(&mut self, script: &str, id: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
        let p = format!(
            "{}/content/v2?version={}",
            script_path(script)?,
            version_id(id)?
        );
        let raw = self.call("GET", &p, &[])?;
        if raw.status != 200 {
            return Err(format!(
                "Cloudflare content download failed: HTTP {}",
                raw.status
            ));
        }
        parse_multipart(&raw.content_type, &raw.body)
    }

    fn workers_dev(&mut self, script: &str) -> Result<(bool, bool), String> {
        let p = format!("{}/subdomain", script_path(script)?);
        let r = self.json("GET", &p, &[], "workers.dev status")?;
        Ok((r["enabled"] == true, r["previews_enabled"] == true))
    }

    fn set_workers_dev(&mut self, script: &str, enabled: bool) -> Result<(), String> {
        let p = format!("{}/subdomain", script_path(script)?);
        let body = self.json_body(&json!({"enabled": enabled, "previews_enabled": false}))?;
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
        self.json("PUT", &p, &form, "script create").map(|_| ())
    }

    fn deploy(&mut self, script: &str, version: &str, message: &str) -> Result<(), String> {
        let p = format!("{}/deployments", script_path(script)?);
        let body = self.json_body(&json!({
            "strategy": "percentage",
            "versions": [{"version_id": version_id(version)?, "percentage": 100}],
            "annotations": {"workers/message": message},
        }))?;
        self.json("POST", &p, &body, "deployment").map(|_| ())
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

fn save(root: &Path, target: &str, command: &str, mut doc: Value) -> Result<PathBuf, String> {
    let dir = root.join(".local/release").join(target);
    std::fs::create_dir_all(&dir).map_err(|_| "cannot create .local/release")?;
    doc["created_at_unix"] = json!(now());
    let path = dir.join(format!("{}-{command}.json", now()));
    let text = serde_json::to_string_pretty(&doc).map_err(|_| "cannot encode evidence")?;
    write_private(&path, text.as_bytes())?;
    Ok(path)
}

fn load(path: &str) -> Result<Value, String> {
    let bytes = read_capped(Path::new(path), 4 * 1024 * 1024)?;
    serde_json::from_slice(&bytes).map_err(|_| format!("invalid JSON in {path}"))
}

struct Args {
    target: Option<String>,
    commit: Option<String>,
    plan: Option<String>,
    evidence: Option<String>,
    drill: Option<String>,
    allow_production: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        target: None,
        commit: None,
        plan: None,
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
            "--evidence" => a.evidence = Some(val()?),
            "--drill" => a.drill = Some(val()?),
            "--allow-production" => a.allow_production = true,
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

pub const HELP: &str = "infra release plan --target NAME --commit SHA [--drill broken-candidate] [--allow-production]
infra release apply --plan .local/release/NAME/<ts>-plan.json [--allow-production]
infra release verify --evidence .local/release/NAME/<ts>-apply.json
infra release rollback --evidence .local/release/NAME/<ts>-apply.json [--allow-production]
Env: INFRA_CF_ACCOUNT_ID (required), CLOUDFLARE_API_TOKEN (optional; else wrangler login),
INFRA_WRANGLER (optional wrangler path). Evidence: .local/release/ (gitignored). See runbooks/RELEASE.md.";

/// Entry point for `infra release ...`. Exit 0 ok, 1 refused/error,
/// 3 post-check failed and rolled back, 4 rollback failed (act now).
pub fn main(root: &Path, args: &[String]) -> ExitCode {
    match run(root, args) {
        Ok((path, doc)) => {
            let outcome =
                doc["outcome"]
                    .as_str()
                    .unwrap_or(if doc["ok"] == false { "failed" } else { "ok" });
            println!(
                "{} {outcome}: evidence {}",
                doc["command"].as_str().unwrap_or("plan"),
                path.display()
            );
            match outcome {
                "rolled_back" => ExitCode::from(3),
                "rollback_failed" | "failed_no_rollback_target" | "released_window_open" => {
                    ExitCode::from(4)
                }
                "failed" => ExitCode::from(1),
                _ => ExitCode::SUCCESS,
            }
        }
        Err(e) => {
            eprintln!("infra release refused: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(root: &Path, args: &[String]) -> Result<(PathBuf, Value), String> {
    let (cmd, rest) = args.split_first().ok_or(HELP)?;
    let a = parse_args(rest)?;
    let targets = release::parse_targets(&read_capped(
        &root.join("deploy/release/targets.json"),
        1 << 20,
    )?)?;
    let account =
        std::env::var("INFRA_CF_ACCOUNT_ID").map_err(|_| "INFRA_CF_ACCOUNT_ID is required")?;
    let source_doc = match cmd.as_str() {
        "plan" => None,
        "apply" => Some(load(a.plan.as_deref().ok_or("--plan is required")?)?),
        "verify" | "rollback" => Some(load(
            a.evidence.as_deref().ok_or("--evidence is required")?,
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
    let target = targets
        .iter()
        .find(|t| t.name == target_name)
        .ok_or("unknown target")?;
    if !release::account_hash_ok(target, &account) {
        return Err("INFRA_CF_ACCOUNT_ID does not match the target".into());
    }
    let work = root
        .join(".local/release/work")
        .join(format!("{}-{}-{cmd}", target.name, now()));
    std::fs::create_dir_all(&work).map_err(|_| "cannot create work directory")?;
    let mut api = CloudflareApi::new(Token::discover()?, &account, &work)?;
    let mut probe = CurlProbe::new(&work);
    let doc = match cmd.as_str() {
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
            };
            match &source_doc {
                None => release::plan(&inputs, &mut api, &mut probe)?,
                Some(p) => release::apply(&inputs, p, &mut api, &mut probe)?,
            }
        }
        "verify" => release::verify(
            target,
            &account,
            source_doc.as_ref().ok_or("missing")?,
            &mut api,
            &mut probe,
        )?,
        _ => release::rollback(
            target,
            &account,
            source_doc.as_ref().ok_or("missing")?,
            a.allow_production,
            &mut api,
            &mut probe,
        )?,
    };
    let path = save(root, &target.name, cmd, doc.clone())?;
    Ok((path, doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_round_trip() {
        let body = b"--XyZ\r\nContent-Disposition: form-data; name=\"worker.js\"; filename=\"worker.js\"\r\nContent-Type: application/javascript+module\r\n\r\nexport default {}\r\n--XyZ\r\nContent-Disposition: form-data; name=\"api.wasm\"\r\n\r\n\0asm\r\n\r\n--XyZ--\r\n";
        let parts = parse_multipart("multipart/form-data; boundary=XyZ", body).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0],
            ("worker.js".to_string(), b"export default {}".to_vec())
        );
        assert_eq!(parts[1], ("api.wasm".to_string(), b"\0asm\r\n".to_vec()));
        assert!(parse_multipart("application/json", body).is_err());
        assert!(parse_multipart("multipart/form-data; boundary=Other", body).is_err());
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
