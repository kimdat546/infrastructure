//! Native verification of owner-bound RS256 tokens. No issuance, discovery from claims,
//! credential logging, or deployment. The platform must supply trusted configuration.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
#[cfg(not(target_arch = "wasm32"))]
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};

/// RS256 (PKCS#1 v1.5, SHA-256, e=65537) verification of `signed` with the
/// selected modulus. Native uses ring; a Workers adapter supplies the result of
/// Web Crypto verification over the same bytes and key.
pub type RsaVerify<'f> = &'f dyn Fn(&[u8], &[u8], &[u8]) -> bool;

#[cfg(not(target_arch = "wasm32"))]
pub fn ring_rs256(modulus: &[u8], signed: &[u8], sig: &[u8]) -> bool {
    RsaPublicKeyComponents {
        n: modulus,
        e: &[1u8, 0, 1][..],
    }
    .verify(&RSA_PKCS1_2048_8192_SHA256, signed, sig)
    .is_ok()
}
use serde_json::Value;

const MAX_SAFE: u64 = 9_007_199_254_740_991;
const PRIVATE: [&str; 8] = ["d", "p", "q", "dp", "dq", "qi", "oth", "k"];
const FORBIDDEN: [&str; 6] = ["crit", "jku", "jwk", "x5u", "x5c", "b64"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    OAuth,
    Access,
}

pub struct Config<'a> {
    pub mode: Mode,
    pub issuer: &'a str,
    pub audience: &'a str,
    pub owner: &'a str,
    pub jwks: &'a Value,
    /// Access mode only: Cloudflare Access service-token Client IDs (the signed
    /// `common_name` claim) that the owner delegated read access to. Empty denies
    /// every service token. Never a client secret; Access consumes secrets at the edge.
    pub service_tokens: &'a [&'a str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    /// RFC 9068 access token issued to an OAuth client (`client_id` claim).
    OAuth,
    /// Interactive owner session asserted by Cloudflare Access.
    AccessUser,
    /// Headless agent authenticated by an allowlisted Access service token.
    AccessService,
}
impl ClientKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OAuth => "oauth",
            Self::AccessUser => "access_user",
            Self::AccessService => "access_service",
        }
    }
}

/// Constructible only after signature and claim verification in this module.
pub struct VerifiedIdentity<'a> {
    owner: &'a str,
    client_id: String,
    kind: ClientKind,
}
impl<'a> VerifiedIdentity<'a> {
    /// Every verified caller acts read-only on behalf of the configured owner.
    pub fn read_identity(&self) -> crate::mcp_policy::Identity<'a> {
        crate::mcp_policy::Identity {
            subject: self.owner,
            scopes: &["infra:read"],
        }
    }
    /// Signed, bounded client identifier used for audit and rate limiting.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }
    pub fn kind(&self) -> ClientKind {
        self.kind
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deny {
    Configuration,
    Missing,
    Format,
    Parse,
    Header,
    KeySelection,
    KeyPolicy,
    KeyParameters,
    Signature,
    Identity,
    Time,
}
impl Deny {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Configuration => "configuration_or_jwks",
            Self::Missing => "assertion_size_or_missing",
            Self::Format => "assertion_format",
            Self::Parse => "parse_or_crypto",
            Self::Header => "header_policy",
            Self::KeySelection => "key_selection",
            Self::KeyPolicy => "key_policy",
            Self::KeyParameters => "key_parameters",
            Self::Signature => "signature",
            Self::Identity => "identity_claims",
            Self::Time => "time_claims",
        }
    }
}

fn safe(s: &str) -> bool {
    !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control)
}
fn safe_value(v: &Value) -> bool {
    v.as_str().is_some_and(safe)
}
/// Conservative identifier charset for audit keys and allowlists.
pub fn client_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._:@".contains(&b))
}
fn has_any(v: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|k| v.get(k).is_some())
}
fn dns(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
/// Deliberately narrower than a general URL parser: canonical HTTPS DNS origin,
/// optional ASCII path, no query/fragment/userinfo/port/encoding or dot segments.
pub fn https(s: &str) -> bool {
    if !safe(s) {
        return false;
    }
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    dns(host)
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._~".contains(&b))
        && !path.split('/').any(|p| p == "." || p == "..")
}
pub fn access_issuer(s: &str) -> bool {
    let Some(team) = s
        .strip_prefix("https://")
        .and_then(|s| s.strip_suffix(".cloudflareaccess.com"))
    else {
        return false;
    };
    !team.is_empty()
        && team.len() <= 63
        && team
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !team.starts_with('-')
        && !team.ends_with('-')
}
pub(crate) fn keys(jwks: &Value) -> Option<&[Value]> {
    let list = jwks["keys"].as_array()?;
    (!list.is_empty()
        && list.len() <= 16
        && list.iter().all(|k| k.is_object() && !has_any(k, &PRIVATE)))
    .then_some(list)
}
fn ts(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= MAX_SAFE)
}
fn decode(s: &str) -> Option<Vec<u8>> {
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return None;
    }
    let b = URL_SAFE_NO_PAD.decode(s).ok()?;
    (URL_SAFE_NO_PAD.encode(&b) == s).then_some(b)
}
fn object(s: &str) -> Option<Value> {
    let v: Value = serde_json::from_slice(&decode(s)?).ok()?;
    v.is_object().then_some(v)
}
pub(crate) fn config_valid(c: &Config<'_>, now: u64) -> bool {
    safe(c.owner)
        && now <= MAX_SAFE
        && c.service_tokens.len() <= 32
        && c.service_tokens.iter().all(|t| client_identifier(t))
        && (c.mode == Mode::Access || c.service_tokens.is_empty())
        && match c.mode {
            Mode::OAuth => https(c.issuer) && https(c.audience),
            Mode::Access => {
                access_issuer(c.issuer)
                    && c.owner.contains('@')
                    && c.audience.len() == 64
                    && c.audience
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }
        }
}
/// Verify the exact signed bytes; no alternate algorithms, remote JWT keys, or
/// implicit trust in Access headers. Only the verified owner/read scope escapes.
#[cfg(not(target_arch = "wasm32"))]
pub fn verify<'a>(
    authorization: Option<&str>,
    c: &Config<'a>,
    now: u64,
) -> Result<VerifiedIdentity<'a>, Deny> {
    verify_with(authorization, c, now, &ring_rs256)
}

/// Same checks as [`verify`] with an injected RS256 primitive. Every header,
/// key, claim and time rule stays in this function.
pub fn verify_with<'a>(
    authorization: Option<&str>,
    c: &Config<'a>,
    now: u64,
    rs256: RsaVerify<'_>,
) -> Result<VerifiedIdentity<'a>, Deny> {
    if !config_valid(c, now) {
        return Err(Deny::Configuration);
    }
    // Select only object keys. A private key in a trusted set is a configuration failure,
    // except a selected private key is categorized as key_policy for legacy diagnostics.
    let list = c.jwks["keys"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 16)
        .ok_or(Deny::Configuration)?;
    let raw = authorization
        .filter(|s| s.len() <= 16384)
        .ok_or(Deny::Missing)?;
    let token = match c.mode {
        Mode::OAuth => raw.strip_prefix("Bearer ").ok_or(Deny::Format)?,
        Mode::Access => raw,
    };
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Deny::Format);
    };
    let header = object(h).ok_or(Deny::Parse)?;
    let claim = object(p).ok_or(Deny::Parse)?;
    let typ_ok = match c.mode {
        Mode::OAuth => header["typ"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case("at+jwt")),
        Mode::Access => header.get("typ").is_none() || header["typ"] == "JWT",
    };
    if header["alg"] != "RS256"
        || !typ_ok
        || !safe_value(&header["kid"])
        || has_any(&header, &FORBIDDEN)
    {
        return Err(Deny::Header);
    }
    let mut matches = list.iter().filter(|k| k["kid"] == header["kid"]);
    let k = matches.next().ok_or(Deny::KeySelection)?;
    if matches.next().is_some() {
        return Err(Deny::KeySelection);
    }
    let meta_ok = match c.mode {
        Mode::OAuth => k["alg"] == "RS256" && k["use"] == "sig",
        Mode::Access => {
            (k.get("alg").is_none() || k["alg"] == "RS256")
                && (k.get("use").is_none() || k["use"] == "sig")
        }
    };
    if k["kty"] != "RSA"
        || !meta_ok
        || has_any(k, &PRIVATE)
        || k.get("key_ops").is_some_and(|v| {
            !v.as_array()
                .is_some_and(|a| a.iter().any(|v| v == "verify"))
        })
    {
        return Err(Deny::KeyPolicy);
    }
    if keys(c.jwks).is_none() {
        return Err(Deny::Configuration);
    }
    let n = k["n"]
        .as_str()
        .filter(|s| s.len() <= 1024)
        .ok_or(Deny::KeyParameters)?;
    let modulus = decode(n).ok_or(Deny::Parse)?;
    if modulus.len() < 256 || modulus[0] == 0 || k["e"] != "AQAB" {
        return Err(Deny::KeyParameters);
    }
    let sig = decode(s).ok_or(Deny::Parse)?;
    let signed = token.get(..h.len() + 1 + p.len()).ok_or(Deny::Parse)?;
    if !rs256(&modulus, signed.as_bytes(), &sig) {
        return Err(Deny::Signature);
    }
    let service = c.mode == Mode::Access && claim.get("common_name").is_some();
    let identity_ok = claim["iss"] == c.issuer
        && match c.mode {
            Mode::OAuth => {
                claim["sub"] == c.owner
                    && claim["aud"] == c.audience
                    && safe_value(&claim["client_id"])
                    && safe_value(&claim["jti"])
                    && claim["scope"]
                        .as_str()
                        .is_some_and(|s| s.len() <= 1024 && s.split(' ').any(|s| s == "infra:read"))
            }
            Mode::Access => {
                let audience_ok = match &claim["aud"] {
                    Value::String(aud) => service && aud == c.audience,
                    Value::Array(aud) => aud.len() == 1 && aud[0] == c.audience,
                    _ => false,
                };
                if !audience_ok || claim["type"] != "app" {
                    return Err(Deny::Identity);
                }
                if service {
                    // Service-token assertion: no user identity, exact allowlisted Client ID.
                    claim.get("email").is_none()
                        && claim["sub"].as_str().is_some_and(|s| s.len() <= 2048)
                        && claim["common_name"].as_str().is_some_and(|cn| {
                            client_identifier(cn) && c.service_tokens.contains(&cn)
                        })
                } else {
                    claim["email"] == c.owner && safe_value(&claim["sub"])
                }
            }
        };
    if !identity_ok {
        return Err(Deny::Identity);
    }
    let (Some(iat), Some(exp)) = (ts(&claim["iat"]), ts(&claim["exp"])) else {
        return Err(Deny::Time);
    };
    let nbf_ok = match claim.get("nbf") {
        None => c.mode == Mode::OAuth || service,
        Some(v) => ts(v).is_some_and(|n| n <= now),
    };
    if iat > now || exp <= now || exp <= iat || exp - iat > 900 || !nbf_ok {
        return Err(Deny::Time);
    }
    let (client_id, kind) = match c.mode {
        Mode::OAuth => (claim["client_id"].as_str(), ClientKind::OAuth),
        Mode::Access if service => (claim["common_name"].as_str(), ClientKind::AccessService),
        Mode::Access => (
            claim["client_id"].as_str().or(Some("access-user")),
            ClientKind::AccessUser,
        ),
    };
    let client_id = client_id
        .filter(|id| client_identifier(id))
        .ok_or(Deny::Identity)?
        .to_owned();
    Ok(VerifiedIdentity {
        owner: c.owner,
        client_id,
        kind,
    })
}

/// Screen the whole incoming set before replacing a working key snapshot.
pub fn valid_access_key_set(jwks: &Value) -> bool {
    let Some(list) = keys(jwks) else { return false };
    let mut ids = std::collections::BTreeSet::new();
    list.iter().all(|k| {
        safe_value(&k["kid"])
            && ids.insert(k["kid"].as_str())
            && k["kty"] == "RSA"
            && k["e"] == "AQAB"
            && k.get("alg").is_none_or(|x| x == "RS256")
            && k.get("use").is_none_or(|x| x == "sig")
            && k.get("key_ops").is_none_or(|x| {
                x.as_array()
                    .is_some_and(|ops| ops.iter().any(|op| op == "verify"))
            })
            && k["n"]
                .as_str()
                .filter(|s| s.len() <= 1024)
                .and_then(decode)
                .is_some_and(|n| {
                    (256..=768).contains(&n.len()) && n[0] != 0 && n[n.len() - 1] & 1 == 1
                })
    })
}

pub struct JwksReply {
    pub status: u16,
    pub redirected: bool,
    pub body: Vec<u8>,
}
/// An injected transport must enforce a 5 s timeout, no redirects and 64 KiB
/// streaming limit before returning. The URL comes only from trusted config.
pub fn load_access_jwks(
    issuer: &str,
    fetch: impl FnOnce(&str) -> Option<JwksReply>,
) -> Option<Value> {
    if !access_issuer(issuer) {
        return None;
    }
    let r = fetch(&format!("{issuer}/cdn-cgi/access/certs"))?;
    if r.status != 200 || r.redirected || r.body.len() > 65_536 {
        return None;
    }
    let v: Value = serde_json::from_slice(&r.body).ok()?;
    keys(&v)?;
    Some(serde_json::json!({"keys":v["keys"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn fixed_issuer_jwks_is_bounded_and_denies_redirects() {
        let issuer = "https://fixture.cloudflareaccess.com";
        let value = json!({"keys":[{"kid":"k","kty":"RSA","n":"mock","e":"AQAB"}]});
        let r = load_access_jwks(issuer, |url| {
            assert_eq!(
                url,
                "https://fixture.cloudflareaccess.com/cdn-cgi/access/certs"
            );
            Some(JwksReply {
                status: 200,
                redirected: false,
                body: value.to_string().into_bytes(),
            })
        });
        assert_eq!(r, Some(value.clone()));
        for invalid in [
            "http://fixture.cloudflareaccess.com",
            "https://fixture.cloudflareaccess.com.evil.test",
            "https://fixture.cloudflareaccess.com/path",
            "https://evil.test",
        ] {
            assert!(
                load_access_jwks(invalid, |_| panic!("invalid issuer must not fetch")).is_none()
            );
        }
        for (status, redirected, body) in [
            (302, false, value.to_string().into_bytes()),
            (200, true, value.to_string().into_bytes()),
            (206, false, value.to_string().into_bytes()),
            (200, false, vec![b' '; 65_537]),
            (200, false, b"{".to_vec()),
            (200, false, b"{\"keys\":[]}".to_vec()),
            (200, false, b"{\"keys\":[{\"d\":\"private\"}]}".to_vec()),
        ] {
            assert!(
                load_access_jwks(issuer, |_| Some(JwksReply {
                    status,
                    redirected,
                    body
                }))
                .is_none()
            );
        }
    }
    #[test]
    fn independently_signed_negative_claims() {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        let jwks = json!({"keys":[f["jwk"]]});
        let cases = f["cases"].as_array().expect("independent signed cases");
        assert!(cases.len() >= 28);
        let aud = "a".repeat(64);
        for c in cases {
            let cfg = if c["mode"] == "oauth" {
                Config {
                    mode: Mode::OAuth,
                    issuer: "https://issuer.example/",
                    audience: "https://resource.example/mcp",
                    owner: "fixture-owner",
                    jwks: &jwks,
                    service_tokens: &[],
                }
            } else {
                Config {
                    mode: Mode::Access,
                    issuer: "https://fixture.cloudflareaccess.com",
                    audience: &aud,
                    owner: "fixture@example.test",
                    jwks: &jwks,
                    service_tokens: &[],
                }
            };
            let result = verify(c["token"].as_str(), &cfg, 100000);
            assert_eq!(result.is_ok(), c["accepted"] == true, "{}", c["name"]);
            if let Ok(identity) = result {
                assert_eq!(identity.read_identity().scopes, &["infra:read"]);
            }
        }
    }
    #[test]
    fn service_token_assertions_require_exact_aud_and_allowlist() {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-service-tokens.json"
        ))
        .unwrap();
        let jwks = json!({"keys":[f["jwk"]]});
        let aud = "a".repeat(64);
        let allow: Vec<&str> = f["service_allowlist"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let cfg = Config {
            mode: Mode::Access,
            issuer: "https://fixture.cloudflareaccess.com",
            audience: &aud,
            owner: "fixture@example.test",
            jwks: &jwks,
            service_tokens: &allow,
        };
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() >= 26);
        for c in cases {
            let r = verify(c["token"].as_str(), &cfg, 100000);
            assert_eq!(r.is_ok(), c["accepted"] == true, "{}", c["name"]);
            if let Ok(id) = r {
                let kind = if c["kind"] == "service" {
                    ClientKind::AccessService
                } else {
                    ClientKind::AccessUser
                };
                assert_eq!(id.kind(), kind, "{}", c["name"]);
                let expected = c["client_id"].as_str().unwrap_or("access-user");
                assert_eq!(id.client_id(), expected, "{}", c["name"]);
                assert_eq!(id.read_identity().scopes, &["infra:read"]);
                assert_eq!(id.read_identity().subject, "fixture@example.test");
            }
        }
        // Neither the original nor the provider-shaped assertion grants access on its own.
        let svc = cases.iter().find(|c| c["name"] == "service_ok").unwrap();
        let closed = Config {
            service_tokens: &[],
            ..cfg
        };
        let shaped = cases
            .iter()
            .find(|c| c["name"] == "service_access_shape")
            .unwrap();
        for case in [svc, shaped] {
            assert!(matches!(
                verify(case["token"].as_str(), &closed, 100000),
                Err(Deny::Identity)
            ));
        }
        // Service tokens are an Access-only path; OAuth config with an allowlist is invalid.
        let oauth = Config {
            mode: Mode::OAuth,
            issuer: "https://issuer.example/",
            audience: "https://resource.example/mcp",
            owner: "fixture-owner",
            jwks: &jwks,
            service_tokens: &allow,
        };
        assert!(matches!(
            verify(svc["token"].as_str(), &oauth, 100000),
            Err(Deny::Configuration)
        ));
        // Allowlist entries must be plain identifiers (no wildcards).
        let wildcard = Config {
            service_tokens: &["*"],
            ..cfg
        };
        assert!(matches!(
            verify(svc["token"].as_str(), &wildcard, 100000),
            Err(Deny::Configuration)
        ));
    }
    #[test]
    fn independent_signed_token_fixture() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        let jwks = json!({"keys":[fixture["jwk"]]});
        let oauth = Config {
            mode: Mode::OAuth,
            issuer: "https://issuer.example/",
            audience: "https://resource.example/mcp",
            owner: "fixture-owner",
            jwks: &jwks,
            service_tokens: &[],
        };
        let aud = "a".repeat(64);
        let access = Config {
            mode: Mode::Access,
            issuer: "https://fixture.cloudflareaccess.com",
            audience: &aud,
            owner: "fixture@example.test",
            jwks: &jwks,
            service_tokens: &[],
        };
        for (cfg, raw) in [
            (
                &oauth,
                format!("Bearer {}", fixture["oauth"].as_str().unwrap()),
            ),
            (&access, fixture["access"].as_str().unwrap().to_owned()),
        ] {
            let id = verify(Some(&raw), cfg, 100000).unwrap().read_identity();
            assert_eq!(id.subject, cfg.owner);
            assert_eq!(id.scopes, &["infra:read"]);
            assert!(matches!(verify(Some(&raw), cfg, 100300), Err(Deny::Time)));
            assert!(matches!(verify(Some(&raw), cfg, 99989), Err(Deny::Time)));
            let mut parts: Vec<_> = raw.split('.').map(str::to_owned).collect();
            let mut sig = decode(&parts[2]).unwrap();
            sig[0] ^= 1;
            parts[2] = URL_SAFE_NO_PAD.encode(sig);
            assert!(matches!(
                verify(Some(&parts.join(".")), cfg, 100000),
                Err(Deny::Signature)
            ));
            assert!(verify(Some(&format!("{raw}=")), cfg, 100000).is_err());
            assert!(verify(None, cfg, 100000).is_err());
            let duplicate = json!({"keys":[fixture["jwk"],fixture["jwk"]]});
            let bad = Config {
                jwks: &duplicate,
                ..*cfg
            };
            assert!(matches!(
                verify(Some(&raw), &bad, 100000),
                Err(Deny::KeySelection)
            ));
            let bad = Config {
                owner: "other@example.test",
                ..*cfg
            };
            assert!(matches!(
                verify(Some(&raw), &bad, 100000),
                Err(Deny::Identity)
            ));
        }
        assert!(verify(Some(fixture["access"].as_str().unwrap()), &oauth, 100000).is_err());
        assert!(verify(Some(fixture["oauth"].as_str().unwrap()), &access, 100000).is_err());
    }
}
