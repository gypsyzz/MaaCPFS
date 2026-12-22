//! The request guards of maa-webui (its DESIGN section 8, `guards.py`), on every request: the `Host` allow list (421),
//! `Origin` and `Sec-Fetch-Site` (403), the `X-MAA-WebUI: 1` header on every method but GET and HEAD (403), JSON bodies
//! only (415); and the security headers on every answer.

use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::sync::Arc;

use super::{error::ApiError, names};

pub const LOOPBACK_NAMES: &[&str] = &["localhost", "127.0.0.1", "[::1]"];
/// The page shell's policy: nothing but the server's own files, no inline script or style.
pub const PAGE_CSP: &str = "default-src 'self'; img-src 'self' blob: data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
pub const MAX_BODY: usize = 2 * 1024 * 1024;
const TABS: &[&str] = &["farm", "battle", "niuza", "settings"];

fn host_name(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_owned() }
}

/// The accepted `Host` values: the bound `<host>:<port>`, the loopback names with the port (also without it on port 80)
/// and the listed ones.
pub fn accepted_hosts(host: &str, port: u16, allowed: &[String]) -> Vec<String> {
    let mut hosts = vec![format!("{}:{port}", host_name(host)).to_lowercase()];
    hosts.extend(LOOPBACK_NAMES.iter().map(|name| format!("{name}:{port}")));
    if port == 80 {
        hosts.push(host_name(host).to_lowercase());
        hosts.extend(LOOPBACK_NAMES.iter().map(|name| (*name).to_owned()));
    }
    hosts.extend(allowed.iter().map(|item| item.to_lowercase()));
    hosts.sort();
    hosts.dedup();
    hosts
}

/// A path a cross-site top-level navigation may open: the user selector, the login, or a profile's page.
pub fn is_page(path: &str) -> bool {
    // The login page too: a link to a page of a server with a password lands there.
    if path == "/" || path == "/login" {
        return true;
    }
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let slug = parts.next().unwrap_or_default();
    if !names::is_slug(slug) || names::RESERVED.contains(&slug) {
        return false;
    }
    match parts.next() {
        None | Some("") => true,
        Some(tab) => TABS.contains(&tab),
    }
}

pub struct Guard {
    hosts: Vec<String>,
    origins: Vec<String>,
    setting: String,
}

impl Guard {
    /// `setting` names where more hosts can be allowed, for the 421 message.
    pub fn new(hosts: Vec<String>, setting: impl Into<String>) -> Self {
        let origins = hosts.iter().flat_map(|host| [format!("http://{host}"), format!("https://{host}")]).collect();
        Self { hosts, origins, setting: setting.into() }
    }

    /// The status and message of a refusal, or None to let the request through.
    pub fn check(&self, method: &Method, path: &str, headers: &HeaderMap) -> Option<(u16, String)> {
        let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok()).map(|value| value.trim().to_lowercase());
        let host = text(header::HOST).unwrap_or_default();
        if !self.hosts.contains(&host) {
            return Some((421, format!("Host not accepted; add it to {}", self.setting)));
        }
        if let Some(origin) = text(header::ORIGIN)
            && !self.origins.iter().any(|accepted| *accepted == origin.trim_end_matches('/'))
        {
            return Some((403, "cross-origin request refused".into()));
        }
        if text(header::HeaderName::from_static("sec-fetch-site")).as_deref() == Some("cross-site") {
            let navigation = text(header::HeaderName::from_static("sec-fetch-mode")).as_deref() == Some("navigate") && *method == Method::GET && is_page(path);
            if !navigation {
                return Some((403, "cross-site request refused".into()));
            }
        }
        if *method != Method::GET && *method != Method::HEAD {
            if headers.get("x-maa-webui").and_then(|value| value.to_str().ok()) != Some("1") {
                return Some((403, "missing X-MAA-WebUI: 1 header".into()));
            }
            let length = text(header::CONTENT_LENGTH).unwrap_or_default();
            let has_body = !(length.is_empty() || length == "0") || headers.contains_key(header::TRANSFER_ENCODING);
            let media = text(header::CONTENT_TYPE).unwrap_or_default();
            if has_body && media.split(';').next().unwrap_or_default().trim() != "application/json" {
                return Some((415, "request body must be application/json".into()));
            }
        }
        None
    }
}

pub fn security_headers(response: &mut Response) {
    let headers = response.headers_mut();
    for (name, value) in [("x-content-type-options", "nosniff"), ("referrer-policy", "no-referrer"), ("cross-origin-resource-policy", "same-origin")] {
        if !headers.contains_key(name) {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }
}

/// The middleware: the guards, then the security headers on whatever is answered.
pub async fn guard(State(guard): State<Arc<Guard>>, request: Request<Body>, next: Next) -> Response {
    let mut response = match guard.check(request.method(), request.uri().path(), request.headers()) {
        Some((status, text)) => ApiError::new(status, text).into_response(),
        None => next.run(request).await,
    };
    security_headers(&mut response);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_static(value));
        }
        map
    }

    fn guard() -> Guard {
        Guard::new(accepted_hosts("192.0.2.10", 6001, &["box.lan:6001".into()]), "allowed_hosts in server.json")
    }

    #[test]
    fn hosts_and_origins() {
        let guard = guard();
        let get = Method::GET;
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "192.0.2.10:6001")])), None);
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "localhost:6001")])), None);
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "BOX.lan:6001")])), None);
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "evil:6001")])).unwrap().0, 421);
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "localhost:6001"), ("origin", "http://localhost:6001/")])), None);
        assert_eq!(guard.check(&get, "/", &headers(&[("host", "localhost:6001"), ("origin", "http://evil")])).unwrap().0, 403);
    }

    #[test]
    fn cross_site_only_for_navigations_to_pages() {
        let guard = guard();
        let nav = headers(&[("host", "localhost:6001"), ("sec-fetch-site", "cross-site"), ("sec-fetch-mode", "navigate")]);
        assert_eq!(guard.check(&Method::GET, "/lisi/farm", &nav), None);
        assert_eq!(guard.check(&Method::GET, "/lisi/api/state", &nav).unwrap().0, 403);
        assert_eq!(guard.check(&Method::GET, "/api/instances", &nav).unwrap().0, 403);
    }

    #[test]
    fn changes_need_the_header_and_json() {
        let guard = guard();
        let post = Method::POST;
        assert_eq!(guard.check(&post, "/lisi/api/stop", &headers(&[("host", "localhost:6001")])).unwrap().0, 403);
        assert_eq!(guard.check(&post, "/lisi/api/stop", &headers(&[("host", "localhost:6001"), ("x-maa-webui", "1")])), None);
        let text = headers(&[("host", "localhost:6001"), ("x-maa-webui", "1"), ("content-length", "2"), ("content-type", "text/plain")]);
        assert_eq!(guard.check(&post, "/lisi/api/run", &text).unwrap().0, 415);
        let json = headers(&[("host", "localhost:6001"), ("x-maa-webui", "1"), ("content-length", "2"), ("content-type", "application/json; charset=utf-8")]);
        assert_eq!(guard.check(&post, "/lisi/api/run", &json), None);
    }

    #[test]
    fn pages() {
        for path in ["/", "/login", "/lisi", "/lisi/", "/lisi/farm", "/lisi/settings"] {
            assert!(is_page(path), "{path}");
        }
        for path in ["/api", "/static/x.js", "/lisi/api/state", "/Lisi", "/lisi/other", "/local/", "/local"] {
            assert!(!is_page(path), "{path}");
        }
    }
}
