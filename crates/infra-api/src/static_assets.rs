//! Startup-only, bounded static artifact loading. Never map request paths to disk.
use axum::{
    body::{Body, Bytes},
    http::{HeaderValue, StatusCode},
    response::Response,
};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const ROUTES: [&str; 4] = [
    "/",
    "/machines/mac/",
    "/machines/thinkpad-e480/",
    "/machines/vps/",
];
fn page_redirect(path: &str) -> Option<&'static str> {
    match path {
        "/machines" | "/machines/" | "/finops" | "/finops/" | "/activity" | "/activity/"
        | "/resources" | "/resources/" | "/compute" | "/compute/" | "/projects" | "/projects/"
        | "/network" | "/network/" | "/policies" | "/policies/" => Some("/"),
        "/machines/mac" => Some("/machines/mac/"),
        "/machines/thinkpad-e480" => Some("/machines/thinkpad-e480/"),
        "/machines/vps" => Some("/machines/vps/"),
        _ => None,
    }
}
// PWA files (runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa). Optional so older
// artifacts still load; each must be a regular file inside the build root.
const PWA_FILES: [(&str, &str); 10] = [
    ("/manifest.webmanifest", "application/manifest+json"),
    ("/service-worker.js", "text/javascript; charset=utf-8"),
    ("/offline.html", "text/html; charset=utf-8"),
    ("/offline.css", "text/css; charset=utf-8"),
    ("/icons/icon-192.png", "image/png"),
    ("/icons/icon-512.png", "image/png"),
    ("/icons/maskable-192.png", "image/png"),
    ("/icons/maskable-512.png", "image/png"),
    ("/icons/apple-touch-icon.png", "image/png"),
    ("/icons/favicon-32.png", "image/png"),
];
const OFFLINE: &str = "/offline.html";
const SERVICE_WORKER: &str = "/service-worker.js";
// frame-ancestors is enforced in the HTTP header, not the meta policy.
const ASSET_CSP: &str =
    "frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'";
const HTML_CSP: &str = "frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'; worker-src 'self'; manifest-src 'self'";
// The service worker's own policy governs its fetch() calls: same-origin only.
const WORKER_CSP: &str =
    "default-src 'none'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'";
const MAX_FILE: usize = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;

struct Asset {
    content: Bytes,
    mime: &'static str,
}
#[derive(Default)]
pub struct StaticAssets {
    files: BTreeMap<String, Asset>,
    total: usize,
    entries: usize,
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.starts_with('.')
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
impl StaticAssets {
    pub fn load(root: &Path) -> Option<Self> {
        // Root and ancestors must be operator-owned and immutable during startup.
        if !fs::symlink_metadata(root).ok()?.file_type().is_dir() {
            return None;
        }
        let mut result = Self::default();
        for route in ROUTES {
            let mut dir = root.to_path_buf();
            for part in route.trim_matches('/').split('/').filter(|p| !p.is_empty()) {
                dir.push(part);
                if !fs::symlink_metadata(&dir).ok()?.file_type().is_dir() {
                    return None;
                }
            }
            result.insert(
                route.to_owned(),
                &dir.join("index.html"),
                "text/html; charset=utf-8",
            )?;
            let data = dir.join("__data.json");
            match fs::symlink_metadata(&data) {
                Ok(_) => result.insert(format!("{route}__data.json"), &data, "application/json")?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return None,
            }
        }
        result.walk_app(&root.join("_app"), "/_app", 0)?;
        for (url, mime) in PWA_FILES {
            let path = root.join(url.trim_start_matches('/'));
            match fs::symlink_metadata(&path) {
                Ok(_) => result.insert(url.to_owned(), &path, mime)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return None,
            }
        }
        if !result.files.keys().any(|p| p.ends_with(".js")) {
            return None;
        }
        Some(result)
    }

    fn insert(&mut self, url: String, path: &Path, mime: &'static str) -> Option<()> {
        let metadata = fs::symlink_metadata(path).ok()?;
        if !metadata.file_type().is_file()
            || metadata.len() > MAX_FILE as u64
            || self.files.len() >= MAX_ENTRIES
            || self.files.contains_key(&url)
        {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take((MAX_FILE + 1) as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_FILE {
            return None;
        }
        if url == OFFLINE {
            // Static, data-free offline shell: strict own CSP and no scripts.
            let html = std::str::from_utf8(&bytes).ok()?;
            if !html.contains("content=\"default-src 'none'; style-src 'self'; img-src 'self'")
                || html.to_ascii_lowercase().contains("<script")
            {
                return None;
            }
        } else if mime.starts_with("text/html") {
            let html = std::str::from_utf8(&bytes).ok()?;
            // Build provenance guard, not an authenticity proof: deploy only reviewed artifacts.
            if !html.contains("name=\"infra-build\" content=\"private-read-only\"")
                || !html
                    .to_ascii_lowercase()
                    .contains("http-equiv=\"content-security-policy\"")
            {
                return None;
            }
        }
        self.total = self.total.checked_add(bytes.len())?;
        if self.total > MAX_TOTAL {
            return None;
        }
        self.files.insert(
            url,
            Asset {
                content: Bytes::from(bytes),
                mime,
            },
        );
        Some(())
    }

    fn walk_app(&mut self, dir: &Path, prefix: &str, depth: usize) -> Option<()> {
        if depth > 8 || !fs::symlink_metadata(dir).ok()?.file_type().is_dir() {
            return None;
        }
        for item in fs::read_dir(dir).ok()? {
            let item = item.ok()?;
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return None;
            }
            let name = item.file_name();
            let name = name.to_str()?;
            if !component(name) {
                return None;
            }
            let url = format!("{prefix}/{name}");
            let kind = item.file_type().ok()?;
            if kind.is_dir() {
                self.walk_app(&item.path(), &url, depth + 1)?;
            } else if kind.is_file() {
                let mime = match item.path().extension()?.to_str()? {
                    "js" => "text/javascript; charset=utf-8",
                    "css" => "text/css; charset=utf-8",
                    "json" => "application/json",
                    "svg" => "image/svg+xml",
                    "png" => "image/png",
                    "woff2" => "font/woff2",
                    _ => return None, // no source maps, compressed variants, or unknown files
                };
                self.insert(url, &item.path(), mime)?;
            } else {
                return None;
            }
        }
        Some(())
    }

    pub fn get(&self, path: &str) -> Option<Response> {
        // This is reached only after the existing signed owner request gate.
        if let Some(location) = page_redirect(path).filter(|_| !self.files.is_empty()) {
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
            for (key, value) in [
                ("location", location),
                ("cache-control", "private, no-store"),
                ("x-content-type-options", "nosniff"),
                ("referrer-policy", "no-referrer"),
                ("x-frame-options", "DENY"),
                (
                    "content-security-policy",
                    "default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
                ),
            ] {
                response
                    .headers_mut()
                    .insert(key, HeaderValue::from_static(value));
            }
            return Some(response);
        }
        let asset = self.files.get(path)?;
        let mut response = Response::new(Body::from(asset.content.clone()));
        *response.status_mut() = StatusCode::OK;
        let (cache, csp) = if path == SERVICE_WORKER {
            // Revalidated on every update check so a release is picked up promptly.
            ("private, no-cache", WORKER_CSP)
        } else if asset.mime.starts_with("text/html") {
            ("private, no-store", HTML_CSP)
        } else {
            ("private, no-store", ASSET_CSP)
        };
        for (key, value) in [
            ("content-type", asset.mime),
            ("cache-control", cache),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "no-referrer"),
            ("x-frame-options", "DENY"),
            // Script/style policy is generated as a hash-based meta CSP by SvelteKit.
            ("content-security-policy", csp),
        ] {
            response
                .headers_mut()
                .insert(key, HeaderValue::from_static(value));
        }
        Some(response)
    }
}

#[cfg(test)]
pub fn fixture_assets() -> StaticAssets {
    let mut assets = StaticAssets::default();
    assets.files.insert(
        "/".into(),
        Asset {
            content: Bytes::from_static(b"fixture"),
            mime: "text/html; charset=utf-8",
        },
    );
    assets.files.insert(
        "/_app/immutable/entry/start.js".into(),
        Asset {
            content: Bytes::from_static(b"export {};"),
            mime: "text/javascript; charset=utf-8",
        },
    );
    assets
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn build_fixture() -> Temp {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "infra-static-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let root = Temp(path);
        for route in ROUTES {
            let dir = root.0.join(route.trim_matches('/'));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("index.html"), r#"<meta name="infra-build" content="private-read-only"><meta http-equiv="content-security-policy" content="default-src 'self'">"#).unwrap();
        }
        fs::create_dir_all(root.0.join("_app/immutable/entry")).unwrap();
        fs::write(root.0.join("_app/immutable/entry/start.js"), b"export {};").unwrap();
        root
    }
    #[test]
    fn loader_requires_private_marker_and_retains_immutable_snapshot() {
        let root = build_fixture();
        let assets = StaticAssets::load(&root.0).unwrap();
        assert!(ROUTES.iter().all(|route| assets.get(route).is_some()));
        fs::write(
            root.0.join("index.html"),
            r#"<meta http-equiv="content-security-policy" content="default-src 'self'">"#,
        )
        .unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
        // The previously loaded artifact is immutable, even after disk changes.
        assert!(assets.get("/").is_some());
    }
    #[test]
    fn loader_rejects_missing_page_or_missing_csp() {
        let root = build_fixture();
        let page = root.0.join("machines/mac/index.html");
        fs::remove_file(&page).unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
        fs::write(
            page,
            r#"<meta name="infra-build" content="private-read-only">"#,
        )
        .unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
    }
    #[test]
    fn fixed_page_redirects_preserve_api_paths() {
        let root = build_fixture();
        let assets = StaticAssets::load(&root.0).unwrap();
        for path in [
            "/machines",
            "/machines/",
            "/finops",
            "/finops/",
            "/activity",
            "/activity/",
            "/resources",
            "/resources/",
            "/compute",
            "/compute/",
            "/projects",
            "/projects/",
            "/network",
            "/network/",
            "/policies",
            "/policies/",
        ] {
            let response = assets.get(path).unwrap();
            assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
            assert_eq!(response.headers()["location"], "/");
            assert_eq!(response.headers()["cache-control"], "private, no-store");
        }
        for (path, target) in [
            ("/machines/mac", "/machines/mac/"),
            ("/machines/thinkpad-e480", "/machines/thinkpad-e480/"),
            ("/machines/vps", "/machines/vps/"),
        ] {
            assert_eq!(assets.get(path).unwrap().headers()["location"], target);
        }
        for path in [
            "/api/v1/machines",
            "/api/v1/machines/",
            "/machines/other/",
            "/finops%2F",
        ] {
            assert!(assets.get(path).is_none());
        }
    }
    #[test]
    fn oversized_and_overbudget_assets_fail_closed() {
        let root = build_fixture();
        let path = root.0.join("_app/large.js");
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_FILE as u64 + 1)
            .unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
        fs::write(&path, b"ab").unwrap();
        let mut assets = StaticAssets {
            total: MAX_TOTAL - 1,
            ..Default::default()
        };
        assert!(
            assets
                .insert("/_app/large.js".into(), &path, "text/javascript")
                .is_none()
        );
        assert!(assets.files.is_empty());
    }
    #[test]
    fn loader_rejects_unexpected_assets() {
        let root = build_fixture();
        fs::write(root.0.join("_app/private.txt"), b"fixture").unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
    }
    #[cfg(unix)]
    #[test]
    fn loader_rejects_symlink() {
        let root = build_fixture();
        std::os::unix::fs::symlink("start.js", root.0.join("_app/immutable/entry/link.js"))
            .unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
    }
    #[test]
    fn pwa_files_load_with_worker_and_html_headers() {
        let root = build_fixture();
        fs::create_dir_all(root.0.join("icons")).unwrap();
        fs::write(root.0.join("manifest.webmanifest"), br#"{"name":"Infra"}"#).unwrap();
        fs::write(root.0.join("service-worker.js"), b"self;").unwrap();
        fs::write(root.0.join("icons/icon-192.png"), b"\x89PNG").unwrap();
        let offline = root.0.join("offline.html");
        fs::write(&offline, r#"<meta http-equiv="content-security-policy" content="default-src 'none'; style-src 'self'; img-src 'self'"><h1>Offline</h1>"#).unwrap();
        let assets = StaticAssets::load(&root.0).unwrap();
        let sw = assets.get("/service-worker.js").unwrap();
        assert_eq!(sw.headers()["cache-control"], "private, no-cache");
        assert!(
            sw.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .starts_with("default-src 'none'; connect-src 'self'")
        );
        let page = assets.get("/").unwrap();
        assert_eq!(page.headers()["cache-control"], "private, no-store");
        assert!(
            page.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .ends_with("worker-src 'self'; manifest-src 'self'")
        );
        assert_eq!(
            assets.get("/manifest.webmanifest").unwrap().headers()["content-type"],
            "application/manifest+json"
        );
        assert_eq!(
            assets.get("/icons/icon-192.png").unwrap().headers()["content-type"],
            "image/png"
        );
        assert!(assets.get("/offline.html").is_some());
        assert!(assets.get("/icons/icon-512.png").is_none());
        // The offline page must stay script-free.
        fs::write(&offline, r#"<meta http-equiv="content-security-policy" content="default-src 'none'; style-src 'self'; img-src 'self'"><script>1</script>"#).unwrap();
        assert!(StaticAssets::load(&root.0).is_none());
    }
    #[test]
    fn exact_manifest_lookup_only() {
        let assets = fixture_assets();
        let r = assets.get("/").unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["cache-control"], "private, no-store");
        for path in [
            "/index.html",
            "/../",
            "/%2e%2e/",
            "/api/v1/unknown",
            "/_app/missing.js",
        ] {
            assert!(assets.get(path).is_none());
        }
    }
}
