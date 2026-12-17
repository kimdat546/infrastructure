//! Fixed read-only route plan and typed summary, no HTTP sender or credentials.
pub const PROTECTED_NAMES: [&str; 3] = ["mono-reset-log", "mono-settings-parity", "web-box"];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    AuthPost,
    Get,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestSpec {
    pub method: Method,
    pub url: &'static str,
    pub limit_bytes: usize,
}
pub const REQUESTS: [RequestSpec; 4] = [
    RequestSpec {
        method: Method::AuthPost,
        url: "https://hub.docker.com/v2/auth/token",
        limit_bytes: 65536,
    },
    RequestSpec {
        method: Method::Get,
        url: "https://public-api.docker.com/v0/openapi",
        limit_bytes: 8388608,
    },
    RequestSpec {
        method: Method::Get,
        url: "https://public-api.docker.com/v0/features",
        limit_bytes: 1048576,
    },
    RequestSpec {
        method: Method::Get,
        url: "https://public-api.docker.com/v0/sandboxes",
        limit_bytes: 1048576,
    },
];
pub const TIMEOUT_SECONDS: u64 = 10;
pub fn request_plan(approved_read_only: bool) -> Option<&'static [RequestSpec; 4]> {
    approved_read_only.then_some(&REQUESTS)
}
#[derive(Debug, Clone, Copy)]
pub struct SandboxNames<'a> {
    pub name: Option<&'a str>,
    pub display_name: Option<&'a str>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct InventorySummary {
    pub returned_count: usize,
    pub protected_names_match_count: usize,
    pub all_three_match: bool,
    pub complete: bool,
    pub account_identity_verified: bool,
}
pub fn summarize_inventory(rows: &[SandboxNames<'_>]) -> InventorySummary {
    let matches = PROTECTED_NAMES
        .iter()
        .filter(|&&name| {
            rows.iter()
                .filter(|row| row.name == Some(name) || row.display_name == Some(name))
                .count()
                == 1
        })
        .count();
    InventorySummary {
        returned_count: rows.len(),
        protected_names_match_count: matches,
        all_three_match: matches == 3,
        complete: false,
        account_identity_verified: false,
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct HostFeatures {
    pub create_served: Option<bool>,
    pub timeout_input: Option<bool>,
    pub on_timeout_input: Option<bool>,
    pub account_permission_verified: bool,
    pub ttl_delete_verified: bool,
}
pub fn summarize_features(served: Option<bool>, inputs: Option<&[&str]>) -> HostFeatures {
    HostFeatures {
        create_served: served,
        timeout_input: inputs.map(|a| a.contains(&"timeout_seconds")),
        on_timeout_input: inputs.map(|a| a.contains(&"on_timeout")),
        account_permission_verified: false,
        ttl_delete_verified: false,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_fixed_routes_only() {
        assert!(request_plan(false).is_none());
        let r = request_plan(true).unwrap();
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].method, Method::AuthPost);
        assert!(r[1..].iter().all(|x| x.method == Method::Get));
        assert_eq!(r[1].limit_bytes, 8388608);
        assert_eq!(TIMEOUT_SECONDS, 10);
    }
    #[test]
    fn names_are_not_identity() {
        let rows = PROTECTED_NAMES.map(|n| SandboxNames {
            name: Some(n),
            display_name: None,
        });
        let result = summarize_inventory(&rows);
        assert!(result.all_three_match);
        assert!(!result.account_identity_verified);
        assert!(!result.complete);
        assert!(!summarize_inventory(&[rows[0], rows[0], rows[1], rows[2]]).all_three_match);
    }
    #[test]
    fn feature_availability_is_not_permission() {
        let f = summarize_features(Some(true), Some(&["timeout_seconds", "on_timeout"]));
        assert_eq!(f.on_timeout_input, Some(true));
        assert!(!f.account_permission_verified);
        assert!(!f.ttl_delete_verified);
        assert_eq!(summarize_features(None, None).on_timeout_input, None);
    }
}
