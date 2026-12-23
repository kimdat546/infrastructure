//! Workers/Wasm adapter core for `infra-mcp-dev`. The TypeScript entry fetches the
//! Access JWKS from the fixed issuer route, verifies the RS256 signature with Web
//! Crypto and passes the verified modulus here; every header, claim, client,
//! protocol, rate-limit and audit rule runs in `infra_finops_json::mcp_protocol`.
//! No network, secrets, write tools or deployment. Read access requires
//! `READ_ENABLED=true` explicitly; anything else answers 503.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use infra_finops_json::mcp_auth::{JwksReply, Mode, client_identifier};
use infra_finops_json::mcp_policy::DiscoveryFailed;
use infra_finops_json::mcp_protocol::{self, FixedWindow, Profile, Request, Settings};
use serde_json::{Value, json};

const MAX_INPUT: usize = 160 * 1024;
const DEFAULT_RATE_PER_MINUTE: u32 = 60;

fn adapter_error() -> Value {
    json!({"status":503,"headers":{"cache-control":"no-store","content-type":"application/json; charset=utf-8"},
        "body":"{\"error\":\"not_configured\"}","audit":null})
}

/// Rate limit settings come from trusted env only. Invalid values fail closed to
/// the default; the limiter lives for the isolate (best effort, $0).
pub fn limiter_from_env(env: &Value) -> FixedWindow {
    let limit = env["RATE_LIMIT_PER_MINUTE"]
        .as_str()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| (1..=600).contains(n))
        .unwrap_or(DEFAULT_RATE_PER_MINUTE);
    let mut w = FixedWindow::new(limit, 60, 1024).expect("static bounds");
    // Optional "client=limit,client=limit" overrides, e.g. lower for service tokens.
    if let Some(list) = env["RATE_LIMIT_OVERRIDES"]
        .as_str()
        .filter(|s| s.len() <= 2048)
    {
        for pair in list.split(',').filter(|p| !p.is_empty()) {
            let Some((id, n)) = pair.trim().split_once('=') else {
                continue;
            };
            let Some(n) = n.parse::<u32>().ok().filter(|n| (1..=600).contains(n)) else {
                continue;
            };
            match w.with_override(id, n) {
                Some(next) => w = next,
                // A malformed override drops all overrides rather than guessing.
                None => return FixedWindow::new(limit, 60, 1024).expect("static bounds"),
            }
        }
    }
    w
}

/// Handle one request envelope: `{"now","env","request":{"method","target",
/// "headers":[[k,v]],"body"},"jwks","verified_n"}`. Returns `{"status","headers",
/// "body","audit"}`; `audit` is for the log sink only.
pub fn run(input: &[u8], limiter: &mut FixedWindow) -> Value {
    if input.len() > MAX_INPUT {
        return adapter_error();
    }
    let Ok(v) = serde_json::from_slice::<Value>(input) else {
        return adapter_error();
    };
    let env = &v["env"];
    let s = |k: &str| env[k].as_str().unwrap_or("");
    let Some(now) = v["now"].as_u64() else {
        return adapter_error();
    };
    let tokens: Vec<&str> = s("SERVICE_TOKENS")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() > 32 || !tokens.iter().all(|t| client_identifier(t)) {
        return adapter_error();
    }
    let capacity_clients: Vec<_> = s("CAPACITY_CLIENTS")
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let settings = Settings {
        enabled: s("READ_ENABLED") == "true",
        mode: Mode::Access,
        profile: if s("CAPACITY_READ_ENABLED") == "true" {
            let recognized = capacity_clients.iter().all(|id| client_identifier(id));
            let valid = capacity_clients.len() <= 32 && recognized;
            Profile::Capacity(if valid { &capacity_clients } else { &[] })
        } else {
            Profile::Baseline
        },
        resource: s("RESOURCE"),
        issuer: s("ISSUER"),
        audience: s("AUDIENCE"),
        owner: s("OWNER"),
        jwks: None,
        remote_jwks: true,
        docker_read_enabled: false,
        docker_discovery_enabled: false,
        credentials_configured: false,
        diagnostics_enabled: false,
        service_tokens: &tokens,
        authorization_server: None,
        dcr_enabled: false,
    };
    let r = &v["request"];
    let Some(pairs) = r["headers"].as_array().filter(|a| a.len() <= 64) else {
        return adapter_error();
    };
    let mut headers = Vec::with_capacity(pairs.len());
    for p in pairs {
        let (Some(k), Some(val)) = (p[0].as_str(), p[1].as_str()) else {
            return adapter_error();
        };
        headers.push((k, val));
    }
    let request = Request {
        method: r["method"].as_str().unwrap_or(""),
        target: r["target"].as_str().unwrap_or(""),
        headers: &headers,
        body: r["body"].as_str().map(str::as_bytes),
    };
    let jwks = v["jwks"].as_str().map(|b| b.as_bytes().to_vec());
    let verified_n = v["verified_n"].as_str();
    // The adapter verified RS256 over this request's assertion with this modulus.
    let rs256 =
        |modulus: &[u8], _: &[u8], _: &[u8]| verified_n == Some(&URL_SAFE_NO_PAD.encode(modulus));
    let resp = mcp_protocol::handle_with(
        &settings,
        &request,
        now,
        limiter,
        |_| {
            jwks.map(|body| JwksReply {
                status: 200,
                redirected: false,
                body,
            })
        },
        || Err(DiscoveryFailed),
        &rs256,
    );
    let mut out = json!({"status":resp.status,"headers":resp.headers,
        "body":resp.body.map(|b| b.to_string()),"audit":resp.audit.to_json()});
    if resp.read_capacity {
        // Only trusted Rust constructs this private continuation. Bind the same
        // evaluation clock for both reads; the SQL is never caller-supplied.
        // D1 binds JavaScript numbers as REAL. Preserve integer slot division
        // at the cutoff source, not by rounding fractional slot IDs later.
        let cutoff = "CAST(?1 AS INTEGER)";
        let sql = infra_finops_json::placement::QUERY.replace("unixepoch('now')", cutoff);
        out["capacity_window_sql"] = json!(sql);
    }
    out
}

#[cfg(target_arch = "wasm32")]
mod ffi {
    use std::cell::RefCell;
    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static LIMITER: RefCell<Option<infra_finops_json::mcp_protocol::FixedWindow>> = const { RefCell::new(None) };
    }
    /// Reserve `len` input bytes and return their address for the host to fill.
    #[unsafe(no_mangle)]
    pub extern "C" fn mcp_input(len: u32) -> *mut u8 {
        INPUT.with(|b| {
            let mut b = b.borrow_mut();
            b.clear();
            b.resize(len.min(super::MAX_INPUT as u32 + 1) as usize, 0);
            b.as_mut_ptr()
        })
    }
    /// Pure second phase; no limiter, identity, I/O or retained continuation.
    #[unsafe(no_mangle)]
    pub extern "C" fn mcp_capacity_project() -> u64 {
        let out = INPUT.with(|i| {
            infra_finops_json::placement::capacity::project(&i.borrow())
                .unwrap_or_default()
                .to_string()
                .into_bytes()
        });
        output(out)
    }

    /// Process the filled input; returns `ptr << 32 | len` of the JSON output.
    #[unsafe(no_mangle)]
    pub extern "C" fn mcp_handle() -> u64 {
        let out = INPUT.with(|i| {
            let input = i.borrow();
            LIMITER.with(|l| {
                let mut l = l.borrow_mut();
                let limiter = l.get_or_insert_with(|| {
                    let env = serde_json::from_slice::<serde_json::Value>(&input)
                        .map(|v| v["env"].clone())
                        .unwrap_or_default();
                    super::limiter_from_env(&env)
                });
                super::run(&input, limiter).to_string().into_bytes()
            })
        });
        output(out)
    }

    fn output(out: Vec<u8>) -> u64 {
        OUTPUT.with(|o| {
            let mut o = o.borrow_mut();
            *o = out;
            ((o.as_ptr() as u64) << 32) | o.len() as u64
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-service-tokens.json"
        ))
        .unwrap()
    }
    fn token(name: &str) -> String {
        fixture()["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    fn env(read: &str) -> Value {
        json!({"ISSUER":"https://fixture.cloudflareaccess.com","AUDIENCE":"a".repeat(64),
            "OWNER":"fixture@example.test","RESOURCE":"https://resource.example/mcp",
            "READ_ENABLED":read,"SERVICE_TOKENS":"allowed-svc.access","RATE_LIMIT_PER_MINUTE":"2"})
    }
    fn envelope(env: &Value, tok: &str, verified: bool, body: &str) -> Vec<u8> {
        let f = fixture();
        json!({"now":100000,"env":env,
            "request":{"method":"POST","target":"https://resource.example/mcp","headers":[
                ["cf-access-jwt-assertion",tok],["content-type","application/json"],
                ["accept","application/json, text/event-stream"],["mcp-protocol-version","2025-06-18"]],
                "body":body},
            "jwks":json!({"keys":[f["jwk"]]}).to_string(),
            "verified_n": if verified { f["jwk"]["n"].clone() } else { Value::Null }})
        .to_string()
        .into_bytes()
    }
    const LIST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

    #[test]
    fn headless_and_user_clients_through_wasm_envelope() {
        let e = env("true");
        let mut lim = limiter_from_env(&e);
        let r = run(&envelope(&e, &token("service_ok"), true, LIST), &mut lim);
        assert_eq!(r["status"], 200, "{r}");
        let body: Value = serde_json::from_str(r["body"].as_str().unwrap()).unwrap();
        let names: Vec<_> = body["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["get_system_status", "docker_discovery_summary"]);
        assert_eq!(r["audit"]["client_id"], "allowed-svc.access");
        assert_eq!(r["audit"]["client_kind"], "access_service");
        // Signature not verified by the host, or verified with a different key: 401.
        let r = run(&envelope(&e, &token("user_ok"), false, LIST), &mut lim);
        assert_eq!(r["status"], 401);
        assert_eq!(r["audit"]["client_kind"], "unauthenticated");
        let mut other = envelope(&e, &token("user_ok"), true, LIST);
        let mut v: Value = serde_json::from_slice(&other).unwrap();
        v["verified_n"] = json!("AQAB");
        other = v.to_string().into_bytes();
        assert_eq!(run(&other, &mut lim)["status"], 401);
        // Wrong aud: 401 even with a verified signature.
        let r = run(
            &envelope(&e, &token("service_wrong_aud"), true, LIST),
            &mut lim,
        );
        assert_eq!(r["status"], 401);
        // Per-client limit (2/min): the service token is now limited, the user is not.
        let r = run(&envelope(&e, &token("service_ok"), true, LIST), &mut lim);
        assert_eq!(r["status"], 200);
        let r = run(&envelope(&e, &token("service_ok"), true, LIST), &mut lim);
        assert_eq!(r["status"], 429);
        assert_eq!(r["audit"]["outcome"], "rate_limited");
        assert_eq!(
            run(&envelope(&e, &token("user_ok"), true, LIST), &mut lim)["status"],
            200
        );
        // Discovery is hard-disabled in this adapter.
        let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"docker_discovery_summary"}}"#;
        let r = run(&envelope(&e, &token("user_ok"), true, call), &mut lim);
        assert!(r["body"].as_str().unwrap().contains("discovery_disabled"));
    }

    #[test]
    fn read_disabled_by_default_and_bad_config_fails_closed() {
        for read in ["", "false", "TRUE", "1"] {
            let e = env(read);
            let mut lim = limiter_from_env(&e);
            let r = run(&envelope(&e, &token("service_ok"), true, LIST), &mut lim);
            assert_eq!(r["status"], 503, "{read}");
        }
        let mut e = env("true");
        e["SERVICE_TOKENS"] = json!("*");
        let mut lim = limiter_from_env(&e);
        assert_eq!(
            run(&envelope(&e, &token("service_ok"), true, LIST), &mut lim)["status"],
            503
        );
        assert_eq!(run(b"not json", &mut lim)["status"], 503);
        assert_eq!(run(&vec![b' '; MAX_INPUT + 1], &mut lim)["status"], 503);
    }

    #[test]
    fn rate_limit_env_is_bounded() {
        let mut lim = limiter_from_env(&json!({"RATE_LIMIT_PER_MINUTE":"100000"}));
        for _ in 0..DEFAULT_RATE_PER_MINUTE {
            assert!(infra_finops_json::mcp_protocol::RateLimiter::admit(&mut lim, "a", 0).is_ok());
        }
        assert!(infra_finops_json::mcp_protocol::RateLimiter::admit(&mut lim, "a", 0).is_err());
        let mut lim = limiter_from_env(
            &json!({"RATE_LIMIT_PER_MINUTE":"5","RATE_LIMIT_OVERRIDES":"svc.access=1"}),
        );
        use infra_finops_json::mcp_protocol::RateLimiter;
        assert!(lim.admit("svc.access", 0).is_ok());
        assert!(lim.admit("svc.access", 0).is_err());
        assert!(lim.admit("other", 0).is_ok());
    }
}
