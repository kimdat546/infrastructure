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
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const PLAN_SCHEMA: &str = "infra-release-plan-v2";
pub const EVIDENCE_SCHEMA: &str = "infra-release-evidence-v2";
const PROJECT: &str = "kimdat546/infrastructure";
/// Staging-only fault injection: a real, deployable candidate whose denial body
/// differs, so the body post-check must fail and trigger the automatic rollback.
pub const DRILL_BROKEN: &str = "broken-candidate";
const DRILL_FROM: &str = "request_denied";
const DRILL_TO: &str = "release_drill_broken";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSpec {
    pub name: String,
    pub content_type: String,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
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

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Staging,
    Production,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WorkersDev {
    /// workers.dev and previews must stay off (production custom domain).
    Disabled,
    /// Off at rest; enabled (previews off) only while probes run, then turned
    /// off again and verified off. Staging with synthetic/no data only.
    DuringProbes,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub settle_seconds: u64,
    pub attempts: u32,
    pub interval_seconds: u64,
    pub confirm_rounds: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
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
        if (t.name == "telemetry-staging" || t.script == "infra-telemetry-staging")
            && (t.name != "telemetry-staging"
                || t.script != "infra-telemetry-staging"
                || t.build != "telemetry"
                || t.kind != Kind::Staging
                || t.workers_dev != WorkersDev::DuringProbes
                || t.drill_allowed
                || !t.required_bindings.is_empty()
                || !t.optional_bindings.is_empty())
        {
            return bad("telemetry staging must be isolated, bindingless and non-drill");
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
pub type Deployment = (String, Vec<(String, u32)>);

pub trait Api {
    fn account_matches(&mut self) -> Result<bool, String>;
    fn script_exists(&mut self, script: &str) -> Result<bool, String>;
    /// Versions of the latest deployment with their traffic percentage.
    fn active(&mut self, script: &str) -> Result<Deployment, String>;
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
    fn deploy(&mut self, script: &str, version: &str, message: &str) -> Result<String, String>;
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
    binding_map(live)?;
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
            return Err("unexpected binding or type".into());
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
    let mut names = std::collections::BTreeSet::new();
    for e in expected {
        let name = e["name"].as_str().ok_or("missing module name")?;
        if !names.insert(name) {
            return Err("duplicate module name".into());
        }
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
        && !reply.location.as_deref().is_some_and(|url| {
            url.strip_prefix(prefix.as_str()).is_some_and(|tail| {
                prefix.ends_with('/') || tail.is_empty() || tail.starts_with('?')
            })
        })
    {
        return Err(format!("{}: redirect target differs", check.name));
    }
    if let Some(body) = &check.body_equals
        && reply.body != body.as_bytes()
    {
        return Err(format!("{}: body differs", check.name));
    }
    if let Some(cc) = &check.cache_control_contains
        && !reply.cache_control.as_deref().is_some_and(|v| {
            v.split(',')
                .any(|directive| directive.trim().eq_ignore_ascii_case(cc))
        })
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

pub(crate) const WINDOW_INCIDENT: &str = "probe_window_unconfirmed";
pub(crate) const CLOSE_UNCONFIRMED: &str = "cannot confirm workers.dev and previews both disabled";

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
            // A failed response is not proof that the enable write was rejected.
            let opened = api
                .set_workers_dev(&target.script, true)
                .and_then(|()| {
                    log.push(json!({"step":"workers_dev","enabled":true}));
                    api.workers_dev_base(&target.script)
                })
                .and_then(|base| warm_up(probe, &base, target, log).map(|()| base));
            if opened.is_err() {
                close_window(api, probe, target, log)?;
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
    for attempt in 1..=CLOSE_ATTEMPTS {
        // The write may have succeeded even when its response is lost. Only
        // the independent read of BOTH flags confirms closure.
        let sent = api.set_workers_dev(&target.script, false);
        let observed = api.workers_dev(&target.script);
        if observed == Ok((false, false)) {
            log.push(
                json!({"step":"workers_dev","enabled":false,"previews":false,"attempt":attempt}),
            );
            return Ok(());
        }
        log.push(
            json!({"step":"close_unconfirmed","attempt":attempt,"write_ack":sent.is_ok(),
            "observed":observed.ok()}),
        );
        if attempt < CLOSE_ATTEMPTS {
            probe.sleep(3);
        }
    }
    Err(CLOSE_UNCONFIRMED.into())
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
    bindings: &'a [Binding],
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
    let head = current(api, target)?;
    let active = head.version.as_str();
    if active != id {
        log.push(json!({"step":"active","ok":false,"expected":id,"active":active}));
        return Err("active version is not the expected one".into());
    }
    let v = pinned_version(api, target, id)?;
    check_runtime(target, &v)?;
    check_bindings(target, &v.bindings)?;
    if !same_set(expected_bindings, &v.bindings) {
        return Err("bindings differ from the previous version".into());
    }
    compare_live(expected, &api.content(&target.script, id)?)?;
    log.push(json!({"step":"live_digests","ok":true,"version":id,"number":v.number}));
    run_checks(probe, base, target, log)?;
    expect_current(api, target, &head)
}

// A Worker has one binding per name. Equal cardinality + membership is
// insufficient: [A,A] must not attest [A,B], or even another [A,A].
fn binding_map(rows: &[Binding]) -> Result<BTreeMap<&str, &str>, &'static str> {
    let mut map = BTreeMap::new();
    for b in rows {
        if !ident(&b.name, 64) || !ident(&b.kind, 32) {
            return Err("invalid binding name or type");
        }
        if map.insert(b.name.as_str(), b.kind.as_str()).is_some() {
            return Err("duplicate binding name");
        }
    }
    Ok(map)
}

pub(crate) fn checked_bindings(rows: Vec<Binding>) -> Result<Vec<Binding>, String> {
    binding_map(&rows)?;
    Ok(rows)
}

fn same_set(a: &[Binding], b: &[Binding]) -> bool {
    matches!((binding_map(a), binding_map(b)), (Ok(x), Ok(y)) if x == y)
}

fn bindings_json(b: &[Binding]) -> Value {
    Value::Array(
        b.iter()
            .map(|b| json!({"name": b.name, "type": b.kind}))
            .collect(),
    )
}

fn bindings_from(v: &Value) -> Result<Vec<Binding>, String> {
    let rows = serde_json::from_value(v.clone()).map_err(|_| "invalid recorded bindings")?;
    checked_bindings(rows)
}

pub struct Inputs<'a> {
    pub target: &'a Target,
    pub account_id: &'a str,
    pub commit: &'a str,
    pub modules: &'a [Artifact],
    pub drill: Option<&'a str>,
    pub allow_production: bool,
    /// A recorded, successful staging apply from the operator's local journal.
    pub staging: Option<(&'a Target, &'a Value)>,
}

// Resolve from the approved production identity, never from a caller-selected proof.
pub(crate) fn staging_pair(target: &Target) -> Option<(&'static str, &'static str)> {
    if target.kind != Kind::Production {
        return None;
    }
    match (
        target.name.as_str(),
        target.script.as_str(),
        target.build.as_str(),
    ) {
        ("dashboard", "infra-dashboard", "dashboard") => {
            Some(("dashboard-staging", "infra-dashboard-staging"))
        }
        ("telemetry", "infra-telemetry", "telemetry") => {
            Some(("telemetry-staging", "infra-telemetry-staging"))
        }
        _ => None,
    }
}

// No account access or probing is needed to know that this lane is closed.
pub(crate) fn rollout_lane(command: &str, target: &Target) -> Result<(), String> {
    if matches!(command, "plan" | "apply")
        && target.kind == Kind::Production
        && staging_pair(target).is_none()
    {
        return Err("hold: no approved staging lane for this production target".into());
    }
    Ok(())
}

fn preflight(command: &str, i: &Inputs<'_>, api: &mut dyn Api) -> Result<(), String> {
    if i.target.kind == Kind::Production && !i.allow_production {
        return Err(
            "production target requires separate owner authorization (--allow-production)".into(),
        );
    }
    if !account_hash_ok(i.target, i.account_id) {
        return Err("account does not match the target".into());
    }
    if i.commit.len() != 40
        || !i
            .commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("commit must be a full 40-hex SHA".into());
    }
    match i.drill {
        None => {}
        Some(DRILL_BROKEN) if i.target.drill_allowed => {}
        Some(_) => return Err("drill not allowed for this target".into()),
    }
    rollout_lane(command, i.target)?;
    check_artifacts(i.target, i.modules)?;
    if !api.account_matches()? {
        return Err("credential cannot read the expected account".into());
    }
    Ok(())
}

// Identity and record boundaries are shared by every command. The hash detects
// copying/editing mistakes. It is not a signature by an independent publisher.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Head {
    deployment: String,
    version: String,
}

fn provider_id(value: &str) -> bool {
    ident(value, 64)
        && !(matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn current(api: &mut dyn Api, target: &Target) -> Result<Head, String> {
    let (deployment, traffic) = api.active(&target.script)?;
    let version = single_active(&traffic)?;
    if !provider_id(&deployment) || !provider_id(&version) {
        return Err("missing or invalid platform identity".into());
    }
    Ok(Head {
        deployment,
        version,
    })
}

fn expect_current(api: &mut dyn Api, target: &Target, head: &Head) -> Result<(), String> {
    if current(api, target)? != *head {
        return Err("live state changed since plan or evidence".into());
    }
    Ok(())
}

fn previous_head(previous: &Value) -> Result<Head, String> {
    let deployment = plan_field(previous, "deployment")?;
    let version = plan_field(previous, "version_id")?;
    if previous["verified"] != true || !provider_id(deployment) || !provider_id(version) {
        return Err("invalid verified recovery identity".into());
    }
    Ok(Head {
        deployment: deployment.into(),
        version: version.into(),
    })
}

fn pinned_version(api: &mut dyn Api, target: &Target, id: &str) -> Result<VersionInfo, String> {
    if !provider_id(id) {
        return Err("expected platform version, not a Git revision".into());
    }
    let version = api.version(&target.script, id)?;
    if version.id != id || version.number == 0 {
        return Err("wrong version detail or missing platform number".into());
    }
    Ok(version)
}

pub(crate) fn scope(t: &Target) -> Value {
    json!({
        "project": PROJECT, "target": t.name, "worker": t.script, "stage": t.kind,
        "account_sha256": t.account_sha256, "policy_sha256": sha256_hex(json!(t).to_string().as_bytes())
    })
}

fn record(t: &Target, mut doc: Value) -> Value {
    doc["scope"] = scope(t);
    let hash = sha256_hex(doc.to_string().as_bytes());
    doc["record_sha256"] = json!(hash);
    doc
}

pub(crate) fn validate_record(t: &Target, doc: &Value, schema: &str) -> Result<(), String> {
    if doc["schema"] != schema || doc["scope"] != scope(t) || doc["target"] != t.name {
        return Err("unbound, legacy or wrong-scope release record".into());
    }
    let commit = plan_field(doc, "commit")?;
    let mut copy = doc.clone();
    let sum = copy.as_object_mut().and_then(|o| o.remove("record_sha256"));
    if commit.len() != 40
        || !commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        || sum != Some(json!(sha256_hex(copy.to_string().as_bytes())))
    {
        return Err("invalid release record or source revision".into());
    }
    Ok(())
}

// Production evidence must describe the *same* reviewed build, not a green
// check for another Worker, even another enrolled production lane.
fn staging_gate(i: &Inputs<'_>, api: &mut dyn Api, probe: &mut dyn Probe) -> Result<Value, String> {
    match (i.target.kind, i.staging) {
        (Kind::Staging, None) => Ok(Value::Null),
        (Kind::Production, Some((stage, proof)))
            if staging_pair(i.target) == Some((stage.name.as_str(), stage.script.as_str()))
                && stage.kind == Kind::Staging
                && stage.account_sha256 == i.target.account_sha256
                && stage.build == i.target.build =>
        {
            validate_record(stage, proof, EVIDENCE_SCHEMA)?;
            if proof["command"] != "apply"
                || proof["outcome"] != "released"
                || proof["ok"] != true
                || proof.get("drill") != Some(&Value::Null)
                || proof["commit"] != i.commit
                || proof["modules"] != json!(digests(i.modules))
            {
                return Err("staging release does not cover this candidate".into());
            }
            let checked = verify(stage, i.account_id, proof, api, probe)?;
            if checked["outcome"] == WINDOW_INCIDENT {
                return Err(CLOSE_UNCONFIRMED.into());
            }
            if checked["ok"] != true {
                return Err("current staging checks did not pass".into());
            }
            Ok(proof.clone())
        }
        _ => Err("required matched staging evidence unavailable for this target".into()),
    }
}

/// Read-only plan. Verifies the current version (the rollback target) is
/// healthy before anything changes.
pub fn plan(i: &Inputs<'_>, api: &mut dyn Api, probe: &mut dyn Probe) -> Result<Value, String> {
    preflight("plan", i, api)?;
    let t = i.target;
    let mut log = vec![];
    let previous = if api.script_exists(&t.script)? {
        at_rest(api, t)?;
        let head = current(api, t)?;
        let id = &head.version;
        let v = pinned_version(api, t, id)?;
        check_runtime(t, &v)?;
        check_bindings(t, &v.bindings)?;
        let live = api.content(&t.script, id)?;
        let mods: Vec<Value> = live
            .iter()
            .map(|(n, b)| json!({"name": n, "bytes": b.len(), "sha256": sha256_hex(b)}))
            .collect();
        if mods.is_empty() {
            return Err("no recovery module evidence".into());
        }
        compare_live(&mods, &live)?;
        let base = open_window(api, probe, t, &mut log)?;
        let checked = run_checks(probe, &base, t, &mut log);
        close_window(api, probe, t, &mut log)?;
        checked.map_err(|e| {
            format!("current version failed its post-checks; not a verified rollback target: {e}")
        })?;
        expect_current(api, t, &head)?;
        json!({"version_id": id, "deployment": head.deployment, "number": v.number, "modules": mods,
               "bindings": bindings_json(&v.bindings), "verified": true})
    } else if t.bootstrap_allowed {
        Value::Null
    } else {
        return Err("script does not exist and bootstrap is not allowed".into());
    };
    let staging = staging_gate(i, api, probe)?;
    let doc = json!({
        "schema": PLAN_SCHEMA,
        "staging": staging,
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
    });
    Ok(record(t, doc))
}

fn plan_field<'a>(plan: &'a Value, key: &str) -> Result<&'a str, String> {
    plan[key]
        .as_str()
        .ok_or_else(|| format!("plan field missing: {key}"))
}

fn recovery_bytes(api: &mut dyn Api, t: &Target, previous: &Value) -> Result<Vec<Binding>, String> {
    let head = previous_head(previous)?;
    let v = pinned_version(api, t, &head.version)?;
    check_runtime(t, &v)?;
    check_bindings(t, &v.bindings)?;
    let bindings = bindings_from(&previous["bindings"])?;
    if previous["number"] != v.number || !same_set(&bindings, &v.bindings) {
        return Err("recovery version or bindings changed since plan".into());
    }
    let modules = previous["modules"]
        .as_array()
        .ok_or("missing recovery digests")?;
    if modules.is_empty() {
        return Err("empty recovery digests".into());
    }
    compare_live(modules, &api.content(&t.script, &head.version)?)?;
    Ok(bindings)
}

fn guarded_deploy(
    api: &mut dyn Api,
    t: &Target,
    from: &Head,
    to: &str,
    message: &str,
) -> Result<Head, String> {
    if from.version == to || !provider_id(to) {
        return Err("invalid platform transition".into());
    }
    expect_current(api, t, from)?;
    let deployment = api.deploy(&t.script, to, message)?;
    if !provider_id(&deployment) || deployment == from.deployment {
        return Err("deployment returned no new platform identity".into());
    }
    Ok(Head {
        deployment,
        version: to.into(),
    })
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
    validate_record(t, plan_doc, PLAN_SCHEMA)?;
    if plan_doc["script"] != t.script
        || plan_doc["account_sha256"] != t.account_sha256
        || plan_doc["production"] != (t.kind == Kind::Production)
        || plan_field(plan_doc, "target")? != t.name
        || plan_field(plan_doc, "commit")? != i.commit
        || plan_doc["drill"].as_str() != i.drill
    {
        return Err("plan does not match target/commit/drill".into());
    }
    preflight("apply", i, api)?;
    let planned = plan_doc["modules"]
        .as_array()
        .ok_or("plan modules missing")?
        .clone();
    if Value::Array(digests(i.modules)) != Value::Array(planned.clone()) {
        return Err("rebuilt artifacts do not reproduce the planned digests".into());
    }
    if staging_gate(i, api, probe)? != plan_doc["staging"] {
        return Err("staging proof differs from the plan".into());
    }
    let previous = &plan_doc["previous"];
    let mut log = vec![];
    let tag = &i.commit[..12];
    let message = format!("infra release {} {}", t.name, i.commit);
    let annotations = json!({"workers/message": message, "workers/tag": tag});
    let (head, prev) = if previous.is_null() {
        if !t.bootstrap_allowed || api.script_exists(&t.script)? {
            return Err("live state changed since plan (script now exists)".into());
        }
        let meta = json!({"main_module": t.main_module, "compatibility_date": t.compatibility_date,
            "compatibility_flags": t.compatibility_flags, "bindings": [], "annotations": annotations});
        api.create_script(&t.script, &meta, i.modules)?;
        log.push(json!({"step":"create_script","ok":true}));
        (current(api, t)?, None)
    } else {
        let prev_head = previous_head(previous)?;
        at_rest(api, t)?;
        expect_current(api, t, &prev_head)?;
        let prev_bindings = recovery_bytes(api, t, previous)?;
        let base = open_window(api, probe, t, &mut log)?;
        let checked = run_checks(probe, &base, t, &mut log);
        close_window(api, probe, t, &mut log)?;
        checked?;
        expect_current(api, t, &prev_head)?;
        let inherit: Vec<Value> = prev_bindings
            .iter()
            .map(|b| json!({"name": b.name, "type": "inherit"}))
            .collect();
        let meta = json!({"main_module": t.main_module, "compatibility_date": t.compatibility_date,
            "compatibility_flags": t.compatibility_flags, "bindings": inherit, "annotations": annotations});
        let id = api.upload_version(&t.script, &meta, i.modules)?;
        log.push(json!({"step":"upload_version","ok":true,"version":id}));
        let uploaded = pinned_version(api, t, &id)?;
        check_runtime(t, &uploaded)?;
        if uploaded.number
            <= previous["number"]
                .as_u64()
                .ok_or("invalid previous number")?
            || !same_set(&uploaded.bindings, &prev_bindings)
        {
            return Err("uploaded version number or inherited bindings differ".into());
        }
        compare_live(&planned, &api.content(&t.script, &id)?)?;
        let head = guarded_deploy(api, t, &prev_head, &id, &message)?;
        log.push(json!({"step":"deploy","ok":true,"version":id,"percentage":100}));
        (head, Some((prev_head.version, prev_bindings)))
    };
    let candidate = &head.version;
    let mut restored = Value::Null;
    let mut window_incident = false;
    let base = match open_window(api, probe, t, &mut log) {
        Ok(b) => b,
        Err(e) => {
            window_incident = e == CLOSE_UNCONFIRMED;
            log.push(json!({"step":"probe_window","ok":false,"error":e}));
            String::new()
        }
    };
    let verdict = if base.is_empty() {
        Err("probe window unavailable".to_string())
    } else {
        let want = Expect {
            id: candidate,
            modules: &planned,
            bindings: prev.as_ref().map_or(&[], |p| p.1.as_slice()),
        };
        expect_current(api, t, &head)
            .and_then(|()| verify_version(api, probe, &base, t, want, &mut log))
            .and_then(|()| expect_current(api, t, &head))
    };
    let mut outcome = "released";
    let mut failure = Value::Null;
    if let Err(e) = verdict {
        failure = json!(e);
        outcome = match &prev {
            None => "failed_no_rollback_target",
            Some((prev_id, prev_bindings)) => {
                log.push(json!({"step":"rollback","reason":e,"to":prev_id}));
                let back = recovery_bytes(api, t, previous)
                    .and_then(|_| {
                        let msg = format!("infra release rollback {}", t.name);
                        guarded_deploy(api, t, &head, prev_id, &msg)
                    })
                    .and_then(|back| {
                        restored = json!(back);
                        expect_current(api, t, &back)?;
                        let expected = previous["modules"].as_array().cloned().unwrap_or_default();
                        if base.is_empty() {
                            return Err("probe window unavailable".into());
                        }
                        let want = Expect {
                            id: prev_id,
                            modules: &expected,
                            bindings: prev_bindings,
                        };
                        verify_version(api, probe, &base, t, want, &mut log)?;
                        expect_current(api, t, &back)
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
    if !base.is_empty()
        && let Err(e) = close_window(api, probe, t, &mut log)
    {
        log.push(json!({"step":"close_window","ok":false,"error":e}));
        window_incident = true;
    }
    // Keep the traffic/recovery verdict even if the probe-window incident
    // takes precedence. A prior close failure is never silently downgraded.
    let traffic_outcome = outcome;
    if window_incident {
        outcome = WINDOW_INCIDENT;
    }
    let doc = json!({
        "schema": EVIDENCE_SCHEMA,
        "command": "apply",
        "plan_sha256": plan_doc["record_sha256"],
        "staging_sha256": plan_doc["staging"]["record_sha256"],
        "candidate_head": head,
        "restored_head": restored,
        "target": t.name,
        "script": t.script,
        "account_sha256": t.account_sha256,
        "commit": i.commit,
        "drill": i.drill,
        "modules": planned,
        "candidate": candidate,
        "previous": previous,
        "outcome": outcome,
        "traffic_outcome": traffic_outcome,
        "window_failure": if window_incident { Some(CLOSE_UNCONFIRMED) } else { None },
        "ok": outcome == "released",
        "failure": failure,
        "log": log,
    });
    Ok(record(t, doc))
}

fn evidence_head(evidence: &Value, field: &str, id: &str) -> Result<Head, String> {
    let head: Head = serde_json::from_value(evidence[field].clone())
        .map_err(|_| "missing verified deployment identity")?;
    if head.version != id || !provider_id(&head.version) || !provider_id(&head.deployment) {
        return Err("recorded deployment/version mismatch".into());
    }
    Ok(head)
}

/// Re-verify that the version recorded in evidence is live and healthy.
pub fn verify(
    target: &Target,
    account_id: &str,
    evidence: &Value,
    api: &mut dyn Api,
    probe: &mut dyn Probe,
) -> Result<Value, String> {
    validate_record(target, evidence, EVIDENCE_SCHEMA)?;
    if !account_hash_ok(target, account_id) || evidence["script"] != target.script {
        return Err("evidence/account does not match the target".into());
    }
    if !api.account_matches()? {
        return Err("credential cannot read the expected account".into());
    }
    let (id, modules, bindings) = match evidence["outcome"].as_str() {
        Some("released") if evidence["command"] == "apply" && evidence["ok"] == true => (
            evidence["candidate"].as_str(),
            &evidence["modules"],
            match evidence.get("previous") {
                Some(Value::Null) if target.bootstrap_allowed => vec![],
                Some(p) => bindings_from(&p["bindings"])?,
                None => return Err("missing recorded binding source".into()),
            },
        ),
        Some("restored") if evidence["command"] == "rollback" && evidence["ok"] == true => {
            let b = bindings_from(&evidence["bindings"])?;
            if !same_set(&b, &bindings_from(&evidence["previous"]["bindings"])?) {
                return Err("restored bindings differ from the recovery record".into());
            }
            (evidence["restored"].as_str(), &evidence["modules"], b)
        }
        Some("rolled_back") if evidence["command"] == "apply" => (
            evidence["previous"]["version_id"].as_str(),
            &evidence["previous"]["modules"],
            bindings_from(&evidence["previous"]["bindings"])?,
        ),
        _ => return Err("evidence has no verified live version".into()),
    };
    let id = id.ok_or("evidence version missing")?.to_string();
    let field = if evidence["outcome"] == "released" {
        "candidate_head"
    } else {
        "restored_head"
    };
    let head = evidence_head(evidence, field, &id)?;
    expect_current(api, target, &head)?;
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
        bindings: &bindings,
    };
    let r = verify_version(api, probe, &base, target, want, &mut log)
        .and_then(|()| expect_current(api, target, &head));
    let closed = close_window(api, probe, target, &mut log);
    let doc = json!({"schema": EVIDENCE_SCHEMA, "command": "verify", "target": target.name,
        "script": target.script, "commit": evidence["commit"], "modules": modules,
        "candidate": evidence["candidate"], "previous": evidence["previous"], "head": head,
        "candidate_modules": evidence.get("candidate_modules").unwrap_or(&evidence["modules"]),
        "staging_sha256": evidence["staging_sha256"],
        "source_sha256": evidence["record_sha256"], "plan_sha256": evidence["plan_sha256"],
        "version": id, "ok": r.is_ok() && closed.is_ok(),
        "outcome": if closed.is_err() { WINDOW_INCIDENT } else if r.is_ok() { "ok" } else { "failed" },
        "probe_failure": r.as_ref().err(), "failure": closed.err().or(r.err()), "log": log});
    Ok(record(target, doc))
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
    validate_record(target, evidence, EVIDENCE_SCHEMA)?;
    if !account_hash_ok(target, account_id)
        || evidence["script"] != target.script
        || evidence["account_sha256"] != target.account_sha256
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
    let candidate = plan_field(evidence, "candidate")?;
    let head = evidence_head(evidence, "candidate_head", candidate)?;
    let active = current(api, target)?;
    let superseded = &active.version;
    let mut log = vec![json!({"step":"superseded","version":superseded})];
    if superseded == prev_id {
        return Err("previous version is already active; nothing to roll back".into());
    }
    if active != head {
        return Err("active candidate or deployment differs; refusing stale rollback".into());
    }
    let candidate_modules = evidence["modules"]
        .as_array()
        .ok_or("missing candidate digests")?;
    let live = pinned_version(api, target, candidate)?;
    if !same_set(&live.bindings, &bindings) {
        return Err("active candidate bindings differ from the recovery record".into());
    }
    compare_live(candidate_modules, &api.content(&target.script, candidate)?)?;
    recovery_bytes(api, target, prev)?;
    let msg = format!("infra release rollback {}", target.name);
    let restore = guarded_deploy(api, target, &head, prev_id, &msg);
    let mut restored = Value::Null;
    let checked = restore.and_then(|back| {
        restored = json!(back);
        expect_current(api, target, &back)?;
        log.push(json!({"step":"deploy","ok":true,"version":prev_id,"percentage":100}));
        let base = open_window(api, probe, target, &mut log)?;
        let want = Expect {
            id: prev_id,
            modules: &modules,
            bindings: &bindings,
        };
        let r = verify_version(api, probe, &base, target, want, &mut log)
            .and_then(|()| expect_current(api, target, &back));
        let closed = close_window(api, probe, target, &mut log);
        closed.and(r)
    });
    let doc = json!({"schema": EVIDENCE_SCHEMA, "command": "rollback", "target": target.name,
        "source_sha256": evidence["record_sha256"], "plan_sha256": evidence["plan_sha256"],
        "commit": evidence["commit"], "candidate": candidate, "candidate_head": head,
        "previous": prev, "restored_head": restored, "candidate_modules": candidate_modules,
        "staging_sha256": evidence["staging_sha256"],
        "script": target.script, "account_sha256": target.account_sha256,
        "superseded": superseded, "restored": prev_id,
        "outcome": match &checked {
            Err(e) if e == CLOSE_UNCONFIRMED => WINDOW_INCIDENT,
            Ok(()) => "restored",
            Err(_) => "restore_failed",
        },
        "modules": modules, "bindings": bindings_json(&bindings),
        "ok": checked.is_ok(), "failure": checked.err(), "log": log});
    Ok(record(target, doc))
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
        generation: u64,
        drift_after_deploy: bool,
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
        lose_enable_ack: bool,
        lose_close_ack: bool,
        preview_lingers: bool,
        uploaded_bindings: Option<Vec<Binding>>,
        reject_http: bool,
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
        fn active(&mut self, _: &str) -> Result<Deployment, String> {
            let w = self.w();
            Ok((format!("deployment-{}", w.generation), w.active.clone()))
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
            w.wd = (enabled, !enabled && w.preview_lingers);
            if (enabled && w.lose_enable_ack) || (!enabled && w.lose_close_ack) {
                return Err("synthetic lost response".into());
            }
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
            let inherited = w.uploaded_bindings.take().unwrap_or(prev.bindings);
            w.versions
                .push((version(&id, prev.number + 1, inherited), content));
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
        fn deploy(&mut self, _: &str, id: &str, _: &str) -> Result<String, String> {
            let mut w = self.w();
            w.calls.push(format!("deploy:{id}"));
            if w.fail_deploy_of.as_deref() == Some(id) {
                return Err("deploy failed".into());
            }
            w.active = vec![(id.to_string(), 100)];
            w.generation += 1;
            let deployment = format!("deployment-{}", w.generation);
            if w.drift_after_deploy {
                w.generation += 1;
            }
            Ok(deployment)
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
            let denied = String::from_utf8_lossy(src).contains("request_denied");
            let body = if denied && !w.reject_http {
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
            staging: None,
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
    fn binding_identity_is_symmetric_unique_and_order_independent() {
        let t = target(Kind::Staging);
        let a = t.required_bindings[0].clone();
        let b = t.optional_bindings[0].clone();
        let prior = vec![a.clone(), b.clone()];
        let duplicate = vec![a.clone(), a.clone()];
        let mut conflict = a.clone();
        conflict.kind = b.kind.clone();
        for bad in [duplicate, vec![a.clone(), conflict]] {
            assert!(!same_set(&bad, &prior));
            assert!(!same_set(&prior, &bad));
            assert!(!same_set(&bad, &bad));
            assert!(check_bindings(&t, &bad).is_err());
            assert!(bindings_from(&bindings_json(&bad)).is_err());
        }
        assert!(same_set(&[b, a], &prior));
    }

    #[test]
    fn uploaded_bindings_must_preserve_optional_as_well_as_required_slots() {
        let t = target(Kind::Staging);
        let a = t.required_bindings[0].clone();
        let b = t.optional_bindings[0].clone();
        let mods = worker("request_denied");
        let i = inputs(&t, &mods, None);
        let f = healthy();
        f.w().versions[0].0.bindings = vec![a.clone(), b.clone()];
        let pl = run_plan(&f, &i).unwrap();
        f.w().uploaded_bindings = Some(vec![a.clone(), a.clone()]);
        let err = run_apply(&f, &i, &pl).unwrap_err();
        assert!(err.contains("inherited bindings differ"));
        assert!(f.w().calls.contains(&"upload:v2".to_string()));
        assert_eq!(deploys(&f), 0);
        assert_eq!(f.w().active, [("v1".to_string(), 100)]);

        // An independent release with reordered fields is valid end to end.
        let f = healthy();
        let prior = vec![a.clone(), b.clone()];
        f.w().versions[0].0.bindings = prior.clone();
        f.w().uploaded_bindings = Some(vec![b, a.clone()]);
        let pl = run_plan(&f, &i).unwrap();
        let ev = run_apply(&f, &i, &pl).unwrap();
        assert_eq!(ev["ok"], true);
        let verify_live = || verify(&t, ACCOUNT, &ev, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(verify_live()["ok"], true);
        // Even losing only an optional binding is drift against this receipt.
        f.w().versions[1].0.bindings = vec![a];
        assert_eq!(verify_live()["ok"], false);
        let back = || rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone());
        assert!(back().is_err());
        assert_eq!(deploys(&f), 1);
        f.w().versions[1].0.bindings = prior;
        assert_eq!(back().unwrap()["outcome"], "restored");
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
    fn scope_corruption_and_legacy_cannot_authorize_traffic() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let i = inputs(&t, &mods, None);
        let pl = run_plan(&f, &i).unwrap();
        let ev = run_apply(&f, &i, &pl).unwrap();
        for field in [
            "project",
            "target",
            "stage",
            "worker",
            "account_sha256",
            "policy_sha256",
        ] {
            let mut bad = pl.clone();
            bad["scope"][field] = json!("other");
            assert!(run_apply(&f, &i, &bad).is_err());
            let mut bad = ev.clone();
            bad["scope"][field] = json!("other");
            assert!(verify(&t, ACCOUNT, &bad, &mut f.clone(), &mut f.clone()).is_err());
            assert!(rollback(&t, ACCOUNT, &bad, false, &mut f.clone(), &mut f.clone()).is_err());
        }
        let fields = [
            "schema",
            "commit",
            "candidate",
            "previous",
            "modules",
            "plan_sha256",
        ];
        for field in fields {
            let mut bad = ev.clone();
            bad[field] = Value::Null;
            assert!(rollback(&t, ACCOUNT, &bad, false, &mut f.clone(), &mut f.clone()).is_err());
        }
        let mut bad = pl;
        bad["schema"] = json!("infra-release-plan-v1");
        assert!(run_apply(&f, &i, &bad).is_err());
        assert_eq!(deploys(&f), 1);
    }

    #[test]
    fn newer_deployment_or_same_version_reactivation_refuses_rollback() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let i = inputs(&t, &mods, None);
        let pl = run_plan(&f, &i).unwrap();
        let ev = run_apply(&f, &i, &pl).unwrap();
        f.w().active = vec![("v3".into(), 100)];
        assert!(rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone()).is_err());
        // ABA: a later deployment put exactly the same candidate back.
        f.w().active = vec![("v2".into(), 100)];
        f.w().generation += 1;
        assert!(rollback(&t, ACCOUNT, &ev, false, &mut f.clone(), &mut f.clone()).is_err());
        assert!(verify(&t, ACCOUNT, &ev, &mut f.clone(), &mut f.clone()).is_err());
        f.w().active = vec![("v1".into(), 100)];
        assert!(run_apply(&f, &i, &pl).is_err());
        assert_eq!(deploys(&f), 1);
    }

    #[test]
    fn drift_during_postcheck_never_auto_restores_over_a_later_deployment() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let i = inputs(&t, &mods, None);
        let pl = run_plan(&f, &i).unwrap();
        f.w().drift_after_deploy = true;
        let ev = run_apply(&f, &i, &pl).unwrap();
        assert_eq!(ev["outcome"], "rollback_failed");
        assert_eq!(deploys(&f), 1);
    }

    #[test]
    fn changed_recovery_artifact_or_version_detail_refuses_before_write() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let i = inputs(&t, &mods, None);
        let pl = run_plan(&f, &i).unwrap();
        f.w().versions[0].1[0].1.push(0);
        assert!(run_apply(&f, &i, &pl).is_err());
        assert_eq!(deploys(&f), 0);
        assert!(!provider_id(COMMIT));
    }

    #[test]
    fn matching_stage_required_and_rechecked_before_production() {
        let mut s = target(Kind::Staging);
        s.name = "dashboard-staging".into();
        s.script = "infra-dashboard-staging".into();
        let mut p = target(Kind::Production);
        p.name = "dashboard".into();
        p.script = "infra-dashboard".into();
        let mods = worker("request_denied");
        let stage = healthy();
        let si = inputs(&s, &mods, None);
        let ready = run_apply(&stage, &si, &run_plan(&stage, &si).unwrap()).unwrap();
        let mut i = inputs(&p, &mods, None);
        i.allow_production = true;
        assert!(staging_gate(&i, &mut stage.clone(), &mut stage.clone()).is_err());
        i.staging = Some((&s, &ready));
        assert!(staging_gate(&i, &mut stage.clone(), &mut stage.clone()).is_ok());
        i.commit = "0123456789abcdef0123456789abcdef01234567";
        assert!(staging_gate(&i, &mut stage.clone(), &mut stage.clone()).is_err());
        i.commit = COMMIT;
        stage.w().generation += 1;
        assert!(staging_gate(&i, &mut stage.clone(), &mut stage.clone()).is_err());
        assert_eq!(deploys(&stage), 1);
    }

    struct ReleaseWorld {
        staging: Fake,
        production: Fake,
    }

    impl ReleaseWorld {
        fn worker(&self, script: &str) -> Fake {
            match script {
                "infra-dashboard-staging" | "infra-telemetry-staging" => self.staging.clone(),
                "infra-dashboard" | "infra-telemetry" => self.production.clone(),
                _ => panic!("unexpected Worker"),
            }
        }
    }

    impl Api for ReleaseWorld {
        fn account_matches(&mut self) -> Result<bool, String> {
            Ok(true)
        }
        fn script_exists(&mut self, script: &str) -> Result<bool, String> {
            self.worker(script).script_exists(script)
        }
        fn active(&mut self, script: &str) -> Result<Deployment, String> {
            self.worker(script).active(script)
        }
        fn version(&mut self, script: &str, id: &str) -> Result<VersionInfo, String> {
            self.worker(script).version(script, id)
        }
        fn content(&mut self, script: &str, id: &str) -> Result<Content, String> {
            self.worker(script).content(script, id)
        }
        fn workers_dev(&mut self, script: &str) -> Result<(bool, bool), String> {
            self.worker(script).workers_dev(script)
        }
        fn set_workers_dev(&mut self, script: &str, on: bool) -> Result<(), String> {
            self.worker(script).set_workers_dev(script, on)
        }
        fn workers_dev_base(&mut self, script: &str) -> Result<String, String> {
            self.worker(script).workers_dev_base(script)
        }
        fn upload_version(
            &mut self,
            script: &str,
            meta: &Value,
            m: &[Artifact],
        ) -> Result<String, String> {
            self.worker(script).upload_version(script, meta, m)
        }
        fn create_script(&mut self, _: &str, _: &Value, _: &[Artifact]) -> Result<(), String> {
            panic!("no production bootstrap")
        }
        fn deploy(&mut self, script: &str, id: &str, message: &str) -> Result<String, String> {
            self.worker(script).deploy(script, id, message)
        }
    }

    struct ReleaseProbe {
        staging: Fake,
        access_ok: bool,
    }

    impl Probe for ReleaseProbe {
        fn send(&mut self, base: &str, check: &Check) -> Result<Reply, String> {
            if base == "https://staging.example" {
                return self.staging.send(base, check);
            }
            assert_eq!(base, "https://infra.example");
            Ok(Reply {
                status: if self.access_ok { 302 } else { 200 },
                location: Some("https://access.example/login/dashboard?next=%2F".into()),
                ..Reply::default()
            })
        }
        fn sleep(&mut self, _: u64) {}
    }

    #[test]
    fn production_uses_its_own_access_gate_and_exact_staged_artifact() {
        let mut s = target(Kind::Staging);
        s.name = "dashboard-staging".into();
        s.script = "infra-dashboard-staging".into();
        let mut p = target(Kind::Production);
        p.name = "dashboard".into();
        p.script = "infra-dashboard".into();
        p.checks[0].expect_status = vec![302];
        p.checks[0].location_prefix = Some("https://access.example/login/dashboard".into());
        p.checks[0].body_equals = None;
        p.checks[0].cache_control_contains = None;
        let mut api = ReleaseWorld {
            staging: healthy(),
            production: healthy(),
        };
        let mut probe = ReleaseProbe {
            staging: api.staging.clone(),
            access_ok: true,
        };
        let mods = worker("request_denied");
        let si = inputs(&s, &mods, None);
        let sp = plan(&si, &mut api, &mut probe).unwrap();
        let proof = apply(&si, &sp, &mut api, &mut probe).unwrap();
        let mut pi = inputs(&p, &mods, None);
        pi.allow_production = true;
        pi.staging = Some((&s, &proof));
        let pp = plan(&pi, &mut api, &mut probe).unwrap();
        for cmd in ["plan", "apply"] {
            api.staging.w().lag_after_close = 99;
            let blocked = match cmd {
                "plan" => plan(&pi, &mut api, &mut probe),
                _ => apply(&pi, &pp, &mut api, &mut probe),
            };
            assert_eq!(blocked.unwrap_err(), CLOSE_UNCONFIRMED);
            assert!(api.production.w().calls.is_empty());
            // Reset the simulated lag between the independent cases.
            api.staging.w().stale_wd_reads = 0;
        }
        probe.access_ok = false;
        assert!(apply(&pi, &pp, &mut api, &mut probe).is_err());
        assert_eq!(deploys(&api.production), 0);
        probe.access_ok = true;
        let ev = apply(&pi, &pp, &mut api, &mut probe).unwrap();
        assert_eq!(ev["staging_sha256"], proof["record_sha256"]);
        assert_eq!(ev["ok"], true);
        assert_eq!(
            verify(&p, ACCOUNT, &ev, &mut api, &mut probe).unwrap()["ok"],
            true
        );
        let rb = rollback(&p, ACCOUNT, &ev, true, &mut api, &mut probe).unwrap();
        assert_eq!(rb["outcome"], "restored");
        assert_eq!(
            verify(&p, ACCOUNT, &rb, &mut api, &mut probe).unwrap()["ok"],
            true
        );
    }

    fn manifest_target(name: &str) -> Target {
        parse_targets(include_bytes!("../../../deploy/release/targets.json"))
            .unwrap()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap()
    }

    struct ReceiverProbe;

    impl Probe for ReceiverProbe {
        fn send(&mut self, base: &str, check: &Check) -> Result<Reply, String> {
            let status = if base == "https://staging.example" {
                403
            } else {
                assert_eq!(base, "https://telemetry.hypercoding.dev");
                match (check.method.as_str(), check.path.as_str()) {
                    ("GET", "/v1/stable/thinkpad-e480") => 204,
                    ("POST", "/v1/samples") => 400,
                    ("GET", "/" | "/v1/samples") => 403,
                    _ => panic!("unexpected production probe"),
                }
            };
            Ok(Reply {
                status,
                cache_control: Some("no-store".into()),
                ..Reply::default()
            })
        }
        fn sleep(&mut self, _: u64) {}
    }

    #[test]
    fn telemetry_bootstrap_and_bound_promotion_recheck_the_limited_stage() {
        let mut s = manifest_target("telemetry-staging");
        let mut p = manifest_target("telemetry");
        s.account_sha256 = sha256_hex(ACCOUNT.as_bytes());
        p.account_sha256 = s.account_sha256.clone();
        let mut mods = worker("fixture receiver");
        mods[0].name = "receiver.js".into();
        let stage = empty();
        let si = inputs(&s, &mods, None);
        let sp = plan(&si, &mut stage.clone(), &mut ReceiverProbe).unwrap();
        assert_eq!(sp["previous"], Value::Null);
        let ready = apply(&si, &sp, &mut stage.clone(), &mut ReceiverProbe).unwrap();
        assert_eq!(ready["outcome"], "released");
        assert_eq!(stage.w().wd, (false, false));
        let mut api = ReleaseWorld {
            staging: stage.clone(),
            production: healthy(),
        };
        api.production.w().versions[0].1[0].0 = "receiver.js".into();
        let mut i = inputs(&p, &mods, None);
        i.allow_production = true;
        assert!(plan(&i, &mut api, &mut ReceiverProbe).is_err());
        i.staging = Some((&s, &ready));

        // Re-seal test receipts, so refusal is not just an invalid record checksum.
        for (field, value) in [
            ("commit", json!("1111111111111111111111111111111111111111")),
            ("modules", json!([])),
            ("command", json!("verify")),
            ("schema", json!("infra-release-evidence-v1")),
            ("drill", json!(DRILL_BROKEN)),
            ("outcome", json!("rolled_back")),
            ("ok", json!(false)),
        ] {
            let mut copy = ready.clone();
            copy.as_object_mut().unwrap().remove("record_sha256");
            copy[field] = value;
            let bad = record(&s, copy);
            let candidate = Inputs {
                staging: Some((&s, &bad)),
                ..i
            };
            assert!(
                plan(&candidate, &mut api, &mut ReceiverProbe).is_err(),
                "{field}"
            );
        }
        let mut other = s.clone();
        other.account_sha256 = "0".repeat(64);
        let foreign = Inputs {
            staging: Some((&other, &ready)),
            ..i
        };
        assert!(plan(&foreign, &mut api, &mut ReceiverProbe).is_err());
        let dashboard = manifest_target("dashboard");
        let dash_stage = manifest_target("dashboard-staging");
        let cross = Inputs {
            target: &dashboard,
            ..i
        };
        assert!(staging_gate(&cross, &mut api, &mut ReceiverProbe).is_err());
        let cross = Inputs {
            staging: Some((&dash_stage, &ready)),
            ..i
        };
        assert!(staging_gate(&cross, &mut api, &mut ReceiverProbe).is_err());
        let unknown = Target {
            name: "other".into(),
            ..p.clone()
        };
        for command in ["plan", "apply"] {
            let err = rollout_lane(command, &unknown).unwrap_err();
            assert!(err.starts_with("hold:"));
        }
        let pp = plan(&i, &mut api, &mut ReceiverProbe).unwrap();
        stage.w().versions[0].0.bindings.push(machines());
        assert!(plan(&i, &mut api, &mut ReceiverProbe).is_err());
        assert!(apply(&i, &pp, &mut api, &mut ReceiverProbe).is_err());
        assert!(api.production.w().calls.is_empty());
        stage.w().versions[0].0.bindings.clear();
        let ev = apply(&i, &pp, &mut api, &mut ReceiverProbe).unwrap();
        assert_eq!(ev["staging_sha256"], ready["record_sha256"]);
        assert_eq!(ev["ok"], true);
        assert_eq!(stage.w().wd, (false, false));
    }

    #[test]
    fn telemetry_stage_manifest_refuses_any_declared_binding() {
        for key in ["optional_bindings", "required_bindings"] {
            let mut t = json!(manifest_target("telemetry-staging"));
            t[key] = json!([{"name": "UNEXPECTED", "type": "secret_text"}]);
            let doc = json!({"schema":"infra-release-targets-v1","targets":[t]});
            assert!(parse_targets(doc.to_string().as_bytes()).is_err(), "{key}");
        }
    }

    #[test]
    fn target_specific_health_and_access_rules_are_not_interchangeable() {
        let bytes = include_bytes!("../../../deploy/release/targets.json");
        let targets = parse_targets(bytes).unwrap();
        let checks = |name: &str| &targets.iter().find(|t| t.name == name).unwrap().checks;
        let reply = |status| Reply {
            status,
            ..Reply::default()
        };
        for c in checks("dashboard") {
            assert!(evaluate(c, &reply(200)).is_err());
            assert!(evaluate(c, &reply(302)).is_err());
        }
        let health = checks("telemetry")
            .iter()
            .find(|c| c.path.starts_with("/v1/stable/"))
            .unwrap();
        assert!(evaluate(health, &reply(204)).is_err());
        for c in checks("dashboard-staging") {
            assert!(evaluate(c, &reply(403)).is_err());
        }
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
        prod.name = "dashboard".into();
        prod.script = "infra-dashboard".into();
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
        assert_eq!(v["failure"], CLOSE_UNCONFIRMED);
        assert_eq!(v["outcome"], WINDOW_INCIDENT);
    }

    #[test]
    fn lost_enable_response_still_closes_and_confirms_even_without_close_ack() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        f.w().lose_enable_ack = true;
        f.w().lose_close_ack = true;
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert_eq!(err, "synthetic lost response");
        assert_eq!(f.w().calls, ["wd:true", "wd:false"]);
        assert_eq!(f.w().wd, (false, false));
        f.w().preview_lingers = true;
        let err = run_plan(&f, &inputs(&t, &mods, None)).unwrap_err();
        assert_eq!(err, CLOSE_UNCONFIRMED);
        assert_eq!(f.w().wd, (false, true));
        assert_eq!(deploys(&f), 0);
    }

    #[test]
    fn verify_preserves_probe_error_but_escalates_unconfirmed_preview_closure() {
        let t = target(Kind::Staging);
        let mods = worker("request_denied");
        let f = healthy();
        let i = inputs(&t, &mods, None);
        let ev = run_apply(&f, &i, &run_plan(&f, &i).unwrap()).unwrap();
        f.w().reject_http = true;
        f.w().preview_lingers = true;
        let v = verify(&t, ACCOUNT, &ev, &mut f.clone(), &mut f.clone()).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["outcome"], WINDOW_INCIDENT);
        assert_eq!(v["failure"], CLOSE_UNCONFIRMED);
        assert!(v["probe_failure"].as_str().unwrap().contains("post-check"));
        assert_eq!(deploys(&f), 1);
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
