//! The program's own releases (maa-webui DESIGN 13, `GET /api/webui`): which release of this project on GitHub is the
//! newest, checked by hand (检查更新) or beside a due automatic update, never installed by itself. Installing from the
//! page comes with the packages (SPEC 12, M4): until then `eligible` says so and `POST /api/webui/update` is refused.
//! Only tags `vX.Y.Z` count: the releases `maacore-<version>` hold the patched library.

use std::{path::Path, time::Duration};

use jiff::Timestamp;
use serde_json::{Value, json};

use super::{doc, options::parse_version, update::Sources};

fn file(data: &Path) -> std::path::PathBuf {
    data.join("cache/webui_release.json")
}

/// The stored result of the last check: `{"version": 1, "checked_at", "ok", "error", "etag", "release"}`.
pub fn stored(data: &Path) -> Value {
    doc::read_json(&file(data)).ok().filter(|stored| stored["version"] == 1).unwrap_or(Value::Null)
}

/// The tag of a program release, `vX.Y.Z`.
fn is_program_tag(tag: &str) -> bool {
    tag.strip_prefix('v').is_some_and(|rest| {
        let parts: Vec<&str> = rest.split('.').collect();
        parts.len() == 3 && parts.iter().all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// The newest version of a release, when it is newer than this program's.
pub fn newer(stored: &Value) -> Option<String> {
    let version = stored["release"]["version"].as_str()?;
    (parse_version(version) > parse_version(env!("CARGO_PKG_VERSION"))).then(|| version.to_owned())
}

/// `GET /api/webui`.
pub fn answer(data: &Path) -> Value {
    let stored = stored(data);
    let newer = newer(&stored);
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "enabled": true,
        "release": stored["release"],
        "newer": newer,
        "checked_at": stored["checked_at"],
        "error": stored["error"],
        // Only with a newer release and no update under way (maa-webui DESIGN 13).
        "eligible": newer.as_ref().filter(|_| super::selfupdate::progress(data)["status"] != "running").map(|_| super::selfupdate::eligible(&super::selfupdate::kind())),
        "update": super::selfupdate::progress(data),
    })
}

/// Asks GitHub for this project's releases (with the ETag of the last answer) and keeps the newest program release.
/// `max_age`: a check younger than this is kept as it is (the automatic update's interval); None asks at once.
pub fn check(data: &Path, sources: &Sources, max_age: Option<Duration>) -> Value {
    let before = stored(data);
    if let Some(max_age) = max_age
        && let Some(at) = before["checked_at"].as_str().and_then(|text| text.parse::<Timestamp>().ok())
        && at <= Timestamp::now()
        && Timestamp::now().duration_since(at).as_secs() < max_age.as_secs() as i64
    {
        return before;
    }
    let url = format!("{}/repos/{}/releases?per_page=30", sources.github_api, sources.own_repo);
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).build().into();
    let mut request = agent.get(&url).header("Accept", "application/vnd.github+json");
    if let Some(tag) = before["etag"].as_str().filter(|_| before["ok"] == true) {
        request = request.header("If-None-Match", tag);
    }
    let now = Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    let error = |code: &str, text: String| json!({"version": 1, "checked_at": now, "ok": false, "error": {"code": code, "text": text}, "etag": null, "release": before["release"]});
    let result = match request.call() {
        Err(problem) => error("network", problem.to_string()),
        Ok(response) if response.status() == 304 => {
            let mut kept = before.clone();
            kept["checked_at"] = json!(now);
            kept
        }
        Ok(response) if matches!(response.status().as_u16(), 403 | 429) && response.headers().get("x-ratelimit-remaining").is_some_and(|left| left == "0") => error("rate_limited", "GitHub's limit of requests without a login is reached; try again in an hour".into()),
        Ok(response) if response.status() != 200 => error("http", format!("HTTP {}", response.status())),
        Ok(mut response) => {
            let tag = response.headers().get("etag").and_then(|value| value.to_str().ok()).map(str::to_owned);
            match response.body_mut().with_config().limit(8 * 1024 * 1024).read_to_string().ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) {
                Some(Value::Array(releases)) => {
                    let newest = releases.iter().filter(|release| release["draft"] != true && release["prerelease"] != true).filter(|release| release["tag_name"].as_str().is_some_and(is_program_tag)).max_by_key(|release| parse_version(release["tag_name"].as_str().unwrap_or_default()));
                    let release = newest.map(|release| {
                        let tag = release["tag_name"].as_str().unwrap_or_default();
                        let notes: String = release["body"].as_str().unwrap_or_default().chars().take(20000).collect();
                        json!({"version": tag.trim_start_matches('v'), "tag": tag, "published_at": release["published_at"], "notes": notes, "url": release["html_url"]})
                    });
                    json!({"version": 1, "checked_at": now, "ok": true, "error": null, "etag": tag, "release": release})
                }
                _ => error("invalid", "the answer is not a list of releases".into()),
            }
        }
    };
    let _ = doc::write_json(&file(data), &result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_program_tags_and_newer_versions() {
        assert!(is_program_tag("v0.2.0") && !is_program_tag("maacore-v6.23.5") && !is_program_tag("v1.2") && !is_program_tag("v1.2.3-beta.1"));
        assert_eq!(newer(&json!({"release": {"version": "999.0.0"}})).as_deref(), Some("999.0.0"));
        assert_eq!(newer(&json!({"release": {"version": "0.0.1"}})), None);
        assert_eq!(newer(&Value::Null), None);
    }
}
