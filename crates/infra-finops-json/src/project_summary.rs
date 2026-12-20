//! One owner-scoped historical inventory view. No runtime I/O, receipt or job source.
use crate::mcp_auth::{ClientKind, VerifiedIdentity};
use serde_json::{Value, json};

pub const PROJECT: &str = "minevo-web";
const SECONDS_PER_DAY: u64 = 86_400;
const MAX_AGE_DAYS: u64 = 7;

/// Selected by the trusted adapter, never deserialized from client input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Catalog {
    Repository,
    Fixture,
}

impl Catalog {
    fn label(self) -> &'static str {
        match self {
            Self::Repository => "checked_in_inventory",
            Self::Fixture => "synthetic_fixture",
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Repository => include_bytes!("../../../inventory/projects.json"),
            Self::Fixture => include_bytes!("../../../fixtures/projects/summary.json"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Forbidden;

pub(crate) fn owner_read(id: &VerifiedIdentity<'_>, owner: &str) -> bool {
    let read = id.read_identity();
    id.kind() == ClientKind::AccessUser
        && !owner.is_empty()
        && read.subject == owner
        && read.scopes.contains(&"infra:read")
}

pub fn read(
    id: Option<&VerifiedIdentity<'_>>,
    owner: &str,
    binding: Option<Catalog>,
    project: &str,
    now: u64,
) -> Result<Value, Forbidden> {
    gated(id, owner, binding, project, |source| {
        project_view(source, now, source.bytes())
    })
}

fn gated<T>(
    id: Option<&VerifiedIdentity<'_>>,
    owner: &str,
    binding: Option<Catalog>,
    project: &str,
    load: impl FnOnce(Catalog) -> T,
) -> Result<T, Forbidden> {
    let binding = binding.ok_or(Forbidden)?;
    if project != PROJECT || !id.is_some_and(|id| owner_read(id, owner)) {
        return Err(Forbidden);
    }
    Ok(load(binding))
}

// Inventory dates have day precision. Never invent an exact observation second.
fn utc_day(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 10
        || !b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
    {
        return None;
    }
    let y = s[..4].parse::<u64>().ok()?;
    let m = s[5..7].parse::<usize>().ok()?;
    let d = s[8..].parse::<u64>().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let mut months = [31_u64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    months[1] += u64::from(leap);
    if !(1..=months[m - 1]).contains(&d) {
        return None;
    }
    let leap_days = |n: u64| n / 4 - n / 100 + n / 400;
    let years = (y - 1970) * 365 + leap_days(y - 1) - leap_days(1969);
    Some(years + months[..m - 1].iter().sum::<u64>() + d - 1)
}

#[derive(serde::Serialize)]
struct Inventory<'a> {
    framework: Option<&'a str>,
    node: Option<&'a str>,
    last_build: Option<&'a str>,
}

#[derive(serde::Serialize)]
struct ProjectSummary<'a> {
    schema_version: u8,
    project: &'static str,
    source: &'static str,
    source_file: &'static str,
    as_of_utc_date: Option<&'a str>,
    age_utc_days: Option<u64>,
    max_age_utc_days: u64,
    freshness: &'static str,
    inventory: Inventory<'a>,
    field_state: &'static str,
    live_health: &'static str,
}

fn project_view(source: Catalog, now: u64, bytes: &[u8]) -> Value {
    let snapshot = serde_json::from_slice::<Value>(bytes).unwrap_or(Value::Null);
    let row = snapshot["vercel"].as_array().and_then(|rows| {
        let mut scoped = rows.iter().filter(|r| r["name"] == PROJECT);
        let only = scoped.next()?;
        scoped.next().is_none().then_some(only)
    });
    let date = snapshot["as_of"].as_str();
    let age = date
        .and_then(utc_day)
        .and_then(|day| (now / SECONDS_PER_DAY).checked_sub(day));
    let observed = row.filter(|_| age.is_some());
    let field = |name: &str, allowed: &[&str]| {
        observed
            .and_then(|r| r[name].as_str())
            .filter(|s| allowed.contains(s))
    };
    let framework = field("framework", &["sveltekit", "nextjs"]);
    let node = field("node", &["20.x", "22.x", "24.x", "26.x"]);
    let build = field("last_build", &["READY", "ERROR"]);
    let field_state = match [framework, node, build].iter().flatten().count() {
        0 => "unknown",
        3 => "known",
        _ => "partial",
    };
    let freshness = match age {
        Some(_) if observed.is_none() => "unknown",
        Some(n) if n > MAX_AGE_DAYS => "stale",
        Some(_) => "fresh",
        None => "unknown",
    };
    json!(ProjectSummary {
        schema_version: 1,
        project: PROJECT,
        source: source.label(),
        source_file: match source {
            Catalog::Repository => "inventory/projects.json",
            Catalog::Fixture => "fixtures/projects/summary.json",
        },
        as_of_utc_date: date.filter(|_| observed.is_some()),
        age_utc_days: age.filter(|_| observed.is_some()),
        max_age_utc_days: MAX_AGE_DAYS,
        freshness,
        inventory: Inventory {
            framework,
            node,
            last_build: build,
        },
        field_state,
        live_health: "unknown",
    })
}

/// One-shot CLI adapter at the trusted native origin. Request fields cannot
/// select keys, owner, binding, clock or source. No arbitrary input paths.
#[cfg(not(target_arch = "wasm32"))]
pub fn cli_request(
    config: &crate::mcp_auth::Config<'_>,
    catalog: Option<Catalog>,
    now: u64,
    bytes: &[u8],
) -> Result<Value, Forbidden> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request<'a> {
        project: &'a str,
        assertion: &'a str,
    }

    if bytes.len() > 20_480 || config.mode != crate::mcp_auth::Mode::Access {
        return Err(Forbidden);
    }
    let req: Request<'_> = serde_json::from_slice(bytes).map_err(|_| Forbidden)?;
    let id = crate::mcp_auth::verify(Some(req.assertion), config, now).map_err(|_| Forbidden)?;
    read(Some(&id), config.owner, catalog, req.project, now)
}

/// CLI replay uses only existing public synthetic verification data and the
/// fixture catalog. The fixed replay credential cannot select a real catalog.
#[cfg(not(target_arch = "wasm32"))]
pub fn fixture_cli(project: &str) -> Result<Value, Forbidden> {
    use crate::mcp_auth::{Config, Mode};
    let packet: Value = serde_json::from_str(include_str!(
        "../../../fixtures/migration/mcp-signed-tokens.json"
    ))
    .map_err(|_| Forbidden)?;
    let keys = json!({"keys":[packet["jwk"]]});
    let c = Config {
        mode: Mode::Access,
        issuer: "https://fixture.cloudflareaccess.com",
        audience: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        owner: "fixture@example.test",
        jwks: &keys,
        service_tokens: &[],
    };
    let request = json!({"project":project,"assertion":packet["access"]}).to_string();
    cli_request(&c, Some(Catalog::Fixture), 100_000, request.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_before_read_and_distinguish_source() {
        let never: fn(Catalog) = |_| panic!("looked up data before admission");
        let grant = Some(Catalog::Repository);
        assert_eq!(gated(None, "owner", grant, PROJECT, never), Err(Forbidden));
        assert_eq!(gated(None, "owner", None, PROJECT, never), Err(Forbidden));
        let day = utc_day("2026-12-17").unwrap();
        let source = Catalog::Repository;
        let view = project_view(source, day * SECONDS_PER_DAY, source.bytes());
        assert_eq!(view["source"], "checked_in_inventory");
        assert_eq!(view["inventory"]["last_build"], "READY");
        assert_eq!(view["inventory"]["framework"], "sveltekit");
        assert_eq!(view["age_utc_days"], 0);
        assert_eq!(view["live_health"], "unknown");
        let replay = fixture_cli(PROJECT).unwrap();
        assert_eq!(replay["source"], "synthetic_fixture");
        assert_eq!(replay["inventory"]["last_build"], "ERROR");
        assert_eq!(fixture_cli("ngoc-blog"), Err(Forbidden));
    }

    #[test]
    fn cli_packet_has_no_request_controlled_trust_and_no_read_on_scope_denial() {
        use crate::mcp_auth::{Config, Mode, verify};
        let packet: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        let jwks = json!({"keys":[packet["jwk"]]});
        let config = Config {
            mode: Mode::Access,
            issuer: "https://fixture.cloudflareaccess.com",
            audience: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            owner: "fixture@example.test",
            jwks: &jwks,
            service_tokens: &[],
        };
        let owner = verify(packet["access"].as_str(), &config, 100_000).unwrap();
        let never: fn(Catalog) = |_| panic!("denied request loaded project data");
        for (configured, grant, project) in [
            (config.owner, None, PROJECT),
            (config.owner, Some(Catalog::Repository), "ngoc-blog"),
            ("other@example.test", Some(Catalog::Repository), PROJECT),
        ] {
            let result = gated(Some(&owner), configured, grant, project, never);
            assert_eq!(result, Err(Forbidden));
        }
        let args = json!({"project":PROJECT,"assertion":packet["access"]});
        let send =
            |v: Value, now, binding| cli_request(&config, binding, now, v.to_string().as_bytes());
        assert_eq!(send(args.clone(), 100_000, None), Err(Forbidden));
        assert_eq!(
            send(args.clone(), 0, Some(Catalog::Fixture)),
            Err(Forbidden)
        );
        let mut forged = args;
        forged["owner"] = json!(true);
        assert_eq!(
            send(forged, 100_000, Some(Catalog::Fixture)),
            Err(Forbidden)
        );
    }

    #[test]
    fn day_precision_boundaries_and_missing_or_ambiguous_rows() {
        let source = Catalog::Fixture;
        let known = |day| project_view(source, day * SECONDS_PER_DAY, source.bytes());
        assert_eq!(known(8)["freshness"], "fresh");
        assert_eq!(known(9)["freshness"], "stale");
        assert_eq!(known(9)["age_utc_days"], 8);
        let bad = ["1900-01-01", "2026-02-29", "2026-1-01", "2026-13-31"];
        for date in bad {
            assert!(utc_day(date).is_none());
        }
        assert_eq!(utc_day("1970-01-01"), Some(0));
        let leap_day = utc_day("2000-02-29").unwrap();
        assert_eq!(utc_day("2000-03-01"), Some(leap_day + 1));
        let last_feb = utc_day("2100-02-28").unwrap();
        assert_eq!(utc_day("2100-03-01"), Some(last_feb + 1));
        assert_eq!(utc_day("2026-12-17"), Some(20804));
        for bytes in [
            b"malformed".as_slice(),
            br#"{"as_of":"1970-01-01","vercel":[{"name":"other","last_build":"READY"}]}"#,
            br#"{"as_of":"1970-01-01","vercel":[{"name":"minevo-web"},{"name":"minevo-web"}]}"#,
            br#"{"vercel":[{"name":"minevo-web","last_build":"READY"}]}"#,
            Catalog::Fixture.bytes(), // future relative to clock 0
        ] {
            let view = project_view(Catalog::Fixture, 0, bytes);
            assert_eq!(view["freshness"], "unknown");
            assert!(view["age_utc_days"].is_null());
            assert!(view["inventory"]["last_build"].is_null());
        }
        let src = br#"{"vercel":[{"name":"minevo-web","node":"secret","framework":"secret","last_build":"secret"}],"as_of":"1970-01-01"}"#;
        let view = project_view(Catalog::Fixture, 0, src);
        let inventory = view["inventory"].as_object().unwrap();
        assert!(inventory.values().all(Value::is_null));
        assert_eq!(view["field_state"], "unknown");
        assert!(!view.to_string().contains("secret"));
        assert!(!known(1).to_string().contains("never-return"));
    }
}
