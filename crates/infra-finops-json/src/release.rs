//! M5 release tool core: plan → apply → verify → rollback for Cloudflare Workers.
//!
//! Pure orchestration over two narrow traits so every safety decision is unit
//! tested with fakes. The native curl/wrangler implementation lives in
//! `release_native.rs`. Rules (runbooks/RELEASE.md):
//! - the target file pins script, account (SHA-256 only), runtime, modules and
//!   the exact binding names/types that may exist; any drift refuses the plan;
//! - artifacts are rebuilt at apply time and must reproduce the planned digests;
//! - a version is uploaded with every live binding as `inherit` (no secret value
//!   is read, sent or re-entered), then deployed at 100%;
//! - post-checks are real: active deployment, live module digests and HTTP probes;
//! - a failed post-check deploys the previous version recorded and verified at
//!   plan time, then verifies it the same way. No automatic retry beyond that.
//! - errors and evidence carry fixed messages only, never API bodies or tokens.
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const PLAN_SCHEMA: &str = "infra-release-plan-v1";
pub const EVIDENCE_SCHEMA: &str = "infra-release-evidence-v1";
/// Staging-only fault injection: a real, deployable candidate whose denial body
/// differs, so the body post-check must fail and trigger the automatic rollback.
pub const DRILL_BROKEN: &str = "broken-candidate";
const DRILL_FROM: &str = "request_denied";
const DRILL_TO: &str = "release_drill_broken";

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSpec {
    pub name: String,
    pub content_type: String,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub name: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
    pub expect_status: Vec<u16>,
    #[serde(default)]
    pub location_prefix: Option<String>,
    #[serde(default)]
    pub body_equals: Option<String>,
    #[serde(default)]
    pub cache_control_contains: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Staging,
    Production,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WorkersDev {
    /// workers.dev and previews must stay off (production custom domain).
    Disabled,
    /// Off at rest; enabled (previews off) only while probes run, then turned
    /// off again and verified off. Staging with synthetic/no data only.
    DuringProbes,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub settle_seconds: u64,
    pub attempts: u32,
    pub interval_seconds: u64,
    pub confirm_rounds: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub kind: Kind,
    pub script: String,
    pub account_sha256: String,
    pub build: String,
    pub main_module: String,
    pub compatibility_date: String,
    pub compatibility_flags: Vec<String>,
    pub modules: Vec<ModuleSpec>,
    pub required_bindings: Vec<Binding>,
    pub optional_bindings: Vec<Binding>,
    /// Absolute https base URL, or null for the script's workers.dev URL.
    pub base_url: Option<String>,
    pub workers_dev: WorkersDev,
    pub bootstrap_allowed: bool,
    pub drill_allowed: bool,
    pub timing: Timing,
    pub checks: Vec<Check>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetFile {
    schema: String,
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    targets: Vec<Target>,
}

fn ident(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

fn hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Parse and validate the committed target file; reject anything ambiguous.
pub fn parse_targets(bytes: &[u8]) -> Result<Vec<Target>, String> {
    let file: TargetFile =
        serde_json::from_slice(bytes).map_err(|_| "invalid release target file".to_string())?;
    if file.schema != "infra-release-targets-v1" || file.targets.is_empty() {
        return Err("unsupported release target schema".into());
    }
    let mut names = std::collections::BTreeSet::new();
    for t in &file.targets {
        let bad = |m: &str| Err(format!("target {}: {m}", t.name));
        if !ident(&t.name, 63) || !names.insert(t.name.clone()) {
            return bad("invalid or duplicate name");
        }
        if !ident(&t.script, 63) || !t.script.starts_with("infra-") || !hex64(&t.account_sha256) {
            return bad("script must be infra-* and account a SHA-256");
        }
        if !matches!(t.build.as_str(), "dashboard" | "telemetry") {
            return bad("unknown build");
        }
        if t.compatibility_date.len() != 10 || t.modules.is_empty() || t.modules.len() > 8 {
            return bad("invalid runtime or module list");
        }
        let mut module_names = std::collections::BTreeSet::new();
        for m in &t.modules {
            let ok_type = matches!(
                m.content_type.as_str(),
                "application/javascript+module" | "application/wasm"
            );
            if !ident(&m.name, 64)
                || !module_names.insert(&m.name)
                || !ok_type
                || !m.source.starts_with("target/")
                || m.source.contains("..")
                || m.source.contains([';', ',', '"'])
            {
                return bad("invalid module");
            }
        }
        if !module_names.contains(&t.main_module) {
            return bad("main module not in module list");
        }
        let mut binding_names = std::collections::BTreeSet::new();
        for b in t.required_bindings.iter().chain(&t.optional_bindings) {
            if !ident(&b.name, 64) || !binding_names.insert(&b.name) || !ident(&b.kind, 32) {
                return bad("invalid or duplicate binding");
            }
        }
        match (&t.base_url, t.workers_dev, t.kind) {
            (Some(u), WorkersDev::Disabled, _)
                if u.starts_with("https://") && !u[8..].contains(['/', '?', '#', '@']) => {}
            (None, WorkersDev::DuringProbes, Kind::Staging) => {}
            _ => return bad("base_url/workers_dev combination not allowed"),
        }
        if t.kind == Kind::Production && (t.bootstrap_allowed || t.drill_allowed) {
            return bad("production cannot bootstrap or drill");
        }
        if t.bootstrap_allowed && !t.required_bindings.is_empty() {
            return bad("bootstrap creates a script without bindings");
        }
        let tm = &t.timing;
        if tm.attempts == 0
            || tm.attempts > 60
            || tm.interval_seconds > 60
            || tm.settle_seconds > 300
        {
            return bad("timing out of bounds");
        }
        if t.checks.is_empty() || t.checks.len() > 32 {
            return bad("checks required");
        }
        for c in &t.checks {
            if !ident(&c.name, 64)
                || !matches!(c.method.as_str(), "GET" | "POST" | "HEAD")
                || !c.path.starts_with('/')
                || c.path.contains(['?', '#', ' '])
                || c.expect_status.is_empty()
                || c.headers.iter().any(|(k, v)| {
                    !ident(k, 64) || v.len() > 256 || v.chars().any(|ch| ch.is_control())
                })
            {
                return bad("invalid check");
            }
        }
    }
    Ok(file.targets)
}

/// A built module ready to upload.
#[derive(Debug, Clone)]
pub struct Artifact {
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VersionInfo {
    pub id: String,
    pub number: u64,
    pub bindings: Vec<Binding>,
    pub compatibility_date: String,
    pub compatibility_flags: Vec<String>,
    pub usage_model: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub cache_control: Option<String>,
    pub body: Vec<u8>,
}

/// Cloudflare Workers API surface used by the tool. Implementations must map
/// failures to fixed strings and never include response bodies or tokens.
pub trait Api {
    fn account_matches(&mut self) -> Result<bool, String>;
    fn script_exists(&mut self, script: &str) -> Result<bool, String>;
    /// Versions of the latest deployment with their traffic percentage.
    fn active(&mut self, script: &str) -> Result<Vec<(String, u32)>, String>;
    fn version(&mut self, script: &str, id: &str) -> Result<VersionInfo, String>;
    fn content(&mut self, script: &str, id: &str) -> Result<Vec<(String, Vec<u8>)>, String>;
    /// (workers.dev enabled, previews enabled)
    fn workers_dev(&mut self, script: &str) -> Result<(bool, bool), String>;
    fn set_workers_dev(&mut self, script: &str, enabled: bool) -> Result<(), String>;
    fn workers_dev_base(&mut self, script: &str) -> Result<String, String>;
    fn upload_version(
        &mut self,
        script: &str,
        metadata: &Value,
        modules: &[Artifact],
    ) -> Result<String, String>;
    fn create_script(
        &mut self,
        script: &str,
        metadata: &Value,
        modules: &[Artifact],
    ) -> Result<(), String>;
    fn deploy(&mut self, script: &str, version: &str, message: &str) -> Result<(), String>;
}

/// Unauthenticated HTTP probes plus the wait between rounds.
pub trait Probe {
    fn send(&mut self, base: &str, check: &Check) -> Result<Reply, String>;
    fn sleep(&mut self, seconds: u64);
}

pub fn account_hash_ok(target: &Target, account_id: &str) -> bool {
    account_id.len() == 32
        && account_id.bytes().all(|b| b.is_ascii_hexdigit())
        && sha256_hex(account_id.as_bytes()) == target.account_sha256
}

pub fn digests(modules: &[Artifact]) -> Vec<Value> {
    modules
        .iter()
        .map(|m| json!({"name": m.name, "bytes": m.bytes.len(), "sha256": sha256_hex(&m.bytes)}))
        .collect()
}

/// Apply the staging-only drill mutation in place (exactly one occurrence).
pub fn apply_drill(target: &Target, modules: &mut [Artifact]) -> Result<(), String> {
    if !target.drill_allowed {
        return Err("drill not allowed for this target".into());
    }
    let main = modules
        .iter_mut()
        .find(|m| m.name == target.main_module)
        .ok_or("main module missing")?;
    let text = std::str::from_utf8(&main.bytes).map_err(|_| "main module is not UTF-8")?;
    if text.matches(DRILL_FROM).count() != 1 {
        return Err("drill marker must occur exactly once".into());
    }
    main.bytes = text.replacen(DRILL_FROM, DRILL_TO, 1).into_bytes();
    Ok(())
}

/// Built artifacts must match the target module list exactly.
pub fn check_artifacts(target: &Target, modules: &[Artifact]) -> Result<(), String> {
    if modules.len() != target.modules.len()
        || target.modules.iter().any(|s| {
            !modules.iter().any(|m| {
                m.name == s.name && m.content_type == s.content_type && !m.bytes.is_empty()
            })
        })
    {
        return Err("built modules do not match the target module list".into());
    }
    Ok(())
}

/// Live bindings: every required one present with its type, nothing outside
/// required + optional. Only names and types are compared.
pub fn check_bindings(target: &Target, live: &[Binding]) -> Result<(), String> {
    for r in &target.required_bindings {
        if !live.contains(r) {
            return Err(format!(
                "required binding missing or wrong type: {}",
                r.name
            ));
        }
    }
    for b in live {
        if !target.required_bindings.contains(b) && !target.optional_bindings.contains(b) {
            return Err(format!("unexpected binding or type: {}", b.name));
        }
    }
    Ok(())
}

pub fn check_runtime(target: &Target, v: &VersionInfo) -> Result<(), String> {
    if v.compatibility_date != target.compatibility_date
        || v.compatibility_flags != target.compatibility_flags
    {
        return Err("live compatibility date/flags differ from target".into());
    }
    Ok(())
}

pub fn single_active(active: &[(String, u32)]) -> Result<String, String> {
    match active {
        [(id, 100)] => Ok(id.clone()),
        _ => Err("expected exactly one version at 100%".into()),
    }
}

/// Compare live module bytes with expected digests (same names, sizes, hashes).
pub fn compare_live(expected: &[Value], live: &[(String, Vec<u8>)]) -> Result<(), String> {
    if expected.len() != live.len() {
        return Err("live module count differs".into());
    }
    for e in expected {
        let name = e["name"].as_str().unwrap_or_default();
        let Some((_, bytes)) = live.iter().find(|(n, _)| n == name) else {
            return Err(format!("live module missing: {name}"));
        };
        if Some(bytes.len() as u64) != e["bytes"].as_u64()
            || Some(sha256_hex(bytes).as_str()) != e["sha256"].as_str()
        {
            return Err(format!("live module digest differs: {name}"));
        }
    }
    Ok(())
}

/// Evaluate one probe reply against its expectations.
pub fn evaluate(check: &Check, reply: &Reply) -> Result<(), String> {
    if !check.expect_status.contains(&reply.status) {
        return Err(format!("{}: status {}", check.name, reply.status));
    }
    if let Some(prefix) = &check.location_prefix
        && !reply
            .location
            .as_deref()
            .is_some_and(|l| l.starts_with(prefix.as_str()))
    {
        return Err(format!("{}: redirect target differs", check.name));
    }
    if let Some(body) = &check.body_equals
        && reply.body != body.as_bytes()
    {
        return Err(format!("{}: body differs", check.name));
    }
    if let Some(cc) = &check.cache_control_contains
        && !reply
            .cache_control
            .as_deref()
            .is_some_and(|v| v.contains(cc.as_str()))
    {
        return Err(format!("{}: cache-control differs", check.name));
    }
    Ok(())
}

fn round(probe: &mut dyn Probe, base: &str, checks: &[Check]) -> Result<(), String> {
    for c in checks {
        let reply = probe.send(base, c)?;
        evaluate(c, &reply)?;
    }
    Ok(())
}

/// Wait `settle`, retry until one full round passes, then require
/// `confirm_rounds` further consecutive passing rounds.
pub fn run_checks(
    probe: &mut dyn Probe,
    base: &str,
    target: &Target,
    log: &mut Vec<Value>,
) -> Result<(), String> {
    let t = &target.timing;
    probe.sleep(t.settle_seconds);
    let mut last = String::from("no round run");
    let mut first_pass = None;
    for attempt in 1..=t.attempts {
        match round(probe, base, &target.checks) {
            Ok(()) => {
                first_pass = Some(attempt);
                break;
            }
            Err(e) => last = e,
        }
        if attempt < t.attempts {
            probe.sleep(t.interval_seconds);
        }
    }
    let Some(attempt) = first_pass else {
        log.push(
            json!({"step":"http_checks","ok":false,"attempts":t.attempts,"last_failure":last}),
        );
        return Err(format!("post-check failed: {last}"));
    };
    for n in 1..=t.confirm_rounds {
        probe.sleep(t.interval_seconds);
        if let Err(e) = round(probe, base, &target.checks) {
            log.push(json!({"step":"http_checks","ok":false,"first_pass_attempt":attempt,"failed_confirm_round":n,"failure":e}));
            return Err(format!("post-check failed in confirmation round {n}: {e}"));
        }
    }
    log.push(json!({"step":"http_checks","ok":true,"checks":target.checks.len(),"first_pass_attempt":attempt,"confirm_rounds":t.confirm_rounds}));
    Ok(())
}

/// Probe base URL; for staging this enables workers.dev (previews off).
/// Probe base URL. For staging this enables workers.dev (previews off) and
/// waits until it answers consistently: right after enabling, some edges
/// still return 404 (observed 2026-12-19). Any failure closes the window again.
fn open_window(
    api: &mut dyn Api,
    probe: &mut dyn Probe,
    target: &Target,
    log: &mut Vec<Value>,
) -> Result<String, String> {
    match (&target.base_url, target.workers_dev) {
        (Some(u), WorkersDev::Disabled) => Ok(u.clone()),
        (None, WorkersDev::DuringProbes) => {
            api.set_workers_dev(&target.script, true)?;
            log.push(json!({"step":"workers_dev","enabled":true}));
            let opened = api
                .workers_dev_base(&target.script)
                .and_then(|base| warm_up(probe, &base, target, log).map(|()| base));
            if opened.is_err() {
                let _ = close_window(api, probe, target, log);
            }
            opened
        }
        _ => Err("invalid probe window".into()),
    }
}

const WARM_ATTEMPTS: u32 = 24;
const WARM_STREAK: u32 = 3;

/// Wait for WARM_STREAK consecutive non-404 answers to the first check.
/// This only waits for routing; it never decides whether a release is healthy.
fn warm_up(
    probe: &mut dyn Probe,
    base: &str,
    target: &Target,
    log: &mut Vec<Value>,
) -> Result<(), String> {
    let first = target.checks.first().ok_or("no checks")?;
    let mut streak = 0;
    for attempt in 1..=WARM_ATTEMPTS {
        match probe.send(base, first) {
            Ok(r) if r.status != 404 && r.status != 0 => streak += 1,
            _ => streak = 0,
        }
        if streak == WARM_STREAK {
            log.push(json!({"step":"warm_up","ok":true,"attempts":attempt}));
            return Ok(());
        }
        probe.sleep(5);
    }
    log.push(json!({"step":"warm_up","ok":false,"attempts":WARM_ATTEMPTS}));
    Err("workers.dev did not become reachable".into())
}

/// Turn workers.dev off and confirm. The status read can lag the write
/// (observed on staging 2026-12-19), so re-send and re-read a bounded number
/// of times before reporting the window as still open.
fn close_window(
    api: &mut dyn Api,
    probe: &mut dyn Probe,
    target: &Target,
    log: &mut Vec<Value>,
) -> Result<(), String> {
    if target.workers_dev != WorkersDev::DuringProbes {
        return Ok(());
    }
    let mut state = (true, true);
    for attempt in 1..=CLOSE_ATTEMPTS {
        api.set_workers_dev(&target.script, false)?;
        state = api.workers_dev(&target.script)?;
        if state == (false, false) {
            log.push(
                json!({"step":"workers_dev","enabled":false,"previews":false,"attempt":attempt}),
            );
            return Ok(());
        }
        probe.sleep(3);
    }
    log.push(
        json!({"step":"workers_dev","enabled":state.0,"previews":state.1,"attempt":CLOSE_ATTEMPTS}),
    );
    Err("workers.dev still enabled after probes".into())
}

const CLOSE_ATTEMPTS: u32 = 5;

fn at_rest(api: &mut dyn Api, target: &Target) -> Result<(), String> {
    if api.workers_dev(&target.script)? != (false, false) {
        return Err("workers.dev or previews enabled at rest; refuse".into());
    }
    Ok(())
}

/// Full verification of one expected version: traffic, runtime, bindings,
/// live digests and (inside the probe window) HTTP checks.
struct Expect<'a> {
    id: &'a str,
    modules: &'a [Value],
    bindings: Option<&'a [Binding]>,
}

fn verify_version(
    api: &mut dyn Api,
    probe: &mut dyn Probe,
    base: &str,
    target: &Target,
    want: Expect<'_>,
    log: &mut Vec<Value>,
) -> Result<(), String> {
    let (id, expected, expected_bindings) = (want.id, want.modules, want.bindings);
    let active = single_active(&api.active(&target.script)?)?;
    if active != id {
        log.push(json!({"step":"active","ok":false,"expected":id,"active":active}));
        return Err("active version is not the expected one".into());
    }
    let v = api.version(&target.script, id)?;
    check_runtime(target, &v)?;
    check_bindings(target, &v.bindings)?;
    if let Some(b) = expected_bindings
        && !same_set(b, &v.bindings)
    {
        return Err("bindings differ from the previous version".into());
    }
    compare_live(expected, &api.content(&target.script, id)?)?;
    log.push(json!({"step":"live_digests","ok":true,"version":id,"number":v.number}));
    run_checks(probe, base, target, log)
}

fn same_set(a: &[Binding], b: &[Binding]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

fn bindings_json(b: &[Binding]) -> Value {
    Value::Array(
        b.iter()
            .map(|b| json!({"name": b.name, "type": b.kind}))
            .collect(),
    )
}

fn bindings_from(v: &Value) -> Result<Vec<Binding>, String> {
    serde_json::from_value(v.clone()).map_err(|_| "invalid bindings in plan".to_string())
}

pub struct Inputs<'a> {
    pub target: &'a Target,
    pub account_id: &'a str,
    pub commit: &'a str,
    pub modules: &'a [Artifact],
    pub drill: Option<&'a str>,
    pub allow_production: bool,
}

fn preflight(i: &Inputs<'_>, api: &mut dyn Api) -> Result<(), String> {
    if i.target.kind == Kind::Production && !i.allow_production {
        return Err(
            "production target requires separate owner authorization (--allow-production)".into(),
        );
    }
    if !account_hash_ok(i.target, i.account_id) {
        return Err("account does not match the target".into());
    }
    if i.commit.len() != 40 || !i.commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("commit must be a full 40-hex SHA".into());
    }
    match i.drill {
        None => {}
        Some(DRILL_BROKEN) if i.target.drill_allowed => {}
        Some(_) => return Err("drill not allowed for this target".into()),
    }
    check_artifacts(i.target, i.modules)?;
    if !api.account_matches()? {
        return Err("credential cannot read the expected account".into());
    }
    Ok(())
}

/// Read-only plan. Verifies the current version (the rollback target) is
/// healthy before anything changes.
pub fn plan(i: &Inputs<'_>, api: &mut dyn Api, probe: &mut dyn Probe) -> Result<Value, String> {
    preflight(i, api)?;
    let t = i.target;
    let mut log = vec![];
    let previous = if api.script_exists(&t.script)? {
        at_rest(api, t)?;
        let id = single_active(&api.active(&t.script)?)?;
        let v = api.version(&t.script, &id)?;
        check_runtime(t, &v)?;
        check_bindings(t, &v.bindings)?;
        let live = api.content(&t.script, &id)?;
        let mods: Vec<Value> = live
            .iter()
            .map(|(n, b)| json!({"name": n, "bytes": b.len(), "sha256": sha256_hex(b)}))
            .collect();
        let base = open_window(api, probe, t, &mut log)?;
        let checked = run_checks(probe, &base, t, &mut log);
        close_window(api, probe, t, &mut log)?;
        checked.map_err(|e| {
            format!("current version failed its post-checks; not a verified rollback target: {e}")
        })?;
        json!({"version_id": id, "number": v.number, "modules": mods,
               "bindings": bindings_json(&v.bindings), "verified": true})
    } else if t.bootstrap_allowed {
        Value::Null
    } else {
        return Err("script does not exist and bootstrap is not allowed".into());
    };
    Ok(json!({
        "schema": PLAN_SCHEMA,
        "target": t.name,
        "production": t.kind == Kind::Production,
        "script": t.script,
        "account_sha256": t.account_sha256,
        "commit": i.commit,
        "drill": i.drill,
        "modules": digests(i.modules),
        "main_module": t.main_module,
        "compatibility_date": t.compatibility_date,
        "previous": previous,
        "log": log,
    }))
}

fn plan_field<'a>(plan: &'a Value, key: &str) -> Result<&'a str, String> {
    plan[key]
        .as_str()
        .ok_or_else(|| format!("plan field missing: {key}"))
}

/// Upload, deploy and verify; roll back automatically on a failed post-check.
/// Returns the evidence (ok or not); Err only for refusals before any change.
pub fn apply(
    i: &Inputs<'_>,
    plan_doc: &Value,
    api: &mut dyn Api,
    probe: &mut dyn Probe,
) -> Result<Value, String> {
    let t = i.target;
    if plan_doc["schema"] != PLAN_SCHEMA
        || plan_field(plan_doc, "target")? != t.name
        || plan_field(plan_doc, "commit")? != i.commit
        || plan_doc["drill"].as_str() != i.drill
    {
        return Err("plan does not match target/commit/drill".into());
    }
    preflight(i, api)?;
    let planned = plan_doc["modules"]
        .as_array()
        .ok_or("plan modules missing")?
        .clone();
    if Value::Array(digests(i.modules)) != Value::Array(planned.clone()) {
        return Err("rebuilt artifacts do not reproduce the planned digests".into());
    }
    let previous = &plan_doc["previous"];
    let mut log = vec![];
    let tag = &i.commit[..12];
    let message = format!("infra release {} {}", t.name, i.commit);
    let annotations = json!({"workers/message": message, "workers/tag": tag});
    let (candidate, prev) = if previous.is_null() {
        if !t.bootstrap_allowed || api.script_exists(&t.script)? {
            return Err("live state changed since plan (script now exists)".into());
        }
        let meta = json!({"main_module": t.main_module, "compatibility_date": t.compatibility_date,
            "compatibility_flags": t.compatibility_flags, "bindings": [], "annotations": annotations});
        api.create_script(&t.script, &meta, i.modules)?;
        log.push(json!({"step":"create_script","ok":true}));
        let id = single_active(&api.active(&t.script)?)?;
        (id, None)
    } else {
        let prev_id = previous["version_id"]
            .as_str()
            .ok_or("plan previous missing")?;
        let prev_bindings = bindings_from(&previous["bindings"])?;
        if previous["verified"] != true {
            return Err("previous version was not verified at plan time".into());
        }
        at_rest(api, t)?;
        let now = single_active(&api.active(&t.script)?)?;
        if now != prev_id {
            return Err("live state changed since plan (active version differs)".into());
        }
        let v = api.version(&t.script, prev_id)?;
        if !same_set(&v.bindings, &prev_bindings) {
            return Err("live bindings changed since plan".into());
        }
        let inherit: Vec<Value> = prev_bindings
            .iter()
            .map(|b| json!({"name": b.name, "type": "inherit"}))
            .collect();
        let meta = json!({"main_module": t.main_module, "compatibility_date": t.compatibility_date,
            "compatibility_flags": t.compatibility_flags, "bindings": inherit, "annotations": annotations});
        let id = api.upload_version(&t.script, &meta, i.modules)?;
        log.push(json!({"step":"upload_version","ok":true,"version":id}));
        api.deploy(&t.script, &id, &message)?;
        log.push(json!({"step":"deploy","ok":true,"version":id,"percentage":100}));
        (id, Some((prev_id.to_string(), prev_bindings)))
    };
    let base = match open_window(api, probe, t, &mut log) {
        Ok(b) => b,
        Err(e) => {
            log.push(json!({"step":"probe_window","ok":false,"error":e}));
            String::new()
        }
    };
    let verdict = if base.is_empty() {
        Err("probe window unavailable".to_string())
    } else {
        let want = Expect {
            id: &candidate,
            modules: &planned,
            bindings: prev.as_ref().map(|p| p.1.as_slice()),
        };
        verify_version(api, probe, &base, t, want, &mut log)
    };
    let mut outcome = "released";
    let mut failure = Value::Null;
    if let Err(e) = verdict {
        failure = json!(e);
        outcome = match &prev {
            None => "failed_no_rollback_target",
            Some((prev_id, prev_bindings)) => {
                log.push(json!({"step":"rollback","reason":e,"to":prev_id}));
                let back = api
                    .deploy(
                        &t.script,
                        prev_id,
                        &format!("infra release rollback {}", t.name),
                    )
                    .and_then(|()| {
                        let expected = previous["modules"].as_array().cloned().unwrap_or_default();
                        if base.is_empty() {
                            return Err("probe window unavailable".into());
                        }
                        let want = Expect {
                            id: prev_id,
                            modules: &expected,
                            bindings: Some(prev_bindings),
                        };
                        verify_version(api, probe, &base, t, want, &mut log)
                    });
                match back {
                    Ok(()) => "rolled_back",
                    Err(e2) => {
                        log.push(json!({"step":"rollback_verify","ok":false,"error":e2}));
                        "rollback_failed"
                    }
                }
            }
        };
    }
    if let Err(e) = close_window(api, probe, t, &mut log) {
        log.push(json!({"step":"close_window","ok":false,"error":e}));
        if outcome == "released" {
            outcome = "released_window_open";
        }
    }
    Ok(json!({
        "schema": EVIDENCE_SCHEMA,
        "command": "apply",
        "target": t.name,
        "script": t.script,
        "account_sha256": t.account_sha256,
        "commit": i.commit,
        "drill": i.drill,
        "modules": planned,
        "candidate": candidate,
        "previous": previous,
        "outcome": outcome,
        "ok": outcome == "released",
        "failure": failure,
        "log": log,
    }))
}

/// Re-verify that the version recorded in evidence is live and healthy.
pub fn verify(
    target: &Target,
    account_id: &str,
    evidence: &Value,
    api: &mut dyn Api,
    probe: &mut dyn Probe,
) -> Result<Value, String> {
    if !account_hash_ok(target, account_id) || evidence["target"] != target.name.as_str() {
        return Err("evidence/account does not match the target".into());
    }
    if !api.account_matches()? {
        return Err("credential cannot read the expected account".into());
    }
    let (id, modules, bindings) = match evidence["outcome"].as_str() {
        Some("released") => (
            evidence["candidate"].as_str(),
            &evidence["modules"],
            None::<Vec<Binding>>,
        ),
        Some("restored") if evidence["command"] == "rollback" => (
            evidence["restored"].as_str(),
            &evidence["modules"],
            Some(bindings_from(&evidence["bindings"])?),
        ),
        Some("rolled_back") => (
            evidence["previous"]["version_id"].as_str(),
            &evidence["previous"]["modules"],
            Some(bindings_from(&evidence["previous"]["bindings"])?),
        ),
        _ => return Err("evidence has no verified live version".into()),
    };
    let id = id.ok_or("evidence version missing")?.to_string();
    let modules = modules
        .as_array()
        .ok_or("evidence modules missing")?
        .clone();
    at_rest(api, target)?;
    let mut log = vec![];
    let base = open_window(api, probe, target, &mut log)?;
    let want = Expect {
        id: &id,
        modules: &modules,
        bindings: bindings.as_deref(),
    };
    let r = verify_version(api, probe, &base, target, want, &mut log);
    let closed = close_window(api, probe, target, &mut log);
    Ok(
        json!({"schema": EVIDENCE_SCHEMA, "command": "verify", "target": target.name,
        "version": id, "ok": r.is_ok() && closed.is_ok(),
        "failure": r.err().or(closed.err()), "log": log}),
    )
}

/// Manual rollback to the previous version recorded (and verified) in an
/// apply evidence file. Never guesses a version.
pub fn rollback(
    target: &Target,
    account_id: &str,
    evidence: &Value,
    allow_production: bool,
    api: &mut dyn Api,
    probe: &mut dyn Probe,
) -> Result<Value, String> {
    if target.kind == Kind::Production && !allow_production {
        return Err(
            "production target requires separate owner authorization (--allow-production)".into(),
        );
    }
    if !account_hash_ok(target, account_id)
        || evidence["target"] != target.name.as_str()
        || evidence["command"] != "apply"
    {
        return Err("evidence/account does not match the target".into());
    }
    let prev = &evidence["previous"];
    let prev_id = prev["version_id"]
        .as_str()
        .filter(|_| prev["verified"] == true)
        .ok_or("evidence has no verified previous version")?;
    let modules = prev["modules"]
        .as_array()
        .ok_or("previous modules missing")?
        .clone();
    let bindings = bindings_from(&prev["bindings"])?;
    if !api.account_matches()? {
        return Err("credential cannot read the expected account".into());
    }
    at_rest(api, target)?;
    let superseded = single_active(&api.active(&target.script)?)?;
    let mut log = vec![json!({"step":"superseded","version":superseded})];
    if superseded == prev_id {
        return Err("previous version is already active; nothing to roll back".into());
    }
    let msg = format!("infra release rollback {}", target.name);
    api.deploy(&target.script, prev_id, &msg)?;
    log.push(json!({"step":"deploy","ok":true,"version":prev_id,"percentage":100}));
    let base = open_window(api, probe, target, &mut log)?;
    let want = Expect {
        id: prev_id,
        modules: &modules,
        bindings: Some(&bindings),
    };
    let r = verify_version(api, probe, &base, target, want, &mut log);
    let closed = close_window(api, probe, target, &mut log);
    Ok(
        json!({"schema": EVIDENCE_SCHEMA, "command": "rollback", "target": target.name,
        "script": target.script, "account_sha256": target.account_sha256,
        "superseded": superseded, "restored": prev_id,
        "outcome": if r.is_ok() && closed.is_ok() { "restored" } else { "restore_failed" },
        "modules": modules, "bindings": bindings_json(&bindings),
        "ok": r.is_ok() && closed.is_ok(),
        "failure": r.err().or(closed.err()), "log": log}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
    const COMMIT: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const TOKEN: &str = "tok_SECRET_should_never_appear_123";

    fn target(kind: Kind) -> Target {
        let staging = kind == Kind::Staging;
        let doc = json!({"schema":"infra-release-targets-v1","targets":[{
            "name": if staging {"dash-staging"} else {"dash"},
            "kind": if staging {"staging"} else {"production"},
            "script": "infra-x", "account_sha256": sha256_hex(ACCOUNT.as_bytes()),
            "build": "dashboard", "main_module": "worker.js", "compatibility_date": "2026-07-30",
            "compatibility_flags": [],
            "modules": [{"name":"worker.js","content_type":"application/javascript+module","source":"target/edge/worker.js"}],
            "required_bindings": [{"name":"MACHINES","type":"d1"}],
            "optional_bindings": [{"name":"GH_READ_TOKEN","type":"secret_text"}],
            "base_url": if staging {Value::Null} else {json!("https://infra.example")},
            "workers_dev": if staging {"during_probes"} else {"disabled"},
            "bootstrap_allowed": false, "drill_allowed": staging,
            "timing": {"settle_seconds":1,"attempts":3,"interval_seconds":1,"confirm_rounds":2},
            "checks": [{"name":"anon","method":"GET","path":"/","expect_status":[403],
                        "body_equals":"{\"error\":\"request_denied\"}","cache_control_contains":"no-store"}]
        }]});
        parse_targets(doc.to_string().as_bytes()).unwrap().remove(0)
    }

    fn worker(body: &str) -> Vec<Artifact> {
        vec![Artifact {
            name: "worker.js".into(),
            content_type: "application/javascript+module".into(),
            bytes: format!("return new Response('{{\"error\":\"{body}\"}}')").into_bytes(),
        }]
    }

    fn version(id: &str, number: u64, bindings: Vec<Binding>) -> VersionInfo {
        VersionInfo {
            id: id.into(),
            number,
            bindings,
            compatibility_date: "2026-07-30".into(),
            compatibility_flags: vec![],
            usage_model: None,
        }
    }

    type Content = Vec<(String, Vec<u8>)>;

    #[derive(Default)]
    struct World {
        exists: bool,
        account_ok: bool,
        active: Vec<(String, u32)>,
        versions: Vec<(VersionInfo, Content)>,
        wd: (bool, bool),
        calls: Vec<String>,
        fail_deploy_of: Option<String>,
        sleeps: u64,
        stale_wd_reads: u32,
        lag_after_close: u32,
        unreachable: bool,
    }

    /// One shared fake world for both the API and the HTTP probes: the probe
    /// serves the denial body of whichever version is active.
    #[derive(Clone)]
    struct Fake(Rc<RefCell<World>>);
    impl Fake {
        fn w(&self) -> std::cell::RefMut<'_, World> {
            self.0.borrow_mut()
        }
    }

    impl Api for Fake {
        fn account_matches(&mut self) -> Result<bool, String> {
            Ok(self.w().account_ok)
        }
        fn script_exists(&mut self, _: &str) -> Result<bool, String> {
            Ok(self.w().exists)
        }
        fn active(&mut self, _: &str) -> Result<Vec<(String, u32)>, String> {
            Ok(self.w().active.clone())
        }
        fn version(&mut self, _: &str, id: &str) -> Result<VersionInfo, String> {
            let w = self.w();
            let v = w.versions.iter().find(|v| v.0.id == id);
            v.map(|v| v.0.clone()).ok_or("version not found".into())
        }
        fn content(&mut self, _: &str, id: &str) -> Result<Content, String> {
            let w = self.w();
            let v = w.versions.iter().find(|v| v.0.id == id);
            v.map(|v| v.1.clone()).ok_or("content not found".into())
        }
        fn workers_dev(&mut self, _: &str) -> Result<(bool, bool), String> {
            let mut w = self.w();
            if w.stale_wd_reads > 0 {
                w.stale_wd_reads -= 1;
                return Ok((true, false));
            }
            Ok(w.wd)
        }
        fn set_workers_dev(&mut self, _: &str, enabled: bool) -> Result<(), String> {
            let mut w = self.w();
            w.calls.push(format!("wd:{enabled}"));
            w.wd = (enabled, false);
            if !enabled && w.stale_wd_reads == 0 {
                // Status reads lag the write once per close.
                w.stale_wd_reads = std::mem::take(&mut w.lag_after_close);
            }
            Ok(())
        }
        fn workers_dev_base(&mut self, _: &str) -> Result<String, String> {
            Ok("https://staging.example".into())
        }
        fn upload_version(
            &mut self,
            _: &str,
            meta: &Value,
            modules: &[Artifact],
        ) -> Result<String, String> {
            let mut w = self.w();
            let prev = w.versions.last().unwrap().0.clone();
            let bindings = meta["bindings"].as_array().unwrap();
            assert!(bindings.iter().all(|b| b["type"] == "inherit"));
            assert!(!meta.to_string().contains(TOKEN));
            let id = format!("v{}", w.versions.len() + 1);
            w.calls.push(format!("upload:{id}"));
            let content = modules
                .iter()
                .map(|m| (m.name.clone(), m.bytes.clone()))
                .collect();
            w.versions
                .push((version(&id, prev.number + 1, prev.bindings), content));
            Ok(id)
        }
        fn create_script(
            &mut self,
            _: &str,
            _: &Value,
            modules: &[Artifact],
        ) -> Result<(), String> {
            let mut w = self.w();
            w.exists = true;
            let content = modules
                .iter()
                .map(|m| (m.name.clone(), m.bytes.clone()))
                .collect();
            w.versions.push((version("v1", 1, vec![]), content));
            w.active = vec![("v1".into(), 100)];
            Ok(())
        }
        fn deploy(&mut self, _: &str, id: &str, _: &str) -> Result<(), String> {
            let mut w = self.w();
            w.calls.push(format!("deploy:{id}"));
            if w.fail_deploy_of.as_deref() == Some(id) {
                return Err("deploy failed".into());
            }
            w.active = vec![(id.to_string(), 100)];
            Ok(())
        }
    }

    impl Probe for Fake {
        fn send(&mut self, _: &str, _: &Check) -> Result<Reply, String> {
            let w = self.w();
            if w.unreachable {
                return Ok(Reply {
                    status: 404,
                    ..Default::default()
                });
            }
            let id = &w.active[0].0;
            let src = &w.versions.iter().find(|v| &v.0.id == id).unwrap().1[0].1;
            let body = if String::from_utf8_lossy(src).contains("request_denied") {
                "{\"error\":\"request_denied\"}"
            } else {
                "{\"error\":\"release_drill_broken\"}"
            };
            Ok(Reply {
                status: 403,
                location: None,
                cache_control: Some("private, no-store".into()),
                body: body.as_bytes().to_vec(),
            })
        }
        fn sleep(&mut self, s: u64) {
            self.w().sleeps += s;
        }
    }

    fn machines() -> Binding {
        Binding {
            name: "MACHINES".into(),
            kind: "d1".into(),
        }
    }

    fn healthy() -> Fake {
        let content = worker("request_denied")
            .into_iter()
            .map(|m| (m.name, m.bytes))
            .collect();
        Fake(Rc::new(RefCell::new(World {
            exists: true,
            account_ok: true,
            active: vec![("v1".into(), 100)],
            versions: vec![(version("v1", 1, vec![machines()]), content)],
            ..Default::default()
        })))
    }

    fn empty() -> Fake {
        Fake(Rc::new(RefCell::new(World {
            account_ok: true,
            ..Default::default()
        })))
    }

    fn inputs<'a>(t: &'a Target, mods: &'a [Artifact], drill: Option<&'a str>) -> Inputs<'a> {
        Inputs {
            target: t,
            account_id: ACCOUNT,
            commit: COMMIT,
            modules: mods,
            drill,
            allow_production: false,
        }
    }

    fn run_plan(f: &Fake, i: &Inputs<'_>) -> Result<Value, String> {
        plan(i, &mut f.clone(), &mut f.clone())
    }
    fn run_apply(f: &Fake, i: &Inputs<'_>, pl: &Value) -> Result<Value, String> {
        apply(i, pl, &mut f.clone(), &mut f.clone())
    }
    fn deploys(f: &Fake) -> usize {
        f.w()
            .calls
            .iter()
            .filter(|c| c.starts_with("deploy:"))
            .count()
    }

    #[test]
    fn plan_rejects_wrong_account() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let mut i = inputs(&t, &mods, None);
        i.account_id = "ffffffffffffffffffffffffffffffff";
        assert_eq!(
            run_plan(&f, &i).unwrap_err(),
            "account does not match the target"
        );
        f.w().account_ok = false;
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("expected account"));
    }

    #[test]
    fn plan_rejects_unexpected_or_missing_binding() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let extra = Binding {
            name: "EXTRA".into(),
            kind: "secret_text".into(),
        };
        f.w().versions[0].0.bindings.push(extra);
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("unexpected binding"), "{err}");
        let wrong_type = Binding {
            name: "MACHINES".into(),
            kind: "kv_namespace".into(),
        };
        f.w().versions[0].0.bindings = vec![wrong_type];
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("required binding"), "{err}");
        f.w().versions[0].0.bindings.clear();
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("required binding"), "{err}");
    }

    #[test]
    fn plan_rejects_split_traffic_runtime_drift_and_exposed_workers_dev() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        f.w().active = vec![("v1".into(), 50), ("v0".into(), 50)];
        assert!(
            run_plan(&f, &inputs(&t, &mods, None))
                .unwrap_err()
                .contains("exactly one")
        );
        f.w().active = vec![("v1".into(), 100)];
        f.w().versions[0].0.compatibility_date = "2025-01-01".into();
        assert!(
            run_plan(&f, &inputs(&t, &mods, None))
                .unwrap_err()
                .contains("compatibility")
        );
        f.w().versions[0].0.compatibility_date = "2026-07-30".into();
        f.w().wd = (true, false);
        assert!(
            run_plan(&f, &inputs(&t, &mods, None))
                .unwrap_err()
                .contains("at rest")
        );
    }

    #[test]
    fn plan_rejects_unhealthy_current_version_as_rollback_target() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        f.w().versions[0].1[0].1 = b"broken".to_vec();
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("not a verified rollback target"), "{err}");
        assert_eq!(f.w().wd, (false, false));
    }

    #[test]
    fn production_needs_explicit_authorization_and_cannot_drill() {
        let t = target(Kind::Production);
        let mods = worker("request_denied");
        let f = healthy();
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert!(err.contains("--allow-production"));
        let mut i = inputs(&t, &mods, Some(DRILL_BROKEN));
        i.allow_production = true;
        assert!(run_plan(&f, &i).unwrap_err().contains("drill not allowed"));
        let mut m2 = mods.clone();
        assert!(apply_drill(&t, &mut m2).is_err());
        assert_eq!(deploys(&f), 0);
    }

    #[test]
    fn healthy_release_is_uploaded_with_inherit_and_verified() {
        let t = target(Kind::Staging);
        let mut mods = worker("request_denied");
        let f = healthy();
        mods[0].bytes.extend_from_slice(b"\n// v2");
        let pl = run_plan(&f, &inputs(&t, &mods, None)).unwrap();
        assert_eq!(pl["previous"]["version_id"], "v1");
        assert_eq!(f.w().wd, (false, false));
        let ev = run_apply(&f, &inputs(&t, &mods, None), &pl).unwrap();
        assert_eq!(ev["outcome"], "released", "{ev}");
        assert_eq!(f.w().active, vec![("v2".to_string(), 100)]);
        assert_eq!(f.w().wd, (false, false));
        assert!(f.w().calls.contains(&"upload:v2".to_string()));
        assert!(f.w().sleeps > 0);
    }

    #[test]
    fn failed_postcheck_rolls_back_to_verified_previous() {
        let t = target(Kind::Staging);
        let mut mods = worker("request_denied");
        apply_drill(&t, &mut mods).unwrap();
        let f = healthy();
        let pl = run_plan(&f, &inputs(&t, &mods, Some(DRILL_BROKEN))).unwrap();
        let ev = run_apply(&f, &inputs(&t, &mods, Some(DRILL_BROKEN)), &pl).unwrap();
        assert_eq!(ev["outcome"], "rolled_back", "{ev}");
        assert_eq!(ev["ok"], false);
        assert!(ev["failure"].as_str().unwrap().contains("body differs"));
        assert_eq!(f.w().active, vec![("v1".to_string(), 100)]);
        assert_eq!(deploys(&f), 2);
        assert_eq!(f.w().wd, (false, false));
        // The rolled-back state verifies; a manual rollback refuses (already active).
        let v = verify(&t, ACCOUNT, &ev, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        let err = rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone()).unwrap_err();
        assert!(err.contains("already active"));
    }

    #[test]
    fn failed_rollback_is_reported_not_retried() {
        let t = target(Kind::Staging);
        let mut mods = worker("request_denied");
        apply_drill(&t, &mut mods).unwrap();
        let f = healthy();
        f.w().fail_deploy_of = Some("v1".into());
        let pl = run_plan(&f, &inputs(&t, &mods, Some(DRILL_BROKEN))).unwrap();
        let ev = run_apply(&f, &inputs(&t, &mods, Some(DRILL_BROKEN)), &pl).unwrap();
        assert_eq!(ev["outcome"], "rollback_failed");
        assert_eq!(f.w().calls.iter().filter(|c| *c == "deploy:v1").count(), 1);
        assert_eq!(f.w().wd, (false, false));
    }

    #[test]
    fn apply_refuses_drift_and_irreproducible_build() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let pl = run_plan(&f, &inputs(&t, &mods, None)).unwrap();
        let other = worker("something_else");
        let err = run_apply(&f, &inputs(&t, &other, None), &pl).unwrap_err();
        assert!(err.contains("reproduce"));
        f.w().active = vec![("v9".into(), 100)];
        let err = run_apply(&f, &inputs(&t, &mods, None), &pl).unwrap_err();
        assert!(err.contains("changed since plan"));
        let calls = f.w().calls.clone();
        assert!(
            calls
                .iter()
                .all(|c| !c.starts_with("upload") && !c.starts_with("deploy"))
        );
    }

    #[test]
    fn manual_rollback_restores_and_verifies_previous() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let pl = run_plan(&f, &inputs(&t, &mods, None)).unwrap();
        let ev = run_apply(&f, &inputs(&t, &mods, None), &pl).unwrap();
        assert_eq!(ev["outcome"], "released");
        let rb = rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(rb["ok"], true, "{rb}");
        assert_eq!(rb["superseded"], "v2");
        assert_eq!(f.w().active, vec![("v1".to_string(), 100)]);
    }

    #[test]
    fn bootstrap_only_where_allowed() {
        let mut t = target(Kind::Staging);
        let f = empty();
        let mods = worker("request_denied");
        assert!(
            run_plan(&f, &inputs(&t, &mods, None))
                .unwrap_err()
                .contains("bootstrap")
        );
        t.required_bindings.clear();
        t.bootstrap_allowed = true;
        let pl = run_plan(&f, &inputs(&t, &mods, None)).unwrap();
        assert!(pl["previous"].is_null());
        let ev = run_apply(&f, &inputs(&t, &mods, None), &pl).unwrap();
        assert_eq!(ev["outcome"], "released", "{ev}");
        let mut prod = target(Kind::Production);
        prod.bootstrap_allowed = false;
        let mut i = inputs(&prod, &mods, None);
        i.allow_production = true;
        assert!(run_plan(&empty(), &i).unwrap_err().contains("bootstrap"));
    }

    #[test]
    fn evaluate_redirect_and_cache_rules() {
        let c = Check {
            name: "anon".into(),
            method: "GET".into(),
            path: "/".into(),
            headers: vec![],
            body: None,
            expect_status: vec![302],
            location_prefix: Some("https://team.cloudflareaccess.com/cdn-cgi/access/login/".into()),
            body_equals: None,
            cache_control_contains: Some("no-store".into()),
        };
        let mut r = Reply {
            status: 302,
            location: Some("https://team.cloudflareaccess.com/cdn-cgi/access/login/x".into()),
            cache_control: Some("private, no-store".into()),
            body: vec![],
        };
        assert!(evaluate(&c, &r).is_ok());
        r.cache_control = Some("public, max-age=60".into());
        assert!(evaluate(&c, &r).unwrap_err().contains("cache-control"));
        r.cache_control = Some("no-store".into());
        r.location = Some("https://evil.example/cdn-cgi/access/login/".into());
        assert!(evaluate(&c, &r).is_err());
        r.status = 200;
        assert!(evaluate(&c, &r).unwrap_err().contains("status 200"));
    }

    #[test]
    fn target_file_rejects_unsafe_shapes() {
        let base = |patch: &dyn Fn(&mut Value)| {
            let mut doc = json!({"schema":"infra-release-targets-v1","targets":[{
                "name":"p","kind":"production","script":"infra-x",
                "account_sha256":sha256_hex(ACCOUNT.as_bytes()),
                "build":"dashboard","main_module":"worker.js","compatibility_date":"2026-07-30",
                "compatibility_flags":[],
                "modules":[{"name":"worker.js","content_type":"application/javascript+module",
                            "source":"target/edge/worker.js"}],
                "required_bindings":[],"optional_bindings":[],
                "base_url":"https://infra.example","workers_dev":"disabled",
                "bootstrap_allowed":false,"drill_allowed":false,
                "timing":{"settle_seconds":1,"attempts":1,"interval_seconds":1,"confirm_rounds":0},
                "checks":[{"name":"a","method":"GET","path":"/","expect_status":[302]}]}]});
            patch(&mut doc["targets"][0]);
            parse_targets(doc.to_string().as_bytes())
        };
        assert!(base(&|_| {}).is_ok());
        assert!(base(&|t| t["script"] = json!("other-worker")).is_err());
        assert!(base(&|t| t["workers_dev"] = json!("during_probes")).is_err());
        assert!(base(&|t| t["drill_allowed"] = json!(true)).is_err());
        assert!(base(&|t| t["base_url"] = json!("http://infra.example")).is_err());
        assert!(base(&|t| t["modules"][0]["source"] = json!("../etc/passwd")).is_err());
        assert!(base(&|t| t["unknown"] = json!(1)).is_err());
        assert!(base(&|t| t["checks"][0]["headers"] = json!([["cookie", "a\nb"]])).is_err());
    }

    #[test]
    fn evidence_never_contains_token_account_or_raw_bodies() {
        let t = target(Kind::Staging);
        let mut mods = worker("request_denied");
        apply_drill(&t, &mut mods).unwrap();
        let f = healthy();
        let pl = run_plan(&f, &inputs(&t, &mods, Some(DRILL_BROKEN))).unwrap();
        let ev = run_apply(&f, &inputs(&t, &mods, Some(DRILL_BROKEN)), &pl).unwrap();
        for doc in [pl, ev] {
            let s = doc.to_string();
            assert!(!s.contains(TOKEN) && !s.contains(ACCOUNT) && !s.contains("Bearer"));
            assert!(
                !s.contains("release_drill_broken\\\"}"),
                "probe bodies are not stored"
            );
        }
    }

    #[test]
    fn lagging_workers_dev_status_is_rechecked_then_reported() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let pl = run_plan(&f, &inputs(&t, &mods, None)).unwrap();
        let ev = run_apply(&f, &inputs(&t, &mods, None), &pl).unwrap();
        let rb = rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(rb["outcome"], "restored");
        f.w().lag_after_close = 2;
        let v = verify(&t, ACCOUNT, &rb, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        f.w().lag_after_close = 99;
        let v = verify(&t, ACCOUNT, &rb, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["failure"], "workers.dev still enabled after probes");
    }

    #[test]
    fn unreachable_workers_dev_closes_window_and_changes_nothing() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        f.w().unreachable = true;
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert_eq!(err, "workers.dev did not become reachable");
        assert_eq!(f.w().wd, (false, false));
        assert_eq!(deploys(&f), 0);
    }

    #[test]
    fn repository_target_file_is_valid() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../deploy/release/targets.json");
        let targets = parse_targets(&std::fs::read(path).unwrap()).unwrap();
        let staging = targets.iter().filter(|t| t.kind == Kind::Staging);
        assert!(staging.clone().all(|t| t.required_bindings.is_empty()));
        assert!(
            targets
                .iter()
                .any(|t| t.script == "infra-dashboard-staging")
        );
    }
}
