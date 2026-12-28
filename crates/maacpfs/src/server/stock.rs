//! 库存合成 (maa-webui DESIGN 7.2, its `stock.py`): the ticked boxes of a list task with their targets, turned into
//! what our patched MaaCore takes (SPEC 9.2): one Custom task of the crafting entry with `params.maacpfs.stock`, the
//! wanted items in crafting order and every item their recipes reach, with its kind and recipe. The depot scan, the plan
//! and the crafting itself run inside MaaCore.
//!
//! 自定义材料 is MaaCPFS's own: a box with a line of entries `item@number`, separated by `;`: an item's name or number,
//! an `@`, its target. These are crafted last, in the order typed.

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
/// 自定义材料: the box and its line; the label. The line is split at `;` (also the full-width one, and a line break).
pub const CUSTOM: &str = "custom";
pub const CUSTOM_ITEMS: &str = "custom_items";
const CUSTOM_LABEL: &str = "自定义材料";
const SEPARATORS: [char; 3] = [';', '；', '\n'];
/// Between an item and its target (`D32钢@20`): a mark that no item name holds on any server, where a dash stands in
/// several (`RMA70-24`, the English `Skill Summary - 3`). Not `#`, which the game writes in a player's name
/// (`name#number`). The user's choice, 2026-12-28.
const MARKS: [char; 2] = ['@', '＠'];
/// Entries read from the line; more are left out with a note (every item the workshop and the factory make is fewer).
const CUSTOM_MAX: usize = 64;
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

/// The entries of 自定义材料 as typed, None when its box is not ticked or its line holds none; and what cannot be used,
/// each with the field it is about. Strict like the other boxes. What an entry names is known only with the item
/// table (`custom_wants`).
fn custom_read(params: &Value) -> (Option<Vec<String>>, Vec<(String, &'static str)>) {
    let mut problems = Vec::new();
    match params.get(CUSTOM) {
        None | Some(Value::Bool(false)) => return (None, problems),
        Some(Value::Bool(true)) => {}
        Some(_) => {
            problems.push((format!("{CUSTOM_LABEL}: {CUSTOM} is not true or false; left out"), CUSTOM));
            return (None, problems);
        }
    }
    let text = match params.get(CUSTOM_ITEMS) {
        None => "",
        Some(Value::String(text)) => text.as_str(),
        Some(_) => {
            problems.push((format!("{CUSTOM_LABEL}: {CUSTOM_ITEMS} is not text; left out"), CUSTOM_ITEMS));
            return (None, problems);
        }
    };
    let mut entries: Vec<String> = text.split(SEPARATORS).map(str::trim).filter(|entry| !entry.is_empty()).map(str::to_owned).collect();
    if entries.is_empty() {
        problems.push((format!("{CUSTOM_LABEL}: no item is typed; left out"), CUSTOM_ITEMS));
        return (None, problems);
    }
    if entries.len() > CUSTOM_MAX {
        problems.push((format!("{CUSTOM_LABEL}: more than {CUSTOM_MAX} entries; those after the first {CUSTOM_MAX} are left out"), CUSTOM_ITEMS));
        entries.truncate(CUSTOM_MAX);
    }
    (Some(entries), problems)
}

/// 自定义材料 of a task: the entries typed, and a note for what cannot be used.
pub fn custom(params: &Value) -> (Option<Vec<String>>, Vec<String>) {
    let (read, problems) = custom_read(params);
    (read, problems.into_iter().map(|(problem, _)| problem).collect())
}

/// A name as it is compared: without blanks and middle dots, in lower case, the full-width dash as the plain one. So
/// `D32 钢` and `技巧概要卷3` are found.
fn plain(name: &str) -> String {
    name.chars().filter(|character| !character.is_whitespace() && !['·', '・', '•', '‧'].contains(character)).map(|character| if character == '－' { '-' } else { character }).flat_map(char::to_lowercase).collect()
}

/// The item a text names: by its number, else by its name in the client's language; of two with that name the one
/// that can be crafted.
fn named<'a>(name: &str, table: &'a ItemTable) -> Option<&'a String> {
    if let Some((id, _)) = table.get_key_value(name.trim()) {
        return Some(id);
    }
    let wanted = plain(name);
    let mut found = table.iter().filter(|(_, item)| plain(&item.name) == wanted).map(|(id, _)| id);
    let first = found.next()?;
    if kind_of(first, table) != "other" {
        return Some(first);
    }
    Some(found.find(|id| kind_of(id, table) != "other").unwrap_or(first))
}

/// The typed entries as wants, in the order typed, each item once: only items the workshop or the factory makes. An
/// entry is `item@number`. An entry that is an item's name alone is that item without a target, and says so.
pub fn custom_wants(typed: &[String], table: &ItemTable, notes: &mut Vec<String>) -> Vec<(String, i64)> {
    let (low, high) = TARGET_RANGE;
    let mut result: Vec<(String, i64)> = Vec::new();
    for entry in typed {
        if let Some(id) = named(entry, table) {
            let name = &table[id].name;
            notes.push(format!("{CUSTOM_LABEL}: {name} [{id}] has no target after it (as in {name}@10); left out"));
            continue;
        }
        let split = entry.rsplit_once(MARKS).and_then(|(item, target)| Some((item.trim(), target.trim().parse::<i64>().ok().filter(|target| (low..=high).contains(target))?))).filter(|(item, _)| !item.is_empty());
        let Some((item, target)) = split else {
            notes.push(format!("{CUSTOM_LABEL}: \"{entry}\" is not written as item@number (as in D32钢@20, with a target from {low} to {high}); left out"));
            continue;
        };
        let Some(id) = named(item, table) else {
            notes.push(format!("{CUSTOM_LABEL}: \"{item}\" is not an item the resource names (a name in the client's language, or the item's number); left out"));
            continue;
        };
        let name = &table[id].name;
        if kind_of(id, table) == "other" {
            notes.push(format!("{CUSTOM_LABEL}: {name} [{id}] is not made in the workshop or as a dual chip; left out"));
        } else if result.iter().any(|(seen, _)| seen == id) {
            notes.push(format!("{CUSTOM_LABEL}: {name} [{id}] is typed more than once; the first counts"));
        } else {
            result.push((id.clone(), target));
        }
    }
    result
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
    let (typed, problems) = custom_read(params);
    if !groups.is_empty() || typed.is_some() {
        return None;
    }
    if let Some(first) = notes.into_iter().next() {
        let field = GROUPS.iter().find(|(key, ..)| params.get(*key) == Some(&Value::Bool(true))).map(|(_, target_key, ..)| format!("params.{target_key}")).unwrap_or_else(|| "params.gold".into());
        return Some((first, field));
    }
    if let Some((first, field)) = problems.into_iter().next() {
        return Some((first, format!("params.{field}")));
    }
    Some(("no box is ticked: tick 全部金色, 全部紫色, a 技巧概要 box, 双芯片 or 自定义材料".into(), "params.gold".into()))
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
        // 精英材料 that the workshop makes: the two tiers the boxes name, and the ones below them, which only 自定义材料
        // asks for.
        return match item.rarity {
            Some(4) => "gold",
            Some(3) => "purple",
            _ => "elite",
        };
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
    let (typed, typed_problems) = custom(&task["params"]);
    let mut own_notes = Vec::new();
    // 自定义材料 last, in the order typed. An item that a ticked box holds too is crafted here, with this target.
    let own = typed.as_ref().map(|typed| custom_wants(typed, table, &mut own_notes)).unwrap_or_default();
    notes.extend(problems.into_iter().chain(typed_problems).chain(own_notes).map(|problem| format!("{LABEL} ({name}): {problem}")));
    if groups.is_empty() && typed.is_none() {
        notes.push(format!("{LABEL} ({name}): no box with a usable target is ticked; left out of this run"));
        return None;
    }
    let mut planned: Vec<(String, i64)> = wants(&groups, table).into_iter().filter(|(item, _)| !own.iter().any(|(mine, _)| mine == item)).collect();
    planned.extend(own);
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
        table.insert("30013".into(), item("固源岩组", 2, &[("30012", 5)]));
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
        assert_eq!(params["items"]["30013"], json!({"kind": "elite", "recipe": {"30012": 5}}), "a 精英材料 below purple that the workshop makes");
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

    /// 自定义材料: a line of entries, `;` between them, read only when its box is ticked.
    #[test]
    fn the_custom_line_as_typed() {
        let (read, notes) = custom(&json!({"custom": true, "custom_items": " 固源岩组@30 ; D32钢 @ 5；技巧概要·卷3＠7;;\n3302@9 "}));
        assert_eq!(read.unwrap(), ["固源岩组@30", "D32钢 @ 5", "技巧概要·卷3＠7", "3302@9"]);
        assert!(notes.is_empty(), "{notes:?}");
        // Not ticked: the line is kept and not read.
        assert_eq!(custom(&json!({"custom": false, "custom_items": "糖"})), (None, vec![]));
        assert_eq!(custom(&json!({"custom_items": "糖@5"})), (None, vec![]));
        for (params, note, field) in [
            (json!({"custom": true}), "自定义材料: no item is typed; left out", "params.custom_items"),
            (json!({"custom": true, "custom_items": " ; ；"}), "自定义材料: no item is typed; left out", "params.custom_items"),
            (json!({"custom": true, "custom_items": ["糖@5"]}), "自定义材料: custom_items is not text; left out", "params.custom_items"),
            (json!({"custom": "yes", "custom_items": "糖@5"}), "自定义材料: custom is not true or false; left out", "params.custom"),
        ] {
            assert_eq!(custom(&params), (None, vec![note.to_owned()]), "{params}");
            assert_eq!(selection_error(&params), Some((note.to_owned(), field.to_owned())), "{params}");
        }
        assert!(selection_error(&json!({"custom": true, "custom_items": "糖@5"})).is_none(), "typed items are enough for a run");
        assert!(selection_error(&json!({"gold": true, "custom": true})).is_none(), "a ticked box is enough beside an empty line");
        assert_eq!(selection_error(&json!({})).unwrap().0, "no box is ticked: tick 全部金色, 全部紫色, a 技巧概要 box, 双芯片 or 自定义材料");
        let many = (0..70).map(|index| format!("item{index}@1")).collect::<Vec<_>>().join(";");
        let (read, notes) = custom(&json!({"custom": true, "custom_items": many}));
        assert_eq!(read.unwrap().len(), 64);
        assert_eq!(notes, ["自定义材料: more than 64 entries; those after the first 64 are left out"]);
    }

    /// An entry is `item@number`: a mark that no name holds, so a name with dashes of its own is read whole.
    #[test]
    fn an_entry_is_an_item_a_mark_and_its_target() {
        let mut table = table();
        table.insert("31024".into(), item("RMA70-24", 3, &[("31023", 1)]));
        table.insert("31023".into(), item("RMA70-12", 2, &[]));
        table.insert("30135".into(), item("D32钢", 4, &[("31024", 1)]));
        let read = |line: &str| {
            let mut notes = Vec::new();
            let typed: Vec<String> = line.split(';').map(|entry| entry.trim().to_owned()).collect();
            (custom_wants(&typed, &table, &mut notes), notes)
        };
        let want = |id: &str, target: i64| (id.to_owned(), target);
        // By name, without blanks and dots, in any case, or by number; with the plain or the full-width mark.
        assert_eq!(read("固源岩组@30; d32 钢 @ 5;技巧概要卷3＠7;3302@9;医疗双芯片@2"), (vec![want("30013", 30), want("30135", 5), want("3303", 7), want("3302", 9), want("3263", 2)], vec![]));
        assert_eq!(read("RMA70-24@5").0, [want("31024", 5)], "a name with a dash of its own");
        assert_eq!(read("RMA70－24 @ 9999").0, [want("31024", 9999)], "typed with the full-width dash");
        // A name alone has no target: nothing is crafted for it, also when it ends like a number.
        let (wants, notes) = read("RMA70-24;D32钢;3303");
        assert!(wants.is_empty());
        assert_eq!(notes, ["自定义材料: RMA70-24 [31024] has no target after it (as in RMA70-24@10); left out", "自定义材料: D32钢 [30135] has no target after it (as in D32钢@10); left out", "自定义材料: 技巧概要·卷3 [3303] has no target after it (as in 技巧概要·卷3@10); left out",]);
        // Not item@number: no mark, no number after it, a number out of range, no item before it, another mark.
        let entries = ["D33钢", "D32钢@多", "D32钢@0", "D32钢@10000", "D32钢@1.5", "@5", "D32钢-5", "D32钢=5", "D32钢#5", "RMA70-24-5"];
        let (wants, notes) = read(&entries.join(";"));
        assert!(wants.is_empty());
        assert_eq!(notes.len(), entries.len());
        for (note, entry) in notes.iter().zip(entries) {
            assert_eq!(note, &format!("自定义材料: \"{entry}\" is not written as item@number (as in D32钢@20, with a target from 1 to 9999); left out"));
        }
        // Written rightly, but nothing the resource names or the workshop makes; and an item typed twice.
        assert_eq!(
            read("D33钢@5;固源岩@5;医疗芯片组@2;固源岩组@3;30013@9").1,
            [
                "自定义材料: \"D33钢\" is not an item the resource names (a name in the client's language, or the item's number); left out",
                "自定义材料: 固源岩 [30012] is not made in the workshop or as a dual chip; left out",
                "自定义材料: 医疗芯片组 [3262] is not made in the workshop or as a dual chip; left out",
                "自定义材料: 固源岩组 [30013] is typed more than once; the first counts",
            ]
        );
    }

    /// The typed items are crafted last, in the order typed: after every ticked box's in the workshop, and after the
    /// box's among the dual chips. An item that a box holds too goes with the typed ones, at the typed target.
    #[test]
    fn custom_items_are_crafted_last() {
        let table = table();
        let plan = |params: Value| {
            let mut notes = Vec::new();
            let task = render(&json!({"id": "k1", "type": "StockCraft", "name": "", "params": params}), &table, &mut notes);
            (task.map(|task| task.params["maacpfs"]["stock"].clone()), notes)
        };
        let wants_of = |stock: &Value| -> Vec<(String, i64)> { stock["wants"].as_array().unwrap().iter().map(|want| (want["id"].as_str().unwrap().to_owned(), want["target"].as_i64().unwrap())).collect() };
        let want = |id: &str, target: i64| (id.to_owned(), target);

        // A 精英材料 below purple too, with its kind.
        let (stock, notes) = plan(json!({"custom": true, "custom_items": "固源岩组@30;技巧概要卷3@7; 30165@30 ;医疗双芯片@2"}));
        let stock = stock.unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(wants_of(&stock), [want("30013", 30), want("3303", 7), want("30165", 30), want("3263", 2)]);
        assert_eq!(stock["items"]["30013"]["kind"], "elite");
        assert_eq!(stock["items"]["30012"]["kind"], "other", "its ingredient, which nothing makes");

        // After the boxes; the typed 重相位对映体 leaves the gold box's turn and takes the typed target.
        let (stock, notes) = plan(json!({"gold": true, "gold_target": 10, "skill3": true, "skill3_target": 4, "dual_chip": true, "custom": true, "custom_items": "固源岩组@50;重相位对映体@20"}));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(wants_of(&stock.unwrap()), [want("30155", 10), want("3303", 4), want("3263", 4), want("30013", 50), want("30165", 20)]);

        // What the line cannot name is left out with the reason, under the task's name; the rest is crafted.
        let (stock, notes) = plan(json!({"custom": true, "custom_items": "D33钢@5;固源岩组@3;固源岩组"}));
        assert_eq!(wants_of(&stock.unwrap()), [want("30013", 3)]);
        assert_eq!(notes, ["库存合成 (库存合成): 自定义材料: \"D33钢\" is not an item the resource names (a name in the client's language, or the item's number); left out", "库存合成 (库存合成): 自定义材料: 固源岩组 [30013] has no target after it (as in 固源岩组@10); left out",]);

        // Nothing of the line can be crafted and no box is ticked: no task.
        let (stock, notes) = plan(json!({"custom": true, "custom_items": "龙门币@5"}));
        assert!(stock.is_none());
        assert_eq!(notes.last().unwrap(), "库存合成 (库存合成): the resource names none of the ticked items; left out of this run");
        // With a box beside it the box's items are crafted.
        let (stock, _) = plan(json!({"skill2": true, "custom": true, "custom_items": "龙门币@5"}));
        assert_eq!(wants_of(&stock.unwrap()), [want("3302", 10)]);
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
