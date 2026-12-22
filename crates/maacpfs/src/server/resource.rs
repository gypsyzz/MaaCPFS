//! What the server reads from the installed resource (maa-webui's `resource.py`): the item table. The resource folders
//! count in MaaCore's order, the installed one, the hot update, the changed tasks; of a file the last copy wins.

use std::{collections::BTreeMap, path::PathBuf};

use serde_json::Value;

use crate::prepare::Installation;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub rarity: Option<i64>,
    pub sort: Option<i64>,
    /// Ingredient id -> amount; empty without a recipe.
    pub formula: BTreeMap<String, i64>,
}

pub type ItemTable = BTreeMap<String, Item>;

/// A numeric item id (`30012`); events also have ids like `act24side_token` that the depot never counts.
pub fn is_item_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The `resource` folders of an installation, in loading order, those that exist.
pub fn dirs(installation: &Installation) -> Vec<PathBuf> {
    [&installation.core, &installation.hot, &installation.changed].iter().map(|base| base.join("resource")).filter(|folder| folder.is_dir()).collect()
}

fn last_json(files: &[PathBuf]) -> Option<Value> {
    files.iter().rev().find_map(|file| std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()))
}

/// Items with their name, rarity, sort key and recipe: names from the client type's `item_index.json`, the rest from it
/// too, else from the common one.
pub fn item_table(installation: &Installation, client_type: &str) -> ItemTable {
    let folders = dirs(installation);
    let common_files: Vec<PathBuf> = folders.iter().map(|folder| folder.join("item_index.json")).collect();
    let common = last_json(&common_files).unwrap_or(Value::Null);
    let local = if matches!(client_type, "Official" | "Bilibili" | "") {
        common.clone()
    } else {
        let files: Vec<PathBuf> = folders.iter().map(|folder| folder.join("global").join(client_type).join("resource/item_index.json")).collect();
        last_json(&files).unwrap_or(Value::Null)
    };
    let mut keys: Vec<&String> = local.as_object().into_iter().flat_map(|map| map.keys()).chain(common.as_object().into_iter().flat_map(|map| map.keys())).collect();
    keys.sort();
    keys.dedup();
    let mut table = ItemTable::new();
    for key in keys {
        if !is_item_number(key) {
            continue;
        }
        let (mine, theirs) = (&local[key.as_str()], &common[key.as_str()]);
        let name = mine["name"].as_str().filter(|name| !name.is_empty()).or_else(|| theirs["name"].as_str()).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let pick = |field: &str| mine.get(field).or_else(|| theirs.get(field)).and_then(Value::as_i64);
        let formula = if mine["formula"].is_object() { &mine["formula"] } else { &theirs["formula"] };
        let formula = formula.as_object().into_iter().flatten().filter(|(item, _)| is_item_number(item)).filter_map(|(item, amount)| amount.as_i64().filter(|amount| *amount > 0).map(|amount| (item.clone(), amount))).collect();
        table.insert(key.clone(), Item { name: name.to_owned(), rarity: pick("rarity"), sort: pick("sortId"), formula });
    }
    table
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_last_copy_and_the_client_s_names() {
        let folder = tempfile::tempdir().unwrap();
        let installation = Installation { library: folder.path().join("core"), core: folder.path().join("core"), hot: folder.path().join("hot"), changed: folder.path().join("changed") };
        let write = |path: &str, value: Value| {
            let file = folder.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, value.to_string()).unwrap();
        };
        write("core/resource/item_index.json", json!({"3303": {"name": "旧", "rarity": 3, "sortId": 1, "formula": {"3302": 3}}, "act_token": {"name": "x"}}));
        write("hot/resource/item_index.json", json!({"3303": {"name": "技巧概要·卷3", "rarity": 3, "sortId": 80001, "formula": {"3302": 3, "bad": 1, "3301": 0}}, "3302": {"name": "技巧概要·卷2", "rarity": 2}}));
        write("hot/resource/global/YoStarEN/resource/item_index.json", json!({"3303": {"name": "Skill Summary - 3"}}));
        let table = item_table(&installation, "Official");
        assert_eq!(table.len(), 2);
        assert_eq!(table["3303"], Item { name: "技巧概要·卷3".into(), rarity: Some(3), sort: Some(80001), formula: [("3302".to_owned(), 3)].into() });
        let english = item_table(&installation, "YoStarEN");
        assert_eq!(english["3303"].name, "Skill Summary - 3");
        assert_eq!(english["3303"].rarity, Some(3), "from the common table");
        assert_eq!(english["3302"].name, "技巧概要·卷2");
    }
}
