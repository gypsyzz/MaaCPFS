//! `maacpfs config` (SPEC 6): the local settings without the app, for a headless machine. With the server running
//! it goes through `/local/api` (a password applies at once); without, it writes `server.json`, checked the same way,
//! which the server reads at its next start.

use std::{io::BufRead, path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::{auth, doc, local};

/// The running server of this data folder, as its address and the token; None when none answers.
fn running(data: &Path) -> Option<(String, String)> {
    let stored = doc::read_json(&data.join("server.json")).unwrap_or(Value::Null);
    let port = stored["port"].as_u64().unwrap_or(6001);
    let token = std::fs::read_to_string(data.join(local::TOKEN_FILE)).ok()?.trim().to_owned();
    let base = format!("http://127.0.0.1:{port}");
    let agent = agent();
    let answer = agent.get(format!("{base}/local/api/settings")).header("Authorization", format!("Bearer {token}")).call().ok()?;
    (answer.status() == 200).then_some((base, token))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().into()
}

fn call(base: &str, token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
    let request = ureq::http::Request::builder().method(method).uri(format!("{base}{path}")).header("Authorization", format!("Bearer {token}")).header("X-MAA-WebUI", "1").header("Content-Type", "application/json");
    let mut response = agent().run(request.body(body.unwrap_or_else(|| json!({})).to_string())?)?;
    let status = response.status();
    let answer: Value = serde_json::from_str(&response.body_mut().read_to_string()?).unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("{}", answer["error"].as_str().unwrap_or("the server refused it"));
    }
    Ok(answer)
}

fn profiles_on_disk(data: &Path) -> impl Fn(&str) -> bool + '_ {
    move |slug| data.join("profiles").join(slug).join("profile.json").is_file()
}

/// `maacpfs config show`.
pub fn show(data: &Path) -> Result<String> {
    if let Some((base, token)) = running(data) {
        let answer = call(&base, &token, "GET", "/local/api/settings", None)?;
        return Ok(format!("{}\n(the server is running)", serde_json::to_string_pretty(&answer)?));
    }
    let mut stored = doc::read_json(&data.join("server.json")).unwrap_or_else(|_| json!({}));
    let password = stored.as_object_mut().and_then(|object| object.remove("password")).is_some();
    let answer = json!({"settings": stored, "password": password, "addresses": local::shown_addresses()});
    Ok(format!("{}\n(the server is not running)", serde_json::to_string_pretty(&answer)?))
}

/// The text of a value as typed: JSON when it is JSON, else the text itself.
pub fn parse_value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
}

/// `maacpfs config set <key> <value>`; `null` removes the key.
pub fn set(data: &Path, key: &str, value: Value) -> Result<String> {
    if key == "password" {
        bail!("set the password with `maacpfs config password`");
    }
    if let Some((base, token)) = running(data) {
        let answer = call(&base, &token, "PUT", "/local/api/settings", Some(json!({key: value})))?;
        return Ok(if answer["restart"] == true { format!("{key} saved; the server takes it at its next start") } else { format!("{key} unchanged") });
    }
    local::check(key, &value, &profiles_on_disk(data)).map_err(|error| anyhow::anyhow!(error.message))?;
    let path = data.join("server.json");
    let mut stored = doc::read_json(&path).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    if value.is_null() {
        stored.as_object_mut().expect("an object").remove(key);
    } else {
        stored[key] = value;
    }
    std::fs::create_dir_all(data)?;
    doc::write_json(&path, &stored).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(format!("{key} saved in {}", path.display()))
}

/// `maacpfs config password`: read from the standard input (one line), or removed.
pub fn password(data: &Path, remove: bool) -> Result<String> {
    let password = if remove {
        None
    } else {
        eprintln!("The page's password (one line; it is shown as typed):");
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        Some(line.trim_end_matches(['\r', '\n']).to_owned())
    };
    if let Some((base, token)) = running(data) {
        call(&base, &token, "POST", "/local/api/password", Some(json!({"password": password})))?;
        return Ok(if remove { "password removed; the page is open to whoever reaches it".into() } else { "password set; every browser logs in again".into() });
    }
    let path = data.join("server.json");
    let mut stored = doc::read_json(&path).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    match password {
        Some(password) => stored["password"] = json!(auth::hash(&password).map_err(|message| anyhow::anyhow!(message))?),
        None => {
            stored.as_object_mut().expect("an object").remove("password");
        }
    }
    std::fs::create_dir_all(data)?;
    doc::write_json(&path, &stored).with_context(|| format!("cannot write {}", path.display()))?;
    let _ = std::fs::remove_file(data.join("sessions.json"));
    Ok(if remove { "password removed".into() } else { "password set".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_running_server() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path();
        assert_eq!(parse_value("6002"), json!(6002));
        assert_eq!(parse_value("0.0.0.0"), json!("0.0.0.0"));
        set(data, "port", json!(6002)).unwrap();
        assert!(set(data, "port", json!(80)).is_err());
        assert!(set(data, "main", json!("nobody")).is_err(), "no such profile on disk");
        assert!(set(data, "nonsense", json!(1)).is_err());
        assert_eq!(doc::read_json(&data.join("server.json")).unwrap(), json!({"port": 6002}));
        set(data, "port", Value::Null).unwrap();
        assert_eq!(doc::read_json(&data.join("server.json")).unwrap(), json!({}));
        password(data, true).unwrap();
        assert!(show(data).unwrap().contains("\"password\": false"));
    }
}
