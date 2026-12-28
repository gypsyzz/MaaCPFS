//! 识别 of 牛杂 (小工具 in MAA's GUI): 公招识别, 干员识别 and 仓库识别, each a run of its own with its result on the page. 干员识别 and
//! 仓库识别 keep their result (`operbox.json`, `depot.json`), whether they ran here or as tasks of the list.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{
    doc,
    error::{ApiError, ApiResult},
    facts::Depot,
    options,
};
use crate::{lines::obtainable, prepare::Installation, protocol::Task};

pub const TOOLS: [&str; 3] = ["recruit", "operbox", "depot"];
const OPERBOX_VERSION: i64 = 1;
const SUB_TASK_EXTRA_INFO: i32 = 20003;

fn now_iso() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// The run of a tool: its task, with the settings of 公招识别 (`recruit_calc`) as MAA's GUI sends them.
pub fn task(tool: &str, config: &Value) -> ApiResult<Task> {
    let (kind, params) = match tool {
        "operbox" => ("OperBox", json!({})),
        "depot" => ("Depot", json!({})),
        "recruit" => {
            let settings = &config["recruit_calc"];
            (
                "Recruit",
                json!({
                    "refresh": false, "force_refresh": false, "select": settings["select"],
                    // -1: only recognise; nothing is confirmed.
                    "confirm": [-1], "times": 0, "expedite": false, "set_time": settings["set_time"],
                    "recruitment_time": {"3": settings["time_3"], "4": settings["time_4"], "5": 540, "6": 540},
                    "report_to_penguin": false, "report_to_yituliu": false,
                }),
            )
        }
        _ => return Err(ApiError::invalid(format!("value must be one of {}", TOOLS.join(", ")), "value")),
    };
    Ok(Task { id: tool.to_owned(), kind: kind.to_owned(), name: String::new(), params: params.as_object().cloned().unwrap_or_default() })
}

/// The operators of the last finished 干员识别: those owned with their state, and the names of all others.
pub struct OperBox {
    path: PathBuf,
    doc: Value,
}

impl OperBox {
    pub fn load(path: PathBuf) -> (Self, Option<String>) {
        let (mut doc, warning) = match doc::read_json(&path) {
            Ok(stored) if stored["version"] == OPERBOX_VERSION && stored["own"].is_array() && stored["missing"].is_array() => (stored, None),
            Ok(_) => (Value::Null, Some("operbox.json is not valid; no operators until the next 干员识别".to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Value::Null, None),
            Err(error) => (Value::Null, Some(format!("operbox.json cannot be read ({error}); no operators until the next 干员识别"))),
        };
        // Up to 0.1.11 they were kept as not owned.
        if let Some(missing) = doc.get_mut("missing").and_then(Value::as_array_mut) {
            missing.retain(obtainable);
        }
        (Self { path, doc }, warning)
    }

    /// A callback: whether a finished scan was taken, and a warning when it was not, or could not be written. An empty
    /// result is a failed scan, after which the operators stay; so they do after one that found fewer than are on record.
    pub fn message(&mut self, code: i32, details: &Value) -> (bool, Option<String>) {
        let found = &details["details"];
        if code != SUB_TASK_EXTRA_INFO || details["what"] != "OperBoxInfo" || found["done"] != true {
            return (false, None);
        }
        let keep = |operator: &Value, keys: &[&str]| -> Value { Value::Object(keys.iter().filter_map(|key| operator.get(*key).map(|value| ((*key).to_owned(), value.clone()))).collect::<Map<_, _>>()) };
        let all = || found["all_opers"].as_array().into_iter().flatten();
        let own: Vec<Value> = found["own_opers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|operator| {
                let mut kept = keep(operator, &["id", "name", "rarity", "elite", "level", "potential"]);
                // Only the list of all operators has the English name.
                if let Some(name) = all().find(|other| other["id"] == operator["id"]).and_then(|other| other.get("name_en")) {
                    kept["name_en"] = name.clone();
                }
                kept
            })
            .collect();
        if own.is_empty() {
            return (false, None);
        }
        // The game takes no operator away, so a later scan finds as many or more. One with fewer has missed some (a scan
        // right after another begins at the end of the game's list), and the record stays (the user's choice, 2026-12-28).
        let before = self.doc["own"].as_array().map_or(0, Vec::len);
        if own.len() < before {
            return (false, Some(format!("干员识别 found {} operators, fewer than the {before} on record, so it has missed some; the record stays as it is", own.len())));
        }
        // An operator with a second form has two entries of one name, and the scan names only the present one.
        let owned = |operator: &Value| own.iter().any(|mine| mine["id"] == operator["id"] || mine["name"] == operator["name"]);
        let missing: Vec<Value> = all().filter(|operator| obtainable(operator) && !owned(operator)).map(|operator| keep(operator, &["id", "name", "name_en", "rarity"])).collect();
        self.doc = json!({"version": OPERBOX_VERSION, "scanned_at": now_iso(), "own": own, "missing": missing});
        (true, doc::write_json(&self.path, &self.doc).err().map(|error| format!("cannot write operbox.json: {error}")))
    }
}

/// What 公招识别 has found, kept until the server ends: MaaCore's combinations as they are.
pub fn recruit_message(result: &mut Value, code: i32, details: &Value) -> bool {
    if code != SUB_TASK_EXTRA_INFO || details["taskchain"] != "Recruit" {
        return false;
    }
    match details["what"].as_str() {
        Some("RecruitTagsDetected") => *result = json!({"at": now_iso(), "tags": details["details"]["tags"], "result": []}),
        Some("RecruitResult") if result.is_object() => result["result"] = details["details"]["result"].clone(),
        _ => return false,
    }
    true
}

/// `GET /api/toolbox`: the three results; null for one that has none yet. Items come in the order of the game's depot.
pub fn answer(recruit: &Value, operbox: &OperBox, depot: &Depot, installation: Option<&Installation>, client_type: &str) -> Value {
    let table = installation.map(|installation| super::resource::item_table(installation, client_type)).unwrap_or_default();
    let names = installation.map(options::item_names).unwrap_or_default();
    let mut items: Vec<(&String, &i64)> = depot.items.iter().collect();
    items.sort_by_key(|(id, _)| (table.get(*id).and_then(|item| item.sort).unwrap_or(i64::MAX), *id));
    let items: Vec<Value> = items.into_iter().map(|(id, count)| json!({"id": id, "name": names.get(id).cloned().unwrap_or_default(), "count": count, "rarity": table.get(id).and_then(|item| item.rarity)})).collect();
    json!({
        "recruit": recruit,
        "operbox": operbox.doc,
        "depot": if items.is_empty() { Value::Null } else { json!({"scanned_at": depot.synced_at, "items": items}) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_operators_of_a_finished_scan() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("operbox.json");
        let (mut box_, warning) = OperBox::load(path.clone());
        assert!(warning.is_none() && box_.doc.is_null());
        let scan = |done: bool, own: Value| {
            json!({"taskchain": "OperBox", "what": "OperBoxInfo", "details": {"done": done, "own_opers": own, "all_opers": [
            {"id": "char_1", "name": "阿米娅", "name_en": "Amiya", "rarity": 5, "own": true}, {"id": "char_1001", "name": "阿米娅", "rarity": 5, "own": true}, {"id": "char_2", "name": "煌", "rarity": 6, "own": false}, {"id": "char_609_acguad", "name": "Sharp", "rarity": 6, "own": false}]}})
        };
        let own = json!([{"id": "char_1", "name": "阿米娅", "own": true, "rarity": 5, "elite": 2, "level": 60, "potential": 6}]);
        assert!(!box_.message(20003, &scan(false, own.clone())).0, "not finished");
        assert_eq!(box_.message(20003, &scan(true, own)), (true, None));
        assert!(!box_.message(20003, &scan(true, json!([]))).0, "an empty scan keeps the operators");
        // The game takes no operator away: a finished scan with fewer than the record has missed some, and the record
        // stays. With as many, or more, it is the new record.
        let amiya = json!({"id": "char_1", "name": "阿米娅", "own": true, "rarity": 5, "elite": 2, "level": 60, "potential": 6});
        let blaze = |level: i64| json!({"id": "char_2", "name": "煌", "own": true, "rarity": 6, "elite": 2, "level": level, "potential": 1});
        assert_eq!(box_.message(20003, &scan(true, json!([amiya, blaze(30)]))), (true, None), "more than before");
        let at = box_.doc["scanned_at"].clone();
        let (taken, warning) = box_.message(20003, &scan(true, json!([blaze(90)])));
        assert!(!taken);
        assert_eq!(warning.unwrap(), "干员识别 found 1 operators, fewer than the 2 on record, so it has missed some; the record stays as it is");
        assert_eq!((box_.doc["own"].as_array().unwrap().len(), box_.doc["own"][1]["level"].clone(), box_.doc["scanned_at"].clone()), (2, json!(30), at));
        assert_eq!(doc::read_json(&path).unwrap()["own"].as_array().unwrap().len(), 2, "the file too");
        assert_eq!(box_.message(20003, &scan(true, json!([amiya, blaze(90)]))), (true, None), "as many as before");
        assert_eq!(box_.doc["own"][1]["level"], 90);
        // Back to the one operator the rest of this test reads.
        let _ = std::fs::remove_file(&path);
        let (mut box_, _) = OperBox::load(path.clone());
        assert_eq!(box_.message(20003, &scan(true, json!([amiya]))), (true, None));
        let (again, warning) = OperBox::load(path.clone());
        assert!(warning.is_none());
        assert_eq!((again.doc["own"].clone(), again.doc["missing"].clone()), (json!([{"id": "char_1", "name": "阿米娅", "name_en": "Amiya", "rarity": 5, "elite": 2, "level": 60, "potential": 6}]), json!([{"id": "char_2", "name": "煌", "rarity": 6}])));
        std::fs::write(&path, r#"{"version": 1, "own": [], "missing": [{"id": "char_504_rguard", "name": "预备干员-近战"}, {"id": "char_503_rang", "name": "巡林者"}]}"#).unwrap();
        assert_eq!(OperBox::load(path.clone()).0.doc["missing"], json!([{"id": "char_503_rang", "name": "巡林者"}]), "a file of an older version");
        std::fs::write(path, "{}").unwrap();
        assert!(OperBox::load(folder.path().join("operbox.json")).1.is_some());
    }

    #[test]
    fn what_the_recruitment_tool_finds() {
        let mut result = Value::Null;
        let info = |what: &str, details: Value| json!({"taskchain": "Recruit", "what": what, "details": details});
        assert!(recruit_message(&mut result, 20003, &info("RecruitTagsDetected", json!({"tags": ["新手", "近战位"]}))));
        let combinations = json!([{"level": 4, "tags": ["新手"], "opers": [{"id": "char_3", "name": "夜刀", "level": 2}]}]);
        assert!(recruit_message(&mut result, 20003, &info("RecruitResult", json!({"level": 4, "result": combinations}))));
        assert_eq!((result["tags"].clone(), result["result"].clone()), (json!(["新手", "近战位"]), combinations));
        assert!(!recruit_message(&mut result, 20003, &info("RecruitSpecialTag", json!({}))));
        let task = task("recruit", &json!({"recruit_calc": {"select": [4, 5], "set_time": true, "time_3": 540, "time_4": 460, "show_potential": true}})).unwrap();
        assert_eq!((task.kind.as_str(), task.params["confirm"].clone(), task.params["times"].clone(), task.params["recruitment_time"]["4"].clone()), ("Recruit", json!([-1]), json!(0), json!(460)));
    }
}
