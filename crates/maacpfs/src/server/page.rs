//! The page's files (`web/`, its README is the contract): the two shells with their placeholders filled in, and the
//! scripts and styles under `/static/`. They are built into the program when `web/dist` exists at build time
//! (`build.rs`); `maacpfs serve --web <dist>` serves another build from disk.

use std::{borrow::Cow, collections::BTreeMap, path::Path};

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use serde_json::{Map, Value, json};

use super::{app::App, guards};

#[cfg(maacpfs_web)]
static BUILT: include_dir::Dir<'static> = include_dir::include_dir!("$MAACPFS_WEB_DIST");

/// A file of the page's build: from `--web` when given, else the one built in.
fn file(app: &App, path: &str) -> Option<Cow<'static, [u8]>> {
    if path.split('/').any(|part| part.is_empty() || part == "." || part == ".." || part.contains('\\')) {
        return None;
    }
    if let Some(folder) = &app.web {
        return std::fs::read(folder.join(path)).ok().map(Cow::Owned);
    }
    #[cfg(maacpfs_web)]
    {
        BUILT.get_file(path).map(|found| Cow::Borrowed(found.contents()))
    }
    #[cfg(not(maacpfs_web))]
    {
        None
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// A shell with every placeholder `__MAACPFS_<NAME>__` replaced by its escaped value.
fn fill(shell: &str, values: &[(&str, String)]) -> String {
    let mut text = shell.to_owned();
    for (name, value) in values {
        text = text.replace(&format!("__MAACPFS_{name}__"), &escape(value));
    }
    text
}

fn not_built() -> Response {
    let mut response =
        (StatusCode::SERVICE_UNAVAILABLE, Html("<!doctype html><meta charset=utf-8><title>MaaCPFS</title><p>The page is not built: <code>npm ci &amp;&amp; npm run build</code> in <code>web/</code>, then build MaaCPFS again or start it with <code>--web web/dist</code>.")).into_response();
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(guards::PAGE_CSP));
    response
}

fn html(text: String) -> Response {
    let mut response = Html(text).into_response();
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(guards::PAGE_CSP));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

pub fn redirect(location: &str) -> Response {
    let mut response = StatusCode::FOUND.into_response();
    if let Ok(location) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, location);
    }
    response
}

/// `?lang=zh` or `?lang=en`, when the query has one of them.
fn asked_lang(query: &BTreeMap<String, String>) -> Option<&'static str> {
    match query.get("lang").map(String::as_str) {
        Some("zh") => Some("zh"),
        Some("en") => Some("en"),
        _ => None,
    }
}

/// The first of Chinese and English in `Accept-Language`, else Chinese.
fn browser_lang(headers: &HeaderMap) -> &'static str {
    let accepted = headers.get(header::ACCEPT_LANGUAGE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    for tag in accepted.split(',').map(|part| part.split(';').next().unwrap_or_default().trim().to_lowercase()) {
        if tag.starts_with("zh") {
            return "zh";
        }
        if tag.starts_with("en") {
            return "en";
        }
    }
    "zh"
}

fn html_lang(lang: &str) -> String {
    if lang == "en" { "en".into() } else { "zh-CN".into() }
}

/// The language and theme of this machine's own screens (the selector, the login, the local settings, the app's tray),
/// `lang` and `theme` in `server.json`: read at each page, so that a change applies at once. No language: the
/// browser's.
pub fn machine_ui(data: &Path) -> (Option<&'static str>, &'static str) {
    let stored = super::doc::read_json(&data.join("server.json")).unwrap_or(Value::Null);
    let lang = match stored["lang"].as_str() {
        Some("zh") => Some("zh"),
        Some("en") => Some("en"),
        _ => None,
    };
    let theme = match stored["theme"].as_str() {
        Some("light") => "light",
        Some("dark") => "dark",
        _ => "system",
    };
    (lang, theme)
}

/// 多用户模式 (`multi_user` in server.json, off by default): off, there is one user and `/` opens its 一键长草 at once;
/// on, `/` lists the users and more can be added. Read at each request, so that a change applies at once.
pub fn multi_user(data: &Path) -> bool {
    super::doc::read_json(&data.join("server.json")).is_ok_and(|stored| stored["multi_user"] == true)
}

fn color_scheme(theme: &str) -> String {
    if theme == "system" { "light dark".into() } else { theme.into() }
}

/// The user selector at `/`.
pub fn selector(app: &App, query: &BTreeMap<String, String>, headers: &HeaderMap) -> Response {
    let Some(shell) = file(app, "selector.html") else {
        return not_built();
    };
    let (machine_lang, theme) = machine_ui(&app.data);
    let lang = asked_lang(query).or(machine_lang).unwrap_or_else(|| browser_lang(headers));
    let texts = app.catalog.i18n[lang].as_object().cloned().unwrap_or_default();
    let strings: Map<String, Value> = texts.into_iter().filter(|(key, _)| key.starts_with("selector.") || key.starts_with("timers.") || key == "msg.network_error").collect();
    let title = strings.get("selector.title").and_then(Value::as_str).map(|title| format!("{title} · MaaCPFS")).unwrap_or_else(|| "MaaCPFS".into());
    let main = app.settings.main.clone();
    let instances: Vec<Value> = app.listed().iter().map(|profile| json!({"slug": profile.slug, "name": profile.name(), "main": main.as_deref() == Some(profile.slug.as_str())})).collect();
    html(fill(
        &String::from_utf8_lossy(&shell),
        &[("HTML_LANG", html_lang(lang)), ("THEME", theme.into()), ("COLOR_SCHEME", color_scheme(theme)), ("TITLE", title), ("LANG", lang.into()), ("INSTANCES", Value::Array(instances).to_string()), ("STRINGS", Value::Object(strings).to_string()), ("CAN_ADD", "true".into())],
    ))
}

/// The login page (SPEC 7): `next` is where it goes after a login, a path of this server only.
pub fn login(app: &App, query: &BTreeMap<String, String>, headers: &HeaderMap) -> Response {
    let Some(shell) = file(app, "login.html") else {
        return not_built();
    };
    let (machine_lang, theme) = machine_ui(&app.data);
    let lang = asked_lang(query).or(machine_lang).unwrap_or_else(|| browser_lang(headers));
    let texts = app.catalog.i18n[lang].as_object().cloned().unwrap_or_default();
    let strings: Map<String, Value> = texts.into_iter().filter(|(key, _)| key.starts_with("login.") || key == "msg.network_error").collect();
    let title = strings.get("login.title").and_then(Value::as_str).map(|title| format!("{title} · MaaCPFS")).unwrap_or_else(|| "MaaCPFS".into());
    html(fill(&String::from_utf8_lossy(&shell), &[("HTML_LANG", html_lang(lang)), ("THEME", theme.into()), ("COLOR_SCHEME", color_scheme(theme)), ("TITLE", title), ("LANG", lang.into()), ("STRINGS", Value::Object(strings).to_string()), ("NEXT", safe_next(query.get("next").map(String::as_str)))]))
}

/// The local settings (SPEC 6), for this machine only: the token comes in the address's fragment, never to the server.
pub fn local(app: &App, query: &BTreeMap<String, String>, headers: &HeaderMap) -> Response {
    let Some(shell) = file(app, "local.html") else {
        return not_built();
    };
    let (machine_lang, theme) = machine_ui(&app.data);
    let lang = asked_lang(query).or(machine_lang).unwrap_or_else(|| browser_lang(headers));
    let texts = app.catalog.i18n[lang].as_object().cloned().unwrap_or_default();
    let strings: Map<String, Value> = texts.into_iter().filter(|(key, _)| key.starts_with("local.") || key.starts_with("login.") || key == "msg.network_error").collect();
    let title = strings.get("local.title").and_then(Value::as_str).map(|title| format!("{title} · MaaCPFS")).unwrap_or_else(|| "MaaCPFS".into());
    html(fill(&String::from_utf8_lossy(&shell), &[("HTML_LANG", html_lang(lang)), ("THEME", theme.into()), ("COLOR_SCHEME", color_scheme(theme)), ("TITLE", title), ("LANG", lang.into()), ("STRINGS", Value::Object(strings).to_string()), ("VERSION", env!("CARGO_PKG_VERSION").into())]))
}

/// Percent-encoding for a query value: all but the unreserved characters.
pub fn encode_query(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// A path of this server to go to after the login; `/` for anything else (never another site).
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(path) if path.starts_with('/') && !path.starts_with("//") && !path.contains('\\') && !path.starts_with("/login") && path.len() <= 512 && !path.chars().any(char::is_control) => path.to_owned(),
        _ => "/".into(),
    }
}

/// One profile's page, its first view `view`.
pub fn profile(app: &App, slug: &str, view: &str, query: &BTreeMap<String, String>, config: &Value, name: &str) -> Response {
    let Some(shell) = file(app, "index.html") else {
        return not_built();
    };
    let lang = asked_lang(query).unwrap_or(if config["ui"]["lang"] == "en" { "en" } else { "zh" });
    let theme = config["ui"]["theme"].as_str().filter(|theme| ["system", "light", "dark"].contains(theme)).unwrap_or("system");
    let scheme = if theme == "system" { "light dark" } else { theme };
    // Without 多用户模式 the one user's name is no news: the title is the program's.
    let multi = multi_user(&app.data);
    let title = if name.is_empty() || !multi { "MaaCPFS".to_owned() } else { format!("{name} · MaaCPFS") };
    html(fill(
        &String::from_utf8_lossy(&shell),
        &[("HTML_LANG", html_lang(lang)), ("THEME", theme.into()), ("COLOR_SCHEME", scheme.into()), ("TITLE", title), ("LANG", lang.into()), ("VIEW", view.into()), ("NAME", name.into()), ("PREFIX", format!("/{slug}")), ("VERSION", env!("CARGO_PKG_VERSION").into()), ("MULTI", multi.to_string())],
    ))
}

fn content_type(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|extension| extension.to_str()) {
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        Some("map") => "application/json",
        _ => "application/octet-stream",
    }
}

/// A file under `/static/`: the hashed names are cached for good, the icon is asked for each time.
pub fn asset(app: &App, path: &str) -> Response {
    let Some(bytes) = file(app, &format!("static/{path}")) else {
        return super::error::ApiError::not_found("not found").into_response();
    };
    let cache = if path == "icon.svg" { "no-cache" } else { "public, max-age=31536000, immutable" };
    let mut response = bytes.into_owned().into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(path)));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_escaped() {
        let shell = r#"<html lang="__MAACPFS_HTML_LANG__"><title>__MAACPFS_TITLE__</title><body data-name="__MAACPFS_NAME__" data-x="__MAACPFS_NAME__">"#;
        let filled = fill(shell, &[("HTML_LANG", "zh-CN".into()), ("TITLE", "A&B · MaaCPFS".into()), ("NAME", "\"<x>'".into())]);
        assert_eq!(filled, r#"<html lang="zh-CN"><title>A&amp;B · MaaCPFS</title><body data-name="&quot;&lt;x&gt;&#39;" data-x="&quot;&lt;x&gt;&#39;">"#);
    }

    #[test]
    fn languages() {
        let mut headers = HeaderMap::new();
        assert_eq!(browser_lang(&headers), "zh");
        headers.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("de-DE,en-US;q=0.8,zh;q=0.5"));
        assert_eq!(browser_lang(&headers), "en");
        let query: BTreeMap<String, String> = [("lang".to_owned(), "zh".to_owned())].into();
        assert_eq!(asked_lang(&query), Some("zh"));
    }
}
