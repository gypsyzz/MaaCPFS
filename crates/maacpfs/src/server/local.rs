//! The local settings (SPEC 4.3, 6): `/local/api/…`, for the app's settings screens and `maacpfs config`. Accepted
//! only from this machine (a loopback peer and Host) with the token of `<data>/local-token`, a random value in a file
//! only the user can read, as `Authorization: Bearer <token>`. Nothing under it is reachable from another device, and
//! commands, paths and container names are set here only, never through the page.

use std::{path::Path, sync::Arc};

use axum::{
    Router,
    body::Bytes,
    extract::{ConnectInfo, Path as UrlPath, Request, State},
    http::header,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    app::App,
    auth, container, doc,
    error::{ApiError, ApiResult},
    names,
};

pub const TOKEN_FILE: &str = "local-token";

/// The token of the data folder, made at the first start.
pub fn token(data: &Path) -> String {
    let path = data.join(TOKEN_FILE);
    if let Ok(found) = std::fs::read_to_string(&path)
        && found.trim().len() == 64
    {
        return found.trim().to_owned();
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    let made: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    if let Err(error) = doc::write_atomic(&path, made.as_bytes()) {
        eprintln!("cannot write {}: {error}", path.display());
    }
    made
}

fn same(a: &str, b: &str) -> bool {
    Sha256::digest(a.as_bytes()) == Sha256::digest(b.as_bytes())
}

/// From this machine, with the token.
pub async fn only_local(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let peer = request.extensions().get::<ConnectInfo<std::net::SocketAddr>>().map(|info| info.0);
    if !auth::is_local(peer, request.headers()) {
        return ApiError::new(403, "the local settings are for this machine only").into_response();
    }
    let given = request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix("Bearer ")).unwrap_or_default();
    if given.is_empty() || !same(given, &app.local_token) {
        return ApiError::new(401, format!("the local settings need the token in {}", TOKEN_FILE)).code("token").into_response();
    }
    next.run(request).await
}

fn body(bytes: &Bytes) -> ApiResult<Value> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(ApiError::invalid("the body must be a JSON object", "")),
    }
}

/// This machine's addresses another device may open the page on: private and link-local IPv4 and IPv6, no loopback,
/// none of a container bridge.
pub fn lan_addresses() -> Vec<String> {
    const VIRTUAL: [&str; 13] = ["lo", "docker", "br-", "veth", "virbr", "vnet", "waydroid", "lxc", "tun", "tap", "cni", "flannel", "podman"];
    let mut found: Vec<String> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback() && !VIRTUAL.iter().any(|prefix| interface.name.starts_with(prefix)))
        .filter_map(|interface| match interface.ip() {
            std::net::IpAddr::V4(address) if address.is_private() || address.is_link_local() => Some(address.to_string()),
            std::net::IpAddr::V6(address) if address.is_unique_local() => Some(address.to_string()),
            _ => None,
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The address other devices open the page on: the one this machine sends from on its main route (with a USB modem
/// or a VPN beside the network the lowest-metric route still wins), when it is a private IPv4 address. A UDP socket
/// "connected" to a documentation address asks the system for the source it would use; nothing is sent. Else the
/// private IPv4 addresses of `lan_addresses`.
pub fn shown_addresses() -> Vec<String> {
    let primary = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| socket.connect("192.0.2.1:9").and_then(|()| socket.local_addr())).ok().map(|address| address.ip());
    match primary {
        Some(std::net::IpAddr::V4(address)) if address.is_private() || address.is_link_local() => vec![address.to_string()],
        _ => lan_addresses().into_iter().filter(|address| !address.contains(':')).collect(),
    }
}

/// The settings of `server.json` the app shows, without the password's hash.
fn settings_doc(app: &App) -> Value {
    let mut stored = doc::read_json(&app.data.join("server.json")).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let settings = &app.settings;
    let object = stored.as_object_mut().expect("an object");
    object.remove("password");
    for (key, value) in [
        ("host", json!(settings.host)),
        ("port", json!(settings.port)),
        ("allowed_hosts", json!(settings.allowed_hosts)),
        ("main", json!(app.main_slug())),
        ("docker", json!(settings.docker)),
        ("waydroid", json!(settings.waydroid)),
        ("systemd_run", json!(settings.systemd_run)),
        ("containers", json!(settings.containers.iter().filter(|(slug, _)| app.default_container(slug).is_some()).collect::<std::collections::BTreeMap<_, _>>())),
    ] {
        object.entry(key).or_insert(value);
    }
    object.entry("lang").or_insert(Value::Null);
    object.entry("theme").or_insert(json!("system"));
    object.entry("multi_user").or_insert(json!(false));
    json!({
        "settings": stored,
        "system": std::env::consts::OS,
        "password": app.password.read().expect("password lock").is_some(),
        "addresses": shown_addresses(),
        "remote": !is_loopback_host(&app.settings.host),
        "data": app.data,
    })
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
}

async fn get_settings(State(app): State<Arc<App>>) -> Response {
    axum::Json(settings_doc(&app)).into_response()
}

/// `server.json` to make a change in: an empty one when there is none. One that cannot be read, or holds no object, is
/// set aside under another name first (`server.json.invalid-<time>`), so that a save never writes over settings it
/// could not read: the port, the password and the users' order are still in the copy.
pub fn settings_to_change(path: &Path) -> Value {
    let broken = |detail: &str| {
        eprintln!("{}", super::store::set_aside(path, detail));
        json!({})
    };
    match doc::read_json(path) {
        Ok(stored) if stored.is_object() => stored,
        Ok(_) => broken("not an object"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => broken(&error.to_string()),
    }
}

/// `POST /local/api/settings`: the keys given, checked, into `server.json`. The server takes them at its next start
/// (`restart` says whether anything changed).
async fn save_settings(State(app): State<Arc<App>>, bytes: Bytes) -> ApiResult<Response> {
    let changes = body(&bytes)?;
    let path = app.data.join("server.json");
    let mut stored = settings_to_change(&path);
    let before = stored.clone();
    for (key, value) in changes.as_object().expect("an object") {
        check(key, value, &|slug| app.profile(slug).is_ok())?;
        if value.is_null() {
            stored.as_object_mut().expect("an object").remove(key);
        } else {
            stored[key] = value.clone();
        }
    }
    doc::write_json(&path, &stored).map_err(|error| ApiError::new(500, format!("cannot write server.json: {error}")))?;
    *app.order.write().expect("order lock") = order_of(&stored);
    let mut answer = settings_doc(&app);
    answer["settings"] = {
        let mut shown = stored.clone();
        shown.as_object_mut().expect("an object").remove("password");
        shown
    };
    // The language, the theme, 多用户模式 (read at each request) and the users' order apply at once, the rest at the
    // next start.
    let without_ui = |doc: &Value| {
        let mut copy = doc.clone();
        if let Some(object) = copy.as_object_mut() {
            object.remove("lang");
            object.remove("theme");
            object.remove("multi_user");
            object.remove("order");
        }
        copy
    };
    answer["restart"] = json!(without_ui(&stored) != without_ui(&before));
    Ok(axum::Json(answer).into_response())
}

/// The users' order in `server.json`.
pub fn order_of(stored: &Value) -> Vec<String> {
    stored["order"].as_array().into_iter().flatten().filter_map(|slug| slug.as_str().map(str::to_owned)).collect()
}

fn text(value: &Value, key: &str) -> ApiResult<String> {
    value.as_str().map(str::to_owned).ok_or_else(|| ApiError::invalid(format!("{key} must be text"), key))
}

/// What each local setting may hold; `profile` says whether a slug is a profile's.
pub fn check(key: &str, value: &Value, profile: &dyn Fn(&str) -> bool) -> ApiResult<()> {
    const KEYS: [&str; 15] = ["host", "port", "allowed_hosts", "stage_table_urls", "main", "order", "lang", "theme", "multi_user", "docker", "waydroid", "systemd_run", "activity_url", "copilot_url", "containers"];
    // null takes a setting away: back to its default.
    if value.is_null() && KEYS.contains(&key) {
        return Ok(());
    }
    match key {
        "host" => {
            let host = text(value, key)?;
            if !(host == "localhost" || host.parse::<std::net::IpAddr>().is_ok()) {
                return Err(ApiError::invalid("host must be an IP address of this machine, 0.0.0.0 or localhost", key));
            }
            if host.parse::<std::net::IpAddr>().is_ok_and(|address| !address.is_unspecified() && !address.is_loopback() && !lan_addresses().contains(&host)) {
                return Err(ApiError::invalid("host must be one of this machine's addresses", key));
            }
        }
        "port" => {
            if !value.as_u64().is_some_and(|port| (1024..=65535).contains(&port)) {
                return Err(ApiError::invalid("port must be a number from 1024 to 65535", key));
            }
        }
        "allowed_hosts" | "stage_table_urls" => {
            if !value.as_array().is_some_and(|items| items.len() <= 32 && items.iter().all(|item| item.as_str().is_some_and(|text| !text.is_empty() && text.len() <= 255 && !text.chars().any(char::is_whitespace)))) {
                return Err(ApiError::invalid(format!("{key} must be a list of names"), key));
            }
        }
        "multi_user" => {
            if !value.is_boolean() {
                return Err(ApiError::invalid("multi_user must be true or false", key));
            }
        }
        "lang" => {
            if !value.as_str().is_some_and(|lang| ["zh", "en"].contains(&lang)) {
                return Err(ApiError::invalid("lang must be zh, en or null (the browser's)", key));
            }
        }
        "theme" => {
            if !value.as_str().is_some_and(|theme| ["system", "light", "dark"].contains(&theme)) {
                return Err(ApiError::invalid("theme must be system, light or dark", key));
            }
        }
        "main" => {
            if !(value.is_null() || value.as_str().is_some_and(profile)) {
                return Err(ApiError::invalid("main must be a profile's slug or null", key));
            }
        }
        "order" => {
            let slugs: Option<Vec<&str>> = value.as_array().and_then(|items| items.iter().map(|item| item.as_str().filter(|slug| profile(slug))).collect());
            if !slugs.is_some_and(|slugs| slugs.iter().collect::<std::collections::BTreeSet<_>>().len() == slugs.len()) {
                return Err(ApiError::invalid("order must list profiles by their slugs, each once", key));
            }
        }
        "docker" | "waydroid" | "systemd_run" | "activity_url" | "copilot_url" => {
            if !(value.is_null() || value.as_str().is_some_and(|text| !text.is_empty() && text.len() <= 4096)) {
                return Err(ApiError::invalid(format!("{key} must be a program or an address"), key));
            }
        }
        "containers" => {
            let valid = value.as_object().is_some_and(|map| map.iter().all(|(slug, name)| names::is_slug(slug) && name.as_str().is_some_and(container::is_name)));
            if !valid {
                return Err(ApiError::invalid("containers maps profiles to Docker container names", key));
            }
        }
        _ => return Err(ApiError::invalid(format!("{key} is not a local setting"), key)),
    }
    Ok(())
}

/// `POST /local/api/password` `{"password": "…"}` or `{"password": null}`: set or remove the page's password; every
/// browser logs in again.
async fn set_password(State(app): State<Arc<App>>, bytes: Bytes) -> ApiResult<Response> {
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["password"]), &["password"])?;
    let hashed = match &body["password"] {
        Value::Null => None,
        Value::String(password) => {
            let password = password.clone();
            Some(tokio::task::spawn_blocking(move || auth::hash(&password)).await.map_err(|_| ApiError::new(500, "no hash"))?.map_err(|message| ApiError::invalid(message, "password"))?)
        }
        _ => return Err(ApiError::invalid("password must be text or null", "password")),
    };
    let path = app.data.join("server.json");
    let mut stored = settings_to_change(&path);
    match &hashed {
        Some(hash) => stored["password"] = json!(hash),
        None => {
            stored.as_object_mut().expect("an object").remove("password");
        }
    }
    doc::write_json(&path, &stored).map_err(|error| ApiError::new(500, format!("cannot write server.json: {error}")))?;
    *app.password.write().expect("password lock") = hashed.clone();
    app.sessions.clear();
    Ok(axum::Json(json!({"password": hashed.is_some()})).into_response())
}

/// `POST /local/api/profiles/<slug>/rename` `{"name"}`.
async fn rename(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["name"]), &["name"])?;
    let name = body["name"].as_str().and_then(names::display_name).ok_or_else(|| ApiError::invalid("a name has 1 to 40 printable characters", "name"))?;
    let taken = app.listed().iter().any(|other| other.slug != slug && other.name().to_lowercase() == name.to_lowercase());
    if taken {
        return Err(ApiError::conflict("another profile has that name").field("name").code("name_taken"));
    }
    profile.rename(&name).map_err(|error| ApiError::new(500, format!("cannot write profile.json: {error}")))?;
    Ok(axum::Json(json!({"slug": slug, "name": name})).into_response())
}

/// `POST /local/api/profiles/<slug>/remove`: the profile's folder goes to `removed/<slug>-<time>/`, never deleted.
async fn remove(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    if !profile.is_idle() {
        return Err(ApiError::conflict("the profile has a run; stop it first"));
    }
    let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
    let target = app.data.join("removed").join(format!("{slug}-{stamp}"));
    std::fs::create_dir_all(app.data.join("removed")).map_err(|error| ApiError::new(500, error.to_string()))?;
    app.profiles.write().expect("profiles lock").remove(&slug);
    if let Err(error) = std::fs::rename(&profile.folder, &target) {
        app.profiles.write().expect("profiles lock").insert(slug.clone(), profile);
        return Err(ApiError::new(500, format!("cannot move the profile aside: {error}")));
    }
    // What server.json holds under the address name goes with the user, here and in the file.
    app.forgotten.write().expect("forgotten lock").insert(slug.clone());
    app.order.write().expect("order lock").retain(|listed| *listed != slug);
    if let Err(problem) = forget(&app.data.join("server.json"), &slug) {
        eprintln!("{problem}");
    }
    Ok(axum::Json(json!({"removed": slug, "kept_in": target})).into_response())
}

/// Takes a removed user out of `server.json`: the place in the order, the place of the user listed first, and the
/// default container. A user who is added later and gets the same address name starts with none of them. A file that
/// cannot be read is left as it is.
fn forget(path: &Path, slug: &str) -> Result<(), String> {
    let mut stored = match doc::read_json(path) {
        Ok(stored) if stored.is_object() => stored,
        Ok(_) => return Err(format!("server.json is no object; what it holds for {slug} stays")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("server.json cannot be read ({error}); what it holds for {slug} stays")),
    };
    let before = stored.clone();
    if let Some(order) = stored.get_mut("order").and_then(Value::as_array_mut) {
        order.retain(|listed| listed != slug);
    }
    if stored["main"] == slug {
        stored.as_object_mut().expect("an object").remove("main");
    }
    if let Some(containers) = stored.get_mut("containers").and_then(Value::as_object_mut) {
        containers.remove(slug);
    }
    if stored == before {
        return Ok(());
    }
    doc::write_json(path, &stored).map_err(|error| format!("cannot write server.json: {error}"))
}

/// `POST /local/api/quit`: the server ends (the app or systemd starts it again when wanted).
async fn quit(State(app): State<Arc<App>>) -> Response {
    app.quit.notify_one();
    axum::Json(json!({"ok": true})).into_response()
}

/// `POST /local/api/restart`: the server ends and starts again, to take the settings of `server.json`.
async fn restart(State(app): State<Arc<App>>) -> Response {
    app.restart.store(true, std::sync::atomic::Ordering::SeqCst);
    app.quit.notify_one();
    axum::Json(json!({"ok": true})).into_response()
}

/// `GET /local/`: the page of the local settings, for this machine only.
async fn local_page(State(app): State<Arc<App>>, axum::extract::Query(query): axum::extract::Query<std::collections::BTreeMap<String, String>>, request: Request) -> Response {
    let peer = request.extensions().get::<ConnectInfo<std::net::SocketAddr>>().map(|info| info.0);
    if !auth::is_local(peer, request.headers()) {
        return ApiError::new(403, "the local settings are for this machine only").into_response();
    }
    super::page::local(&app, &query, request.headers())
}

pub fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/local/api/settings", get(get_settings).post(save_settings))
        .route("/local/api/password", post(set_password))
        .route("/local/api/profiles/{slug}/rename", post(rename))
        .route("/local/api/profiles/{slug}/remove", post(remove))
        .route("/local/api/quit", post(quit))
        .route("/local/api/restart", post(restart))
        .layer(axum::middleware::from_fn_with_state(app.clone(), only_local))
        .route("/local/", get(local_page))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_addresses_are_private_ipv4() {
        for address in shown_addresses() {
            let parsed: std::net::Ipv4Addr = address.parse().unwrap();
            assert!(parsed.is_private() || parsed.is_link_local(), "{address}");
        }
    }

    #[test]
    fn the_token_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let first = token(folder.path());
        assert_eq!(first.len(), 64);
        assert_eq!(token(folder.path()), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(folder.path().join(TOKEN_FILE)).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "only the user may read the token: {mode:o}");
        }
        assert!(same(&first, &first) && !same(&first, "x"));
    }
}
