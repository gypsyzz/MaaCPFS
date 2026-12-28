//! A run from the files of maa-cli, as maa-webui writes them: `profiles/default.json` and `tasks/run.json` of a config
//! folder. For comparison runs: the same settings and the same list, without maa-cli.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    prepare::{Installation, complete, touch_mode},
    protocol::{Connection, InstanceOptions, Mode, Plan, Task},
};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Profile {
    connection: ProfileConnection,
    resource: ProfileResource,
    static_options: ProfileStatic,
    instance_options: InstanceOptions,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ProfileConnection {
    preset: String,
    adb_path: Option<String>,
    address: Option<String>,
    config: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ProfileResource {
    user_resource: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ProfileStatic {
    gpu_ocr: Option<Value>,
}

#[derive(Deserialize)]
struct TaskFile {
    client_type: String,
    tasks: Vec<TaskFileEntry>,
}

#[derive(Deserialize)]
struct TaskFileEntry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    params: Map<String, Value>,
}

/// maa-cli's folders on Linux: its data folder with the library and the resources, its cache with the changed tasks.
pub fn installation(data: &Path, cache: &Path) -> Installation {
    Installation { library: data.join("lib"), core: data.into(), hot: data.join("MaaResource"), changed: cache.into() }
}

/// The connection config maa-cli takes when none is set.
fn default_config() -> &'static str {
    if cfg!(target_os = "macos") {
        "CompatMac"
    } else if cfg!(windows) {
        "General"
    } else {
        "CompatPOSIXShell"
    }
}

/// `config`: the folder with `profiles/` and `tasks/`. `only`: run these task types or names of the list, not all.
pub fn plan(config: &Path, installation: &Installation, user_dir: PathBuf, only: &[String]) -> Result<Plan> {
    let profile: Profile = read(&config.join("profiles").join("default.json"))?;
    let list: TaskFile = read(&config.join("tasks").join("run.json"))?;
    let playcover = profile.connection.preset == "PlayCover";
    let own = if profile.resource.user_resource { vec![config.to_path_buf()] } else { vec![] };
    let config_name = profile.connection.config.unwrap_or_else(|| default_config().into());
    let connection = if playcover {
        Connection::PlayCover { address: profile.connection.address.unwrap_or_else(|| "127.0.0.1:1717".into()), config: config_name }
    } else {
        let address = profile.connection.address.context("the profile has no address")?;
        Connection::Adb { adb_path: profile.connection.adb_path.unwrap_or_else(|| "adb".into()), address, config: config_name, extras: None }
    };
    let mut tasks = Vec::new();
    for entry in list.tasks {
        if !only.is_empty() && !only.contains(&entry.kind) && !only.contains(&entry.name) {
            continue;
        }
        let mut task = Task { id: format!("t{}", tasks.len() + 1), kind: entry.kind, name: entry.name, params: entry.params };
        complete(&mut task, &list.client_type, config);
        tasks.push(task);
    }
    if tasks.is_empty() {
        bail!("no task to run");
    }
    Ok(Plan {
        mode: Mode::Run,
        library: installation.library.join(maacpfs_core::LIBRARY_FILE),
        user_dir,
        gpu_ocr: profile.static_options.gpu_ocr.map(|gpu| gpu.as_str().map_or_else(|| gpu.to_string(), str::to_owned)),
        resources: installation.layers(&list.client_type, playcover.then_some("iOS"), &own),
        options: InstanceOptions { client_type: Some(list.client_type), touch_mode: profile.instance_options.touch_mode.as_deref().map(|name| touch_mode(name).to_owned()), ..profile.instance_options },
        connection,
        tasks,
        after: None,
        hold: false,
        reconnects: 0,
        looks: false,
    })
}

fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Result<T> {
    let text = std::fs::read(file).with_context(|| file.display().to_string())?;
    serde_json::from_slice(&text).with_context(|| file.display().to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_of_maa_webui() {
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("maa");
        for path in ["profiles", "tasks", "resource/tasks"] {
            std::fs::create_dir_all(config.join(path)).unwrap();
        }
        std::fs::create_dir_all(folder.path().join("data/resource")).unwrap();
        let profile = json!({"connection": {"preset": "ADB", "adb_path": "adb", "address": "127.0.0.1:5555"}, "instance_options": {"touch_mode": "MaaTouch", "adb_lite_enabled": true}, "static_options": {"gpu_ocr": 0}, "resource": {"user_resource": true}});
        let list = json!({"client_type": "Official", "tasks": [{"type": "StartUp", "params": {}}, {"type": "Fight", "name": "剿灭", "params": {"stage": "Annihilation"}}]});
        std::fs::write(config.join("profiles/default.json"), profile.to_string()).unwrap();
        std::fs::write(config.join("tasks/run.json"), list.to_string()).unwrap();
        let installation = installation(&folder.path().join("data"), &folder.path().join("cache"));

        let whole = plan(&config, &installation, "state".into(), &[]).unwrap();
        assert_eq!(whole.gpu_ocr.as_deref(), Some("0"));
        assert_eq!(whole.resources, [folder.path().join("data"), config.clone()]);
        assert_eq!(whole.options.client_type.as_deref(), Some("Official"));
        assert_eq!(whole.options.adb_lite_enabled, Some(true));
        assert_eq!(whole.options.touch_mode.as_deref(), Some("maatouch"));
        assert_eq!(whole.tasks.iter().map(|task| task.kind.as_str()).collect::<Vec<_>>(), ["StartUp", "Fight"]);
        assert_eq!(Value::Object(whole.tasks[1].params.clone()), json!({"stage": "Annihilation", "client_type": "Official", "server": "CN"}));

        let one = plan(&config, &installation, "state".into(), &["剿灭".into()]).unwrap();
        assert_eq!(one.tasks.len(), 1);
        assert!(plan(&config, &installation, "state".into(), &["Mall".into()]).is_err());
    }
}
