//! Remote access with an optional password (SPEC 7). Without a password the page is open to whoever reaches the
//! address, as maa-webui's. With one, a browser logs in once: a random session token in a cookie (HttpOnly,
//! SameSite=Strict, a year), of which only the SHA-256 is kept, in `sessions.json`, so a restart logs nobody out.
//! Five wrong passwords from one address within 15 minutes hold it off for the rest of those minutes.
//!
//! The machine itself never needs the password: a request from a loopback address with a loopback Host (the app, a
//! browser on the same machine) that no proxy has passed on. A reverse proxy on the same machine is known by the headers
//! it adds, or by the Host when it keeps the visitor's; nginx does neither unless told to (README).

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::http::{HeaderMap, header};
use jiff::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::doc;

pub const COOKIE: &str = "maacpfs_session";
const WINDOW: Duration = Duration::from_secs(15 * 60);
const ATTEMPTS: usize = 5;
const MAX_SESSIONS: usize = 200;
const MIN_LENGTH: usize = 4;
const MAX_LENGTH: usize = 256;
/// What proxies add to a request they pass on for somebody else.
const PASSED_ON: [&str; 8] = ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "x-forwarded-server", "x-real-ip", "via", "cf-connecting-ip"];

/// The argon2id hash of a password, as kept in `server.json`.
pub fn hash(password: &str) -> Result<String, String> {
    if !(MIN_LENGTH..=MAX_LENGTH).contains(&password.chars().count()) {
        return Err(format!("a password has {MIN_LENGTH} to {MAX_LENGTH} characters"));
    }
    Argon2::default().hash_password(password.as_bytes()).map(|hash| hash.to_string()).map_err(|error| error.to_string())
}

pub fn verify(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

fn digest(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A host name without its port, lowercase; IPv6 without brackets.
fn host_name(host: &str) -> String {
    let host = host.trim().to_lowercase();
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split(']').next().unwrap_or_default().to_owned();
    }
    host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit())).map(|(name, _)| name.to_owned()).unwrap_or(host)
}

/// A request from this machine: a loopback peer, a loopback Host, and no sign of a proxy.
pub fn is_local(peer: Option<SocketAddr>, headers: &HeaderMap) -> bool {
    if PASSED_ON.iter().any(|name| headers.contains_key(*name)) {
        return false;
    }
    let name = host_name(headers.get(header::HOST).and_then(|value| value.to_str().ok()).unwrap_or_default());
    let loopback_host = name == "localhost" || name.parse::<IpAddr>().is_ok_and(|address| address.is_loopback());
    peer.is_some_and(|peer| peer.ip().is_loopback() || peer.ip().to_canonical().is_loopback()) && loopback_host
}

/// The session token of a Cookie header.
pub fn cookie_token(cookies: &str) -> Option<&str> {
    cookies.split(';').filter_map(|pair| pair.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map(|(_, value)| value.trim()).filter(|value| !value.is_empty())
}

pub struct Sessions {
    path: PathBuf,
    /// SHA-256 of each token -> when it was made.
    known: Mutex<HashMap<String, String>>,
    failures: Mutex<HashMap<IpAddr, (Instant, usize)>>,
    /// Counts the logins that ended: what was let in by one looks again whether it still holds (`changes`).
    ended: tokio::sync::watch::Sender<u64>,
}

impl Sessions {
    pub fn open(data: &Path) -> Self {
        let path = data.join("sessions.json");
        let known = doc::read_json(&path).ok().and_then(|stored| stored["sessions"].as_object().cloned()).unwrap_or_default().into_iter().filter_map(|(hash, made)| made.as_str().map(|made| (hash, made.to_owned()))).collect();
        Self { path, known: Mutex::new(known), failures: Mutex::new(HashMap::new()), ended: tokio::sync::watch::Sender::new(0) }
    }

    fn save(&self, known: &HashMap<String, String>) {
        let _ = doc::write_json(&self.path, &json!({"version": 1, "sessions": known}));
    }

    /// Changes whenever a login has ended (退出登录, a new or removed password).
    pub fn changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.ended.subscribe()
    }

    pub fn valid(&self, token: &str) -> bool {
        self.known.lock().expect("sessions lock").contains_key(&digest(token))
    }

    /// Seconds an address must wait before it may try again; None when it may.
    pub fn held_off(&self, address: IpAddr) -> Option<u64> {
        let failures = self.failures.lock().expect("sessions lock");
        let (since, count) = failures.get(&address)?;
        (*count >= ATTEMPTS && since.elapsed() < WINDOW).then(|| (WINDOW - since.elapsed()).as_secs().max(1))
    }

    /// A login: the token of a new session, or the failure counted.
    pub fn login(&self, address: IpAddr, password: &str, stored: &str) -> Option<String> {
        if !verify(password, stored) {
            let mut failures = self.failures.lock().expect("sessions lock");
            // Those of every address are over after the 15 minutes, not only this one's.
            failures.retain(|_, (since, _)| since.elapsed() < WINDOW);
            failures.entry(address).or_insert((Instant::now(), 0)).1 += 1;
            return None;
        }
        self.failures.lock().expect("sessions lock").remove(&address);
        let token = random_token();
        let mut known = self.known.lock().expect("sessions lock");
        if known.len() >= MAX_SESSIONS
            && let Some(oldest) = known.iter().min_by(|a, b| a.1.cmp(b.1)).map(|(hash, _)| hash.clone())
        {
            known.remove(&oldest);
        }
        known.insert(digest(&token), Timestamp::now().to_string());
        self.save(&known);
        Some(token)
    }

    pub fn logout(&self, token: &str) {
        let mut known = self.known.lock().expect("sessions lock");
        if known.remove(&digest(token)).is_some() {
            self.save(&known);
            drop(known);
            self.ended.send_modify(|count| *count += 1);
        }
    }

    /// A new or removed password: every browser logs in again.
    pub fn clear(&self) {
        let mut known = self.known.lock().expect("sessions lock");
        known.clear();
        self.save(&known);
        drop(known);
        self.ended.send_modify(|count| *count += 1);
    }
}

/// The cookie of a new session, and the one that ends it.
pub fn set_cookie(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000")
}

pub fn clear_cookie() -> String {
    format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")
}

/// `GET /api/session`: whether a password is set, whether this browser is in, whether it is this machine.
pub fn session_doc(password: bool, logged_in: bool, local: bool) -> Value {
    json!({"password": password, "logged_in": logged_in || local || !password, "local": local})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_hosts_and_cookies() {
        let stored = hash("secret").unwrap();
        assert!(stored.starts_with("$argon2id$") && verify("secret", &stored) && !verify("Secret", &stored));
        assert!(hash("abc").is_err());
        let loopback: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let lan: SocketAddr = "192.0.2.4:5000".parse().unwrap();
        let host = |host: &str| HeaderMap::from_iter([(header::HOST, host.parse().unwrap())]);
        assert!(is_local(Some(loopback), &host("127.0.0.1:6001")) && is_local(Some(loopback), &host("localhost:6001")) && is_local(Some("[::1]:5".parse().unwrap()), &host("[::1]:6001")));
        assert!(!is_local(Some(loopback), &host("maa.example:6001")), "a proxy on this machine that keeps the Host");
        for name in ["X-Forwarded-For", "Forwarded", "Via", "CF-Connecting-IP"] {
            let mut passed_on = host("127.0.0.1:6001");
            passed_on.insert(header::HeaderName::try_from(name).unwrap(), "203.0.113.5".parse().unwrap());
            assert!(!is_local(Some(loopback), &passed_on), "a proxy on this machine that sets the Host: {name}");
        }
        assert!(!is_local(Some(lan), &host("127.0.0.1:6001")) && !is_local(None, &host("127.0.0.1:6001")));
        assert_eq!(cookie_token("a=1; maacpfs_session=abc; b=2"), Some("abc"));
        assert_eq!(cookie_token("maacpfs_session="), None);
    }

    #[test]
    fn sessions_and_attempts() {
        let folder = tempfile::tempdir().unwrap();
        let stored = hash("secret").unwrap();
        let sessions = Sessions::open(folder.path());
        let address: IpAddr = "192.0.2.4".parse().unwrap();
        let token = sessions.login(address, "secret", &stored).unwrap();
        assert!(sessions.valid(&token) && Sessions::open(folder.path()).valid(&token), "kept over a restart");
        for _ in 0..ATTEMPTS {
            assert!(sessions.login(address, "wrong", &stored).is_none());
        }
        assert!(sessions.held_off(address).is_some_and(|seconds| seconds > 800));
        if let Some(before) = Instant::now().checked_sub(WINDOW) {
            sessions.failures.lock().unwrap().get_mut(&address).unwrap().0 = before;
            assert!(sessions.held_off(address).is_none());
            sessions.login("192.0.2.5".parse().unwrap(), "wrong", &stored);
            assert_eq!(sessions.failures.lock().unwrap().len(), 1, "the old ones are forgotten");
        }
        sessions.logout(&token);
        assert!(!sessions.valid(&token));
    }
}
