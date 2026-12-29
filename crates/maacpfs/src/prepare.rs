//! From an installation and a list of tasks to what MaaCore gets: the resource folders in their order, and the params
//! that depend on the client type.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::protocol::Task;

/// The folders with MaaCore and its resources. Each resource folder is the parent of a folder named `resource`.
#[derive(Clone, Debug)]
pub struct Installation {
    /// The folder of the MaaCore library.
    pub library: PathBuf,
    /// The resource MaaCore was released with.
    pub core: PathBuf,
    /// The hot update (MaaResource).
    pub hot: PathBuf,
    /// The tasks MAA's server changes between releases.
    pub changed: PathBuf,
}

/// The resource of a client type besides the common one; `None` for the two that need none.
pub fn client_resource(client_type: &str) -> Option<&str> {
    (!matches!(client_type, "Official" | "Bilibili" | "")).then_some(client_type)
}

/// MaaCore's own name of a touch mode; the settings keep the spelling of maa-cli and the page.
pub fn touch_mode(name: &str) -> &str {
    match name {
        "ADB" => "adb",
        "MiniTouch" => "minitouch",
        "MaaTouch" => "maatouch",
        other => other,
    }
}

/// What the drop reports call the server of a client type.
fn report_server(client_type: &str) -> Option<&'static str> {
    match client_type {
        "Official" | "Bilibili" | "" => Some("CN"),
        "YoStarEN" => Some("US"),
        "YoStarJP" => Some("JP"),
        "YoStarKR" => Some("KR"),
        _ => None,
    }
}

impl Installation {
    /// MaaCore's own plan files of 基建换班: those of the downloaded resources when they bring any, else the release's.
    pub fn plans_folder(&self) -> PathBuf {
        let of = |base: &Path| base.join("resource").join("custom_infrast");
        [&self.changed, &self.hot].into_iter().map(|base| of(base)).find(|folder| folder.is_dir()).unwrap_or_else(|| of(&self.core))
    }

    /// The resource folders in MaaCore's order (SPEC 3.1): the common ones, those of the client type, those of the
    /// platform when the game is not Android's (`iOS` for PlayCover, `PC` for the Windows client), then for the Windows
    /// client of a client type other than Official and Bilibili its own (`platform_diff/PC/global/<client type>`, as
    /// the Windows GUI loads it since MAA #19825), and last our own (`own`), so nothing overrides them. Folders that do
    /// not exist are left out.
    pub fn layers(&self, client_type: &str, platform: Option<&str>, own: &[PathBuf]) -> Vec<PathBuf> {
        let bases = [&self.core, &self.hot, &self.changed];
        let mut layers: Vec<PathBuf> = bases.iter().map(|base| base.to_path_buf()).collect();
        if let Some(client) = client_resource(client_type) {
            layers.extend(bases.iter().map(|base| base.join("resource").join("global").join(client)));
        }
        if let Some(platform) = platform {
            layers.extend(bases.iter().map(|base| base.join("resource").join("platform_diff").join(platform)));
            if platform == "PC"
                && let Some(client) = client_resource(client_type)
            {
                layers.extend(bases.iter().map(|base| base.join("resource").join("platform_diff").join(platform).join("global").join(client)));
            }
        }
        layers.extend_from_slice(own);
        layers.retain(|folder| folder.join("resource").is_dir());
        layers
    }
}

/// Add what MaaCore needs to know of the client type, and make a relative `filename` one below `files/<type>`.
pub fn complete(task: &mut Task, client_type: &str, files: &Path) {
    let params: &mut Map<String, Value> = &mut task.params;
    if matches!(task.kind.as_str(), "StartUp" | "Fight" | "CloseDown") {
        params.insert("client_type".into(), json!(client_type));
    }
    if matches!(task.kind.as_str(), "Fight" | "Recruit")
        && !params.contains_key("server")
        && let Some(server) = report_server(client_type)
    {
        params.insert("server".into(), json!(server));
    }
    if let Some(name) = params.get("filename").and_then(Value::as_str)
        && Path::new(name).is_relative()
    {
        let file = files.join(task.kind.to_lowercase()).join(name);
        if file.is_file() {
            params.insert("filename".into(), json!(file.to_string_lossy()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(kind: &str, params: Value) -> Task {
        Task { id: String::new(), kind: kind.into(), name: String::new(), params: params.as_object().unwrap().clone() }
    }

    #[test]
    fn our_own_files_load_last_and_missing_folders_not_at_all() {
        let folder = tempfile::tempdir().unwrap();
        let at = |path: &str| folder.path().join(path);
        for path in ["core/resource/global/YoStarJP/resource", "core/resource/platform_diff/iOS/resource", "hot/resource", "changed/resource/global/YoStarJP/resource", "own/resource"] {
            std::fs::create_dir_all(at(path)).unwrap();
        }
        let installation = Installation { library: at("lib"), core: at("core"), hot: at("hot"), changed: at("changed") };
        let own = [at("own"), at("none")];
        assert_eq!(installation.layers("Official", None, &own), [at("core"), at("hot"), at("changed"), at("own")]);
        assert_eq!(installation.layers("YoStarJP", None, &own), [at("core"), at("hot"), at("changed"), at("core/resource/global/YoStarJP"), at("changed/resource/global/YoStarJP"), at("own")]);
        assert_eq!(installation.layers("Official", Some("iOS"), &[]), [at("core"), at("hot"), at("changed"), at("core/resource/platform_diff/iOS")]);
        // The PC client of an overseas server: its own differences right after the PC's, in each base that has them.
        for path in ["core/resource/platform_diff/PC/resource", "core/resource/platform_diff/PC/global/YoStarJP/resource", "hot/resource/platform_diff/PC/global/YoStarJP/resource", "core/resource/platform_diff/iOS/global/YoStarJP/resource", "core/resource/platform_diff/PC/global/Official/resource"]
        {
            std::fs::create_dir_all(at(path)).unwrap();
        }
        let japanese = [at("core"), at("hot"), at("changed"), at("core/resource/global/YoStarJP"), at("changed/resource/global/YoStarJP")];
        let pc = at("core/resource/platform_diff/PC");
        let japanese_pc = [at("core/resource/platform_diff/PC/global/YoStarJP"), at("hot/resource/platform_diff/PC/global/YoStarJP")];
        assert_eq!(installation.layers("YoStarJP", Some("PC"), &own), [&japanese[..], &[pc.clone()][..], &japanese_pc[..], &[at("own")][..]].concat());
        assert_eq!(installation.layers("Official", Some("PC"), &own), [at("core"), at("hot"), at("changed"), pc.clone(), at("own")], "not for the Chinese clients");
        assert_eq!(installation.layers("YoStarJP", Some("iOS"), &[]), [&japanese[..], &[at("core/resource/platform_diff/iOS")][..]].concat(), "only the PC client's");
        assert_eq!(installation.layers("YoStarEN", Some("PC"), &[]), [at("core"), at("hot"), at("changed"), pc], "a client type without such a folder");
    }

    #[test]
    fn the_client_type_reaches_the_tasks_that_need_it() {
        let files = Path::new("nowhere");
        for (kind, client, expected) in [("StartUp", "Bilibili", json!({"client_type": "Bilibili"})), ("Fight", "YoStarJP", json!({"client_type": "YoStarJP", "server": "JP"})), ("Recruit", "txwy", json!({})), ("Award", "Official", json!({}))] {
            let mut task = task(kind, json!({}));
            complete(&mut task, client, files);
            assert_eq!(Value::Object(task.params), expected, "{kind}");
        }
        let mut chosen = task("Fight", json!({"server": "US"}));
        complete(&mut chosen, "Official", files);
        assert_eq!(chosen.params["server"], "US");
    }

    #[test]
    fn a_relative_plan_file_is_looked_for_in_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("infrast").join("plan.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{}").unwrap();
        for (name, expected) in [("plan.json", file.to_str().unwrap()), ("other.json", "other.json")] {
            let mut task = task("Infrast", json!({"filename": name}));
            complete(&mut task, "Official", folder.path());
            assert_eq!(task.params["filename"], expected);
        }
    }
}
