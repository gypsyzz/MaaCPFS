//! The option sources of `options_from` fields (`GET /api/options/<source>`, maa-webui DESIGN 6.4, 6.5, 6.7, its
//! `stages.py`, `operators.py`, `options.py`): the stage suggestions with their drops, the operators of 干员培养, and
//! the items of 指定材料.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use super::{doc, niuza, render, resource, stagedrops::Drops};
use crate::prepare::Installation;

/// A semantic version (`v6.21.1`, `6.22.1-beta.1`) as a sort key; None when it does not parse (as the GUI's
/// SemVersion.TryParse). A release sorts after its pre-releases; numeric identifiers before alphanumeric ones.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64, Pre)> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let text = text.split('+').next()?;
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let number = |part: &str| (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())).then(|| part.parse().ok()).flatten();
    let [major, minor, patch] = parts[..] else { return None };
    let pre = match pre {
        None => Pre::Release,
        Some(pre) => {
            let mut keys = Vec::new();
            for part in pre.split('.') {
                if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
                    return None;
                }
                keys.push(if part.bytes().all(|byte| byte.is_ascii_digit()) { Part::Number(part.parse().ok()?) } else { Part::Text(part.to_owned()) });
            }
            Pre::Pre(keys)
        }
    };
    Some((number(major)?, number(minor)?, number(patch)?, pre))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Number(u64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pre {
    Pre(Vec<Part>),
    Release,
}

/// `12-17-HARD` is `12-17`: the tough stage drops the same.
pub fn stage_code(value: &str) -> &str {
    for suffix in ["-HARD", "-NORMAL"] {
        if value.len() > suffix.len() && value[value.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
            return &value[..value.len() - suffix.len()];
        }
    }
    value
}

/// MaaCore's own way to the stages, since this release of MAA: a resource stage by its kind alone (`CE`: the highest
/// stage that is open and can be auto-deployed) or by its full code (`CE-5`), and every normal stage of an event's
/// first part through the event's entry (`XX-OpenOpt`). Before it, every stage needed a task of its own name in the
/// resource, and the resource stages had one for the highest stage only.
pub const OWN_WAY_SINCE: &str = "v6.24.0-beta.1";

/// Whether a MaaCore of this version finds the stages its own way (`OWN_WAY_SINCE`).
pub fn own_way(core_version: &str) -> bool {
    parse_version(core_version).is_some_and(|core| Some(core) >= parse_version(OWN_WAY_SINCE))
}

/// The kinds of resource stages, each with its highest stage.
pub const RESOURCE_KINDS: [(&str, u8); 5] = [("CE", 6), ("LS", 6), ("CA", 5), ("AP", 5), ("SK", 5)];

/// The kind of a resource stage: `CE` for `CE` itself and for `CE-1` to `CE-6`, whatever the case of the letters, as
/// MaaCore takes them.
pub fn resource_kind(stage: &str) -> Option<&'static str> {
    let (kind, level) = match stage.split_once('-') {
        Some((kind, level)) => (kind, Some(level)),
        None => (stage, None),
    };
    let (name, highest) = RESOURCE_KINDS.iter().find(|(name, _)| name.eq_ignore_ascii_case(kind))?;
    let fits = |level: &str| !level.starts_with('0') && level.len() <= 2 && level.bytes().all(|byte| byte.is_ascii_digit()) && level.parse::<u8>().is_ok_and(|level| (1..=*highest).contains(&level));
    level.is_none_or(fits).then_some(*name)
}

/// The two letters of an event stage's code (`UR` of `UR-7`), in capitals: two letters, a dash and a number from 1 on
/// without a leading zero, which is what MaaCore's own way takes for a normal stage of an event.
pub fn event_letters(stage: &str) -> Option<String> {
    let (letters, number) = stage.split_once('-')?;
    let fits = letters.len() == 2 && letters.bytes().all(|byte| byte.is_ascii_alphabetic()) && (1..=2).contains(&number.len()) && number.bytes().all(|byte| byte.is_ascii_digit()) && !number.starts_with('0');
    fits.then(|| letters.to_ascii_uppercase())
}

/// Whether MaaCore finds the stage with the installed resource: through the stage's own task in resource/tasks/Stages;
/// `SSReopen-XX` through `XX-OpenOpt`; and with MaaCore's own way (`own_way`) a normal stage of an event through that
/// entry too, unless the event keeps a way of its own (`XX-CustomStageNavFlag`): MaaCore then refuses its `SSReopen-XX`
/// as well.
fn in_resource(value: &str, names: &HashSet<String>, own_way: bool) -> bool {
    if value.starts_with("SSReopen-") && value.chars().count() == 11 {
        return names.contains(&format!("{}-OpenOpt", &value[9..])) && !(own_way && names.contains(&format!("{}{OWN_NAV}", &value[9..])));
    }
    names.contains(value) || (own_way && event_letters(value).is_some_and(|letters| names.contains(&format!("{letters}-OpenOpt")) && !names.contains(&format!("{letters}{OWN_NAV}"))))
}

/// How the task ends that marks an event with a way to its stages of its own, in MAA's resource.
const OWN_NAV: &str = "-CustomStageNavFlag";

/// The letters of the events whose `SSReopen-XX` MaaCore with its own way refuses (`no_rerun` of the stage list), in
/// order.
fn no_rerun(names: &HashSet<String>, own_way: bool) -> Vec<String> {
    let letters: BTreeSet<String> = names.iter().filter(|_| own_way).filter_map(|name| name.strip_suffix(OWN_NAV)).filter(|letters| letters.len() == 2 && letters.bytes().all(|byte| byte.is_ascii_alphabetic())).map(str::to_ascii_uppercase).collect();
    letters.into_iter().collect()
}

/// Python's `a or b` for JSON: the first that is not null, false, 0 or empty.
fn truthy(value: &Value) -> bool {
    !(value.is_null() || value == &json!(false) || value == &json!(0) || value == "" || value.as_array().is_some_and(Vec::is_empty) || value.as_object().is_some_and(Map::is_empty))
}

fn either<'a>(a: &'a Value, b: &'a Value) -> &'a Value {
    if truthy(a) { a } else { b }
}

fn text_of(value: &Value) -> String {
    value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())
}

struct EventStage {
    value: String,
    display: String,
    event: String,
    minimum: String,
    start: Option<Timestamp>,
    expire: Option<Timestamp>,
    drop: String,
    /// 合成玉 per sanity, as MAA's data gives it for a stage that is fought for 玉 (`OrundumEfficiency`, since MAA
    /// v6.24.0-beta.1): a number above 0, as it is written there.
    efficiency: Option<String>,
}

/// A number above 0, written as a number or as a text, kept as it is written; anything else is none.
fn positive(value: &Value) -> Option<String> {
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        _ => return None,
    };
    text.parse::<f64>().is_ok_and(|number| number.is_finite() && number > 0.0).then_some(text)
}

/// Stages of the block's `sideStoryStage` groups with their activity's times; like the GUI, a stage without a
/// parsable `MinimumRequired` (its own or its group's) is skipped.
fn event_stages(block: Option<&Value>) -> Vec<EventStage> {
    let Some(groups) = block.and_then(|block| block["sideStoryStage"].as_object()) else {
        return Vec::new();
    };
    let mut stages = Vec::new();
    for group in groups.values().filter(|group| group.is_object()) {
        let group_activity = either(&group["Activity"], &group["activity"]);
        let group_minimum = either(&group["MinimumRequired"], &group["minimumRequired"]);
        let Some(items) = either(&group["Stages"], &group["stages"]).as_array() else { continue };
        for item in items.iter().filter(|item| item.is_object()) {
            let value = if truthy(&item["Value"]) { text_of(&item["Value"]) } else { String::new() };
            let minimum = either(&item["MinimumRequired"], group_minimum);
            let activity = either(&item["Activity"], group_activity);
            let times = if activity.is_object() { niuza::activity_times(activity) } else { Some((None, None)) };
            let minimum_text = minimum.as_str().unwrap_or_default();
            let (Some((start, expire)), false, Some(_)) = (times, value.is_empty(), parse_version(minimum_text).filter(|_| minimum.is_string())) else { continue };
            let name = if activity.is_object() { either(&activity["StageName"], &activity["Tip"]) } else { &Value::Null };
            stages.push(EventStage {
                display: if truthy(&item["Display"]) { text_of(&item["Display"]) } else { value.clone() },
                value,
                event: if truthy(name) { text_of(name) } else { String::new() },
                minimum: minimum_text.to_owned(),
                start,
                expire,
                drop: if truthy(&item["Drop"]) { text_of(&item["Drop"]) } else { String::new() },
                efficiency: positive(either(&item["OrundumEfficiency"], &item["orundumEfficiency"])),
            });
        }
    }
    stages
}

fn resource_collection_open(block: Option<&Value>, now: Timestamp) -> bool {
    let Some(token) = block.map(|block| &block["resourceCollection"]).filter(|token| token.is_object()) else {
        return false;
    };
    matches!(niuza::activity_times(token), Some((start, Some(expire))) if start.is_none_or(|start| start < now) && now < expire)
}

/// What the drops of the stage suggestions are made of: item names in both page languages, MAA's main drops, the depot
/// stock and the stage table's normal drops.
#[derive(Default)]
pub struct DropData {
    pub names: BTreeMap<String, Map<String, Value>>,
    pub main: BTreeMap<String, String>,
    pub stock: BTreeMap<String, i64>,
    pub table: Drops,
}

fn utc_iso(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The `stages` option source: events that ended are left out; the page hides entries that are not `open` (or not
/// `usable`) when `ui.hide_closed_stages` is on.
pub fn stage_options(permanent: &[Value], data: Option<&Value>, client_type: &str, now: Timestamp, names: &HashSet<String>, core_version: &str, drops: &DropData) -> Value {
    let key = if client_type == "Bilibili" { "Official" } else { client_type };
    let block = data.and_then(|data| data.get(key)).filter(|block| block.is_object());
    let day = render::game_day(now, client_type);
    let collection = resource_collection_open(block, now);
    let core = parse_version(core_version);
    let own_way = own_way(core_version);
    let mut options: Vec<Value> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut event_drops: BTreeMap<String, String> = BTreeMap::new();
    for stage in event_stages(block) {
        if seen.contains(&stage.value) || stage.expire.is_none_or(|expire| now >= expire) {
            continue;
        }
        seen.insert(stage.value.clone());
        let minimum = parse_version(&stage.minimum);
        let reason = if core.is_some() && minimum.is_some() && core < minimum {
            "core_too_old"
        } else if names.is_empty() {
            "no_resource"
        } else if !in_resource(&stage.value, names, own_way) {
            "not_in_resource"
        } else {
            ""
        };
        options.push(json!({
            "value": stage.value, "label": {"zh": stage.display, "en": stage.display}, "kind": "event", "open": stage.start.is_none_or(|start| start < now),
            "usable": reason.is_empty(), "reason": reason, "event": stage.event, "start": stage.start.map(utc_iso), "expire": stage.expire.map(utc_iso), "minimum_required": stage.minimum,
            "orundum_efficiency": stage.efficiency,
        }));
        event_drops.insert(stage.value, stage.drop);
    }
    let weekday = i64::from(day.weekday().to_monday_one_offset());
    let mut by_value: BTreeMap<String, &Value> = BTreeMap::new();
    for stage in permanent {
        let value = stage["value"].as_str().unwrap_or_default().to_owned();
        by_value.insert(value.clone(), stage);
        if !seen.insert(value.clone()) {
            continue;
        }
        let days: Vec<i64> = stage["days"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        let mut entry = json!({"value": value, "label": stage["label"], "kind": "permanent", "open": days.is_empty() || collection || days.contains(&weekday), "days": days});
        if truthy(&stage["tip"]) {
            entry["tip"] = stage["tip"].clone();
        }
        if stage["hidden"] == true {
            entry["hidden"] = json!(true);
        }
        if stage["stock"].is_array() {
            entry["stock"] = stage["stock"].clone();
        }
        options.push(entry);
    }
    let mut result = json!({"options": options, "game_day": day.to_string(), "weekday": weekday, "resource_collection": collection, "activity": block.is_some(), "own_way": own_way, "no_rerun": no_rerun(names, own_way)});
    add_drops(&mut result, &event_drops, &by_value, drops);
    result
}

/// Each entry's `drops`: an event stage its activity's `Drop`, a permanent stage the catalog's `drops`, else MAA's one
/// main drop; an event stage whose `Drop` is a text gets it as `drop_text`. The stage table only fills gaps. A
/// permanent stage's `stock` (the catalog's: item and what one of it counts, as CE's 龙门币 and LS's 作战记录 by their 经验)
/// is passed on as it is, and its items are among those the page gets the stock of.
fn add_drops(result: &mut Value, events: &BTreeMap<String, String>, permanent: &BTreeMap<String, &Value>, drops: &DropData) {
    let mut used: BTreeSet<String> = BTreeSet::new();
    let named = |code: &str| -> Vec<String> { drops.table.get(code).into_iter().flatten().filter(|item| drops.names.contains_key(*item)).cloned().collect() };
    let is_id = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    for entry in result["options"].as_array_mut().into_iter().flatten() {
        let value = entry["value"].as_str().unwrap_or_default().to_owned();
        let groups: Vec<Vec<String>> = if entry["kind"] == "event" {
            let drop = events.get(&value).cloned().unwrap_or_default();
            let groups = if drops.names.contains_key(&drop) { vec![vec![drop.clone()]] } else { Vec::new() };
            entry["drop_text"] = json!(if !groups.is_empty() || is_id(&drop) { String::new() } else { drop });
            let table = if !groups.is_empty() || value.starts_with("SSReopen-") { Vec::new() } else { named(&value) };
            if !table.is_empty() {
                used.extend(table.iter().cloned());
                entry["table_drops"] = json!(table);
            }
            groups
        } else {
            let own: Vec<Vec<String>> = permanent.get(&value).and_then(|stage| stage["drops"].as_array()).into_iter().flatten().map(|group| group.as_array().into_iter().flatten().filter_map(|item| item.as_str().map(str::to_owned)).collect()).collect();
            match drops.main.get(stage_code(&value)) {
                Some(main) if own.is_empty() && drops.names.contains_key(main) => vec![vec![main.clone()]],
                _ => own,
            }
        };
        used.extend(groups.iter().flatten().cloned());
        used.extend(entry["stock"].as_array().into_iter().flatten().filter_map(|part| part[0].as_str().map(str::to_owned)));
        entry["drops"] = json!(groups);
    }
    let main: BTreeMap<String, String> = drops.main.iter().filter(|(_, item)| drops.names.contains_key(*item)).map(|(code, item)| (code.clone(), item.clone())).collect();
    used.extend(main.values().cloned());
    let listed: BTreeSet<String> = result["options"].as_array().into_iter().flatten().filter_map(|entry| entry["value"].as_str().map(str::to_owned)).collect();
    let table: BTreeMap<String, Vec<String>> = drops.table.keys().filter(|code| !main.contains_key(*code) && !listed.contains(*code)).map(|code| (code.clone(), named(code))).filter(|(_, items)| !items.is_empty()).collect();
    used.extend(table.values().flatten().cloned());
    result["main_drops"] = json!(main);
    result["table_drops"] = json!(table);
    result["items"] = Value::Object(
        used.into_iter()
            .map(|item| {
                let name = drops.names.get(&item).cloned().unwrap_or_default();
                let count = drops.stock.get(&item).copied();
                (item, json!({"name": name, "count": count}))
            })
            .collect(),
    );
}

/// Usable event stages (not `SSReopen-XX`) that MAA's data names no item for and the stage table does not list.
pub fn table_gaps(result: &Value, table: &Drops) -> Vec<String> {
    result["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["kind"] == "event" && entry["usable"] == true && entry["drops"].as_array().is_some_and(Vec::is_empty))
        .filter_map(|entry| entry["value"].as_str())
        .filter(|value| !value.starts_with("SSReopen-") && !table.contains_key(*value))
        .map(str::to_owned)
        .collect()
}

/// The item_index.json of a client type, as id -> name.
pub fn item_index(installation: &Installation, client_type: &str) -> BTreeMap<String, String> {
    let relative = if matches!(client_type, "Official" | "Bilibili") { "item_index.json".to_owned() } else { format!("global/{client_type}/resource/item_index.json") };
    let files: Vec<_> = resource::dirs(installation).iter().map(|folder| folder.join(&relative)).collect();
    let document = files.iter().rev().find_map(|file| doc::read_json(file).ok()).unwrap_or(Value::Null);
    document.as_object().into_iter().flatten().filter_map(|(key, value)| value["name"].as_str().filter(|name| !name.is_empty()).map(|name| (key.clone(), name.to_owned()))).collect()
}

/// Item names in the page's two languages: Chinese from the base resource, English from YoStarEN's.
pub fn item_names(installation: &Installation) -> BTreeMap<String, Map<String, Value>> {
    let (zh, en) = (item_index(installation, "Official"), item_index(installation, "YoStarEN"));
    zh.keys()
        .chain(en.keys())
        .map(|item| {
            let mut names = Map::new();
            if let Some(name) = zh.get(item) {
                names.insert("zh".into(), json!(name));
            }
            if let Some(name) = en.get(item) {
                names.insert("en".into(), json!(name));
            }
            (item.clone(), names)
        })
        .collect()
}

/// Stage code -> its one main drop (`NORMAL_DROP`) from the resource's stages.json; a code listed more than once only
/// when every listing agrees.
pub fn main_drops(installation: &Installation) -> BTreeMap<String, String> {
    let files: Vec<_> = resource::dirs(installation).iter().map(|folder| folder.join("stages.json")).collect();
    let document = files.iter().rev().find_map(|file| doc::read_json(file).ok()).unwrap_or(Value::Null);
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for stage in document.as_array().into_iter().flatten() {
        let (Some(code), Some(infos)) = (stage["code"].as_str(), stage["dropInfos"].as_array()) else { continue };
        let normal: Vec<&Value> = infos.iter().filter(|drop| drop["dropType"] == "NORMAL_DROP").map(|drop| &drop["itemId"]).collect();
        let item = (normal.len() == 1).then(|| normal[0].as_str().filter(|item| resource::is_item_number(item)).map(str::to_owned)).flatten();
        let agreed = match found.get(code) {
            Some(known) if *known != item => None,
            _ => item,
        };
        found.insert(code.to_owned(), agreed);
    }
    found.into_iter().filter_map(|(code, item)| item.map(|item| (code, item))).collect()
}

/// battle_data.json `profession` -> the class as the GUI writes it into a plan's `role`.
fn role(profession: &str) -> Option<&'static str> {
    Some(match profession.to_uppercase().as_str() {
        "WARRIOR" => "Warrior",
        "PIONEER" => "Pioneer",
        "MEDIC" => "Medic",
        "TANK" => "Tank",
        "SNIPER" => "Sniper",
        "CASTER" => "Caster",
        "SUPPORT" => "Support",
        "SPECIAL" => "Special",
        _ => return None,
    })
}

/// No operator one can own (the GUI's virtual operators), and the three 阿米娅 forms the GUI holds back.
const EXCLUDED: [&str; 33] = [
    "char_504_rguard",
    "char_505_rcast",
    "char_506_rmedic",
    "char_507_rsnipe",
    "char_508_aguard",
    "char_509_acast",
    "char_510_amedic",
    "char_511_asnipe",
    "char_512_aprot",
    "char_513_apionr",
    "char_514_rdfend",
    "char_600_cpione",
    "char_601_cguard",
    "char_602_cdfend",
    "char_603_csnipe",
    "char_604_ccast",
    "char_605_cmedic",
    "char_606_csuppo",
    "char_607_cspec",
    "char_608_acpion",
    "char_609_acguad",
    "char_610_acfend",
    "char_611_acnipe",
    "char_612_accast",
    "char_613_acmedc",
    "char_614_acsupo",
    "char_615_acspec",
    "char_616_pithst",
    "char_617_sharp2",
    "char_618_acrbot",
    "char_002_amiya",
    "char_1001_amiya2",
    "char_1037_amiya3",
];

/// `operators` (DESIGN 6.5): every operator with the name MaaCore takes, the English one, class and rarity; rarity from
/// high to low, then name; `shared` marks a name more than one listed operator has.
pub fn operators(installation: &Installation) -> Value {
    let files: Vec<_> = resource::dirs(installation).iter().map(|folder| folder.join("battle_data.json")).collect();
    let document = files.iter().rev().find_map(|file| doc::read_json(file).ok()).unwrap_or(Value::Null);
    let Some(chars) = document["chars"].as_object() else {
        return json!({"options": [], "available": false});
    };
    let mut options: Vec<Value> = Vec::new();
    for (key, character) in chars {
        if EXCLUDED.contains(&key.as_str()) {
            continue;
        }
        let (Some(role), Some(name), Some(rarity)) = (character["profession"].as_str().and_then(role), character["name"].as_str().filter(|name| !name.trim().is_empty()), doc::whole(&character["rarity"]).filter(|rarity| (1..=6).contains(rarity))) else { continue };
        let name_en = character["name_en"].as_str().filter(|name| !name.trim().is_empty()).unwrap_or(name);
        options.push(json!({"name": name, "name_en": name_en, "role": role, "rarity": rarity}));
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for option in &options {
        *counts.entry(option["name"].as_str().unwrap_or_default().to_owned()).or_default() += 1;
    }
    for option in &mut options {
        if counts[option["name"].as_str().unwrap_or_default()] > 1 {
            option["shared"] = json!(true);
        }
    }
    options.sort_by(|a, b| (std::cmp::Reverse(a["rarity"].as_i64()), a["name"].as_str(), a["role"].as_str()).cmp(&(std::cmp::Reverse(b["rarity"].as_i64()), b["name"].as_str(), b["role"].as_str())));
    let available = !options.is_empty();
    json!({"options": options, "available": available})
}

/// Items no stage drops, left out of 指定材料 as by the GUI.
const NOT_DROPPED: [&str; 28] = ["3213", "3223", "3233", "3243", "3253", "3263", "3273", "3283", "7001", "7002", "7003", "7004", "4004", "4005", "3105", "3131", "3132", "3133", "6001", "3141", "4002", "32001", "30115", "30125", "30135", "30145", "30155", "30165"];

/// `items` (DESIGN 6.7): every numeric item id but those no stage drops, in the order of their ids as text.
pub fn items(installation: &Installation) -> Value {
    let (zh, en) = (item_index(installation, "Official"), item_index(installation, "YoStarEN"));
    let ids: BTreeSet<&String> = zh.keys().chain(en.keys()).collect();
    let options: Vec<Value> = ids
        .into_iter()
        .filter(|item| resource::is_item_number(item) && !NOT_DROPPED.contains(&item.as_str()))
        .map(|item| {
            let name = zh.get(item).or_else(|| en.get(item)).cloned().unwrap_or_else(|| item.clone());
            json!({"value": item, "label": {"zh": name, "en": en.get(item).cloned().unwrap_or_else(|| name.clone())}})
        })
        .collect();
    let available = !options.is_empty();
    json!({"options": options, "available": available})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_sort_as_semver() {
        assert!(parse_version("v6.23.5") > parse_version("6.23.5-beta.1"));
        assert!(parse_version("6.22.1-beta.2") > parse_version("6.22.1-beta.1"));
        assert!(parse_version("6.22.1-beta.1") < parse_version("6.22.1-rc"));
        assert!(parse_version("6.22.1-1") < parse_version("6.22.1-a"));
        assert_eq!(parse_version("v6.23"), None);
        assert_eq!(parse_version("x"), None);
        assert_eq!(stage_code("12-17-hard"), "12-17");
        assert_eq!(stage_code("1-7"), "1-7");
    }

    #[test]
    fn event_and_permanent_stages() {
        let data = json!({"Official": {"sideStoryStage": {"活动": {
            "Activity": {"UtcStartTime": "2026/12/01 16:00:00", "UtcExpireTime": "2026/12/31 03:59:59", "TimeZone": 8, "StageName": "活动名"},
            "MinimumRequired": "v6.20.0",
            "Stages": [{"Display": "XX-8", "Value": "XX-8", "Drop": "30012"}, {"Value": "XX-9", "Drop": "代理1~9关", "OrundumEfficiency": 0.7}, {"Value": "XX-10", "MinimumRequired": "v9.0.0", "orundumEfficiency": "0"}],
        }}}});
        let now: Timestamp = "2026-12-22T04:00:00Z".parse().unwrap();
        let names: HashSet<String> = ["XX-8".to_owned(), "XX-9".to_owned()].into();
        let mut drops = DropData::default();
        drops.names.insert("30012".into(), json!({"zh": "固源岩"}).as_object().unwrap().clone());
        drops.names.insert("30062".into(), json!({"zh": "装置"}).as_object().unwrap().clone());
        drops.main.insert("1-7".into(), "30012".into());
        drops.table.insert("XX-9".into(), vec!["30062".into()]);
        drops.stock.insert("30012".into(), 7);
        drops.names.insert("2001".into(), json!({"zh": "基础作战记录"}).as_object().unwrap().clone());
        drops.stock.insert("2001".into(), 3);
        let permanent = vec![
            json!({"value": "1-7", "label": {"zh": "1-7", "en": "1-7"}, "days": [], "hidden": false}),
            json!({"value": "CE-6", "label": {"zh": "CE", "en": "CE"}, "days": [2, 4], "hidden": true}),
            json!({"value": "LS", "label": {"zh": "经验", "en": "LS"}, "days": [], "stock": [["2001", 200], ["2004", 2000]]}),
        ];
        let result = stage_options(&permanent, Some(&data), "Official", now, &names, "v6.23.5", &drops);
        let options = result["options"].as_array().unwrap();
        assert_eq!(options[0]["event"], "活动名");
        assert_eq!((options[0]["drops"].clone(), options[0]["drop_text"].clone()), (json!([["30012"]]), json!("")));
        assert_eq!((options[1]["drop_text"].clone(), options[1]["table_drops"].clone()), (json!("代理1~9关"), json!(["30062"])));
        assert_eq!((options[0]["orundum_efficiency"].clone(), options[1]["orundum_efficiency"].clone(), options[2]["orundum_efficiency"].clone()), (Value::Null, json!("0.7"), Value::Null));
        assert_eq!((positive(&json!("1.25")), positive(&json!(" 2 ")), positive(&json!(-1)), positive(&json!("x")), positive(&json!(true))), (Some("1.25".into()), Some("2".into()), None, None, None));
        assert_eq!((options[2]["usable"].clone(), options[2]["reason"].clone()), (json!(false), json!("core_too_old")));
        assert_eq!(options[3]["drops"], json!([["30012"]]), "the main drop of a permanent stage");
        assert_eq!((options[4]["open"].clone(), options[4]["hidden"].clone()), (json!(true), json!(true)), "2026-12-22 is a Tuesday");
        assert_eq!(result["items"]["30012"], json!({"name": {"zh": "固源岩"}, "count": 7}));
        // What a stage counts in the depot goes to the page as the catalog has it, with the stock of each item of it.
        assert_eq!((options[5]["stock"].clone(), options[5]["drops"].clone(), options[3].get("stock")), (json!([["2001", 200], ["2004", 2000]]), json!([]), None));
        assert_eq!((result["items"]["2001"]["count"].clone(), result["items"]["2004"]["count"].clone()), (json!(3), Value::Null));
        assert_eq!(result["weekday"], 2);
        assert!(table_gaps(&result, &drops.table).is_empty());
        assert_eq!(result["own_way"], false);
    }

    /// Since MAA v6.24.0-beta.1 MaaCore finds the stages its own way: an event's stage needs the event's entry in the
    /// resource, no task of its own name.
    #[test]
    fn the_stages_maacore_finds_its_own_way() {
        assert!(!own_way("v6.23.5") && own_way("v6.24.0-beta.1") && own_way("v6.24.0") && own_way("v7.0.0") && !own_way("") && !own_way("v6.24.0-alpha.3"));
        for (stage, kind) in [("CE", Some("CE")), ("ce", Some("CE")), ("CE-6", Some("CE")), ("LS-1", Some("LS")), ("ap-5", Some("AP")), ("CE-7", None), ("AP-6", None), ("SK-0", None), ("CA-05", None), ("CA-+5", None), ("PR-A-1", None), ("UR-5", None), ("", None)] {
            assert_eq!(resource_kind(stage), kind, "{stage}");
        }
        for (stage, letters) in [("UR-7", Some("UR")), ("ur-12", Some("UR")), ("UR-0", None), ("UR-07", None), ("URX-7", None), ("U1-7", None), ("UR-123", None), ("1-7", None), ("SSReopen-UR", None)] {
            assert_eq!(event_letters(stage).as_deref(), letters, "{stage}");
        }
        let names: HashSet<String> = ["UR-OpenOpt", "XX-8", "ZZ-OpenOpt", "ZZ-CustomStageNavFlag", "ZZ-2"].map(str::to_owned).into();
        // Its own task; the event's entry; a rerun; an event with a way of its own, where only the named stages work.
        assert!(in_resource("XX-8", &names, false) && in_resource("UR-7", &names, true) && in_resource("SSReopen-UR", &names, false) && in_resource("ZZ-2", &names, true));
        assert!(!in_resource("UR-7", &names, false) && !in_resource("XX-9", &names, true) && !in_resource("ZZ-3", &names, true) && !in_resource("SSReopen-XX", &names, true));
        // The rerun of an event with a way of its own: the MaaCore that finds the stages itself refuses it.
        let kept: HashSet<String> = ["DT-OpenOpt", "DT-CustomStageNavFlag", "DT-3", "UR-OpenOpt", "x-CustomStageNavFlag"].into_iter().map(str::to_owned).collect();
        assert!(in_resource("SSReopen-DT", &kept, false) && !in_resource("SSReopen-DT", &kept, true) && in_resource("SSReopen-UR", &kept, true) && in_resource("DT-3", &kept, true) && !in_resource("DT-4", &kept, true));
        assert_eq!((no_rerun(&kept, true), no_rerun(&kept, false)), (vec!["DT".to_owned()], Vec::<String>::new()));

        let data = json!({"Official": {"sideStoryStage": {"活动": {
            "Activity": {"UtcStartTime": "2026/12/01 16:00:00", "UtcExpireTime": "2026/12/31 03:59:59", "TimeZone": 8, "StageName": "活动名"},
            "MinimumRequired": "v6.20.0",
            "Stages": [{"Value": "UR-7"}],
        }}}});
        let now: Timestamp = "2026-12-22T04:00:00Z".parse().unwrap();
        let usable = |core: &str| {
            let result = stage_options(&[], Some(&data), "Official", now, &names, core, &DropData::default());
            (result["own_way"].clone(), result["options"][0]["usable"].clone(), result["options"][0]["reason"].clone())
        };
        assert_eq!(usable("v6.24.0-beta.1"), (json!(true), json!(true), json!("")));
        assert_eq!(usable("v6.23.5"), (json!(false), json!(false), json!("not_in_resource")));
    }
}
