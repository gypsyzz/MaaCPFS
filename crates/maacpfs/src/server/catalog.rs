//! The catalog (maa-webui DESIGN section 6): the task schemas the page builds its forms from, the 牛杂 and 自动战斗
//! entries, the page's texts and the permanent stages. The files are maa-webui's (`crates/maacpfs/catalog/`), embedded
//! in the program. They are normalised as maa-webui's `catalog.py` does it for valid files; a test compares the result
//! with what maa-webui's own loader makes of the same files (`tests/data/catalog_expected.json`).

use std::sync::OnceLock;

use include_dir::{Dir, include_dir};
use serde_json::{Map, Value, json};

use super::store::{OWN_TASK_TYPES, TASK_TYPES};

static FILES: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/catalog");

pub struct Catalog {
    pub tasks: Map<String, Value>,
    pub order: Vec<String>,
    pub minigames: Value,
    pub i18n: Value,
    pub stages: Vec<Value>,
    pub problems: Vec<String>,
}

fn read(path: &str, problems: &mut Vec<String>) -> Option<Value> {
    let Some(file) = FILES.get_file(path) else {
        problems.push(format!("{path}: missing"));
        return None;
    };
    match serde_json::from_slice(file.contents()) {
        Ok(value) => Some(value),
        Err(error) => {
            problems.push(format!("{path}: cannot read: {error}"));
            None
        }
    }
}

fn is_i18n(value: &Value) -> bool {
    value.get("zh").is_some_and(Value::is_string) && value.get("en").is_some_and(Value::is_string)
}

impl Catalog {
    /// The embedded catalog, loaded once.
    pub fn get() -> &'static Catalog {
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        CATALOG.get_or_init(Catalog::load)
    }

    fn load() -> Catalog {
        let mut problems = Vec::new();
        let mut tasks = Map::new();
        let mut names: Vec<&str> = FILES.get_dir("tasks").map(|dir| dir.files().filter_map(|file| file.path().file_name()?.to_str()).filter(|name| name.ends_with(".json") && !name.starts_with('_')).collect()).unwrap_or_default();
        names.sort_unstable();
        for name in names {
            let kind = name.trim_end_matches(".json");
            let Some(mut schema) = read(&format!("tasks/{name}"), &mut problems) else {
                continue;
            };
            let known = TASK_TYPES.contains(&kind) || OWN_TASK_TYPES.contains(&kind);
            if schema["type"] != kind || !known || !is_i18n(&schema["label"]) || !schema["addable"].is_boolean() || !schema["defaults"].is_object() {
                problems.push(format!("tasks/{name}: not a valid task schema"));
                continue;
            }
            let weekly = schema.get("weekly_schedule") == Some(&Value::Bool(true));
            schema["weekly_schedule"] = json!(weekly);
            if schema.get("fields").is_none() {
                schema["fields"] = json!([]);
            }
            tasks.insert(kind.to_owned(), schema);
        }
        let mut order = Vec::new();
        for name in read("tasks/_order.json", &mut problems).and_then(|value| value.as_array().cloned()).unwrap_or_default() {
            match name.as_str() {
                Some(name) if tasks.contains_key(name) && !order.iter().any(|kind| kind == name) => order.push(name.to_owned()),
                _ => problems.push(format!("tasks/_order.json: {name} is not a loaded task type or is repeated")),
            }
        }
        for (name, schema) in &tasks {
            if schema["addable"] == true && !order.contains(name) {
                problems.push(format!("tasks/_order.json: addable type '{name}' is missing; appended"));
                order.push(name.clone());
            }
        }

        let mut minigames = read("minigames.json", &mut problems).unwrap_or_else(|| json!({}));
        for key in ["categories", "event_shop_presets", "entries"] {
            if !minigames[key].is_array() {
                minigames[key] = json!([]);
            }
        }
        for category in minigames["categories"].as_array_mut().into_iter().flatten() {
            if !matches!(category.get("page").and_then(Value::as_str), Some("niuza" | "battle")) {
                category["page"] = json!("niuza");
            }
        }
        for entry in minigames["entries"].as_array_mut().into_iter().flatten() {
            if entry.get("spends_currency").is_none() {
                entry["spends_currency"] = json!(false);
            }
            if entry.get("fields").is_none() {
                entry["fields"] = json!([]);
            }
        }
        let minigames = json!({"categories": minigames["categories"], "event_shop_presets": minigames["event_shop_presets"], "entries": minigames["entries"]});

        let mut i18n = Map::new();
        for lang in ["zh", "en"] {
            let strings: Map<String, Value> = read(&format!("i18n/{lang}.json"), &mut problems).and_then(|value| value.as_object().cloned()).unwrap_or_default().into_iter().filter(|(_, text)| text.is_string()).collect();
            i18n.insert(lang.to_owned(), Value::Object(strings));
        }
        let mut stages = read("stages.json", &mut problems).and_then(|value| value["permanent"].as_array().cloned()).unwrap_or_default();
        for stage in &mut stages {
            let mut days: Vec<i64> = stage["days"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            days.sort_unstable();
            stage["days"] = json!(days);
            let hidden = stage.get("hidden") == Some(&Value::Bool(true));
            stage["hidden"] = json!(hidden);
        }
        Catalog { tasks, order, minigames, i18n: Value::Object(i18n), stages, problems }
    }

    /// `GET /api/catalog` without `cli_types`, which depends on the installed MaaCore.
    pub fn to_api(&self) -> Value {
        json!({"tasks": self.tasks, "order": self.order, "minigames": self.minigames, "i18n": self.i18n, "problems": self.problems})
    }

    /// A task type's catalog defaults (`{}` for a type without a schema).
    pub fn task_defaults(&self, kind: &str) -> Value {
        self.tasks.get(kind).map(|schema| schema["defaults"].clone()).unwrap_or_else(|| json!({}))
    }

    pub fn entry(&self, value: &str) -> Option<&Value> {
        self.minigames["entries"].as_array()?.iter().find(|entry| entry["value"] == value)
    }

    /// Task type -> the entry that shares the settings of the list's first task of that type (DESIGN 7.4).
    pub fn shared_entries(&self) -> Vec<(String, String)> {
        self.minigames["entries"].as_array().into_iter().flatten().filter(|entry| entry["shared_with_list"] == true).filter_map(|entry| Some((entry["task_type"].as_str()?.to_owned(), entry["value"].as_str()?.to_owned()))).collect()
    }

    /// The page that lists a category's entries: 牛杂 unless the category names another.
    pub fn page_of(&self, category: &Value) -> &str {
        self.minigames["categories"].as_array().into_iter().flatten().find(|item| item["key"] == *category).and_then(|item| item["page"].as_str()).unwrap_or("niuza")
    }

    /// Task types whose `weekdays` decide whether a list run includes them.
    pub fn weekly_types(&self) -> Vec<&str> {
        self.tasks.iter().filter(|(_, schema)| schema["weekly_schedule"] == true).map(|(kind, _)| kind.as_str()).collect()
    }

    pub fn text(&self, lang: &str, key: &str) -> Option<&str> {
        self.i18n[lang][key].as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What maa-webui's own loader (`load_catalog(...).to_api()` and its accessors) makes of the same files.
    fn expected() -> Value {
        serde_json::from_str(include_str!("../../tests/data/catalog_expected.json")).unwrap()
    }

    /// Writes `tests/data/catalog_expected.json` anew from the catalog as it loads now, for a change to the catalog's
    /// files that is meant: `cargo test -p maacpfs --lib -- --ignored write_the_expected_catalog`, then read the diff.
    #[test]
    #[ignore = "rewrites the expected catalog"]
    fn write_the_expected_catalog() {
        use serde::Serialize;
        let catalog = Catalog::get();
        let defaults: Map<String, Value> = expected()["defaults"].as_object().unwrap().keys().map(|kind| (kind.clone(), catalog.task_defaults(kind))).collect();
        let shared: Map<String, Value> = catalog.shared_entries().into_iter().map(|(kind, entry)| (kind, json!(entry))).collect();
        let mut weekly = catalog.weekly_types();
        weekly.sort_unstable();
        let whole = json!({"api": catalog.to_api(), "defaults": defaults, "shared": shared, "weekly": weekly, "stages": catalog.stages});
        let mut text = Vec::new();
        whole.serialize(&mut serde_json::Serializer::with_formatter(&mut text, serde_json::ser::PrettyFormatter::with_indent(b" "))).unwrap();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/catalog_expected.json"), text).unwrap();
    }

    #[test]
    fn as_maa_webui_loads_it() {
        let catalog = Catalog::get();
        let expected = expected();
        assert_eq!(catalog.problems, Vec::<String>::new());
        assert_eq!(catalog.to_api(), expected["api"]);
        for (kind, defaults) in expected["defaults"].as_object().unwrap() {
            assert_eq!(&catalog.task_defaults(kind), defaults, "{kind}");
        }
        let shared: Map<String, Value> = catalog.shared_entries().into_iter().map(|(kind, entry)| (kind, json!(entry))).collect();
        assert_eq!(Value::Object(shared), expected["shared"]);
        let mut weekly = catalog.weekly_types();
        weekly.sort_unstable();
        assert_eq!(json!(weekly), expected["weekly"]);
        assert_eq!(json!(catalog.stages), expected["stages"]);
    }

    /// The user's choice of 2026-12-28, unlike MAA's GUI: PR-X-1 drops chips only and PR-X-2 chip packs only, so each
    /// shows the stock of its own tier for its two classes and nothing else (no dual chips: no stage drops them).
    #[test]
    fn a_chip_stage_shows_only_the_stock_of_what_it_drops() {
        let catalog = Catalog::get();
        let chip_stages: Vec<&Value> = catalog.stages.iter().filter(|stage| stage["value"].as_str().is_some_and(|value| value.starts_with("PR-"))).collect();
        assert_eq!(chip_stages.len(), 8);
        for stage in chip_stages {
            let value = stage["value"].as_str().unwrap();
            let tier = value.chars().last().unwrap();
            let groups = stage["drops"].as_array().unwrap();
            assert_eq!(groups.len(), 1, "{value}");
            let items: Vec<&str> = groups[0].as_array().unwrap().iter().map(|item| item.as_str().unwrap()).collect();
            assert_eq!(items.len(), 2, "{value}");
            // Chips are 32x1, chip packs 32x2, with x the class.
            assert!(items.iter().all(|item| item.len() == 4 && item.starts_with("32") && item.ends_with(tier)), "{value}: {items:?}");
            for lang in ["zh", "en"] {
                assert!(stage["tip"][lang].as_str().unwrap().starts_with(&format!("{value}: ")), "{value} {lang}");
            }
        }
    }

    #[test]
    fn the_add_user_texts_are_there() {
        let catalog = Catalog::get();
        assert!(catalog.i18n["zh"].as_object().unwrap().keys().any(|key| key.contains("add")), "the add-user strings of maa-webui's add-user branch");
    }
}
