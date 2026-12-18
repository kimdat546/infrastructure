//! Native loopback-only read-only dashboard API candidate. No provider calls.
mod static_assets;
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use infra_finops_json::mcp_auth::{self, Config, Mode};
use serde_json::{Value, json};
use static_assets::StaticAssets;
use std::{
    io::Read,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const HOST: &str = "infra.hypercoding.dev";
const ORIGIN: &str = "https://infra.hypercoding.dev";

struct Settings {
    issuer: String,
    audience: String,
    owner: String,
    jwks: Value,
    key_expiry: u64,
    assets: StaticAssets,
}

fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}
fn single<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = h.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}
fn response(status: StatusCode, value: Value) -> Response {
    let mut r = (status, Json(value)).into_response();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        r.headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    r
}
fn error(status: StatusCode, code: &str) -> Response {
    response(status, json!({"error":code}))
}
fn snapshot() -> Value {
    let sections = [
        "overview", "compute", "machines", "projects", "network", "finops", "activity", "policies",
    ]
    .map(|name| json!({"id":name,"status":"not_connected","records":null}));
    json!({"schema_version":1,"source":"unconnected","observed_at_utc":null,
      "sections":sections,
      "policy":{"incremental_cash_target_usd":0,"actual_invoice_usd":null,
        "quota_baseline_complete":false,"new_jobs_allowed":false}})
}
fn handle(s: &Settings, req: &Request, clock: u64) -> Response {
    let headers = req.headers();
    if single(headers, "host") != Some(HOST)
        || headers.contains_key("origin") && single(headers, "origin") != Some(ORIGIN)
        || headers.len() > 64
    {
        return error(StatusCode::FORBIDDEN, "forbidden");
    }
    if s.key_expiry <= clock {
        return error(StatusCode::SERVICE_UNAVAILABLE, "verification_unavailable");
    }
    let cfg = Config {
        mode: Mode::Access,
        issuer: &s.issuer,
        audience: &s.audience,
        owner: &s.owner,
        jwks: &s.jwks,
    };
    if mcp_auth::verify(single(headers, "cf-access-jwt-assertion"), &cfg, clock).is_err() {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    if req.method() != axum::http::Method::GET {
        return error(StatusCode::METHOD_NOT_ALLOWED, "read_only");
    }
    if headers.contains_key("transfer-encoding")
        || headers.contains_key("content-length") && single(headers, "content-length") != Some("0")
        || req.uri().query().is_some()
    {
        return error(StatusCode::BAD_REQUEST, "invalid_request");
    }
    match req.uri().path() {
        "/api/v1/session" => response(
            StatusCode::OK,
            json!({"schema_version":1,"authenticated":true,"role":"owner","read_only":true}),
        ),
        "/api/v1/dashboard" => response(StatusCode::OK, snapshot()),
        path => s
            .assets
            .get(path)
            .unwrap_or_else(|| error(StatusCode::NOT_FOUND, "not_found")),
    }
}
async fn route(State(s): State<Arc<Settings>>, req: Request) -> Response {
    match now() {
        Some(clock) => handle(&s, &req, clock),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "verification_unavailable"),
    }
}
fn load() -> Option<Settings> {
    let issuer = std::env::var("INFRA_ACCESS_ISSUER").ok()?;
    let audience = std::env::var("INFRA_ACCESS_AUDIENCE").ok()?;
    let owner = std::env::var("INFRA_ACCESS_OWNER_EMAIL").ok()?;
    if !mcp_auth::access_issuer(&issuer)
        || audience.len() != 64
        || !audience
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || owner.len() > 254
        || !owner.contains('@')
        || owner.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    // Operator-supplied trusted public JWKS only. No network or automatic refresh yet.
    let path = std::env::var_os("INFRA_ACCESS_JWKS_FILE")?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(65_537)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 65_536 {
        return None;
    }
    let key_expiry = std::env::var("INFRA_ACCESS_JWKS_EXPIRES_UNIX")
        .ok()?
        .parse::<u64>()
        .ok()?;
    let clock = now()?;
    if key_expiry <= clock || key_expiry - clock > 3600 {
        return None;
    }
    let jwks = mcp_auth::load_access_jwks(&issuer, |_| {
        Some(mcp_auth::JwksReply {
            status: 200,
            redirected: false,
            body: bytes,
        })
    })?;
    let assets = match std::env::var_os("INFRA_PRIVATE_ASSETS_DIR") {
        Some(path) => StaticAssets::load(std::path::Path::new(&path))?,
        None => StaticAssets::default(),
    };
    Some(Settings {
        issuer,
        audience,
        owner,
        jwks,
        key_expiry,
        assets,
    })
}
fn main() -> std::process::ExitCode {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--local-read-only"] {
        eprintln!("Usage: infra-api --local-read-only");
        return std::process::ExitCode::FAILURE;
    }
    let Some(settings) = load() else {
        eprintln!("API configuration missing, invalid or expired.");
        return std::process::ExitCode::FAILURE;
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return std::process::ExitCode::FAILURE;
    };
    let result = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:8787").await?;
        eprintln!("Read-only API listening on loopback:8787");
        axum::serve(
            listener,
            Router::new().fallback(route).with_state(Arc::new(settings)),
        )
        .await
    });
    if result.is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Settings, String) {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        (
            Settings {
                issuer: "https://fixture.cloudflareaccess.com".into(),
                audience: "a".repeat(64),
                owner: "fixture@example.test".into(),
                jwks: json!({"keys":[f["jwk"]]}),
                key_expiry: 100100,
                assets: StaticAssets::default(),
            },
            f["access"].as_str().unwrap().into(),
        )
    }
    fn req(method: &str, path: &str, token: Option<&str>) -> Request {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("host", HOST);
        if let Some(t) = token {
            b = b.header("cf-access-jwt-assertion", t);
        }
        b.body(axum::body::Body::empty()).unwrap()
    }
    #[test]
    fn signed_owner_only_and_no_mutation() {
        let (s, t) = fixture();
        let get = |path| req("GET", path, Some(&t));
        assert_eq!(handle(&s, &get("/api/v1/session"), 100000).status(), 200);
        assert_eq!(handle(&s, &get("/api/v1/dashboard"), 100000).status(), 200);
        assert_eq!(
            handle(&s, &req("POST", "/api/v1/dashboard", Some(&t)), 100000).status(),
            405
        );
        assert_eq!(handle(&s, &get("/api/v1/unknown"), 100000).status(), 404);
        assert_eq!(
            handle(&s, &get("/api/v1/dashboard?x=1"), 100000).status(),
            400
        );
        assert_eq!(
            handle(&s, &req("GET", "/api/v1/dashboard", None), 100000).status(),
            401
        );
        assert_eq!(
            handle(
                &s,
                &req("GET", "/api/v1/dashboard", Some("spoofed")),
                100000
            )
            .status(),
            401
        );
        assert_eq!(handle(&s, &get("/api/v1/dashboard"), 100100).status(), 503);
        let wrong = Settings {
            audience: "b".repeat(64),
            ..s
        };
        assert_eq!(
            handle(&wrong, &get("/api/v1/dashboard"), 100000).status(),
            401
        );
    }
    #[test]
    fn origin_and_duplicate_assertion_denied() {
        let (s, t) = fixture();
        let mut r = req("GET", "/api/v1/dashboard", Some(&t));
        r.headers_mut().append(
            "cf-access-jwt-assertion",
            HeaderValue::from_str(&t).unwrap(),
        );
        assert_eq!(handle(&s, &r, 100000).status(), 401);
        let mut r = req("GET", "/api/v1/dashboard", Some(&t));
        r.headers_mut()
            .insert("origin", HeaderValue::from_static("https://wrong.example"));
        assert_eq!(handle(&s, &r, 100000).status(), 403);
        let mut r = req("GET", "/api/v1/dashboard", Some(&t));
        r.headers_mut()
            .insert("host", HeaderValue::from_static("wrong.example"));
        assert_eq!(handle(&s, &r, 100000).status(), 403);
    }
    #[test]
    fn static_and_api_share_authentication_gate() {
        let (mut s, t) = fixture();
        s.assets = static_assets::fixture_assets();
        for path in ["/", "/_app/immutable/entry/start.js"] {
            assert_eq!(handle(&s, &req("GET", path, None), 100000).status(), 401);
            assert_eq!(
                handle(&s, &req("GET", path, Some("spoofed")), 100000).status(),
                401
            );
            assert_eq!(
                handle(&s, &req("GET", path, Some(&t)), 100000).status(),
                200
            );
            assert_eq!(
                handle(&s, &req("POST", path, Some(&t)), 100000).status(),
                405
            );
            assert_eq!(
                handle(&s, &req("GET", path, Some(&t)), 100100).status(),
                503
            );
        }
        assert_eq!(
            handle(&s, &req("GET", "/%2e%2e/", Some(&t)), 100000).status(),
            404
        );
    }
    #[test]
    fn snapshot_never_invents_live_data() {
        let v = snapshot();
        assert_eq!(v["sections"].as_array().unwrap().len(), 8);
        assert!(
            v["sections"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["records"].is_null())
        );
        assert!(v["policy"]["actual_invoice_usd"].is_null());
        assert_eq!(v["policy"]["new_jobs_allowed"], false);
    }
}
