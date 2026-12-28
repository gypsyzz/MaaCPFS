//! 库存合成 (maa-webui DESIGN 7.2, its `stock.py`): the ticked boxes of a list task with their targets, turned into
//! what our patched MaaCore takes (SPEC 9.2): one Custom task of the crafting entry with `params.maacpfs.stock`, the
//! wanted items in crafting order and every item their recipes reach, with its kind and recipe. The depot scan, the plan
//! and the crafting itself run inside MaaCore.

use serde_json::{Map, Value, json};

use super::resource::ItemTable;
use crate::protocol::Task;

pub const TASK_TYPE: &str = "StockCraft";
pub const LABEL: &str = "库存合成";
pub const ENTRY: &str = "MiniGame@MaterialSynthesis@Begin";
pub const TARGET_RANGE: (i64, i64) = (1, 9999);
/// 仅在有对应加成干员时加工: the task's key and the key of `params.maacpfs.stock`. On unless it is stored as off, for the
/// tasks from before it too (the user's choice, 2026-12-28).
pub const BONUS_ONLY: &str = "bonus_only";

/// The boxes in crafting order: key, its target's key, label, the target's default (the form's). Gold first, since gold
/// uses up purple; 卷3 before 卷2 for the same reason; the dual chips last, in a factory, after the workshop.
const GROUPS: [(&str, &str, &str, i64); 5] = [("gold", "gold_target", "全部金色", 10), ("purple", "purple_target", "全部紫色", 10), ("skill3", "skill3_target", "技巧概要·卷3", 10), ("skill2", "skill2_target", "技巧概要·卷2", 10), ("dual_chip", "dual_chip_target", "双芯片", 4)];
const SKILL_ITEMS: [(&str, &str); 2] = [("skill3", "3303"), ("skill2", "3302")];
/// The eight dual chips in the order of the factory's list: each from two of its class's 芯片组 and one 芯片助剂 (32001).
const DUAL_CHIPS: [&str; 8] = ["3213", "3223", "3233", "3243", "3253", "3263", "3273", "3283"];

pub fn task_name(task: &Value) -> String {
    match task["name"].as_str() {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => LABEL.to_owned(),
    }
}

/// The ticked boxes with their targets, in crafting order, and a note for every box that cannot be used. Strict: a box
/// counts only when it is `true`; a ticked box needs a whole number target from 1 to 9999. A target not stored at all
/// is the form's default.
pub fn selection(params: &Value) -> (Vec<(&'static str, i64)>, Vec<String>) {
    let (mut groups, mut notes) = (Vec::new(), Vec::new());
    let (low, high) = TARGET_RANGE;
    for (key, target_key, label, default) in GROUPS {
        match params.get(key) {
            None | Some(Value::Bool(false)) => continue,
            Some(Value::Bool(true)) => {}
            Some(_) => {
                notes.push(format!("{label}: {key} is not true or false; left out"));
                continue;
            }
        }
        let target = match params.get(target_key) {
            None => Some(default),
            Some(value) => super::doc::whole(value),
        };
        match target {
            Some(target) if (low..=high).contains(&target) => groups.push((key, target)),
            _ => notes.push(format!("{label}: the target ({target_key}) is not a whole number from {low} to {high}; left out")),
        }
    }
    (groups, notes)
}

/// 仅在有对应加成干员时加工, and a note when what is stored is neither true nor false (taken as on then).
pub fn bonus_only(params: &Value) -> (bool, Option<String>) {
    match params.get(BONUS_ONLY) {
        None | Some(Value::Bool(true)) => (true, None),
        Some(Value::Bool(false)) => (false, None),
        Some(_) => (true, Some(format!("{BONUS_ONLY} is not true or false; taken as on"))),
    }
}

/// Whether a task for MaaCore is a 库存合成 that asks for the byproduct bonus.
pub fn asks_bonus(task: &Task) -> bool {
    task.params.get("maacpfs").is_some_and(|ours| ours["stock"][BONUS_ONLY] == true)
}

/// Why a single run of the task cannot start (message, field), or None.
pub fn selection_error(params: &Value) -> Option<(String, String)> {
    let (groups, notes) = selection(params);
    if !groups.is_empty() {
        return None;
    }
    if let Some(first) = notes.into_iter().next() {
        let field = GROUPS.iter().find(|(key, ..)| params.get(*key) == Some(&Value::Bool(true))).map(|(_, target_key, ..)| format!("params.{target_key}")).unwrap_or_else(|| "params.gold".into());
        return Some((first, field));
    }
    Some(("no box is ticked: tick 全部金色, 全部紫色, a 技巧概要 box or 双芯片".into(), "params.gold".into()))
}

fn is_elite(item: &str) -> bool {
    item.len() == 5 && (item.starts_with("30") || item.starts_with("31")) && item.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn kind_of(id: &str, table: &ItemTable) -> &'static str {
    let Some(item) = table.get(id) else {
        return "other";
    };
    if SKILL_ITEMS.iter().any(|(_, skill)| *skill == id) {
        return "skill";
    }
    if DUAL_CHIPS.contains(&id) && !item.formula.is_empty() {
        return "dualchip";
    }
    if is_elite(id) && !item.formula.is_empty() {
        match item.rarity {
            Some(4) => return "gold",
            Some(3) => return "purple",
            _ => {}
        }
    }
    "other"
}

/// A box's items in the order of the game's list (descending ids).
fn group_items(group: &str, table: &ItemTable) -> Vec<String> {
    if let Some((_, item)) = SKILL_ITEMS.iter().find(|(key, _)| *key == group) {
        return table.get(*item).filter(|row| !row.formula.is_empty()).map(|_| vec![(*item).to_owned()]).unwrap_or_default();
    }
    if group == "dual_chip" {
        return DUAL_CHIPS.iter().filter(|item| table.get(**item).is_some_and(|row| !row.formula.is_empty())).map(|item| (*item).to_owned()).collect();
    }
    let rarity = if group == "gold" { 4 } else { 3 };
    let mut items: Vec<String> = table.iter().filter(|(id, row)| is_elite(id) && !row.formula.is_empty() && row.rarity == Some(rarity)).map(|(id, _)| id.clone()).collect();
    items.sort_by_key(|id| std::cmp::Reverse(id.parse::<u64>().unwrap_or(0)));
    items
}

/// Items to craft with their targets, in crafting order, each once: every product comes before what it consumes.
pub fn wants(groups: &[(&str, i64)], table: &ItemTable) -> Vec<(String, i64)> {
    let mut ordered: Vec<&(&str, i64)> = groups.iter().collect();
    ordered.sort_by_key(|(group, _)| GROUPS.iter().position(|(key, ..)| key == group));
    let mut result: Vec<(String, i64)> = Vec::new();
    for (group, target) in ordered {
        for item in group_items(group, table) {
            if !result.iter().any(|(seen, _)| *seen == item) {
                result.push((item, *target));
            }
        }
    }
    result
}

/// The items and every item their recipes reach, each once, the items first.
pub fn reachable(items: &[String], table: &ItemTable) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut queue: std::collections::VecDeque<String> = items.iter().cloned().collect();
    while let Some(item) = queue.pop_front() {
        if order.contains(&item) || !table.contains_key(&item) {
            continue;
        }
        queue.extend(table[&item].formula.keys().cloned());
        order.push(item);
    }
    order
}

/// `params.maacpfs.stock` for these wants: the items with their kinds and recipes (only ingredients the table knows),
/// then the wants.
pub fn stock_params(planned: &[(String, i64)], table: &ItemTable) -> Value {
    let ids: Vec<String> = planned.iter().map(|(item, _)| item.clone()).collect();
    let mut items = Map::new();
    for item in reachable(&ids, table) {
        let mut entry = json!({"kind": kind_of(&item, table)});
        let recipe: Map<String, Value> = table[&item].formula.iter().filter(|(ingredient, _)| table.contains_key(*ingredient)).map(|(ingredient, amount)| (ingredient.clone(), json!(amount))).collect();
        if !recipe.is_empty() {
            entry["recipe"] = Value::Object(recipe);
        }
        items.insert(item, entry);
    }
    let wants: Vec<Value> = planned.iter().filter(|(item, _)| table.contains_key(item)).map(|(item, target)| json!({"id": item, "target": target})).collect();
    json!({"items": items, "wants": wants})
}

/// The task MaaCore gets for a 库存合成 task of the list; None (with a note) when the table gives it nothing to craft.
pub fn render(task: &Value, table: &ItemTable, notes: &mut Vec<String>) -> Option<Task> {
    let name = task_name(task);
    let (groups, problems) = selection(&task["params"]);
    notes.extend(problems.into_iter().map(|problem| format!("{LABEL} ({name}): {problem}")));
    if groups.is_empty() {
        notes.push(format!("{LABEL} ({name}): no box with a usable target is ticked; left out of this run"));
        return None;
    }
    let planned = wants(&groups, table);
    if planned.is_empty() {
        notes.push(format!("{LABEL} ({name}): the resource names none of the ticked items; left out of this run"));
        return None;
    }
    let (bonus, problem) = bonus_only(&task["params"]);
    notes.extend(problem.map(|problem| format!("{LABEL} ({name}): {problem}")));
    let mut stock = stock_params(&planned, table);
    stock[BONUS_ONLY] = json!(bonus);
    let mut params = Map::new();
    params.insert("task_names".into(), json!([ENTRY]));
    params.insert("maacpfs".into(), json!({"stock": stock}));
    Some(Task { id: task["id"].as_str().unwrap_or_default().to_owned(), kind: "Custom".into(), name, params })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::server::resource::Item;

    fn item(name: &str, rarity: i64, formula: &[(&str, i64)]) -> Item {
        Item { name: name.into(), rarity: Some(rarity), sort: None, formula: formula.iter().map(|(id, amount)| ((*id).to_owned(), *amount)).collect() }
    }

    fn table() -> ItemTable {
        let mut table = BTreeMap::new();
        table.insert("30165".into(), item("重相位对映体", 4, &[("31074", 1), ("31084", 1), ("31094", 2)]));
        table.insert("30155".into(), item("烧结核凝晶", 4, &[("31044", 2), ("31054", 1), ("31064", 1)]));
        table.insert("31094".into(), item("环烃预制体", 3, &[("30023", 1), ("31083", 1), ("31093", 1)]));
        table.insert("31074".into(), item("固化纤维板", 3, &[("30013", 1)]));
        table.insert("30013".into(), item("固源岩", 2, &[("30012", 5)]));
        table.insert("30012".into(), item("固源岩", 1, &[]));
        table.insert("3303".into(), item("技巧概要·卷3", 3, &[("3302", 3)]));
        table.insert("3302".into(), item("技巧概要·卷2", 2, &[("3301", 3)]));
        table.insert("3301".into(), item("技巧概要·卷1", 1, &[]));
        table.insert("3263".into(), item("医疗双芯片", 4, &[("3262", 2), ("32001", 1)]));
        table.insert("3262".into(), item("医疗芯片组", 3, &[]));
        table.insert("32001".into(), item("芯片助剂", 4, &[]));
        table
    }

    #[test]
    fn boxes_and_targets_strictly() {
        let (groups, notes) = selection(&json!({"gold": true, "purple": false, "skill3": true, "skill3_target": 0, "skill2": "yes", "dual_chip": true}));
        assert_eq!(groups, [("gold", 10), ("dual_chip", 4)]);
        assert_eq!(notes, ["技巧概要·卷3: the target (skill3_target) is not a whole number from 1 to 9999; left out", "技巧概要·卷2: skill2 is not true or false; left out"]);
        assert_eq!(selection_error(&json!({})).unwrap().1, "params.gold");
        assert_eq!(selection_error(&json!({"skill3": true, "skill3_target": 1.5})).unwrap().1, "params.skill3_target");
        assert!(selection_error(&json!({"skill2": true})).is_none());
    }

    #[test]
    fn wants_in_crafting_order_and_the_items_they_reach() {
        let table = table();
        let planned = wants(&[("skill2", 5), ("gold", 20), ("skill3", 3), ("dual_chip", 2)], &table);
        assert_eq!(planned, [("30165".to_owned(), 20), ("30155".into(), 20), ("3303".into(), 3), ("3302".into(), 5), ("3263".into(), 2)]);
        let params = stock_params(&planned, &table);
        assert_eq!(params["items"]["30165"], json!({"kind": "gold", "recipe": {"31074": 1, "31094": 2}}), "only ingredients the table knows");
        assert_eq!(params["items"]["31074"], json!({"kind": "purple", "recipe": {"30013": 1}}));
        assert_eq!(params["items"]["30012"], json!({"kind": "other"}));
        assert_eq!(params["items"]["3263"], json!({"kind": "dualchip", "recipe": {"32001": 1, "3262": 2}}));
        assert_eq!(params["wants"][2], json!({"id": "3303", "target": 3}));
        assert!(!params["items"].as_object().unwrap().contains_key("31084"));
    }

    #[test]
    fn a_list_task_becomes_one_crafting_task() {
        let table = table();
        let mut notes = Vec::new();
        let task = render(&json!({"id": "k1", "type": "StockCraft", "name": "", "params": {"skill3": true, "skill3_target": 7}}), &table, &mut notes).unwrap();
        assert_eq!((task.id.as_str(), task.kind.as_str(), task.name.as_str()), ("k1", "Custom", "库存合成"));
        assert_eq!(task.params["task_names"], json!([ENTRY]));
        assert_eq!(task.params["maacpfs"]["stock"]["wants"], json!([{"id": "3303", "target": 7}]));
        assert_eq!(task.params["maacpfs"]["stock"]["items"].as_object().unwrap().len(), 3);
        assert!(render(&json!({"id": "k2", "type": "StockCraft", "name": "空", "params": {}}), &table, &mut notes).is_none());
        assert_eq!(notes, ["库存合成 (空): no box with a usable target is ticked; left out of this run"]);
    }

    #[test]
    fn the_byproduct_bonus_is_asked_for_unless_it_is_switched_off() {
        let table = table();
        let stock = |params: Value, notes: &mut Vec<String>| render(&json!({"id": "k1", "type": "StockCraft", "name": "", "params": params}), &table, notes).unwrap();
        let mut notes = Vec::new();
        // A task from before the box was there has no key: on, as a new one.
        let before = stock(json!({"skill3": true}), &mut notes);
        assert_eq!(before.params["maacpfs"]["stock"][BONUS_ONLY], true);
        assert!(asks_bonus(&before));
        let on = stock(json!({"skill3": true, "bonus_only": true}), &mut notes);
        assert!(asks_bonus(&on));
        let off = stock(json!({"skill3": true, "bonus_only": false}), &mut notes);
        assert_eq!(off.params["maacpfs"]["stock"][BONUS_ONLY], false);
        assert!(!asks_bonus(&off));
        assert_eq!(notes, Vec::<String>::new());
        assert!(asks_bonus(&stock(json!({"skill3": true, "bonus_only": "no"}), &mut notes)));
        assert_eq!(notes, ["库存合成 (库存合成): bonus_only is not true or false; taken as on"]);
        let other = Task { id: "c".into(), kind: "Custom".into(), name: String::new(), params: json!({"task_names": ["X"]}).as_object().unwrap().clone() };
        assert!(!asks_bonus(&other));
    }
}
