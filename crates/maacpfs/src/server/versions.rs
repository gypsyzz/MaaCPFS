//! `GET /api/versions` and `GET /api/about` (maa-webui DESIGN 11, its `links.py`): what is installed, and the links of
//! 设置 → 关于 and of 更新设置's 更新日志. The page only shows the links; nothing here contacts them.

use std::path::Path;

use serde_json::{Value, json};

use super::{doc, install, resource, update};

const MAA_REPO: &str = "https://github.com/MaaAssistantArknights/MaaAssistantArknights";

/// The newest `version.json` of the resource layers: its date and its activity's name.
fn resource_version(installation: &crate::prepare::Installation) -> Value {
    let mut best = json!({"last_updated": "", "activity": ""});
    for folder in resource::dirs(installation) {
        let Ok(found) = doc::read_json(&folder.join("version.json")) else { continue };
        let last = found["last_updated"].as_str().unwrap_or_default();
        if last >= best["last_updated"].as_str().unwrap_or_default() {
            best = json!({"last_updated": last, "activity": found["activity"]["name"].as_str().unwrap_or_default()});
        }
    }
    best
}

/// The program's version, MaaCore's (the installed folder) and the resource's; `notes` say what keeps runs from
/// working. There is no maa-cli: `maa_cli` stays empty.
pub fn versions(data: &Path) -> Value {
    let installed = install::installed(data);
    let mut notes: Vec<String> = Vec::new();
    let (core, resource) = match &installed {
        None => {
            notes.push("MaaCore is not installed; runs cannot start until an update installs it".into());
            (String::new(), json!({"last_updated": "", "activity": ""}))
        }
        Some(installed) => {
            if !installed.patched {
                notes.push("the patched MaaCore of this version is missing; 库存合成 and the crafting of 牛杂 are not available".into());
            }
            // After the program was updated and before MaaCore was: what the page offers anew is not there yet.
            if update::older_than_base(&installed.version) {
                notes.push(format!("MaaCore {} is older than the one this MaaCPFS is made for ({}); what is new with that one does not work until MaaCore is updated", installed.version, update::base()));
            }
            (installed.full_version(), resource_version(&installed.installation))
        }
    };
    json!({"webui": env!("CARGO_PKG_VERSION"), "maa_cli": "", "maa_core": core, "resource": resource, "notes": notes, "core_waiting": install::waiting(data)})
}

/// The links of 关于 and the 更新日志 of each part of 更新设置. MAA's own support channels are left out, so that problems
/// of this program do not land there.
pub fn about() -> Value {
    let base = env!("CARGO_PKG_REPOSITORY");
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "project": [
            {"key": "source", "url": base},
            {"key": "changelog", "url": format!("{base}/releases")},
            {"key": "issues", "url": format!("{base}/issues")},
        ],
        "maa": [
            {"key": "maa_site", "url": "https://maa.plus"},
            {"key": "maa_docs", "url": "https://docs.maa.plus"},
            {"key": "maa_github", "url": MAA_REPO},
        ],
        "changelog": {"maa": format!("{MAA_REPO}/releases"), "webui": format!("{base}/releases")},
    })
}
