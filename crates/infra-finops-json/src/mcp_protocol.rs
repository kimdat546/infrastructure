//! Native, stateless MCP request boundary. No HTTP listener, deployed Worker,
//! OAuth issuance or live sender. Platform adapters must supply trusted settings,
//! verified request framing, bounded streamed body and transport deadlines.
use crate::mcp_auth::{self, ClientKind, Config, Deny, JwksReply, Mode};
use crate::mcp_clients::{self, AuthServer};
use crate::mcp_inbox;
use crate::mcp_policy::{self, DiscoveryConfig, DiscoveryFailed};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Latest first. Older revisions are accepted for clients that have not moved to
/// the newest spec yet (Claude Code, Codex, other Streamable HTTP clients).
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const VERSION: &str = VERSIONS[0];
const META: &str = "/.well-known/oauth-protected-resource/mcp";
const META_ROOT: &str = "/.well-known/oauth-protected-resource";
const AS_META: &str = "/.well-known/oauth-authorization-server";
const MAX_BODY: usize = 16_384;
const MAX_SAFE: i64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    ReadOnly,
    Baseline,
    Diagnostic,
}

pub struct Settings<'a> {
    /// Infrastructure read tools (`READ_ENABLED`).
    pub enabled: bool,
    /// Agent inbox tools (`INBOX_ENABLED`), independent of `enabled`.
    pub inbox_enabled: bool,
    /// Trusted `(agent name, verified client id)` pairs allowed to use the inbox.
    pub inbox_agents: &'a [(&'a str, &'a str)],
    pub mode: Mode,
    pub profile: Profile,
    pub resource: &'a str,
    pub issuer: &'a str,
    pub audience: &'a str,
    pub owner: &'a str,
    pub jwks: Option<&'a Value>,
    pub remote_jwks: bool,
    pub docker_read_enabled: bool,
    pub docker_discovery_enabled: bool,
    pub credentials_configured: bool,
    pub diagnostics_enabled: bool,
    /// Access mode: allowlisted service-token Client IDs for headless agents.
    pub service_tokens: &'a [&'a str],
    /// OAuth mode: same-origin authorization server metadata, if one is hosted.
    pub authorization_server: Option<&'a AuthServer<'a>>,
    pub dcr_enabled: bool,
}

/// Per-client admission. Returns `Err(retry_after_seconds)` when limited.
pub trait RateLimiter {
    fn admit(&mut self, client_id: &str, now: u64) -> Result<(), u64>;
}

/// Fixed-window limiter keyed by verified client id with bounded state. In a
/// Worker this is per-isolate (best effort); a global limiter is an adapter choice.
pub struct FixedWindow {
    limit: u32,
    window: u64,
    max_clients: usize,
    overrides: BTreeMap<String, u32>,
    state: BTreeMap<String, (u64, u32)>,
}
impl FixedWindow {
    pub fn new(limit: u32, window_secs: u64, max_clients: usize) -> Option<Self> {
        (limit > 0 && (1..=3600).contains(&window_secs) && (1..=4096).contains(&max_clients)).then(
            || Self {
                limit,
                window: window_secs,
                max_clients,
                overrides: BTreeMap::new(),
                state: BTreeMap::new(),
            },
        )
    }
    /// Per-client limit (e.g. lower for a headless service token).
    pub fn with_override(mut self, client_id: &str, limit: u32) -> Option<Self> {
        (limit > 0 && mcp_auth::client_identifier(client_id) && self.overrides.len() < 64).then(
            || {
                self.overrides.insert(client_id.to_owned(), limit);
                self
            },
        )
    }
}
impl RateLimiter for FixedWindow {
    fn admit(&mut self, client_id: &str, now: u64) -> Result<(), u64> {
        let start = now - now % self.window;
        let retry = start + self.window - now;
        let limit = self.overrides.get(client_id).copied().unwrap_or(self.limit);
        if !self.state.contains_key(client_id) && self.state.len() >= self.max_clients {
            self.state.retain(|_, (s, _)| *s == start);
            if self.state.len() >= self.max_clients {
                return Err(retry); // fail closed rather than evicting active clients
            }
        }
        let entry = self.state.entry(client_id.to_owned()).or_insert((start, 0));
        if entry.0 != start {
            *entry = (start, 0);
        }
        if entry.1 >= limit {
            return Err(retry);
        }
        entry.1 += 1;
        Ok(())
    }
}

/// One record per request. Contains only bounded enums and the signed client id;
/// never tokens, headers, bodies or tool output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Audit {
    pub at: u64,
    pub client_id: Option<String>,
    pub client_kind: Option<ClientKind>,
    pub http_method: &'static str,
    pub route: &'static str,
    pub rpc_method: Option<&'static str>,
    pub tool: Option<&'static str>,
    pub status: u16,
    pub outcome: &'static str,
}
impl Audit {
    pub fn to_json(&self) -> Value {
        json!({"at":self.at,"client_id":self.client_id,
            "client_kind":self.client_kind.map(ClientKind::as_str).unwrap_or("unauthenticated"),
            "http_method":self.http_method,"route":self.route,"rpc_method":self.rpc_method,
            "tool":self.tool,"status":self.status,"outcome":self.outcome})
    }
}
fn known_http(m: &str) -> &'static str {
    match m {
        "GET" => "GET",
        "POST" => "POST",
        "DELETE" => "DELETE",
        "PUT" => "PUT",
        "OPTIONS" => "OPTIONS",
        _ => "OTHER",
    }
}
fn known_rpc(m: &str) -> &'static str {
    match m {
        "initialize" => "initialize",
        "ping" => "ping",
        "tools/list" => "tools/list",
        "tools/call" => "tools/call",
        "notifications/initialized" => "notifications/initialized",
        m if m.starts_with("notifications/") => "notifications/other",
        _ => "unknown",
    }
}

pub struct Request<'a> {
    pub method: &'a str,
    pub target: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: Option<&'a [u8]>,
}

pub struct Response {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Value>,
    /// Internal fixed enum only; never serialized in HTTP response.
    pub diagnostic: Option<Deny>,
    /// Sink-only record for the adapter's audit log; never sent to the client.
    pub audit: Audit,
    /// Validated inbox call awaiting execution by the adapter's store; the
    /// HTTP body is produced by [`finish_inbox`].
    pub inbox: Option<InboxCall>,
}

/// An authenticated, rate-limited and validated inbox tool call.
#[derive(Debug, Clone, PartialEq)]
pub struct InboxCall {
    pub rpc_id: Value,
    pub tool: &'static str,
    pub actor: String,
    pub now: u64,
    pub statements: Vec<mcp_inbox::Stmt>,
}

/// Build the final JSON-RPC response for an executed inbox call. `results` is
/// `None` when the store failed; the audit outcome is updated accordingly.
pub fn finish_inbox(call: &InboxCall, results: Option<&[Value]>, mut audit: Audit) -> Response {
    let payload = match results {
        Some(rows) => mcp_inbox::render(call.tool, &call.actor, call.now, rows),
        None => json!({"error":"store_unavailable"}),
    };
    let is_error = payload.get("error").is_some();
    let mut r = rpc(
        &call.rpc_id,
        json!({"content":[{"type":"text","text":payload.to_string()}],"isError":is_error}),
    );
    audit.status = 200;
    audit.outcome = match (results.is_some(), is_error) {
        (false, _) => "store_error",
        (true, true) => "tool_error",
        (true, false) => "ok",
    };
    r.audit = audit;
    r
}

fn response(status: u16, body: Option<Value>) -> Response {
    let mut headers = BTreeMap::from([
        ("cache-control".into(), "no-store".into()),
        ("x-content-type-options".into(), "nosniff".into()),
    ]);
    if body.is_some() {
        headers.insert(
            "content-type".into(),
            "application/json; charset=utf-8".into(),
        );
    }
    Response {
        status,
        headers,
        body,
        diagnostic: None,
        audit: Audit::default(),
        inbox: None,
    }
}
fn problem(status: u16, code: &str) -> Response {
    response(status, Some(json!({"error":code})))
}
fn rpc(id: &Value, result: Value) -> Response {
    response(200, Some(json!({"jsonrpc":"2.0","id":id,"result":result})))
}
fn rpc_error(status: u16, id: &Value, code: i32, message: &str) -> Response {
    response(
        status,
        Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})),
    )
}
fn invalid_params(id: &Value) -> Response {
    rpc_error(200, id, -32602, "Invalid params")
}
fn empty_object(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.is_empty())
}
fn origin_of(resource: &str) -> Option<&str> {
    let origin = resource.strip_suffix("/mcp")?;
    let host = origin.strip_prefix("https://")?;
    (!host.contains('/') && mcp_auth::https(resource)).then_some(origin)
}
fn headers<'a>(pairs: &'a [(&'a str, &'a str)]) -> Option<BTreeMap<String, &'a str>> {
    if pairs.len() > 64 {
        return None;
    }
    let mut out = BTreeMap::new();
    for &(key, value) in pairs {
        if key.is_empty()
            || key.len() > 128
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.len() > 16_384
            || value.bytes().any(|b| b < 32 && b != b'\t' || b == 127)
            || out.insert(key.to_ascii_lowercase(), value.trim()).is_some()
        {
            return None;
        }
    }
    Some(out)
}
fn media(v: &str) -> String {
    v.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}
fn tools(s: &Settings<'_>) -> Value {
    let mut entries = Vec::new();
    let read: &[&str] = if s.enabled {
        &["get_system_status", "docker_discovery_summary"]
    } else {
        &[]
    };
    for &name in read {
        let discovery = name == "docker_discovery_summary";
        let description = if !discovery {
            "Read development builder configuration; execution remains disabled."
        } else if s.profile == Profile::ReadOnly {
            "Read sanitized Docker API capability and inventory counts when explicitly enabled; never mutate a sandbox."
        } else {
            "Report that Docker discovery is disabled in this transport candidate."
        };
        entries.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":{},"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":discovery&&s.profile==Profile::ReadOnly},
            "securitySchemes":[{"type":"oauth2","scopes":if s.mode==Mode::Access {vec![]}else{vec!["infra:read"]}}]}));
    }
    if s.inbox_enabled {
        entries.extend(mcp_inbox::descriptors());
    }
    json!({"tools":entries})
}
fn challenge(s: &Settings<'_>, origin: &str, reason: Deny) -> Response {
    let mut r = problem(401, "unauthorized");
    let value = if s.mode == Mode::Access {
        "Bearer error=\"invalid_token\"".into()
    } else {
        format!("Bearer resource_metadata=\"{origin}{META}\", scope=\"infra:read\"")
    };
    r.headers.insert("www-authenticate".into(), value);
    if s.mode == Mode::Access && s.profile == Profile::Diagnostic && s.diagnostics_enabled {
        r.diagnostic = Some(reason);
    }
    r
}
fn assertion_shape(v: &str) -> bool {
    v.len() <= 16_384
        && v.split('.').count() == 3
        && v.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        })
}

/// Only the configured public JWKS route may be passed to the first closure.
/// The discovery closure may be called once, only after real signature
/// verification, owner/read scope and both independent server-side flags.
#[cfg(not(target_arch = "wasm32"))]
pub fn handle(
    s: &Settings<'_>,
    request: &Request<'_>,
    now: u64,
    limiter: &mut dyn RateLimiter,
    fetch_jwks: impl FnOnce(&str) -> Option<JwksReply>,
    discover: impl FnOnce() -> Result<Value, DiscoveryFailed>,
) -> Response {
    handle_with(
        s,
        request,
        now,
        limiter,
        fetch_jwks,
        discover,
        &mcp_auth::ring_rs256,
    )
}

/// [`handle`] with an injected RS256 primitive for platform adapters (Workers).
pub fn handle_with(
    s: &Settings<'_>,
    request: &Request<'_>,
    now: u64,
    limiter: &mut dyn RateLimiter,
    fetch_jwks: impl FnOnce(&str) -> Option<JwksReply>,
    discover: impl FnOnce() -> Result<Value, DiscoveryFailed>,
    rs256: mcp_auth::RsaVerify<'_>,
) -> Response {
    let mut audit = Audit {
        at: now,
        http_method: known_http(request.method),
        route: "other",
        ..Audit::default()
    };
    let ports = Ports {
        limiter,
        rs256,
        audit: &mut audit,
    };
    let mut r = inner(s, request, now, ports, fetch_jwks, discover);
    audit.status = r.status;
    audit.outcome = match r.status {
        _ if r.inbox.is_some() => "pending",
        429 => "rate_limited",
        401 => "unauthorized",
        503 => "not_configured",
        200 if r.body.as_ref().is_some_and(|b| b.get("error").is_some()) => "rpc_error",
        200 if r
            .body
            .as_ref()
            .is_some_and(|b| b["result"]["isError"] == true) =>
        {
            "tool_error"
        }
        200..=299 => "ok",
        _ => "rejected",
    };
    r.audit = audit;
    r
}

struct Ports<'p> {
    limiter: &'p mut dyn RateLimiter,
    rs256: mcp_auth::RsaVerify<'p>,
    audit: &'p mut Audit,
}

fn inner(
    s: &Settings<'_>,
    request: &Request<'_>,
    now: u64,
    ports: Ports<'_>,
    fetch_jwks: impl FnOnce(&str) -> Option<JwksReply>,
    discover: impl FnOnce() -> Result<Value, DiscoveryFailed>,
) -> Response {
    let Ports {
        limiter,
        rs256,
        audit,
    } = ports;
    let Some(origin) = origin_of(s.resource).filter(|_| s.enabled || s.inbox_enabled) else {
        return problem(503, "not_configured");
    };
    let static_keys = s.jwks.unwrap_or(&Value::Null);
    let config = Config {
        mode: s.mode,
        issuer: s.issuer,
        audience: s.audience,
        owner: s.owner,
        jwks: static_keys,
        service_tokens: s.service_tokens,
    };
    let as_meta = s.authorization_server.map(|a| {
        (a.issuer.trim_end_matches('/') == origin && a.issuer == s.issuer)
            .then(|| mcp_clients::authorization_server_metadata(a, s.dcr_enabled))
            .flatten()
    });
    if !mcp_auth::config_valid(&config, now)
        || (s.mode == Mode::Access && (s.authorization_server.is_some() || s.dcr_enabled))
        || (s.inbox_enabled && (s.mode != Mode::Access || !mcp_inbox::agents_valid(s.inbox_agents)))
        || matches!(as_meta, Some(None))
        || (s.dcr_enabled && s.authorization_server.is_none())
        || (s.mode == Mode::OAuth && s.audience != s.resource)
        || (s.remote_jwks && s.mode != Mode::Access)
        || (!s.remote_jwks
            && (mcp_auth::keys(static_keys).is_none() || static_keys.to_string().len() > 32_768))
    {
        return problem(503, "not_configured");
    }
    let Some(h) = headers(request.headers) else {
        return problem(400, "invalid_headers");
    };
    let get = |key: &str| h.get(key).copied();
    let Some(path) = request
        .target
        .strip_prefix(origin)
        .filter(|p| p.starts_with('/'))
    else {
        return problem(403, "forbidden");
    };
    if get("origin").is_some_and(|v| v != origin) {
        return problem(403, "forbidden");
    }
    if path.contains(['?', '#']) {
        return problem(404, "not_found");
    }
    if s.mode == Mode::OAuth && matches!(path, META | META_ROOT) && request.method == "GET" {
        audit.route = "metadata";
        return response(
            200,
            Some(
                json!({"resource":s.audience,"authorization_servers":[s.issuer],
            "scopes_supported":["infra:read"],"bearer_methods_supported":["header"]}),
            ),
        );
    }
    if let (Mode::OAuth, AS_META, "GET", Some(Some(m))) = (s.mode, path, request.method, &as_meta) {
        audit.route = "metadata";
        return response(200, Some(m.clone()));
    }
    if path != "/mcp" {
        return problem(404, "not_found");
    }
    audit.route = "mcp";
    let authorization = if s.mode == Mode::Access {
        get("cf-access-jwt-assertion")
    } else {
        get("authorization")
    };
    let remote = if s.remote_jwks && authorization.is_some_and(assertion_shape) {
        mcp_auth::load_access_jwks(s.issuer, fetch_jwks)
    } else {
        None
    };
    let config = Config {
        jwks: if s.remote_jwks {
            remote.as_ref().unwrap_or(&Value::Null)
        } else {
            static_keys
        },
        ..config
    };
    let verified = match mcp_auth::verify_with(authorization, &config, now, rs256) {
        Ok(i) => i,
        Err(reason) => return challenge(s, origin, reason),
    };
    let identity = verified.read_identity();
    audit.client_id = Some(verified.client_id().to_owned());
    audit.client_kind = Some(verified.kind());
    if let Err(retry) = limiter.admit(verified.client_id(), now) {
        let mut r = problem(429, "rate_limited");
        r.headers
            .insert("retry-after".into(), retry.max(1).to_string());
        return r;
    }
    if request.method != "POST" {
        let mut r = response(405, None);
        r.headers.insert("allow".into(), "POST".into());
        return r;
    }
    if get("mcp-session-id").is_some() {
        return problem(400, "sessions_unsupported");
    }
    let version = get("mcp-protocol-version");
    if version.is_some_and(|v| !VERSIONS.contains(&v)) {
        return problem(400, "unsupported_protocol");
    }
    if get("content-type").map(media).as_deref() != Some("application/json") {
        return problem(415, "unsupported_media");
    }
    let accept: Vec<_> = get("accept").unwrap_or("").split(',').map(media).collect();
    if !accept.iter().any(|v| v == "application/json")
        || !accept.iter().any(|v| v == "text/event-stream")
    {
        return problem(406, "not_acceptable");
    }
    if get("content-length").is_some_and(|v| {
        v.is_empty()
            || !v.bytes().all(|b| b.is_ascii_digit())
            || v.parse::<usize>().map_or(true, |n| n > MAX_BODY)
    }) || request.body.is_some_and(|b| b.len() > MAX_BODY)
    {
        return problem(413, "too_large");
    }
    let Some(msg) = request
        .body
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
    else {
        return rpc_error(400, &Value::Null, -32700, "Parse error");
    };
    let Some(method) = msg["method"]
        .as_str()
        .filter(|_| msg.is_object() && msg["jsonrpc"] == "2.0")
    else {
        return rpc_error(400, &Value::Null, -32600, "Invalid Request");
    };
    audit.rpc_method = Some(known_rpc(method));
    let Some(id) = msg.get("id") else {
        return if method.starts_with("notifications/") {
            response(202, None)
        } else {
            rpc_error(400, &Value::Null, -32600, "Invalid Request")
        };
    };
    if !id
        .as_i64()
        .is_some_and(|n| (-MAX_SAFE..=MAX_SAFE).contains(&n))
        && !id.as_str().is_some_and(|s| s.len() <= 128)
    {
        return rpc_error(400, &Value::Null, -32600, "Invalid Request");
    }
    if method == "initialize" {
        let Some(requested) = msg["params"]["protocolVersion"]
            .as_str()
            .filter(|_| msg["params"].is_object())
        else {
            return invalid_params(id);
        };
        // Spec negotiation: echo a supported version, otherwise offer the latest.
        let negotiated = VERSIONS
            .iter()
            .find(|v| **v == requested)
            .unwrap_or(&VERSION);
        return rpc(
            id,
            json!({"protocolVersion":negotiated,"capabilities":{"tools":{"listChanged":false}},
            "serverInfo":{"name":"infrastructure-mcp","version":"0.1.0"}}),
        );
    }
    if version.is_none() {
        return problem(400, "protocol_header_required");
    }
    match method {
        "ping" => rpc(id, json!({})),
        "tools/list" => {
            if msg.get("params").is_some_and(|p| !empty_object(p)) {
                invalid_params(id)
            } else {
                rpc(id, tools(s))
            }
        }
        "tools/call" => {
            let p = &msg["params"];
            let Some(params) = p.as_object() else {
                return invalid_params(id);
            };
            if params
                .keys()
                .any(|k| !matches!(k.as_str(), "name" | "arguments" | "_meta"))
            {
                return invalid_params(id);
            }
            if let Some(tool) = p["name"].as_str().and_then(mcp_inbox::canonical) {
                audit.tool = Some(tool);
                if !s.inbox_enabled {
                    return problem(503, "inbox_disabled");
                }
                let tool_error = |v: Value| {
                    rpc(
                        id,
                        json!({"content":[{"type":"text","text":v.to_string()}],"isError":true}),
                    )
                };
                // The actor is derived from the signed client id only.
                let Some(actor) = mcp_inbox::actor(s.inbox_agents, verified.client_id()) else {
                    return tool_error(json!({"error":"inbox_forbidden"}));
                };
                let op = match mcp_inbox::parse(tool, p.get("arguments"), s.inbox_agents) {
                    Ok(op) => op,
                    Err(mcp_inbox::Invalid(field)) => {
                        return tool_error(json!({"error":"invalid_argument","field":field}));
                    }
                };
                let mut r = response(200, None);
                r.inbox = Some(InboxCall {
                    rpc_id: id.clone(),
                    tool,
                    actor: actor.to_owned(),
                    now,
                    statements: mcp_inbox::plan(&op, actor, now),
                });
                return r;
            }
            let Some(name) = p["name"]
                .as_str()
                .filter(|v| matches!(*v, "get_system_status" | "docker_discovery_summary"))
            else {
                return invalid_params(id);
            };
            audit.tool = Some(if name == "get_system_status" {
                "get_system_status"
            } else {
                "docker_discovery_summary"
            });
            if !s.enabled {
                return problem(503, "read_disabled");
            }
            if p.get("arguments").is_some_and(|a| !empty_object(a)) {
                return invalid_params(id);
            }
            let result = if name == "get_system_status" {
                mcp_policy::public_status(Some(&identity), s.owner)
            } else if s.profile == Profile::ReadOnly
                && s.docker_discovery_enabled
                && s.docker_read_enabled
            {
                mcp_policy::discovery_summary(
                    Some(&identity),
                    &DiscoveryConfig {
                        owner: s.owner,
                        enabled: true,
                        credentials_configured: s.credentials_configured,
                    },
                    discover,
                )
            } else {
                json!({"error":"discovery_disabled","execution_enabled":false})
            };
            rpc(
                id,
                json!({"content":[{"type":"text","text":result.to_string()}],"isError":result.get("error").is_some()}),
            )
        }
        _ => rpc_error(200, id, -32601, "Method not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn normalize(v: &mut Value) {
        if let Some(content) = v
            .get_mut("result")
            .and_then(|r| r.get_mut("content"))
            .and_then(Value::as_array_mut)
        {
            for c in content {
                if let Some(text) = c["text"].as_str() {
                    if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                        c["text"] = parsed;
                    }
                }
            }
        }
    }
    #[test]
    fn complete_independent_protocol_oracle() {
        let signed: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-protocol-parity.json"
        ))
        .unwrap();
        let jwks = json!({"keys":[signed["jwk"]]});
        let aud = "a".repeat(64);
        let cases = fixture["cases"]
            .as_array()
            .expect("independent protocol cases");
        assert!(cases.len() >= 32);
        for c in cases {
            let access = c["mode"] == "access";
            let settings = Settings {
                enabled: c["enabled"] != false,
                mode: if access { Mode::Access } else { Mode::OAuth },
                profile: match c["profile"].as_str() {
                    Some("baseline") => Profile::Baseline,
                    Some("diagnostic") => Profile::Diagnostic,
                    _ => Profile::ReadOnly,
                },
                resource: "https://resource.example/mcp",
                issuer: if access {
                    "https://fixture.cloudflareaccess.com"
                } else {
                    "https://issuer.example/"
                },
                audience: if access {
                    &aud
                } else {
                    "https://resource.example/mcp"
                },
                owner: c["owner"].as_str().unwrap_or(if access {
                    "fixture@example.test"
                } else {
                    "fixture-owner"
                }),
                jwks: Some(&jwks),
                remote_jwks: c["remote"] == true,
                docker_read_enabled: c["docker_read"] == true,
                docker_discovery_enabled: c["docker_discovery"] == true,
                credentials_configured: c["credentials"] == true,
                diagnostics_enabled: c["diagnostics"] == true,
                service_tokens: &[],
                authorization_server: None,
                dcr_enabled: false,
                inbox_enabled: false,
                inbox_agents: &[],
            };
            let headers: Vec<_> = c["headers"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str().unwrap()))
                .collect();
            let req = Request {
                method: c["method"].as_str().unwrap(),
                target: c["target"].as_str().unwrap(),
                headers: &headers,
                body: c["body"].as_str().map(str::as_bytes),
            };
            let mut jwks_calls = 0;
            let mut discovery_calls = 0;
            let mut limiter = FixedWindow::new(1000, 60, 16).unwrap();
            let r = handle(
                &settings,
                &req,
                100000,
                &mut limiter,
                |url| {
                    jwks_calls += 1;
                    assert_eq!(
                        url,
                        "https://fixture.cloudflareaccess.com/cdn-cgi/access/certs"
                    );
                    Some(JwksReply {
                        status: if c["jwks_failure"] == true { 503 } else { 200 },
                        redirected: false,
                        body: jwks.to_string().into_bytes(),
                    })
                },
                || {
                    discovery_calls += 1;
                    Ok(
                        json!({"status":"partial","auth_http_status":200,"endpoints":{
                    "openapi":{"status":"observed","http_status":200},
                    "features":{"status":"observed","http_status":200},
                    "identity_evidence":{"status":"observed","http_status":200,"data":{"returned_count":1,"private":"fixture-secret"}}}}),
                    )
                },
            );
            let mut actual = json!({"status":r.status,"headers":r.headers,"body":r.body,"diagnostic":r.diagnostic.map(Deny::reason)});
            let expected = &c["expected"];
            normalize(&mut actual["body"]);
            assert_eq!(actual, *expected, "{}", c["name"]);
            assert_eq!(Some(jwks_calls), c["jwks_calls"].as_u64(), "{}", c["name"]);
            assert_eq!(
                Some(discovery_calls),
                c["discovery_calls"].as_u64(),
                "{}",
                c["name"]
            );
            assert!(!actual.to_string().contains("fixture-secret"));
        }
    }

    fn fixture(name: &str) -> Value {
        serde_json::from_str(match name {
            "signed" => include_str!("../../../fixtures/migration/mcp-signed-tokens.json"),
            _ => include_str!("../../../fixtures/migration/mcp-service-tokens.json"),
        })
        .unwrap()
    }
    fn svc_token(name: &str) -> String {
        fixture("service")["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    const AUD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ALLOW: [&str; 1] = ["allowed-svc.access"];
    fn access_settings<'a>(jwks: &'a Value) -> Settings<'a> {
        Settings {
            enabled: true,
            mode: Mode::Access,
            profile: Profile::ReadOnly,
            resource: "https://resource.example/mcp",
            issuer: "https://fixture.cloudflareaccess.com",
            audience: AUD,
            owner: "fixture@example.test",
            jwks: Some(jwks),
            remote_jwks: false,
            docker_read_enabled: false,
            docker_discovery_enabled: false,
            credentials_configured: false,
            diagnostics_enabled: false,
            service_tokens: &ALLOW,
            authorization_server: None,
            dcr_enabled: false,
            inbox_enabled: false,
            inbox_agents: &[],
        }
    }
    fn call(
        s: &Settings<'_>,
        limiter: &mut dyn RateLimiter,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
        now: u64,
    ) -> Response {
        let target = format!("https://resource.example{path}");
        let req = Request {
            method,
            target: &target,
            headers,
            body: Some(body.as_bytes()),
        };
        handle(
            s,
            &req,
            now,
            limiter,
            |_| panic!("no remote jwks"),
            || panic!("discovery must stay disabled"),
        )
    }
    fn rpc_headers<'a>(
        auth_key: &'a str,
        token: &'a str,
        version: &'a str,
    ) -> Vec<(&'a str, &'a str)> {
        vec![
            (auth_key, token),
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
            ("mcp-protocol-version", version),
        ]
    }
    const LIST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    const STATUS: &str =
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_system_status"}}"#;

    const INBOX_AGENTS: [(&str, &str); 2] =
        [("claude", "allowed-svc.access"), ("dot", "claude-code")];
    fn inbox_call(name: &str, args: &str) -> String {
        format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
        )
    }

    #[test]
    fn inbox_flag_identity_validation_and_rate_limit() {
        let f = fixture("service");
        let jwks = json!({"keys":[f["jwk"]]});
        let svc = svc_token("service_ok");
        let dot = svc_token("user_client_claim");
        let plain_user = svc_token("user_ok");
        let hs = rpc_headers("cf-access-jwt-assertion", &svc, VERSION);
        let hd = rpc_headers("cf-access-jwt-assertion", &dot, VERSION);
        let hu = rpc_headers("cf-access-jwt-assertion", &plain_user, VERSION);
        let create = inbox_call("task_create", r#"{"title":"Fix CI","assignee":"dot"}"#);
        let mut lim = FixedWindow::new(100, 60, 16).unwrap();

        // Inbox off (default): tool calls answer 503 even with reads on, and
        // inbox tools are not listed. Both flags off: whole endpoint 503.
        let mut s = access_settings(&jwks);
        s.inbox_agents = &INBOX_AGENTS;
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000);
        assert_eq!((r.status, r.audit.tool), (503, Some("task_create")));
        assert_eq!(r.body.unwrap()["error"], "inbox_disabled");
        assert!(r.inbox.is_none());
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, LIST, 100000);
        assert_eq!(
            r.body.unwrap()["result"]["tools"].as_array().unwrap().len(),
            2
        );
        s.enabled = false;
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000).status,
            503
        );

        // Inbox on, reads off: inbox tools listed, read tools 503.
        s.inbox_enabled = true;
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, LIST, 100000);
        let names: Vec<_> = r.body.unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, mcp_inbox::TOOLS);
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, STATUS, 100000);
        assert_eq!((r.status, r.audit.outcome), (503, "not_configured"));
        assert_eq!(r.body.unwrap()["error"], "read_disabled");

        // Authenticated agents get a pending call bound to their verified name.
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000);
        assert_eq!((r.status, r.audit.outcome), (200, "pending"));
        let pending = r.inbox.clone().unwrap();
        assert_eq!(
            (pending.tool, pending.actor.as_str()),
            ("task_create", "claude")
        );
        assert_eq!(pending.statements[0].params[3], "claude");
        let r = call(
            &s,
            &mut lim,
            "POST",
            "/mcp",
            &hd,
            &inbox_call("task.claim", r#"{"id":1}"#),
            100000,
        );
        let pending_dot = r.inbox.unwrap();
        assert_eq!(
            (pending_dot.tool, pending_dot.actor.as_str()),
            ("task_claim", "dot")
        );
        // Spoofing identity in arguments is rejected; unmapped clients are forbidden.
        let spoof = inbox_call("task_comment", r#"{"id":1,"body":"hi","author":"dot"}"#);
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, &spoof, 100000);
        assert!(r.inbox.is_none());
        assert_eq!(r.audit.outcome, "tool_error");
        let text = r.body.unwrap()["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(text.contains("unknown_argument"));
        let r = call(&s, &mut lim, "POST", "/mcp", &hu, &create, 100000);
        assert!(r.inbox.is_none());
        assert!(
            r.body.unwrap()["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("inbox_forbidden")
        );
        // Size limit.
        let big = inbox_call(
            "task_create",
            &format!(r#"{{"title":"{}"}}"#, "x".repeat(201)),
        );
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, &big, 100000);
        assert!(r.inbox.is_none() && r.audit.outcome == "tool_error");

        // finish_inbox: ok, tool error and store failure outcomes.
        let done = finish_inbox(
            &pending,
            Some(&[json!({"rows":[{"id":4}]})]),
            r.audit.clone(),
        );
        assert_eq!(done.audit.outcome, "ok");
        assert!(
            done.body.as_ref().unwrap()["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"id\":4")
        );
        assert_eq!(done.body.unwrap()["id"], 9);
        let full = finish_inbox(&pending, Some(&[json!({"rows":[]})]), Audit::default());
        assert_eq!(full.audit.outcome, "tool_error");
        let failed = finish_inbox(&pending, None, Audit::default());
        assert_eq!(failed.audit.outcome, "store_error");
        assert_eq!(failed.body.unwrap()["result"]["isError"], true);

        // Inbox calls count against the same per-client limit.
        let mut lim = FixedWindow::new(2, 60, 16).unwrap();
        assert!(
            call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000)
                .inbox
                .is_some()
        );
        assert!(
            call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000)
                .inbox
                .is_some()
        );
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, &create, 100000);
        assert_eq!((r.status, r.audit.outcome), (429, "rate_limited"));
        assert!(r.inbox.is_none());

        // Invalid agent mapping or OAuth mode with inbox: fail closed.
        let bad = [("dot", "x"), ("dot", "y")];
        s.inbox_agents = &bad;
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hd, LIST, 100000).status,
            503
        );
    }

    #[test]
    fn headless_service_token_is_read_only_and_audited() {
        let f = fixture("service");
        let jwks = json!({"keys":[f["jwk"]]});
        let s = access_settings(&jwks);
        let mut lim = FixedWindow::new(100, 60, 16).unwrap();
        let ok = svc_token("service_ok");
        let h = rpc_headers("cf-access-jwt-assertion", &ok, VERSION);
        let r = call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000);
        assert_eq!(r.status, 200);
        let tools = r.body.as_ref().unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(tools.len(), 2);
        for t in &tools {
            assert_eq!(t["annotations"]["readOnlyHint"], true);
            assert_eq!(t["annotations"]["destructiveHint"], false);
        }
        assert_eq!(r.audit.client_id.as_deref(), Some("allowed-svc.access"));
        assert_eq!(r.audit.client_kind, Some(ClientKind::AccessService));
        assert_eq!(
            (r.audit.route, r.audit.rpc_method, r.audit.outcome),
            ("mcp", Some("tools/list"), "ok")
        );
        let r = call(&s, &mut lim, "POST", "/mcp", &h, STATUS, 100000);
        assert_eq!(r.audit.tool, Some("get_system_status"));
        let text = r.body.as_ref().unwrap()["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(text.contains("\"execution_enabled\":false"));
        // Write/exec style tools do not exist for any client.
        for name in ["run_command", "docker_exec", "write_file"] {
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"{name}"}}}}"#
            );
            let r = call(&s, &mut lim, "POST", "/mcp", &h, &body, 100000);
            assert_eq!(r.body.as_ref().unwrap()["error"]["code"], -32602, "{name}");
            assert_eq!(r.audit.outcome, "rpc_error");
            assert_eq!(r.audit.tool, None);
        }
        // Wrong aud, not allowlisted, ambiguous email+common_name: 401, unauthenticated audit.
        for bad in [
            "service_wrong_aud",
            "service_not_allowlisted",
            "service_with_email",
            "service_long_lived",
        ] {
            let t = svc_token(bad);
            let h = rpc_headers("cf-access-jwt-assertion", &t, VERSION);
            let r = call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000);
            assert_eq!(r.status, 401, "{bad}");
            assert_eq!(r.audit.client_id, None, "{bad}");
            assert_eq!(r.audit.outcome, "unauthorized");
            assert_eq!(r.audit.to_json()["client_kind"], "unauthenticated");
        }
        // A raw service-token secret header is never treated as identity.
        let h = vec![
            ("cf-access-client-id", "allowed-svc.access"),
            ("cf-access-client-secret", "fixture-secret"),
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
            ("mcp-protocol-version", VERSION),
        ];
        let r = call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000);
        assert_eq!(r.status, 401);
        assert!(!format!("{:?}", r.audit).contains("fixture-secret"));
        // Empty allowlist (the default) closes the headless path.
        let closed = Settings {
            service_tokens: &[],
            ..access_settings(&jwks)
        };
        let h = rpc_headers("cf-access-jwt-assertion", &ok, VERSION);
        assert_eq!(
            call(&closed, &mut lim, "POST", "/mcp", &h, LIST, 100000).status,
            401
        );
        // read_enabled=false keeps every client closed.
        let off = Settings {
            enabled: false,
            ..access_settings(&jwks)
        };
        let r = call(&off, &mut lim, "POST", "/mcp", &h, LIST, 100000);
        assert_eq!((r.status, r.audit.outcome), (503, "not_configured"));
        // Interactive owner session still works alongside service tokens.
        let user = svc_token("user_client_claim");
        let h = rpc_headers("cf-access-jwt-assertion", &user, VERSION);
        let r = call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000);
        assert_eq!(r.status, 200);
        assert_eq!(r.audit.client_id.as_deref(), Some("claude-code"));
        assert_eq!(r.audit.client_kind, Some(ClientKind::AccessUser));
    }

    #[test]
    fn rate_limit_is_per_client_with_retry_after_and_audit() {
        let f = fixture("service");
        let jwks = json!({"keys":[f["jwk"]]});
        let s = access_settings(&jwks);
        let mut lim = FixedWindow::new(2, 60, 16)
            .unwrap()
            .with_override("allowed-svc.access", 1)
            .unwrap();
        let svc = svc_token("service_ok");
        let user = svc_token("user_ok");
        let hs = rpc_headers("cf-access-jwt-assertion", &svc, VERSION);
        let hu = rpc_headers("cf-access-jwt-assertion", &user, VERSION);
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hs, LIST, 100000).status,
            200
        );
        let r = call(&s, &mut lim, "POST", "/mcp", &hs, LIST, 100001);
        assert_eq!(r.status, 429);
        assert_eq!(r.body, Some(json!({"error":"rate_limited"})));
        assert_eq!(r.headers["retry-after"], "19"); // window 99960..100020
        assert_eq!(r.audit.client_id.as_deref(), Some("allowed-svc.access"));
        assert_eq!(r.audit.outcome, "rate_limited");
        // The user client has its own budget (default 2).
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hu, LIST, 100001).status,
            200
        );
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hu, LIST, 100002).status,
            200
        );
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hu, LIST, 100003).status,
            429
        );
        // Next window resets.
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &hs, LIST, 100020).status,
            200
        );
        // Unauthenticated requests never consume a client budget.
        let mut tight = FixedWindow::new(1, 60, 1).unwrap();
        let bad = svc_token("service_wrong_aud");
        let hb = rpc_headers("cf-access-jwt-assertion", &bad, VERSION);
        for _ in 0..3 {
            assert_eq!(
                call(&s, &mut tight, "POST", "/mcp", &hb, LIST, 100000).status,
                401
            );
        }
        assert_eq!(
            call(&s, &mut tight, "POST", "/mcp", &hs, LIST, 100000).status,
            200
        );
        // State is bounded: a full table denies new clients instead of evicting active ones.
        assert_eq!(
            call(&s, &mut tight, "POST", "/mcp", &hu, LIST, 100000).status,
            429
        );
    }

    #[test]
    fn fixed_window_validation_and_eviction() {
        assert!(FixedWindow::new(0, 60, 1).is_none());
        assert!(FixedWindow::new(1, 0, 1).is_none());
        assert!(FixedWindow::new(1, 3601, 1).is_none());
        assert!(FixedWindow::new(1, 60, 0).is_none());
        assert!(
            FixedWindow::new(1, 60, 1)
                .unwrap()
                .with_override("bad id", 1)
                .is_none()
        );
        assert!(
            FixedWindow::new(1, 60, 1)
                .unwrap()
                .with_override("ok", 0)
                .is_none()
        );
        let mut w = FixedWindow::new(1, 10, 1).unwrap();
        assert_eq!(w.admit("a", 100), Ok(()));
        assert_eq!(w.admit("b", 105), Err(5));
        // Expired windows are evicted before denying.
        assert_eq!(w.admit("b", 110), Ok(()));
        assert_eq!(w.admit("b", 119), Err(1));
    }

    #[test]
    fn multi_client_protocol_versions_and_oauth_audit() {
        let signed = fixture("signed");
        let jwks = json!({"keys":[signed["jwk"]]});
        let s = Settings {
            mode: Mode::OAuth,
            issuer: "https://issuer.example/",
            audience: "https://resource.example/mcp",
            owner: "fixture-owner",
            service_tokens: &[],
            ..access_settings(&jwks)
        };
        let bearer = format!("Bearer {}", signed["oauth"].as_str().unwrap());
        let mut lim = FixedWindow::new(100, 60, 16).unwrap();
        for (requested, expected) in [
            ("2025-11-25", "2025-11-25"),
            ("2025-06-18", "2025-06-18"),
            ("2025-03-26", "2025-03-26"),
            ("2024-11-05", "2025-11-25"),
        ] {
            let h = rpc_headers("authorization", &bearer, VERSION);
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"{requested}","capabilities":{{}},"clientInfo":{{"name":"x","version":"1"}}}}}}"#
            );
            let r = call(&s, &mut lim, "POST", "/mcp", &h, &body, 100000);
            assert_eq!(
                r.body.as_ref().unwrap()["result"]["protocolVersion"],
                expected
            );
            assert_eq!(r.audit.rpc_method, Some("initialize"));
        }
        for v in ["2025-06-18", "2025-03-26"] {
            let h = rpc_headers("authorization", &bearer, v);
            let r = call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000);
            assert_eq!(r.status, 200, "{v}");
            assert_eq!(r.audit.client_id.as_deref(), Some("fixture-client"));
            assert_eq!(r.audit.client_kind, Some(ClientKind::OAuth));
        }
        let h = rpc_headers("authorization", &bearer, "2024-11-05");
        assert_eq!(
            call(&s, &mut lim, "POST", "/mcp", &h, LIST, 100000).status,
            400
        );
        // Audit never contains the bearer token or its parts.
        let r = call(
            &s,
            &mut lim,
            "POST",
            "/mcp",
            &rpc_headers("authorization", &bearer, VERSION),
            STATUS,
            100000,
        );
        let audit = r.audit.to_json().to_string();
        for part in signed["oauth"].as_str().unwrap().split('.') {
            assert!(!audit.contains(part));
        }
        // Service tokens are rejected in OAuth mode configuration.
        let mixed = Settings {
            service_tokens: &ALLOW,
            ..s
        };
        assert_eq!(
            call(&mixed, &mut lim, "POST", "/mcp", &h, LIST, 100000).status,
            503
        );
    }

    #[test]
    fn oauth_discovery_metadata_for_generic_clients() {
        let signed = fixture("signed");
        let jwks = json!({"keys":[signed["jwk"]]});
        let base = Settings {
            mode: Mode::OAuth,
            issuer: "https://resource.example",
            audience: "https://resource.example/mcp",
            owner: "fixture-owner",
            service_tokens: &[],
            ..access_settings(&jwks)
        };
        let mut lim = FixedWindow::new(100, 60, 16).unwrap();
        for path in [META, META_ROOT] {
            let r = call(&base, &mut lim, "GET", path, &[], "", 100000);
            assert_eq!(r.status, 200, "{path}");
            assert_eq!(
                r.body.as_ref().unwrap()["resource"],
                "https://resource.example/mcp"
            );
            assert_eq!(r.audit.route, "metadata");
        }
        // No AS metadata unless a same-origin authorization server is configured.
        assert_eq!(
            call(&base, &mut lim, "GET", AS_META, &[], "", 100000).status,
            404
        );
        let a = AuthServer {
            issuer: "https://resource.example",
            authorization_endpoint: "https://resource.example/authorize",
            token_endpoint: "https://resource.example/token",
            registration_endpoint: Some("https://resource.example/register"),
        };
        let with_as = Settings {
            authorization_server: Some(&a),
            dcr_enabled: true,
            inbox_enabled: false,
            inbox_agents: &[],
            ..base
        };
        let r = call(&with_as, &mut lim, "GET", AS_META, &[], "", 100000);
        assert_eq!(r.status, 200);
        let m = r.body.unwrap();
        assert_eq!(m["code_challenge_methods_supported"], json!(["S256"]));
        assert_eq!(
            m["registration_endpoint"],
            "https://resource.example/register"
        );
        // Cross-origin AS or DCR without an AS is a configuration error.
        let other = AuthServer {
            issuer: "https://other.example",
            ..a
        };
        let bad = Settings {
            authorization_server: Some(&other),
            issuer: "https://other.example",
            ..with_as
        };
        assert_eq!(
            call(&bad, &mut lim, "GET", AS_META, &[], "", 100000).status,
            503
        );
        let bad = Settings {
            authorization_server: None,
            ..with_as
        };
        assert_eq!(
            call(&bad, &mut lim, "GET", META, &[], "", 100000).status,
            503
        );
        // Access mode cannot host an AS (Access is the authorization server).
        let bad = Settings {
            mode: Mode::Access,
            issuer: "https://fixture.cloudflareaccess.com",
            audience: AUD,
            owner: "fixture@example.test",
            ..with_as
        };
        assert_eq!(
            call(&bad, &mut lim, "GET", META, &[], "", 100000).status,
            503
        );
    }
}
