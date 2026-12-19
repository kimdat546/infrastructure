//! Multi-client OAuth 2.1 policy for the read-only MCP resource. Pure validation
//! only: no token or code issuance, storage, randomness, network or deployment.
//! A platform adapter (or the configured authorization server) must persist
//! codes/registrations and never redirect when `may_redirect()` is false.
use crate::mcp_auth::{self, client_identifier};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const READ_SCOPE: &str = "infra:read";
const MAX_CLIENTS: usize = 64;
const MAX_ALLOWLIST: usize = 32;
const MAX_REDIRECTS: usize = 5;
const MAX_URI: usize = 512;

/// A pre-registered OAuth client (owner-configured list). Public clients only:
/// no client secrets exist in this policy.
pub struct Client<'a> {
    pub client_id: &'a str,
    pub redirect_uris: &'a [&'a str],
}

pub struct ClientPolicy<'a> {
    pub clients: &'a [Client<'a>],
    /// Exact HTTPS redirect URIs, or a fixed HTTPS host + path prefix ending in
    /// `/*` (one trailing wildcard, e.g. the ChatGPT connector). No host wildcards.
    pub redirect_allowlist: &'a [&'a str],
    /// Canonical MCP resource (RFC 8707 `resource` value), e.g. `https://host/mcp`.
    pub resource: &'a str,
    /// Dynamic Client Registration (RFC 7591). Default off: configured list only.
    pub dcr_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectKind {
    /// RFC 8252 native-app loopback (`http://127.0.0.1`, `http://localhost`, `http://[::1]`).
    Loopback,
    Allowlisted,
}

fn path_ok(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= MAX_URI
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._~".contains(&b))
        && !path.split('/').any(|p| p == "." || p == "..")
}

/// Returns (host, path) of a strict loopback redirect URI; port is optional and
/// may vary per RFC 8252 §7.3. Rejects userinfo, query, fragment and encoding.
fn loopback_parts(uri: &str) -> Option<(&str, &str)> {
    if uri.len() > MAX_URI {
        return None;
    }
    let rest = uri.strip_prefix("http://")?;
    let slash = rest.find('/')?;
    let (authority, path) = rest.split_at(slash);
    let (host, port) = if let Some(h) = authority.strip_prefix("[::1]") {
        ("[::1]", h)
    } else {
        match authority.split_once(':') {
            Some((h, _)) => (h, &authority[h.len()..]),
            None => (authority, ""),
        }
    };
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return None;
    }
    if !port.is_empty() {
        let digits = port.strip_prefix(':')?;
        if digits.is_empty()
            || digits.len() > 5
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || digits.starts_with('0')
            || digits.parse::<u32>().ok().is_none_or(|n| n > 65_535)
        {
            return None;
        }
    }
    path_ok(path).then_some((host, path))
}

/// Allowlist entries are validated before use; a bad entry invalidates the policy.
pub fn allowlist_entry_valid(entry: &str) -> bool {
    if entry.len() > MAX_URI {
        return false;
    }
    match entry.strip_suffix('*') {
        Some(prefix) => {
            prefix.ends_with('/')
                && mcp_auth::https(prefix.trim_end_matches('/'))
                && prefix
                    .strip_prefix("https://")
                    .and_then(|r| r.split_once('/'))
                    .is_some_and(|(_, p)| p.len() > 1)
                && !prefix.contains('*')
        }
        None => mcp_auth::https(entry),
    }
}

fn allowlisted(list: &[&str], uri: &str) -> bool {
    uri.len() <= MAX_URI
        && mcp_auth::https(uri)
        && list.iter().any(|entry| match entry.strip_suffix('*') {
            Some(prefix) => uri
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && path_ok(&format!("/{rest}"))),
            None => *entry == uri,
        })
}

/// Global redirect policy: loopback for CLI/desktop agents, or the explicit allowlist.
pub fn redirect_allowed(policy: &ClientPolicy<'_>, uri: &str) -> Option<RedirectKind> {
    if loopback_parts(uri).is_some() {
        Some(RedirectKind::Loopback)
    } else if allowlisted(policy.redirect_allowlist, uri) {
        Some(RedirectKind::Allowlisted)
    } else {
        None
    }
}

/// Per-client match: exact registered URI, or the same loopback host/path with
/// any port (native apps bind an ephemeral port).
fn client_redirect(policy: &ClientPolicy<'_>, client: &Client<'_>, uri: &str) -> bool {
    let kind = redirect_allowed(policy, uri);
    kind.is_some()
        && client.redirect_uris.iter().any(|registered| {
            *registered == uri
                || (kind == Some(RedirectKind::Loopback)
                    && loopback_parts(registered) == loopback_parts(uri))
        })
}

impl ClientPolicy<'_> {
    pub fn valid(&self) -> bool {
        let mut ids = BTreeSet::new();
        mcp_auth::https(self.resource)
            && self.clients.len() <= MAX_CLIENTS
            && self.redirect_allowlist.len() <= MAX_ALLOWLIST
            && self
                .redirect_allowlist
                .iter()
                .all(|e| allowlist_entry_valid(e))
            && self.clients.iter().all(|c| {
                client_identifier(c.client_id)
                    && ids.insert(c.client_id)
                    && !c.redirect_uris.is_empty()
                    && c.redirect_uris.len() <= MAX_REDIRECTS
                    && c.redirect_uris
                        .iter()
                        .all(|u| redirect_allowed(self, u).is_some())
            })
    }
    pub fn client(&self, id: &str) -> Option<&Client<'_>> {
        self.clients.iter().find(|c| c.client_id == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizeDeny {
    Configuration,
    InvalidRequest,
    UnknownClient,
    RedirectUri,
    ResponseType,
    Pkce,
    Scope,
    Resource,
}
impl AuthorizeDeny {
    /// RFC 6749 §4.1.2.1: never redirect to an unverified client or URI.
    pub const fn may_redirect(self) -> bool {
        !matches!(
            self,
            Self::Configuration | Self::InvalidRequest | Self::UnknownClient | Self::RedirectUri
        )
    }
    pub const fn oauth_error(self) -> &'static str {
        match self {
            Self::Configuration => "server_error",
            Self::InvalidRequest | Self::RedirectUri | Self::Pkce | Self::Resource => {
                "invalid_request"
            }
            Self::UnknownClient => "unauthorized_client",
            Self::ResponseType => "unsupported_response_type",
            Self::Scope => "invalid_scope",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AuthorizeRequest<'a> {
    pub client_id: &'a str,
    pub redirect_uri: &'a str,
    pub redirect_kind: RedirectKind,
    pub code_challenge: &'a str,
    pub state: Option<&'a str>,
    pub scope: &'static str,
}

/// RFC 7636 verifier syntax: 43–128 unreserved characters.
pub fn pkce_verifier_valid(v: &str) -> bool {
    (43..=128).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
}
/// An S256 challenge is exactly BASE64URL(SHA-256) without padding: 43 chars.
pub fn pkce_challenge_valid(c: &str) -> bool {
    c.len() == 43
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
/// S256 only; `plain` is never accepted.
pub fn verify_pkce_s256(verifier: &str, challenge: &str) -> bool {
    if !pkce_verifier_valid(verifier) || !pkce_challenge_valid(challenge) {
        return false;
    }
    let computed = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    computed.len() == challenge.len()
        && computed
            .bytes()
            .zip(challenge.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// Validate an authorization request (query parameters, already percent-decoded
/// by the adapter). Duplicate or missing parameters fail before any redirect.
pub fn validate_authorize<'a>(
    policy: &ClientPolicy<'_>,
    params: &[(&'a str, &'a str)],
) -> Result<AuthorizeRequest<'a>, AuthorizeDeny> {
    if !policy.valid() {
        return Err(AuthorizeDeny::Configuration);
    }
    let mut seen = BTreeSet::new();
    if params.len() > 16
        || !params
            .iter()
            .all(|(k, v)| seen.insert(*k) && v.len() <= 1024)
    {
        return Err(AuthorizeDeny::InvalidRequest);
    }
    let get = |k: &str| params.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
    let client_id = get("client_id").ok_or(AuthorizeDeny::InvalidRequest)?;
    let client = policy
        .client(client_id)
        .ok_or(AuthorizeDeny::UnknownClient)?;
    let redirect_uri = get("redirect_uri").ok_or(AuthorizeDeny::RedirectUri)?;
    if !client_redirect(policy, client, redirect_uri) {
        return Err(AuthorizeDeny::RedirectUri);
    }
    let redirect_kind = redirect_allowed(policy, redirect_uri).ok_or(AuthorizeDeny::RedirectUri)?;
    if get("response_type") != Some("code") {
        return Err(AuthorizeDeny::ResponseType);
    }
    let code_challenge = get("code_challenge")
        .filter(|c| pkce_challenge_valid(c))
        .ok_or(AuthorizeDeny::Pkce)?;
    if get("code_challenge_method") != Some("S256") {
        return Err(AuthorizeDeny::Pkce);
    }
    if get("scope").is_some_and(|s| s.split(' ').any(|x| x != READ_SCOPE)) {
        return Err(AuthorizeDeny::Scope);
    }
    // MCP authorization requires RFC 8707 resource indicators bound to this server.
    if get("resource") != Some(policy.resource) {
        return Err(AuthorizeDeny::Resource);
    }
    let state = get("state");
    if state.is_some_and(|s| s.is_empty() || s.bytes().any(|b| !(0x20..0x7f).contains(&b))) {
        return Err(AuthorizeDeny::InvalidRequest);
    }
    Ok(AuthorizeRequest {
        client_id,
        redirect_uri,
        redirect_kind,
        code_challenge,
        state,
        scope: READ_SCOPE,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationDeny {
    Disabled,
    InvalidMetadata,
    RedirectUri,
    ConfidentialClient,
    GrantType,
    Scope,
}
impl RegistrationDeny {
    pub const fn oauth_error(self) -> &'static str {
        match self {
            Self::RedirectUri => "invalid_redirect_uri",
            Self::Disabled => "access_denied",
            _ => "invalid_client_metadata",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Registration {
    pub redirect_uris: Vec<String>,
    pub client_name: Option<String>,
}

/// RFC 7591 request screening for public clients. The adapter supplies a random
/// `client_id` and storage; this function never echoes unknown metadata.
pub fn validate_registration(
    policy: &ClientPolicy<'_>,
    body: &Value,
) -> Result<Registration, RegistrationDeny> {
    if !policy.dcr_enabled {
        return Err(RegistrationDeny::Disabled);
    }
    if !policy.valid() || !body.is_object() || body.to_string().len() > 8192 {
        return Err(RegistrationDeny::InvalidMetadata);
    }
    let uris = body["redirect_uris"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_REDIRECTS)
        .ok_or(RegistrationDeny::RedirectUri)?;
    let mut redirect_uris = Vec::new();
    for u in uris {
        let u = u.as_str().ok_or(RegistrationDeny::RedirectUri)?;
        if redirect_allowed(policy, u).is_none() {
            return Err(RegistrationDeny::RedirectUri);
        }
        redirect_uris.push(u.to_owned());
    }
    if body
        .get("token_endpoint_auth_method")
        .is_some_and(|m| m != "none")
        || ["client_secret", "jwks", "jwks_uri"]
            .iter()
            .any(|k| body.get(k).is_some())
    {
        return Err(RegistrationDeny::ConfidentialClient);
    }
    let list_ok = |key: &str, allowed: &[&str], required: &str| {
        body.get(key).is_none_or(|v| {
            v.as_array().is_some_and(|a| {
                !a.is_empty()
                    && a.iter()
                        .all(|x| x.as_str().is_some_and(|s| allowed.contains(&s)))
                    && a.iter().any(|x| x == required)
            })
        })
    };
    if !list_ok(
        "grant_types",
        &["authorization_code", "refresh_token"],
        "authorization_code",
    ) || !list_ok("response_types", &["code"], "code")
    {
        return Err(RegistrationDeny::GrantType);
    }
    if body.get("scope").is_some_and(|s| {
        !s.as_str()
            .is_some_and(|s| s.split(' ').all(|x| x == READ_SCOPE))
    }) {
        return Err(RegistrationDeny::Scope);
    }
    let client_name = match body.get("client_name") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|s| {
                    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| (0x20..0x7f).contains(&b))
                })
                .ok_or(RegistrationDeny::InvalidMetadata)?
                .to_owned(),
        ),
    };
    Ok(Registration {
        redirect_uris,
        client_name,
    })
}

/// RFC 7591 response body for an adapter-issued public client id.
pub fn registration_response(client_id: &str, r: &Registration) -> Option<Value> {
    client_identifier(client_id).then(|| {
        json!({"client_id":client_id,"redirect_uris":r.redirect_uris,"client_name":r.client_name,
            "token_endpoint_auth_method":"none","grant_types":["authorization_code","refresh_token"],
            "response_types":["code"],"scope":READ_SCOPE})
    })
}

pub struct AuthServer<'a> {
    pub issuer: &'a str,
    pub authorization_endpoint: &'a str,
    pub token_endpoint: &'a str,
    /// Advertised only when DCR is enabled in the client policy.
    pub registration_endpoint: Option<&'a str>,
}

/// RFC 8414 metadata. S256 only, public clients only, read scope only.
pub fn authorization_server_metadata(a: &AuthServer<'_>, dcr_enabled: bool) -> Option<Value> {
    let endpoints_ok = mcp_auth::https(a.issuer.trim_end_matches('/'))
        && mcp_auth::https(a.authorization_endpoint)
        && mcp_auth::https(a.token_endpoint)
        && a.registration_endpoint.is_none_or(mcp_auth::https);
    if !endpoints_ok || (dcr_enabled && a.registration_endpoint.is_none()) {
        return None;
    }
    let mut m = json!({"issuer":a.issuer,"authorization_endpoint":a.authorization_endpoint,
        "token_endpoint":a.token_endpoint,"response_types_supported":["code"],
        "grant_types_supported":["authorization_code","refresh_token"],
        "code_challenge_methods_supported":["S256"],
        "token_endpoint_auth_methods_supported":["none"],
        "scopes_supported":[READ_SCOPE]});
    if dcr_enabled {
        m["registration_endpoint"] = json!(a.registration_endpoint);
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHATGPT: [&str; 2] = [
        "https://chatgpt.com/connector_platform_oauth_redirect",
        "https://chatgpt.com/connector/oauth/*",
    ];
    const CLAUDE_REDIRECTS: [&str; 1] = ["http://localhost/callback"];
    const CODEX_REDIRECTS: [&str; 1] = ["http://127.0.0.1/auth/callback"];
    const CHATGPT_REDIRECTS: [&str; 1] = ["https://chatgpt.com/connector_platform_oauth_redirect"];

    fn clients() -> [Client<'static>; 3] {
        [
            Client {
                client_id: "claude-code",
                redirect_uris: &CLAUDE_REDIRECTS,
            },
            Client {
                client_id: "codex",
                redirect_uris: &CODEX_REDIRECTS,
            },
            Client {
                client_id: "chatgpt",
                redirect_uris: &CHATGPT_REDIRECTS,
            },
        ]
    }
    fn policy<'a>(clients: &'a [Client<'a>], dcr: bool) -> ClientPolicy<'a> {
        ClientPolicy {
            clients,
            redirect_allowlist: &CHATGPT,
            resource: "https://resource.example/mcp",
            dcr_enabled: dcr,
        }
    }
    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    #[test]
    fn redirect_policy_accepts_loopback_and_allowlist_only() {
        let c = clients();
        let p = policy(&c, false);
        assert!(p.valid());
        for ok in [
            "http://127.0.0.1:33418/callback",
            "http://127.0.0.1/callback",
            "http://localhost:8080/oauth/callback",
            "http://[::1]:5000/cb",
            "http://localhost:65535/x",
        ] {
            assert_eq!(
                redirect_allowed(&p, ok),
                Some(RedirectKind::Loopback),
                "{ok}"
            );
        }
        for ok in [
            "https://chatgpt.com/connector_platform_oauth_redirect",
            "https://chatgpt.com/connector/oauth/abc-123",
        ] {
            assert_eq!(
                redirect_allowed(&p, ok),
                Some(RedirectKind::Allowlisted),
                "{ok}"
            );
        }
        for bad in [
            "http://localhost.evil.test/cb",
            "http://127.0.0.1.evil.test/cb",
            "http://evil.test@127.0.0.1/cb",
            "http://127.0.0.1@evil.test/cb",
            "http://127.0.0.2/cb",
            "http://localhost:0/cb",
            "http://localhost:65536/cb",
            "http://localhost:/cb",
            "http://localhost:08080/cb",
            "http://localhost",
            "http://localhost:8080",
            "http://localhost:8080/cb?x=1",
            "http://localhost:8080/cb#frag",
            "http://localhost:8080/%2e%2e/cb",
            "http://localhost:8080/../cb",
            "http://LOCALHOST:8080/cb",
            "https://localhost:8080/cb",
            "http://[::2]:8080/cb",
            "http://chatgpt.com/connector_platform_oauth_redirect",
            "https://chatgpt.com/connector_platform_oauth_redirect/extra",
            "https://chatgpt.com/connector/oauth/",
            "https://chatgpt.com/connector/oauth/../../steal",
            "https://chatgpt.com/connector/oauthx",
            "https://chatgpt.com.evil.test/connector/oauth/a",
            "https://evil.test/connector/oauth/a",
            "https://chatgpt.com/connector/oauth/a?code=x",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(redirect_allowed(&p, bad), None, "{bad}");
        }
    }

    #[test]
    fn allowlist_rejects_arbitrary_wildcards() {
        for bad in [
            "https://*.chatgpt.com/cb",
            "https://*",
            "https://chatgpt.com/*",
            "https://chatgpt.com*",
            "https://chatgpt.com/a/*/b",
            "https://chatgpt.com/a*",
            "http://chatgpt.com/cb",
            "https://chatgpt.com/cb?x=1",
        ] {
            assert!(!allowlist_entry_valid(bad), "{bad}");
            let list = [bad];
            let c = clients();
            let p = ClientPolicy {
                redirect_allowlist: &list,
                ..policy(&c, false)
            };
            assert!(!p.valid(), "{bad}");
        }
        for ok in CHATGPT {
            assert!(allowlist_entry_valid(ok), "{ok}");
        }
        // A configured client cannot register a URI outside the global policy.
        let evil = ["https://evil.test/cb"];
        let c = [Client {
            client_id: "x",
            redirect_uris: &evil,
        }];
        assert!(!policy(&c, false).valid());
    }

    fn params<'a>(over: &[(&'a str, &'a str)], drop: &[&str]) -> Vec<(&'a str, &'a str)> {
        let mut base = vec![
            ("response_type", "code"),
            ("client_id", "claude-code"),
            ("redirect_uri", "http://localhost:49152/callback"),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
            ("scope", "infra:read"),
            ("resource", "https://resource.example/mcp"),
            ("state", "xyz"),
        ];
        base.retain(|(k, _)| !drop.contains(k) && !over.iter().any(|(o, _)| o == k));
        base.extend_from_slice(over);
        base
    }

    #[test]
    fn authorize_binds_client_redirect_pkce_scope_and_resource() {
        let c = clients();
        let p = policy(&c, false);
        let ok = validate_authorize(&p, &params(&[], &[])).unwrap();
        assert_eq!(ok.client_id, "claude-code");
        assert_eq!(ok.redirect_kind, RedirectKind::Loopback);
        assert_eq!(ok.scope, "infra:read");
        // Loopback: any port, same host/path (RFC 8252 §7.3).
        assert!(
            validate_authorize(
                &p,
                &params(&[("redirect_uri", "http://localhost:1455/callback")], &[])
            )
            .is_ok()
        );
        let codex = params(
            &[
                ("client_id", "codex"),
                ("redirect_uri", "http://127.0.0.1:1455/auth/callback"),
            ],
            &[],
        );
        assert!(validate_authorize(&p, &codex).is_ok());
        let chatgpt = params(
            &[
                ("client_id", "chatgpt"),
                (
                    "redirect_uri",
                    "https://chatgpt.com/connector_platform_oauth_redirect",
                ),
            ],
            &[],
        );
        assert_eq!(
            validate_authorize(&p, &chatgpt).unwrap().redirect_kind,
            RedirectKind::Allowlisted
        );
        let deny = |over: &[(&str, &str)], drop: &[&str]| {
            validate_authorize(&p, &params(over, drop)).unwrap_err()
        };
        use AuthorizeDeny::*;
        assert_eq!(deny(&[("client_id", "unknown")], &[]), UnknownClient);
        assert_eq!(deny(&[], &["client_id"]), InvalidRequest);
        // Another client's URI, other loopback host/path, or arbitrary host.
        assert_eq!(
            deny(
                &[("redirect_uri", "http://127.0.0.1:1455/auth/callback")],
                &[]
            ),
            RedirectUri
        );
        assert_eq!(
            deny(&[("redirect_uri", "http://localhost:1455/other")], &[]),
            RedirectUri
        );
        assert_eq!(
            deny(&[("redirect_uri", "https://evil.test/callback")], &[]),
            RedirectUri
        );
        assert_eq!(deny(&[], &["redirect_uri"]), RedirectUri);
        assert_eq!(deny(&[("response_type", "token")], &[]), ResponseType);
        assert_eq!(deny(&[("code_challenge_method", "plain")], &[]), Pkce);
        assert_eq!(deny(&[], &["code_challenge_method"]), Pkce);
        assert_eq!(deny(&[], &["code_challenge"]), Pkce);
        assert_eq!(deny(&[("code_challenge", "short")], &[]), Pkce);
        assert_eq!(deny(&[("scope", "infra:read infra:write")], &[]), Scope);
        assert_eq!(deny(&[("scope", "infra:exec")], &[]), Scope);
        assert_eq!(deny(&[], &["resource"]), Resource);
        assert_eq!(
            deny(&[("resource", "https://other.example/mcp")], &[]),
            Resource
        );
        // Duplicate parameter is rejected before client lookup.
        let mut dup = params(&[], &[]);
        dup.push(("redirect_uri", "https://evil.test/cb"));
        assert_eq!(validate_authorize(&p, &dup).unwrap_err(), InvalidRequest);
        assert!(!UnknownClient.may_redirect() && !RedirectUri.may_redirect());
        assert!(Pkce.may_redirect() && Scope.may_redirect());
    }

    #[test]
    fn pkce_s256_rfc7636_vector_and_rejections() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert!(verify_pkce_s256(verifier, CHALLENGE));
        // plain (challenge == verifier) is never accepted.
        assert!(!verify_pkce_s256(verifier, verifier));
        assert!(!verify_pkce_s256(
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXK",
            CHALLENGE
        ));
        assert!(!verify_pkce_s256("short", CHALLENGE));
        assert!(!verify_pkce_s256(&"a".repeat(129), CHALLENGE));
        assert!(!verify_pkce_s256(&format!("{verifier}+"), CHALLENGE));
        assert!(!verify_pkce_s256(verifier, &format!("{CHALLENGE}=")));
        assert!(pkce_verifier_valid(&"a".repeat(43)) && pkce_verifier_valid(&"~".repeat(128)));
        assert!(!pkce_verifier_valid(&"a".repeat(42)));
    }

    #[test]
    fn dynamic_registration_is_off_by_default_and_public_loopback_only() {
        let c = clients();
        let body = json!({"redirect_uris":["http://127.0.0.1:0/cb"]});
        assert_eq!(
            validate_registration(&policy(&c, false), &body),
            Err(RegistrationDeny::Disabled)
        );
        let p = policy(&c, true);
        let ok = json!({"client_name":"Claude Code","redirect_uris":["http://localhost:51234/callback"],
            "grant_types":["authorization_code","refresh_token"],"response_types":["code"],
            "token_endpoint_auth_method":"none","scope":"infra:read","logo_uri":"https://ignored.test/x"});
        let r = validate_registration(&p, &ok).unwrap();
        let resp = registration_response("dcr-0001", &r).unwrap();
        assert_eq!(resp["token_endpoint_auth_method"], "none");
        assert!(resp.get("logo_uri").is_none());
        assert!(registration_response("bad id", &r).is_none());
        use RegistrationDeny::*;
        for (body, want) in [
            (
                json!({"redirect_uris":["https://evil.test/cb"]}),
                RedirectUri,
            ),
            (json!({"redirect_uris":[]}), RedirectUri),
            (json!({}), RedirectUri),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"token_endpoint_auth_method":"client_secret_basic"}),
                ConfidentialClient,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"jwks_uri":"https://evil.test/k"}),
                ConfidentialClient,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"grant_types":["client_credentials"]}),
                GrantType,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"grant_types":["implicit","authorization_code"]}),
                GrantType,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"response_types":["token"]}),
                GrantType,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"scope":"infra:read infra:write"}),
                Scope,
            ),
            (
                json!({"redirect_uris":["http://localhost:1/cb"],"client_name":"\u{0007}"}),
                InvalidMetadata,
            ),
            (json!([]), InvalidMetadata),
        ] {
            assert_eq!(validate_registration(&p, &body), Err(want), "{body}");
        }
    }

    #[test]
    fn authorization_server_metadata_is_s256_public_read_only() {
        let a = AuthServer {
            issuer: "https://resource.example",
            authorization_endpoint: "https://resource.example/authorize",
            token_endpoint: "https://resource.example/token",
            registration_endpoint: Some("https://resource.example/register"),
        };
        let m = authorization_server_metadata(&a, false).unwrap();
        assert_eq!(m["code_challenge_methods_supported"], json!(["S256"]));
        assert_eq!(m["token_endpoint_auth_methods_supported"], json!(["none"]));
        assert_eq!(m["scopes_supported"], json!(["infra:read"]));
        assert!(m.get("registration_endpoint").is_none());
        let m = authorization_server_metadata(&a, true).unwrap();
        assert_eq!(
            m["registration_endpoint"],
            "https://resource.example/register"
        );
        let bad = AuthServer {
            token_endpoint: "http://resource.example/token",
            ..a
        };
        assert!(authorization_server_metadata(&bad, false).is_none());
        let no_reg = AuthServer {
            registration_endpoint: None,
            ..a
        };
        assert!(authorization_server_metadata(&no_reg, true).is_none());
    }
}
