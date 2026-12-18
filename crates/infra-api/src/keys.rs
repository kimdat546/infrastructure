//! Trusted key snapshots. Refresh runs independently of requests and their headers.
use infra_finops_json::mcp_auth::{self, JwksReply};
use serde_json::Value;
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};

const LIMIT: usize = 65_536;
const TTL: u64 = 900;
const REFRESH: u64 = 300;
const RETRY: u64 = 60;

struct Snapshot {
    keys: Arc<Value>,
    issued: u64,
    expires: u64,
    deadline: Instant,
}

impl Snapshot {
    fn new(keys: Value, issued: u64, ttl: u64) -> Option<Self> {
        if !(1..=3600).contains(&ttl) || !mcp_auth::valid_access_key_set(&keys) {
            return None;
        }
        Some(Self {
            keys: Arc::new(keys),
            issued,
            expires: issued.checked_add(ttl)?,
            deadline: Instant::now().checked_add(Duration::from_secs(ttl))?,
        })
    }
}

pub struct KeyStore(RwLock<Snapshot>);

impl KeyStore {
    pub fn new(keys: Value, issued: u64, ttl: u64) -> Option<Self> {
        Some(Self(RwLock::new(Snapshot::new(keys, issued, ttl)?)))
    }

    pub fn current(&self, now: u64) -> Option<Arc<Value>> {
        let s = self.0.read().ok()?;
        (now >= s.issued && now < s.expires && Instant::now() < s.deadline)
            .then(|| Arc::clone(&s.keys))
    }

    fn replace(&self, keys: Value, now: u64) -> Option<()> {
        let next = Snapshot::new(keys, now, TTL)?;
        let mut guard = self.0.write().ok()?;
        if now < guard.issued {
            return None;
        }
        *guard = next;
        Some(())
    }

    pub fn load(issuer: &str) -> Option<Self> {
        match std::env::var("INFRA_ACCESS_JWKS_MODE").as_deref() {
            Ok("https")
                if std::env::var_os("INFRA_ACCESS_JWKS_FILE").is_none()
                    && std::env::var_os("INFRA_ACCESS_JWKS_EXPIRES_UNIX").is_none() =>
            {
                Self::new(fetch(issuer)?, super::now()?, TTL)
            }
            Err(std::env::VarError::NotPresent) | Ok("file") => {
                let path = std::env::var_os("INFRA_ACCESS_JWKS_FILE")?;
                if !std::fs::symlink_metadata(&path).ok()?.is_file() {
                    return None;
                }
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .ok()?
                    .take((LIMIT + 1) as u64)
                    .read_to_end(&mut bytes)
                    .ok()?;
                let keys = mcp_auth::load_access_jwks(issuer, |_| {
                    Some(JwksReply {
                        status: 200,
                        redirected: false,
                        body: bytes,
                    })
                })?;
                let expires = std::env::var("INFRA_ACCESS_JWKS_EXPIRES_UNIX")
                    .ok()?
                    .parse::<u64>()
                    .ok()?;
                let now = super::now()?;
                Self::new(keys, now, expires.checked_sub(now)?)
            }
            _ => None,
        }
    }

    pub fn start(self: &Arc<Self>, issuer: String) -> Option<()> {
        if std::env::var("INFRA_ACCESS_JWKS_MODE").as_deref() != Ok("https") {
            return Some(());
        }
        let store = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("access-keys".into())
            .spawn(move || {
                let mut delay = REFRESH;
                loop {
                    std::thread::sleep(Duration::from_secs(delay));
                    let Some(store) = store.upgrade() else { return };
                    let result = fetch(&issuer).and_then(|keys| store.replace(keys, super::now()?));
                    delay = if result.is_some() {
                        REFRESH
                    } else {
                        eprintln!("Key refresh failed. Original expiry retained.");
                        RETRY
                    };
                }
            })
            .ok()?;
        Some(())
    }
}

fn parse_output(mut bytes: Vec<u8>) -> Option<JwksReply> {
    if bytes.len() > LIMIT + 4 || !bytes.ends_with(b"\n200") {
        return None;
    }
    bytes.truncate(bytes.len() - 4);
    Some(JwksReply {
        status: 200,
        redirected: false,
        body: bytes,
    })
}

fn fetch(issuer: &str) -> Option<Value> {
    mcp_auth::load_access_jwks(issuer, |url| {
        // Fixed executable, no config, environment, credentials, cookies, proxy or redirects.
        let mut child = Command::new("/usr/bin/curl")
            .env_clear()
            .args([
                "--disable",
                "--silent",
                "--globoff",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--noproxy",
                "*",
                "--connect-timeout",
                "3",
                "--max-time",
                "5",
                "--max-redirs",
                "0",
                "--retry",
                "0",
                "--max-filesize",
                "65536",
                "--header",
                "Accept: application/json",
                "--write-out",
                "\n%{http_code}",
                "--url",
                url,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let mut bytes = Vec::new();
        let ok = child.stdout.take().is_some_and(|stream| {
            stream
                .take((LIMIT + 5) as u64)
                .read_to_end(&mut bytes)
                .is_ok()
        });
        if !ok || bytes.len() > LIMIT + 4 {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        if !child.wait().ok()?.success() {
            return None;
        }
        parse_output(bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> Value {
        let f: Value = serde_json::from_str(include_str!(
            "../../../fixtures/migration/mcp-signed-tokens.json"
        ))
        .unwrap();
        json!({"keys":[f["jwk"]]})
    }
    #[test]
    fn atomic_rotation_drops_previous_keys_and_rejects_duplicates() {
        let initial = fixture();
        let store = KeyStore::new(initial.clone(), 1000, TTL).unwrap();
        let old = store.current(1001).unwrap();
        let mut new = initial.clone();
        new["keys"][0]["kid"] = json!("replacement");
        store.replace(new.clone(), 1300).unwrap();
        assert_eq!(*old, initial);
        assert_eq!(*store.current(1300).unwrap(), new);
        let key = &new["keys"][0];
        assert!(store.replace(json!({"keys":[key,key]}), 1400).is_none());
        assert!(store.replace(initial, 1299).is_none());
        assert_eq!(*store.current(2199).unwrap(), new);
        assert!(store.current(2200).is_none());
    }
    #[test]
    fn invalid_refresh_never_extends_expiry_or_accepts_clock_rollback() {
        let store = KeyStore::new(fixture(), 100, 30).unwrap();
        assert!(store.current(99).is_none());
        for (key, value) in [
            ("alg", "none"),
            ("kid", ""),
            ("kty", "EC"),
            ("d", "private"),
            ("n", "x"),
            ("e", "Aw"),
            ("use", "enc"),
        ] {
            let mut bad = fixture();
            bad["keys"][0][key] = json!(value);
            assert!(store.replace(bad, 120).is_none());
        }
        assert!(store.current(129).is_some());
        assert!(store.current(130).is_none());
        store.replace(fixture(), 131).unwrap();
        store.0.write().unwrap().deadline = Instant::now();
        assert!(store.current(132).is_none());
        for ttl in [0, 3601, u64::MAX] {
            assert!(KeyStore::new(fixture(), 1, ttl).is_none());
        }
    }
    #[test]
    fn transport_requires_exact_200_and_bounded_payload() {
        for body in ["", "x\n302", "x\n206", "x\n200\n503", "x\n200 "] {
            assert!(parse_output(body.as_bytes().to_vec()).is_none());
        }
        let mut bytes = vec![b'x'; LIMIT];
        bytes.extend(b"\n200");
        assert_eq!(parse_output(bytes.clone()).unwrap().body.len(), LIMIT);
        bytes.insert(0, 1);
        assert!(parse_output(bytes).is_none());
    }
}
