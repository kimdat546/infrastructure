//! Pure MCP read-tool policy and sanitized report projection.
//! Not a token verifier, HTTP server or execution authorization.
use serde_json::{Map, Value, json};

pub struct Identity<'a> {
    pub subject: &'a str,
    pub scopes: &'a [&'a str],
}

fn authorized(identity: Option<&Identity<'_>>, owner: &str) -> bool {
    !owner.is_empty()
        && identity.is_some_and(|i| i.subject == owner && i.scopes.contains(&"infra:read"))
}

pub fn public_status(identity: Option<&Identity<'_>>, owner: &str) -> Value {
    if !authorized(identity, owner) {
        return json!({"error":"forbidden"});
    }
    json!({"service":"infrastructure-mcp","mode":"read_only","execution_enabled":false,
        "development_builder":"large","credit_reserve_microusd":570000,"credit_balance_microusd":null})
}

pub struct DiscoveryConfig<'a> {
    pub owner: &'a str,
    pub enabled: bool,
    pub credentials_configured: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DiscoveryFailed;

fn http(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| (100..=599).contains(n))
}

/// The caller must establish identity by verified middleware, not tool input.
/// The closure is invoked only after policy checks; it cannot enable execution.
pub fn discovery_summary(
    identity: Option<&Identity<'_>>,
    config: &DiscoveryConfig<'_>,
    discover: impl FnOnce() -> Result<Value, DiscoveryFailed>,
) -> Value {
    if !authorized(identity, config.owner) {
        return json!({"error":"forbidden"});
    }
    if !config.enabled {
        return json!({"error":"discovery_disabled"});
    }
    if !config.credentials_configured {
        return json!({"error":"credential_unconfigured"});
    }
    let Ok(r) = discover() else {
        return json!({"error":"discovery_failed"});
    };
    let mut endpoints = Map::new();
    for key in ["openapi", "features", "identity_evidence"] {
        let e = &r["endpoints"][key];
        let status = e["status"]
            .as_str()
            .filter(|s| matches!(*s, "observed" | "unavailable" | "invalid_or_network_error"))
            .unwrap_or("unknown");
        endpoints.insert(
            key.into(),
            json!({"status":status,"http_status":http(&e["http_status"])}),
        );
    }
    let status = r["status"]
        .as_str()
        .filter(|s| matches!(*s, "blocked" | "partial"))
        .unwrap_or("unknown");
    let count = r["endpoints"]["identity_evidence"]["data"]["returned_count"]
        .as_u64()
        .filter(|n| *n <= 9_007_199_254_740_991);
    json!({"status":status,"auth_http_status":http(&r["auth_http_status"]),"endpoints":endpoints,
        "returned_count":count,"complete":false,"account_identity_verified":false,
        "ttl_verified":false,"execution_enabled":false})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_read_tool_reports_and_no_provider_call_on_denial() {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-read-policy-parity.json"
        ))
        .unwrap();
        let cases = f["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 17);
        for c in cases {
            let scopes: Vec<_> = c["identity"]["scopes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let identity = c["identity"]["subject"].as_str().map(|subject| Identity {
                subject,
                scopes: &scopes,
            });
            let owner = c["owner"].as_str().unwrap();
            let mut calls = 0;
            let actual = if c["kind"] == "status" {
                public_status(identity.as_ref(), owner)
            } else {
                let config = DiscoveryConfig {
                    owner,
                    enabled: c["enabled"] == true,
                    credentials_configured: c["credentials_configured"] == true,
                };
                let result = discovery_summary(identity.as_ref(), &config, || {
                    calls += 1;
                    if c["failed"] == true {
                        Err(DiscoveryFailed)
                    } else {
                        Ok(c["reply"].clone())
                    }
                });
                assert_eq!(Some(calls), c["calls"].as_u64());
                result
            };
            assert_eq!(actual, c["expected"], "{}", c["name"]);
            assert!(!actual.to_string().contains("fixture-secret"));
        }
    }
}
