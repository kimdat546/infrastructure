//! Offline Docker wire projections. No auth exchange, HTTP sender or mutation.
use infra_core::discovery::{SandboxNames, summarize_features, summarize_inventory};
use serde_json::{Value, json};

const ROUTES: [(&str, &str, &str); 4] = [
    ("create", "/v0/sandboxes", "post"),
    ("inspect", "/v0/sandboxes/{sandbox_id}", "get"),
    ("exec", "/v0/sandboxes/{sandbox_id}/exec", "post"),
    ("remove", "/v0/sandboxes/{sandbox_id}", "delete"),
];

fn openapi_version(v: &Value) -> bool {
    let Some(s) = v.as_str() else { return false };
    let Some(patch) = s.strip_prefix("3.0.").or_else(|| s.strip_prefix("3.1.")) else {
        return false;
    };
    !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit())
}

fn response_codes(v: &Value) -> Vec<&str> {
    v.as_object()
        .into_iter()
        .flat_map(|m| m.keys())
        .map(String::as_str)
        .filter(|s| {
            let b = s.as_bytes();
            b.len() == 3 && (b'1'..=b'5').contains(&b[0]) && b[1..].iter().all(u8::is_ascii_digit)
        })
        .collect()
}

pub fn inspect_contract(doc: &Value) -> Value {
    let operations = ROUTES.into_iter().map(|(k, p, m)| {
        let o = &doc["paths"][p][m];
        (k.into(), json!({"present":o.is_object(),"requestBodyPresent":o["requestBody"].is_object(),"responseCodes":response_codes(&o["responses"])}))
    }).collect::<serde_json::Map<_, _>>();
    json!({"openapiVersionRecognized":openapi_version(&doc["openapi"]),"operations":operations,"wireSchemaVerified":false,"liveAllowed":false})
}

fn rows(body: &Value) -> Option<&[Value]> {
    let list = if let Some(a) = body.as_array() {
        a
    } else {
        match (body["sandboxes"].as_array(), body["items"].as_array()) {
            (Some(a), None) | (None, Some(a)) => a,
            _ => return None,
        }
    };
    list.iter().all(Value::is_object).then_some(list.as_slice())
}

pub fn summarize(kind: &str, data: &Value) -> Option<Value> {
    match kind {
        "openapi" if openapi_version(&data["openapi"]) && data["paths"].is_object() => {
            let operations = ROUTES.into_iter().map(|(k,p,m)| {
                let o = &data["paths"][p][m];
                (k.into(),json!({"present":o.is_object(),"body_present":o["requestBody"].is_object(),"responses":response_codes(&o["responses"])}))
            }).collect::<serde_json::Map<_, _>>();
            Some(json!({"operations":operations,"wire_schema_verified":false}))
        }
        "openapi" => None,
        "features" if data["actions"].is_object() => {
            let c = &data["actions"]["sandbox.create"];
            let inputs: Option<Vec<&str>> = c["inputs"]
                .as_array()
                .and_then(|a| a.iter().map(Value::as_str).collect());
            let f = summarize_features(c["served"].as_bool(), inputs.as_deref());
            Some(
                json!({"create_served":f.create_served,"timeout_input":f.timeout_input,"on_timeout_input":f.on_timeout_input,"account_permission_verified":false,"ttl_delete_verified":false,"network_verified":false}),
            )
        }
        "features" => None,
        "identity_evidence" => {
            let rows: Vec<_> = rows(data)?
                .iter()
                .map(|r| SandboxNames {
                    name: r["name"].as_str(),
                    display_name: r["display_name"].as_str(),
                })
                .collect();
            let s = summarize_inventory(&rows);
            Some(
                json!({"returned_count":s.returned_count,"protected_names_match_count":s.protected_names_match_count,"all_three_match":s.all_three_match,"complete":false,"account_identity_verified":false}),
            )
        }
        _ => None,
    }
}

fn fail(
    error: &str,
    http: Option<u16>,
    auth: Option<u16>,
    stage: &str,
    diagnostic: Value,
) -> Value {
    json!({"status":"unavailable","error":error,"http_status":http,"auth_http_status":auth,"stage":stage,"diagnostic":diagnostic,"inventory":null})
}

/// Captured synthetic replies only. This boundary cannot make requests.
pub enum Reply<'a> {
    Network,
    InvalidJson(u16),
    Json(u16, &'a Value),
}

fn status(r: &Reply<'_>) -> Option<u16> {
    match r {
        Reply::Network => None,
        Reply::InvalidJson(s) | Reply::Json(s, _) => Some(*s),
    }
}

pub(crate) fn secret(v: &str) -> bool {
    !v.is_empty() && v.len() <= 8192 && v.bytes().all(|b| (b'!'..=b'~').contains(&b))
}

pub(crate) fn username_ok(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 80
        && v.as_bytes()[0].is_ascii_alphanumeric()
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn body_type(v: &Value) -> &'static str {
    match v {
        Value::Array(_) => "array",
        Value::Null => "null",
        Value::Object(_) => "object",
        Value::Bool(_) => "boolean",
        Value::String(_) => "string",
        Value::Number(_) => "number",
    }
}

pub fn list_projection(approved: bool, username: &str, pat: &str, replies: &[Reply<'_>]) -> Value {
    let null = Value::Null;
    if !approved {
        return fail(
            "explicit_read_approval_required",
            None,
            None,
            "configuration",
            null,
        );
    }
    if !username_ok(username) || !secret(pat) {
        return fail(
            "invalid_credentials_config",
            None,
            None,
            "configuration",
            null,
        );
    }
    let auth = replies.first().and_then(status);
    if let Some(s) = auth.filter(|s| !(200..=299).contains(s)) {
        return fail("auth_http_error", Some(s), auth, "authentication", null);
    }
    let Some(Reply::Json(_, body)) = replies.first() else {
        return fail(
            "auth_network_or_response_error",
            None,
            auth,
            "authentication",
            null,
        );
    };
    if !body["access_token"].as_str().is_some_and(secret) {
        return fail("invalid_auth_response", auth, auth, "authentication", null);
    }
    let http = replies.get(1).and_then(status);
    if let Some(s) = http.filter(|s| !(200..=299).contains(s)) {
        return fail("list_http_error", Some(s), auth, "list", null);
    }
    let Some(Reply::Json(_, body)) = replies.get(1) else {
        return fail("list_network_or_response_error", None, auth, "list", null);
    };
    let Some(rows) = rows(body) else {
        return fail(
            "unrecognized_list_shape",
            http,
            auth,
            "list",
            json!({"body_type":body_type(body),"sandboxes_is_array":body["sandboxes"].is_array(),"items_is_array":body["items"].is_array()}),
        );
    };
    let count = rows.len();
    let declared = body["total_count"]
        .as_u64()
        .filter(|n| *n <= 9_007_199_254_740_991 && *n >= count as u64);
    let cursor = body["next_page_cursor"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|_| true);
    json!({"status":"partial","http_status":http,"auth_http_status":auth,"stage":"list","error":null,"inventory":{"returned_count":count,"reported_total_count":declared,"next_cursor_present":cursor,"complete":false,"account_identity_verified":false,"active_count":null,"credit_balance_usd":null}})
}
