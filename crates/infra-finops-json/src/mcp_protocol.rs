//! Native, stateless MCP request boundary. No HTTP listener, deployed Worker,
//! OAuth issuance or live sender. Platform adapters must supply trusted settings,
//! verified request framing, bounded streamed body and transport deadlines.
use crate::mcp_auth::{self, Config, Deny, JwksReply, Mode};
use crate::mcp_policy::{self, DiscoveryConfig, DiscoveryFailed};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSION: &str = "2025-11-25";
const META: &str = "/.well-known/oauth-protected-resource/mcp";
const MAX_BODY: usize = 16_384;
const MAX_SAFE: i64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    ReadOnly,
    Baseline,
    Diagnostic,
}

pub struct Settings<'a> {
    pub enabled: bool,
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
    for name in ["get_system_status", "docker_discovery_summary"] {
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
pub fn handle(
    s: &Settings<'_>,
    request: &Request<'_>,
    now: u64,
    fetch_jwks: impl FnOnce(&str) -> Option<JwksReply>,
    discover: impl FnOnce() -> Result<Value, DiscoveryFailed>,
) -> Response {
    let Some(origin) = origin_of(s.resource).filter(|_| s.enabled) else {
        return problem(503, "not_configured");
    };
    let static_keys = s.jwks.unwrap_or(&Value::Null);
    let config = Config {
        mode: s.mode,
        issuer: s.issuer,
        audience: s.audience,
        owner: s.owner,
        jwks: static_keys,
    };
    if !mcp_auth::config_valid(&config, now)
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
    if s.mode == Mode::OAuth && path == META && request.method == "GET" {
        return response(
            200,
            Some(
                json!({"resource":s.audience,"authorization_servers":[s.issuer],
            "scopes_supported":["infra:read"],"bearer_methods_supported":["header"]}),
            ),
        );
    }
    if path != "/mcp" {
        return problem(404, "not_found");
    }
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
    let verified = match mcp_auth::verify(authorization, &config, now) {
        Ok(i) => i,
        Err(reason) => return challenge(s, origin, reason),
    };
    let identity = verified.read_identity();
    if request.method != "POST" {
        let mut r = response(405, None);
        r.headers.insert("allow".into(), "POST".into());
        return r;
    }
    if get("mcp-session-id").is_some() {
        return problem(400, "sessions_unsupported");
    }
    let version = get("mcp-protocol-version");
    if version.is_some_and(|v| v != VERSION) {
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
        if !msg["params"].is_object() || !msg["params"]["protocolVersion"].is_string() {
            return invalid_params(id);
        }
        return rpc(
            id,
            json!({"protocolVersion":VERSION,"capabilities":{"tools":{"listChanged":false}},
            "serverInfo":{"name":"infrastructure-mcp","version":"0.1.0"}}),
        );
    }
    if version != Some(VERSION) {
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
            let Some(name) = p["name"]
                .as_str()
                .filter(|v| matches!(*v, "get_system_status" | "docker_discovery_summary"))
            else {
                return invalid_params(id);
            };
            if params
                .keys()
                .any(|k| !matches!(k.as_str(), "name" | "arguments" | "_meta"))
                || p.get("arguments").is_some_and(|a| !empty_object(a))
            {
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
            let r = handle(
                &settings,
                &req,
                100000,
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
}
