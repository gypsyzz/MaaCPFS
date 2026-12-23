//! The plan files 基建换班 can use (自定义基建配置): MaaCore's own (`resource/custom_infrast/`, 内置配置 in MAA's GUI) and
//! those the user has given this profile (`files/infrast/`), chosen from a list instead of typed as a path.

use std::path::Path;

use serde_json::{Value, json};

use super::{
    error::{ApiError, ApiResult},
    facts::{parse_plans, read_plans},
    render::BUILTIN_PLAN,
};
use crate::prepare::Installation;

/// More than any plan file: MaaCore's own have about 20 KiB.
pub const FILE_LIMIT: usize = 1024 * 1024;
const NAME_LIMIT: usize = 80;

fn json_files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| entry.path().is_file()).filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| name.to_ascii_lowercase().ends_with(".json")).collect();
    names.sort();
    names
}

/// `243_layout_3_times_a_day.json` as MAA's GUI names it: 243 一天 3 换; another name as it is.
fn label(name: &str) -> Value {
    let stem = name.strip_suffix(".json").unwrap_or(name);
    let named = stem.split_once("_layout_").and_then(|(layout, rest)| {
        let (orundum, rest) = rest.strip_prefix("for_Orundum_").map_or((false, rest), |rest| (true, rest));
        let times = rest.strip_suffix("_times_a_day").filter(|times| times.parse::<u8>().is_ok())?;
        Some((layout, orundum, times))
    });
    match named {
        Some((layout, orundum, times)) => json!({
            "zh": format!("{layout} 一天 {times} 换{}", if orundum { "（搓玉）" } else { "" }),
            "en": format!("{layout}, {times} shifts a day{}", if orundum { " (Orundum)" } else { "" }),
        }),
        None => json!({"zh": stem, "en": stem}),
    }
}

/// The names of a file's plans, in their order; empty for a plan without one.
fn names(plans: &[Value]) -> Vec<String> {
    plans.iter().map(|plan| plan["name"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

fn entry(value: String, label: Value, builtin: bool, path: &Path) -> Value {
    match read_plans(path) {
        Ok(plans) => json!({"value": value, "label": label, "builtin": builtin, "plans": names(&plans)}),
        Err(reason) => json!({"value": value, "label": label, "builtin": builtin, "plans": [], "error": reason}),
    }
}

/// `GET /api/options/infrast_plans`: MaaCore's own files, then the profile's, each with the names of its plans.
pub fn list(files: &Path, installation: Option<&Installation>) -> Value {
    let mut options: Vec<Value> = Vec::new();
    if let Some(folder) = installation.map(Installation::plans_folder) {
        options.extend(json_files(&folder).into_iter().map(|name| entry(format!("{BUILTIN_PLAN}{name}"), label(&name), true, &folder.join(&name))));
    }
    let own = files.join("infrast");
    options.extend(json_files(&own).into_iter().map(|name| entry(name.clone(), json!({"zh": name, "en": name}), false, &own.join(&name))));
    json!({"options": options})
}

/// `POST /api/infrast/files` `{"name", "text"}`: a plan file for this profile; one of the same name is replaced.
pub fn save(files: &Path, name: &str, text: &str) -> ApiResult<Value> {
    // A browser gives the name alone, an older one the whole path.
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let usable = !name.starts_with('.') && name.chars().count() <= NAME_LIMIT && name.to_ascii_lowercase().ends_with(".json") && !name.chars().any(|c| c.is_control() || r#":*?"<>|"#.contains(c));
    if !usable {
        return Err(ApiError::invalid(format!("the file needs a name of at most {NAME_LIMIT} characters that ends in .json"), "name"));
    }
    if text.len() > FILE_LIMIT {
        return Err(ApiError::invalid("the file is too large for a base plan", "text"));
    }
    let plans = parse_plans(text).map_err(|reason| ApiError::invalid(format!("not a base plan: {reason}"), "text").code("not_a_plan"))?;
    let folder = files.join("infrast");
    let path = folder.join(name);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string()).and_then(|()| super::doc::write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())).map_err(|error| ApiError::new(500, format!("cannot write {}: {error}", path.display())))?;
    Ok(json!({"value": name, "plans": names(&plans)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_to_choose_from() {
        let folder = tempfile::tempdir().unwrap();
        let (core, files) = (folder.path().join("core"), folder.path().join("files"));
        std::fs::create_dir_all(core.join("resource/custom_infrast/old")).unwrap();
        for (name, text) in [("243_layout_3_times_a_day.json", r#"{"plans": [{"name": "早班"}, {}]}"#), ("333_layout_for_Orundum_3_times_a_day.json", "{}")] {
            std::fs::write(core.join("resource/custom_infrast").join(name), text).unwrap();
        }
        let installation = Installation { core, library: folder.path().into(), hot: folder.path().join("hot"), changed: folder.path().join("changed") };
        assert_eq!(save(&files, r"C:\plans\我的排班.json", "\u{feff}{\"plans\": [{\"name\": \"甲\"}] /* own */}").unwrap(), json!({"value": "我的排班.json", "plans": ["甲"]}));
        for (name, text) in [("a.txt", "{}"), ("..json", "{\"plans\": []}"), ("a.json", "{}"), ("a.json", "[")] {
            assert_eq!(save(&files, name, text).unwrap_err().status, 400, "{name} {text}");
        }
        let listed = list(&files, Some(&installation));
        let options = listed["options"].as_array().unwrap();
        assert_eq!(options.iter().map(|option| option["value"].as_str().unwrap()).collect::<Vec<_>>(), ["builtin:243_layout_3_times_a_day.json", "builtin:333_layout_for_Orundum_3_times_a_day.json", "我的排班.json"]);
        assert_eq!((options[0]["label"]["zh"].clone(), options[0]["plans"].clone(), options[1]["label"]["zh"].clone()), (json!("243 一天 3 换"), json!(["早班", ""]), json!("333 一天 3 换（搓玉）")));
        assert!(options[1]["error"].is_string() && options[2]["builtin"] == false);
        assert_eq!(list(&files, None)["options"].as_array().unwrap().len(), 1, "without MaaCore: the profile's own");
    }
}
