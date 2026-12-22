//! `maacpfs migrate <checkout>` (SPEC 13): a maa-webui checkout's main instance (`data/`, `local.env`) and its extra
//! instances (`instances/<name>/`) become profiles with the same slugs, names, lists, timers and switches, and the
//! gateway's address and the instances' options go into `server.json`. All timers arrive switched off. It only copies:
//! the checkout stays usable and nothing in it is changed. With `--adopt-core`, MaaCore as maa-cli installed it is
//! used in place, through links.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use super::{catalog::Catalog, container, doc, names, store::Store};

/// A shell file of `KEY=value` lines as maa-webui's scripts load it: later lines win, comments and blank lines are
/// skipped, one level of quotes is removed.
pub fn read_env(path: &Path) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path) else { return values };
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
            continue;
        }
        let value = value.trim();
        let value = if value.len() >= 2 && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\''))) { &value[1..value.len() - 1] } else { value };
        values.insert(key.to_owned(), value.to_owned());
    }
    values
}

/// One maa-webui instance as its scripts see it.
#[derive(Debug)]
struct Instance {
    slug: String,
    name: String,
    data: PathBuf,
    port: u16,
    container: Option<String>,
    touch: bool,
}

/// The values maa-webui keeps for one instance only (scripts/common.sh `INSTANCE_ONLY_VARS`).
const INSTANCE_ONLY: [&str; 7] = ["MAA_WEBUI_PORT", "MAA_WEBUI_ALLOWED_HOSTS", "MAA_WEBUI_DATA", "MAA_WEBUI_NAME", "MAA_WEBUI_CONTAINER", "MAA_WEBUI_TOUCH", "MAA_WEBUI_SLUG"];

fn truthy(value: Option<&String>) -> bool {
    value.is_some_and(|value| matches!(value.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

fn instances(checkout: &Path, report: &mut Vec<String>) -> Vec<Instance> {
    let main_env = read_env(&checkout.join("local.env"));
    let at = |text: &str| if Path::new(text).is_absolute() { PathBuf::from(text) } else { checkout.join(text) };
    let mut found = vec![Instance {
        slug: main_env.get("MAA_WEBUI_SLUG").map(|slug| slug.to_lowercase()).filter(|slug| !slug.is_empty()).unwrap_or_else(|| "main".into()),
        name: main_env.get("MAA_WEBUI_NAME").cloned().unwrap_or_default(),
        data: at(main_env.get("MAA_WEBUI_DATA").map(String::as_str).filter(|data| !data.is_empty()).unwrap_or("data")),
        port: main_env.get("MAA_WEBUI_PORT").and_then(|port| port.parse().ok()).unwrap_or(0),
        container: main_env.get("MAA_WEBUI_CONTAINER").filter(|name| !name.is_empty()).cloned(),
        touch: truthy(main_env.get("MAA_WEBUI_TOUCH")),
    }];
    let mut extra: Vec<Instance> = Vec::new();
    let mut folders: Vec<PathBuf> = std::fs::read_dir(checkout.join("instances")).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.join("local.env").is_file()).collect();
    folders.sort();
    for folder in folders {
        let folder_name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let mut env: BTreeMap<String, String> = main_env.iter().filter(|(key, _)| !INSTANCE_ONLY.contains(&key.as_str())).map(|(key, value)| (key.clone(), value.clone())).collect();
        env.extend(read_env(&folder.join("local.env")));
        extra.push(Instance {
            slug: folder_name.to_lowercase(),
            name: env.get("MAA_WEBUI_NAME").filter(|name| !name.is_empty()).cloned().unwrap_or_else(|| folder_name.clone()),
            data: env.get("MAA_WEBUI_DATA").filter(|data| !data.is_empty()).map(|data| at(data)).unwrap_or_else(|| folder.join("data")),
            port: env.get("MAA_WEBUI_PORT").and_then(|port| port.parse().ok()).unwrap_or(0),
            container: env.get("MAA_WEBUI_CONTAINER").filter(|name| !name.is_empty()).cloned(),
            touch: truthy(env.get("MAA_WEBUI_TOUCH")),
        });
    }
    // As maa-webui's selector: the main one first, then by port.
    extra.sort_by(|a, b| (a.port, &a.slug).cmp(&(b.port, &b.slug)));
    found.extend(extra);
    let mut kept: Vec<Instance> = Vec::new();
    for instance in found {
        if !names::is_slug(&instance.slug) || names::RESERVED.contains(&instance.slug.as_str()) {
            report.push(format!("left out: /{} is not a slug MaaCPFS takes", instance.slug));
        } else if kept.iter().any(|known| known.slug == instance.slug) {
            report.push(format!("left out: /{} is there twice", instance.slug));
        } else if !instance.data.join("config.json").is_file() {
            report.push(format!("left out: /{} has no config.json in {}", instance.slug, instance.data.display()));
        } else {
            kept.push(instance);
        }
    }
    kept
}

fn copy_file(from: &Path, to: &Path) -> std::io::Result<bool> {
    if !from.is_file() {
        return Ok(false);
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::copy(from, to)?;
    Ok(true)
}

/// The files of a folder (not below it) whose names pass `wanted`, by name.
fn files_of(folder: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_file() && path.file_name().is_some_and(|name| wanted(&name.to_string_lossy()))).collect();
    files.sort();
    files
}

/// One instance's files into `profiles/<slug>/`: settings, list, state with the timers off, depot, permits, plan files
/// of 自定义基建配置, 作业 and the run log of the last three days. MaaCore's own folder is left behind (its caches are
/// made again; its debug log stays with maa-webui).
fn copy_profile(instance: &Instance, folder: &Path, added: &str) -> std::io::Result<Vec<String>> {
    std::fs::create_dir_all(folder)?;
    doc::write_json(&folder.join("profile.json"), &json!({"name": instance.name, "added": added}))?;
    let mut copied: Vec<String> = Vec::new();
    for name in ["config.json", "queue.json", "depot.json", "permits.json"] {
        if copy_file(&instance.data.join(name), &folder.join(name))? {
            copied.push(name.to_owned());
        }
    }
    let mut state = doc::read_json(&instance.data.join("state.json")).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    state["timers_enabled"] = json!(false);
    // A planned stop belongs to maa-webui's run; a deferred timer to its scheduler.
    state["container_stop_at"] = Value::Null;
    state["container_stop_exit"] = Value::Null;
    doc::write_json(&folder.join("state.json"), &state)?;
    copied.push("state.json (timers off)".into());
    let plans = files_of(&instance.data.join("maa/infrast"), |_| true);
    for plan in &plans {
        copy_file(plan, &folder.join("files/infrast").join(plan.file_name().expect("a file")))?;
    }
    if !plans.is_empty() {
        copied.push(format!("{} plan files", plans.len()));
    }
    let jobs = files_of(&instance.data.join("copilot"), |name| name.ends_with(".json"));
    for job in &jobs {
        copy_file(job, &folder.join("copilot").join(job.file_name().expect("a file")))?;
    }
    if !jobs.is_empty() {
        copied.push(format!("{} 作业", jobs.len()));
    }
    let logs = files_of(&instance.data.join("logs"), |name| name.len() == 14 && name.ends_with(".log"));
    for log in logs.iter().rev().take(3) {
        copy_file(log, &folder.join("logs").join(log.file_name().expect("a file")))?;
    }
    if !logs.is_empty() {
        copied.push(format!("{} days of log", logs.len().min(3)));
    }
    Ok(copied)
}

/// maa-cli's MaaCore and resources as the installation in use, through links (Linux and macOS).
#[cfg(unix)]
fn adopt(maa_data: &Path, data: &Path, report: &mut Vec<String>) -> anyhow::Result<()> {
    use anyhow::Context;
    let lib = maa_data.join("lib");
    let library = lib.join(maacpfs_core::LIBRARY_FILE);
    anyhow::ensure!(library.is_file() && maa_data.join("resource").is_dir(), "{} has no MaaCore installed by maa-cli (lib/ and resource/)", maa_data.display());
    let version = unsafe { maacpfs_core::Library::load(&library) }.context("MaaCore cannot be loaded")?.version();
    anyhow::ensure!(super::update::is_version(&version), "MaaCore reports the version {version:?}");
    let folder = data.join("core").join(&version);
    anyhow::ensure!(!folder.exists(), "{} exists already", folder.display());
    std::fs::create_dir_all(&folder)?;
    for entry in std::fs::read_dir(&lib)?.flatten() {
        std::os::unix::fs::symlink(entry.path(), folder.join(entry.file_name()))?;
    }
    std::os::unix::fs::symlink(maa_data.join("resource"), folder.join("resource"))?;
    if maa_data.join("MaaResource/resource").is_dir() && !data.join("hot").exists() {
        std::os::unix::fs::symlink(maa_data.join("MaaResource"), data.join("hot"))?;
    }
    doc::write_atomic(&data.join("core/current"), version.as_bytes())?;
    report.push(format!("MaaCore {version} of maa-cli is used in place (links to {}); updates of maa-cli change it too, and the next update of MaaCPFS adds the patched library", maa_data.display()));
    Ok(())
}

#[cfg(not(unix))]
fn adopt(_maa_data: &Path, _data: &Path, _report: &mut Vec<String>) -> anyhow::Result<()> {
    anyhow::bail!("maa-cli's MaaCore is adopted on Linux only; let MaaCPFS install its own")
}

/// The migration; what was done, line by line.
pub fn migrate(checkout: &Path, data: &Path, adopt_core: Option<&Path>) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(checkout.join("maa_webui").is_dir() && checkout.join("local.env").is_file(), "{} is not a maa-webui checkout with its local.env", checkout.display());
    let in_use = data.join("server.json").exists() || std::fs::read_dir(data.join("profiles")).is_ok_and(|mut entries| entries.next().is_some());
    anyhow::ensure!(!in_use, "{} is in use already (server.json or profiles); give an empty data folder with --data", data.display());
    let mut report = Vec::new();
    let found = instances(checkout, &mut report);
    anyhow::ensure!(!found.is_empty(), "no instance to take over");
    let start = Timestamp::now();
    let catalog = Catalog::get();
    let mut settings = Map::new();
    let gateway = read_env(&checkout.join("gateway.env"));
    let main_env = read_env(&checkout.join("local.env"));
    settings.insert("host".into(), json!(gateway.get("MAA_WEBUI_GATEWAY_HOST").filter(|host| !host.is_empty()).cloned().unwrap_or_else(|| "127.0.0.1".into())));
    settings.insert("port".into(), json!(gateway.get("MAA_WEBUI_GATEWAY_PORT").and_then(|port| port.parse::<u16>().ok()).unwrap_or(6001)));
    let allowed: Vec<String> = gateway.get("MAA_WEBUI_GATEWAY_ALLOWED_HOSTS").map(|hosts| hosts.split(',').map(str::trim).filter(|host| !host.is_empty()).map(str::to_owned).collect()).unwrap_or_default();
    settings.insert("allowed_hosts".into(), json!(allowed));
    settings.insert("main".into(), json!(found[0].slug));
    settings.insert("touch".into(), json!(found[0].touch));
    if found.iter().any(|instance| instance.touch != found[0].touch) {
        report.push(format!("touch input is one setting of the server now: {} as for /{} (the instances differed)", if found[0].touch { "on" } else { "off" }, found[0].slug));
    }
    for (env, key) in [("MAA_WEBUI_ACTIVITY_URL", "activity_url"), ("MAA_WEBUI_COPILOT_URL", "copilot_url"), ("MAA_WEBUI_DOCKER_BIN", "docker")] {
        if let Some(value) = main_env.get(env).filter(|value| !value.is_empty()) {
            settings.insert(key.into(), json!(value));
        }
    }
    if let Some(urls) = main_env.get("MAA_WEBUI_STAGE_TABLE_URLS") {
        settings.insert("stage_table_urls".into(), json!(urls.split(',').map(str::trim).filter(|url| !url.is_empty()).collect::<Vec<_>>()));
    }
    let mut containers = Map::new();
    for (index, instance) in found.iter().enumerate() {
        let added = start.checked_add(jiff::SignedDuration::from_secs(index as i64)).unwrap_or(start).strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
        let folder = data.join("profiles").join(&instance.slug);
        let copied = copy_profile(instance, &folder, &added)?;
        let (_, warnings) = Store::load(&folder, &|kind| catalog.task_defaults(kind));
        report.push(format!("/{} ({}): {}", instance.slug, if instance.name.is_empty() { "no name" } else { &instance.name }, copied.join(", ")));
        for warning in warnings {
            report.push(format!("/{}: {warning}", instance.slug));
        }
        if let Some(name) = &instance.container {
            if container::is_name(name) {
                containers.insert(instance.slug.clone(), json!(name));
            } else {
                report.push(format!("/{}: its container name is not one Docker takes; not carried over", instance.slug));
            }
        }
    }
    if !containers.is_empty() {
        settings.insert("containers".into(), Value::Object(containers));
    }
    doc::write_json(&data.join("server.json"), &Value::Object(settings.clone()))?;
    report.push(format!("server.json: {}:{} as maa-webui's gateway; stop the gateway before MaaCPFS listens there", settings["host"].as_str().unwrap_or_default(), settings["port"]));
    if let Some(maa_data) = adopt_core {
        adopt(maa_data, data, &mut report)?;
    } else {
        report.push("MaaCore is not installed yet: the first update installs it (设置 → 软件更新), or migrate again with --adopt-core".into());
    }
    let mut units = vec!["maa-webui.service".to_owned(), "maa-webui-gateway.service".to_owned()];
    units.extend(std::fs::read_dir(checkout.join("instances")).into_iter().flatten().flatten().filter(|entry| entry.path().join("local.env").is_file()).map(|entry| format!("maa-webui@{}.service", entry.file_name().to_string_lossy())));
    units.sort();
    report.push(format!("all timers are off; once MaaCPFS serves, stop and disable maa-webui's user units: {} (nothing in the checkout was changed)", units.join(", ")));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_settings() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.env"), "# x\nMAA_WEBUI_PORT=6002\nexport MAA_WEBUI_NAME=\"肥 宅\"\nMAA_WEBUI_PORT='6003'\nbad line\n").unwrap();
        let read = read_env(&folder.path().join("a.env"));
        assert_eq!((read["MAA_WEBUI_PORT"].as_str(), read["MAA_WEBUI_NAME"].as_str()), ("6003", "肥 宅"));
        assert_eq!(read.len(), 2);
    }
}
