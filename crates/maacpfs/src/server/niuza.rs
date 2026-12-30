//! 牛杂 and 自动战斗's entries (maa-webui DESIGN 7, its `niuza.py`): the open entries of MAA's activity list first, then
//! the catalog's, each marked usable or not for the installed resource; and the one-off task of an entry. 合成数量
//! above 0 becomes the count of our patch (SPEC 9.2).

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use jiff::{Timestamp, civil::DateTime};
use serde_json::{Map, Value, json};

use super::{
    catalog::Catalog,
    doc,
    error::{ApiError, ApiResult},
    render::{get_path, set_path},
    resource,
    store::TASK_TYPES,
};
use crate::{prepare::Installation, protocol::Task};

pub const DEFAULT_ACTIVITY_URL: &str = "https://api.maa.plus/MaaAssistantArknights/api/gui/StageActivityV2.json";
const TTL: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(600);
pub const COUNT_MAX: i64 = 999;

fn utc_iso(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// MAA's activity list (`StageActivityV2.json`), with a file cache: fetched again after 6 hours, from the cache while
/// fetching fails, tried again 10 minutes after a failure. Shared by every profile.
pub struct ActivitySource {
    url: String,
    cache: PathBuf,
    state: Mutex<ActivityState>,
}

#[derive(Default)]
struct ActivityState {
    loaded: bool,
    data: Option<Value>,
    fetched_at: Option<Timestamp>,
    last_failure: Option<Instant>,
}

/// What the source has: the data, when it was fetched, `remote`, `cache` or `none`, and the error of a failed fetch.
pub struct Activity {
    pub data: Option<Value>,
    pub fetched_at: Option<Timestamp>,
    pub source: &'static str,
    pub error: String,
}

fn fetch(url: &str) -> Result<Value, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).build();
    let mut response = ureq::Agent::new_with_config(config).get(url).call().map_err(|error| error.to_string())?;
    let text = response.body_mut().read_to_string().map_err(|error| error.to_string())?;
    let data: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if !data.is_object() {
        return Err("the activity file is not a JSON object".into());
    }
    Ok(data)
}

impl ActivitySource {
    pub fn new(url: String, cache: PathBuf) -> Self {
        Self { url, cache, state: Mutex::new(ActivityState::default()) }
    }

    /// Blocking: call it off the async threads.
    pub fn get(&self, force: bool) -> Activity {
        let mut state = self.state.lock().expect("activity lock");
        if !state.loaded {
            state.loaded = true;
            if let Ok(stored) = doc::read_json(&self.cache)
                && let (Some(at), true) = (stored["fetched_at"].as_str().and_then(|at| at.parse::<Timestamp>().ok()), stored["data"].is_object())
            {
                state.data = Some(stored["data"].clone());
                state.fetched_at = Some(at);
            }
        }
        let now = Timestamp::now();
        let fresh = state.fetched_at.is_some_and(|at| now.duration_since(at).as_secs() < i64::try_from(TTL.as_secs()).unwrap_or(i64::MAX));
        let backoff = state.last_failure.is_some_and(|at| at.elapsed() < RETRY);
        let mut error = String::new();
        if force || (!fresh && !backoff) {
            match fetch(&self.url) {
                Ok(data) => {
                    state.data = Some(data.clone());
                    state.fetched_at = Some(now);
                    state.last_failure = None;
                    let _ = doc::write_json(&self.cache, &json!({"fetched_at": utc_iso(now), "url": self.url, "data": data}));
                    return Activity { data: Some(data), fetched_at: Some(now), source: "remote", error };
                }
                Err(reason) => {
                    state.last_failure = Some(Instant::now());
                    error = format!("fetching the activity list failed: {reason}");
                }
            }
        }
        match &state.data {
            Some(data) => Activity { data: Some(data.clone()), fetched_at: state.fetched_at, source: "cache", error },
            None => Activity { data: None, fetched_at: None, source: "none", error },
        }
    }
}

/// A time of the activity list (local time of its `TimeZone`) in UTC; None when missing or bad.
fn parse_time(token: &Value, key: &str, hours: i64) -> Option<Timestamp> {
    let local = DateTime::strptime("%Y/%m/%d %H:%M:%S", token[key].as_str()?).ok()?;
    let offset = jiff::tz::Offset::from_seconds(i32::try_from(hours * 3600).ok()?).ok()?;
    local.to_zoned_datetime(offset.to_time_zone()).ok().map(|time| time.timestamp())
}

/// The start and expiry of an activity token in UTC (the GUI's ParseDateTime: local time less `TimeZone` hours); a
/// missing or bad time is None; None as a whole when `TimeZone` is not a number.
pub fn activity_times(token: &Value) -> Option<(Option<Timestamp>, Option<Timestamp>)> {
    let hours = match &token["TimeZone"] {
        Value::Null => 0,
        zone if zone == &json!(0) || zone == "" || zone == &json!(false) => 0,
        zone => zone.as_i64().or_else(|| zone.as_str().and_then(|text| text.trim().parse().ok()))?,
    };
    Some((parse_time(token, "UtcStartTime", hours), parse_time(token, "UtcExpireTime", hours)))
}

/// An entry of the activity list: value, display, tip, start, expiry, the MaaCore version it needs.
struct Parsed {
    value: String,
    display: String,
    tip: Option<String>,
    start: Option<Timestamp>,
    expire: Option<Timestamp>,
    minimum: Option<String>,
}

/// The GUI's ParseMiniGameEntry: a string, or an object with Display/DisplayKey/Value/Tip/UtcStartTime/UtcExpireTime/
/// TimeZone. A missing time is open-ended on that side.
fn parse_entry(token: &Value) -> Option<Parsed> {
    if let Some(text) = token.as_str() {
        return Some(Parsed { value: text.to_owned(), display: text.to_owned(), tip: None, start: None, expire: None, minimum: None });
    }
    let object = token.as_object()?;
    let text = |key: &str| object.get(key).filter(|value| !value.is_null() && *value != "" && *value != false).map(|value| value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()));
    let value = text("Value").or_else(|| text("value")).unwrap_or_default();
    let display = text("Display").or_else(|| text("DisplayKey").map(|key| if value.is_empty() { key } else { value.clone() })).unwrap_or_else(|| if value.is_empty() { token.to_string() } else { value.clone() });
    let value = if value.is_empty() { display.clone() } else { value };
    let hours = match object.get("TimeZone") {
        None | Some(Value::Null) => 0,
        Some(zone) => zone.as_i64().or_else(|| zone.as_str().and_then(|text| text.trim().parse().ok()))?,
    };
    Some(Parsed { value, display, tip: text("Tip"), start: parse_time(token, "UtcStartTime", hours), expire: parse_time(token, "UtcExpireTime", hours), minimum: text("MinimumRequired") })
}

/// The entries of the client's `miniGame` block open now, as catalog-style entries.
pub fn open_entries(data: Option<&Value>, client_type: &str, now: Timestamp) -> Vec<Value> {
    let key = if client_type == "Bilibili" { "Official" } else { client_type };
    let Some(block) = data.and_then(|data| data.get(key)).filter(|block| block.is_object()) else {
        return Vec::new();
    };
    let tokens = match &block["miniGame"] {
        Value::Null => return Vec::new(),
        Value::Array(items) => items.clone(),
        other => vec![other.clone()],
    };
    let mut entries = Vec::new();
    for token in &tokens {
        let Some(Parsed { value, display, tip, start, expire, minimum }) = parse_entry(token) else { continue };
        // A missing expiry is a past one: such an entry never shows (as the GUI's MinValue).
        if !(start.is_none_or(|start| start < now) && expire.is_some_and(|expire| now < expire)) {
            continue;
        }
        let mut entry = json!({
            "value": value, "label": {"zh": display, "en": display}, "category": "current_event", "build": "plain", "check_task": value,
            "spends_currency": false, "fields": [], "start": start.map(utc_iso), "expire": expire.map(utc_iso), "minimum_required": minimum,
        });
        if let Some(tip) = tip {
            entry["tip"] = json!({"zh": tip, "en": tip});
        }
        entries.push(entry);
    }
    entries
}

/// Open activity entries first, then the catalog's; an activity entry the catalog knows takes the catalog's texts,
/// build and fields.
pub fn merge(catalog: &Catalog, activity: Vec<Value>) -> Vec<Value> {
    let known: Vec<&Value> = catalog.minigames["entries"].as_array().into_iter().flatten().collect();
    let mut used: Vec<String> = Vec::new();
    let mut merged = Vec::new();
    for entry in activity {
        let value = entry["value"].as_str().unwrap_or_default().to_owned();
        if used.contains(&value) {
            continue;
        }
        match known.iter().find(|item| item["value"] == value.as_str()) {
            Some(item) => {
                let mut combined = (*item).clone();
                for key in ["start", "expire", "minimum_required"] {
                    combined[key] = entry[key].clone();
                }
                combined["category"] = json!("current_event");
                merged.push(combined);
            }
            None => merged.push(entry),
        }
        used.push(value);
    }
    merged.extend(known.into_iter().filter(|item| !used.iter().any(|value| item["value"] == value.as_str())).cloned());
    for entry in &mut merged {
        entry["page"] = json!(catalog.page_of(&entry["category"]));
    }
    merged
}

/// Every task name of the installed resource's task files.
pub fn task_names(installation: &Installation) -> HashSet<String> {
    let mut names = HashSet::new();
    for folder in resource::dirs(installation) {
        let mut files = Vec::new();
        collect(&folder.join("tasks"), &mut files);
        for file in files {
            if let Ok(Value::Object(tasks)) = doc::read_json(&file) {
                names.extend(tasks.keys().cloned());
            }
        }
    }
    names
}

fn collect(folder: &std::path::Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "json") {
            files.push(path);
        }
    }
}

/// DESIGN 7: the exact name, or for `A@B@C` without one, the base name `B@C`.
pub fn has_task(name: &str, names: &HashSet<String>) -> bool {
    names.contains(name) || (name.matches('@').count() >= 2 && name.split_once('@').is_some_and(|(_, base)| names.contains(base)))
}

/// Marks each entry usable or not, with the reason. `core`: the installed MaaCore's version; an entry of an event that
/// asks for a later one (`minimum_required`) is not usable, as a stage of such an event is not (`stage_options`).
/// `level`: what our patch in the installed library can do (`Installed::level`), 0 for MAA's own, None while it is not
/// known; an entry of our own code (`min_level`) is not usable with a library from before it.
pub fn annotate(entries: &mut [Value], names: &HashSet<String>, core: &str, level: Option<u32>) {
    let installed = super::options::parse_version(core);
    for entry in entries {
        let check = entry["check_task"].as_str().filter(|check| !check.is_empty());
        let kind = entry["task_type"].as_str().unwrap_or_default();
        let minimum = entry["minimum_required"].as_str().unwrap_or_default();
        let wanted = super::options::parse_version(minimum);
        let since = entry["min_level"].as_u64().unwrap_or(0);
        let reason = match check {
            _ if installed.is_some() && wanted.is_some() && installed < wanted => format!("MaaCore {minimum} or later is needed; {core} is installed"),
            _ if since > 0 && level == Some(0) => format!("MaaCPFS's patched MaaCore is needed; MaaCore {core} is MAA's own"),
            _ if level.is_some_and(|level| u64::from(level) < since) => "a newer patched MaaCore than the installed one is needed; update MaaCore".to_owned(),
            Some(_) if names.is_empty() => "no MAA resource found".to_owned(),
            Some(check) if !has_task(check, names) => format!("task '{check}' is not in the installed resource"),
            _ if matches!(entry["build"].as_str(), Some("task" | "copilot")) && !TASK_TYPES.contains(&kind) => format!("this MaaCore does not know task type '{kind}'"),
            _ => String::new(),
        };
        entry["usable"] = json!(reason.is_empty());
        entry["reason"] = json!(reason);
    }
}

/// `GET /api/niuza`: the entries for this client, with where the activity list came from.
pub fn listing(catalog: &Catalog, activity: &Activity, client_type: &str, names: &HashSet<String>, core: &str, level: Option<u32>) -> Value {
    let mut entries = merge(catalog, open_entries(activity.data.as_ref(), client_type, Timestamp::now()));
    entries.retain(|entry| for_client(entry, client_type));
    annotate(&mut entries, names, core, level);
    let mut result = json!({"entries": entries, "fetched_at": activity.fetched_at.map(utc_iso), "source": activity.source});
    if !activity.error.is_empty() {
        result["error"] = json!(activity.error);
    }
    result
}

/// Whether the entry is for this client: one that names its clients (`clients`) reads the game's own words, which
/// are written for those only. Bilibili shows what Official shows.
pub fn for_client(entry: &Value, client_type: &str) -> bool {
    let key = if client_type == "Bilibili" { "Official" } else { client_type };
    entry["clients"].as_array().is_none_or(|clients| clients.iter().any(|client| client == key))
}

/// An option of 紫票商店 that no form has and that is never saved: a run with it buys nothing (`start_niuza`).
pub const DRY: &str = "dry";

/// The most names 紫票商店 leaves out, as our code in MaaCore takes them (SkipsMax in core-patch/files/MaaCPFS.cpp).
pub const SHOP_SKIPS_MAX: usize = 32;

/// The names `options.custom` holds, cut at semicolons (as 活动商店's 黑名单).
fn custom_names(opts: &Map<String, Value>) -> ApiResult<Vec<String>> {
    let custom = match opts.get("custom") {
        None | Some(Value::Null) => "",
        Some(Value::String(text)) => text.as_str(),
        Some(_) => return Err(ApiError::invalid("options.custom must be a string", "options.custom")),
    };
    Ok(custom.split(';').map(str::trim).filter(|item| !item.is_empty()).map(str::to_owned).collect())
}

/// The list `options.<key>` of ticked boxes.
fn ticked(opts: &Map<String, Value>, key: &str) -> ApiResult<Vec<Value>> {
    match opts.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(_) => Err(ApiError::invalid(format!("options.{key} must be a list"), format!("options.{key}"))),
    }
}

fn unique(items: Vec<String>) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for item in items {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique
}

/// `options.count` of 合成数量: 0 (MaaCore as it is) to 999.
pub fn synthesis_count(options: &Map<String, Value>) -> ApiResult<i64> {
    match options.get("count") {
        None => Ok(0),
        Some(value) => doc::whole(value).filter(|count| (0..=COUNT_MAX).contains(count)).ok_or_else(|| ApiError::invalid(format!("options.count must be a whole number from 0 to {COUNT_MAX}"), "options.count")),
    }
}

fn fill_defaults(fields: &Value, options: &Map<String, Value>) -> Map<String, Value> {
    let mut filled = options.clone();
    let whole = Value::Object(options.clone());
    for field in fields.as_array().into_iter().flatten() {
        let key = field["key"].as_str().unwrap_or_default();
        if !key.is_empty() && get_path(&whole, key).is_none() {
            set_path(&mut filled, key, field.get("default").cloned().unwrap_or(Value::Null));
        }
    }
    filled
}

/// 黄票商店's second thing to buy, a step of its own in MAA's resource since v6.24.0-beta.1; the entry's own value is
/// the step for the 寻访凭证.
pub const YELLOW_BLOCKS: &str = "YellowTicketModuleDataBlock@Store@Begin";
/// A step of it that MAA's resource names in full. `…@Store@Begin` itself is made from the shops' common `Store@Begin`
/// by its name alone, which an older resource would do as well, without knowing what to buy.
const YELLOW_BLOCKS_CHECK: &str = "YellowTicketModuleDataBlock@Store@ChooseTicketType";

/// The tasks of an entry that is not a 作业, in the order they run. All but 黄票商店 have one. That one has a tick for
/// each of the two things it buys, and each is a step of MAA's: the 寻访凭证 first, as MAA's GUI runs them. (Its GUI
/// hands both to one Custom task with `sequential`; two tasks one after the other are the same, as MAA's document on
/// that field says.) `names`: the task names of the installed resource.
pub fn build_tasks(entry: &Value, options: &Map<String, Value>, client_type: &str, catalog: &Catalog, names: &HashSet<String>) -> ApiResult<(Vec<Task>, i64)> {
    if entry["build"] != "yellow_tickets" {
        return build_task(entry, options, client_type, catalog).map(|(task, count)| (vec![task], count));
    }
    let opts = fill_defaults(&entry["fields"], options);
    let ticked = |key: &str| match opts.get(key) {
        Some(Value::Bool(ticked)) => Ok(*ticked),
        _ => Err(ApiError::invalid(format!("options.{key} must be true or false"), format!("options.{key}"))),
    };
    let value = entry["value"].as_str().unwrap_or_default();
    let mut steps = Vec::new();
    if ticked("headhunting_permit")? {
        steps.push(value);
    }
    if ticked("module_data_block")? {
        if !names.contains(YELLOW_BLOCKS_CHECK) {
            return Err(ApiError::invalid(format!("模组数据块 cannot be bought: task '{YELLOW_BLOCKS_CHECK}' is not in the installed resource; update MaaCore"), "options.module_data_block"));
        }
        steps.push(YELLOW_BLOCKS);
    }
    if steps.is_empty() {
        return Err(ApiError::invalid("tick at least one thing to exchange", "options"));
    }
    let tasks = steps.into_iter().map(|step| Task { id: format!("niuza-{step}"), kind: "Custom".into(), name: String::new(), params: json!({"task_names": [step]}).as_object().cloned().unwrap_or_default() }).collect();
    Ok((tasks, 0))
}

/// The one-off task of an entry that is not a 作业 (DESIGN 7); `count`: 合成数量's number, when above 0.
pub fn build_task(entry: &Value, options: &Map<String, Value>, client_type: &str, catalog: &Catalog) -> ApiResult<(Task, i64)> {
    let value = entry["value"].as_str().unwrap_or_default();
    let task = |kind: &str, params: Map<String, Value>| Task { id: format!("niuza-{value}"), kind: kind.to_owned(), name: String::new(), params };
    if entry["build"] == "task" {
        let kind = entry["task_type"].as_str().unwrap_or_default();
        let params = if options.is_empty() { catalog.task_defaults(kind).as_object().cloned().unwrap_or_default() } else { options.clone() };
        return Ok((task(kind, params), 0));
    }
    let opts = fill_defaults(&entry["fields"], options);
    let mut params = Map::new();
    params.insert("task_names".into(), json!([value]));
    let mut count = 0;
    match entry["build"].as_str() {
        Some("event_shop") => {
            let mut blacklist = custom_names(&opts)?;
            for key in ticked(&opts, "presets")?.iter().filter_map(Value::as_str) {
                let keyword = catalog.minigames["event_shop_presets"].as_array().into_iter().flatten().find(|preset| preset["key"] == key).and_then(|preset| preset["keyword"][client_type].as_str());
                if let Some(keyword) = keyword.filter(|keyword| !keyword.is_empty()) {
                    blacklist.push(keyword.to_owned());
                }
            }
            let unique = unique(blacklist);
            if !unique.is_empty() {
                params.insert("params".into(), json!({"event_shop": {"blacklist": unique}}));
            }
        }
        // 紫票商店: our code in MaaCore (core-patch/files/Shop.cpp), reached as the crafting is. A ticked box is the
        // word the game's client has for it (as 活动商店's 黑名单), of the entry's own options only.
        Some("intel_shop") => {
            let boxes: Vec<&Value> = entry["fields"].as_array().into_iter().flatten().filter(|field| field["key"] == "skip").flat_map(|field| field["options"].as_array().into_iter().flatten()).collect();
            let word = |key: &str| boxes.iter().find(|option| option["value"] == key).and_then(|option| option["keyword"][client_type].as_str()).filter(|word| !word.is_empty()).map(str::to_owned);
            let mut skip: Vec<String> = ticked(&opts, "skip")?.iter().filter_map(Value::as_str).filter_map(word).collect();
            skip.extend(custom_names(&opts)?);
            let skip = unique(skip);
            if skip.len() > SHOP_SKIPS_MAX || skip.iter().any(|word| word.len() > 60) {
                return Err(ApiError::invalid(format!("options.custom may hold up to {SHOP_SKIPS_MAX} names of up to 60 bytes with the ticked ones"), "options.custom"));
            }
            let mut shop = json!({"skip": skip});
            // For checks on a device, through the API only (`DRY`): everything is opened and read, nothing is bought.
            if opts.get(DRY) == Some(&Value::Bool(true)) {
                shop["dry"] = json!(true);
            }
            params.insert("task_names".into(), json!(["MiniGame@MaterialSynthesis@Begin"]));
            params.insert("maacpfs".into(), json!({"shop": shop}));
        }
        Some("auto_raise_potential") => {
            if get_path(&Value::Object(opts.clone()), "use_normal_token") == Some(&Value::Bool(true)) {
                params.insert("params".into(), json!({"auto_raise_potential": {"use_normal_token": true}}));
            }
        }
        Some("material_synthesis") => {
            count = synthesis_count(&opts)?;
            if count > 0 {
                params.insert("maacpfs".into(), json!({"count": count}));
            }
        }
        Some("secret_front") => {
            let ending = match opts.get("ending") {
                None | Some(Value::Null) => "A".to_owned(),
                Some(Value::String(ending)) if ending.is_empty() => "A".to_owned(),
                Some(Value::String(ending)) if ending.chars().all(|character| character.is_ascii_alphanumeric()) => ending.clone(),
                Some(_) => return Err(ApiError::invalid("options.ending must be an ending letter", "options.ending")),
            };
            let event = match opts.get("event") {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(event)) => event.clone(),
                Some(_) => return Err(ApiError::invalid("options.event must be a string", "options.event")),
            };
            let name = if event.is_empty() { format!("{value}@Begin@Ending{ending}") } else { format!("{value}@Begin@Ending{ending}@{event}") };
            params.insert("task_names".into(), json!([name]));
        }
        _ => {}
    }
    Ok((task("Custom", params), count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_activity_entries_in_utc() {
        let data = json!({"Official": {"miniGame": [
            {"Display": "活动商店", "Value": "SS@Store@Begin", "UtcStartTime": "2026/12/01 16:00:00", "UtcExpireTime": "2026/12/31 03:59:59", "TimeZone": 8, "Tip": "买"},
            {"Display": "旧", "Value": "Old@Begin", "UtcStartTime": "2026/01/01 16:00:00", "UtcExpireTime": "2026/02/01 03:59:59", "TimeZone": 8},
            "Endless@Begin",
        ]}});
        let now: Timestamp = "2026-12-22T04:00:00Z".parse().unwrap();
        let entries = open_entries(Some(&data), "Bilibili", now);
        assert_eq!(entries.len(), 1, "an entry without times has none open");
        assert_eq!(entries[0]["expire"], "2026-12-30T19:59:59Z");
        assert_eq!(entries[0]["tip"], json!({"zh": "买", "en": "买"}));
        let merged = merge(Catalog::get(), entries);
        assert_eq!(merged[0]["value"], "SS@Store@Begin");
        assert_eq!(merged[0]["category"], "current_event");
        assert_eq!(merged[0]["build"], "event_shop", "the catalog's build for a value it knows");
        assert_eq!(merged.iter().filter(|entry| entry["value"] == "SS@Store@Begin").count(), 1);
        assert_eq!(merged.iter().find(|entry| entry["value"] == "Copilot").unwrap()["page"], "battle");
    }

    #[test]
    fn usable_by_the_resource() {
        let names: HashSet<String> = ["SS@Store@Begin".to_owned(), "MaterialSynthesis@Begin".to_owned()].into();
        assert!(has_task("MiniGame@MaterialSynthesis@Begin", &names));
        let mut entries = vec![json!({"check_task": "GreenTicket@Store@Begin"}), json!({"check_task": "SS@Store@Begin"}), json!({"build": "task", "task_type": "Nope"})];
        annotate(&mut entries, &names, "v6.23.5", Some(5));
        assert_eq!(entries[0]["reason"], "task 'GreenTicket@Store@Begin' is not in the installed resource");
        assert_eq!(entries[1]["usable"], true);
        assert_eq!(entries[2]["reason"], "this MaaCore does not know task type 'Nope'");
    }

    /// An event's entry names the lowest MaaCore that can run it (最低需求): with an older one installed it is not usable,
    /// whatever the resource holds, as a stage of such an event is not.
    #[test]
    fn usable_by_the_installed_maacore() {
        let names: HashSet<String> = ["SS@Store@Begin".to_owned()].into();
        let entry = |minimum: &str| json!({"check_task": "SS@Store@Begin", "minimum_required": minimum});
        let mut entries = vec![entry("v6.24.0"), entry("v6.23.5"), entry("v6.1.0"), entry(""), entry("soon"), json!({"check_task": "SS@Store@Begin"})];
        annotate(&mut entries, &names, "v6.23.5", Some(5));
        assert_eq!((entries[0]["usable"].clone(), entries[0]["reason"].clone()), (json!(false), json!("MaaCore v6.24.0 or later is needed; v6.23.5 is installed")));
        for entry in &entries[1..] {
            assert_eq!(entry["usable"], true, "{entry}");
        }
        // The installed version is not known (nothing installed, a version of another form): the resource decides alone.
        let mut unknown = vec![entry("v6.24.0")];
        annotate(&mut unknown, &names, "", None);
        assert_eq!(unknown[0]["usable"], true);
    }

    /// 黄票商店 has a tick for each of the two things it buys; 红票商店 is one step.
    #[test]
    fn the_shops_of_the_certificates() {
        let catalog = Catalog::get();
        let entry = |value: &str| catalog.entry(value).unwrap().clone();
        let options = |value: Value| value.as_object().unwrap().clone();
        let new: HashSet<String> = ["Store@Begin", "YellowTicketModuleDataBlock@Store@ChooseTicketType", "Monthly@RedTicket@Store@ChooseTicketType"].map(str::to_owned).into();
        let old: HashSet<String> = ["Store@Begin".to_owned()].into();
        let steps = |ticks: Value, names: &HashSet<String>| build_tasks(&entry("YellowTicket@Store@Begin"), &options(ticks), "Official", catalog, names).map(|(tasks, _)| tasks.into_iter().map(|task| (task.kind, Value::Object(task.params))).collect::<Vec<_>>());
        let step = |name: &str| ("Custom".to_owned(), json!({"task_names": [name]}));
        assert_eq!(steps(json!({}), &new).unwrap(), [step("YellowTicket@Store@Begin")], "as the form shows it at first: the 寻访凭证 only");
        assert_eq!(steps(json!({"headhunting_permit": true, "module_data_block": true}), &new).unwrap(), [step("YellowTicket@Store@Begin"), step(YELLOW_BLOCKS)], "the 寻访凭证 first");
        assert_eq!(steps(json!({"headhunting_permit": false, "module_data_block": true}), &new).unwrap(), [step(YELLOW_BLOCKS)]);
        assert_eq!(steps(json!({"headhunting_permit": false}), &new).unwrap_err().field.as_deref(), Some("options"), "nothing ticked");
        assert_eq!(steps(json!({"module_data_block": 1}), &new).unwrap_err().field.as_deref(), Some("options.module_data_block"));
        // A resource from before the step for the 模组数据块: refused, never the shops' common steps under that name.
        assert_eq!(steps(json!({"module_data_block": true}), &old).unwrap_err().field.as_deref(), Some("options.module_data_block"));
        assert_eq!(steps(json!({}), &old).unwrap().len(), 1);
        let ids: Vec<String> = build_tasks(&entry("YellowTicket@Store@Begin"), &options(json!({"module_data_block": true})), "Official", catalog, &new).unwrap().0.into_iter().map(|task| task.id).collect();
        assert!(ids[0] != ids[1], "{ids:?}");

        let (red, _) = build_tasks(&entry("Monthly@RedTicket@Store@Begin"), &options(json!({})), "Official", catalog, &new).unwrap();
        assert_eq!((red.len(), Value::Object(red[0].params.clone())), (1, json!({"task_names": ["Monthly@RedTicket@Store@Begin"]})));
        let mut entries = vec![entry("Monthly@RedTicket@Store@Begin"), entry("YellowTicket@Store@Begin")];
        annotate(&mut entries, &old, "v6.23.5", Some(5));
        assert_eq!((entries[0]["usable"].clone(), entries[1]["usable"].clone()), (json!(false), json!(true)), "红票商店 needs MAA's steps for it");
        annotate(&mut entries, &new, "v6.24.0-beta.1", Some(6));
        assert_eq!(entries[0]["usable"], true);
    }

    /// An entry of our own code in MaaCore names the level of our library that it needs: a library from before it, or
    /// MAA's own, cannot run it, and says so. While the level is not known (no run has loaded the library yet) the entry
    /// can be started, and the worker refuses it then.
    #[test]
    fn usable_by_the_library_s_level() {
        let names: HashSet<String> = ["Store@Begin".to_owned()].into();
        let shop = || vec![Catalog::get().entry("MaaCPFS@IntelShop").unwrap().clone(), json!({"check_task": "Store@Begin"})];
        let reason = |level: Option<u32>| {
            let mut entries = shop();
            annotate(&mut entries, &names, "v6.23.5", level);
            assert_eq!(entries[1]["usable"], true, "an entry without min_level, level {level:?}");
            entries[0]["reason"].as_str().unwrap().to_owned()
        };
        assert_eq!(reason(Some(0)), "MaaCPFS's patched MaaCore is needed; MaaCore v6.23.5 is MAA's own");
        assert_eq!(reason(Some(5)), "a newer patched MaaCore than the installed one is needed; update MaaCore");
        assert_eq!(reason(Some(6)), "");
        assert_eq!(reason(Some(9)), "");
        assert_eq!(reason(None), "");
        // Without MAA's own way into the shop in the resource, the resource is named.
        let mut entries = shop();
        annotate(&mut entries, &HashSet::new(), "v6.23.5", Some(6));
        assert_eq!(entries[0]["reason"], "no MAA resource found");
    }

    /// An entry that names its clients is for those only, Bilibili as Official. 紫票商店 names none: the zone's name of
    /// every client is in the library, so it is listed for all of them.
    #[test]
    fn an_entry_for_some_clients_only() {
        let some = json!({"value": "X", "clients": ["Official", "YoStarJP"]});
        assert_eq!(["Official", "Bilibili", "txwy", "YoStarEN", "YoStarJP", "YoStarKR"].map(|client| for_client(&some, client)), [true, true, false, false, true, false]);
        let shop = Catalog::get().entry("MaaCPFS@IntelShop").unwrap();
        assert!(["Official", "Bilibili", "txwy", "YoStarEN", "YoStarJP", "YoStarKR"].iter().all(|client| for_client(shop, client)));
        assert!(for_client(Catalog::get().entry("GreenTicket@Store@Begin").unwrap(), "YoStarEN"));
        let nothing = Activity { data: None, fetched_at: None, source: "none", error: String::new() };
        let listed = |client: &str| listing(Catalog::get(), &nothing, client, &HashSet::new(), "", None)["entries"].as_array().unwrap().iter().any(|entry| entry["value"] == "MaaCPFS@IntelShop");
        assert_eq!((listed("Official"), listed("YoStarJP"), listed("YoStarEN"), listed("YoStarKR"), listed("txwy")), (true, true, true, true, true));
    }

    #[test]
    fn the_tasks_of_entries() {
        let catalog = Catalog::get();
        let entry = |value: &str| catalog.entry(value).unwrap().clone();
        let options = |value: Value| value.as_object().unwrap().clone();
        let (shop, _) = build_task(&entry("SS@Store@Begin"), &options(json!({"custom": "a; b;a", "presets": []})), "Official", catalog).unwrap();
        assert_eq!(Value::Object(shop.params), json!({"task_names": ["SS@Store@Begin"], "params": {"event_shop": {"blacklist": ["a", "b"]}}}));
        let (shop, _) = build_task(&entry("SS@Store@Begin"), &options(json!({"custom": "a", "presets": ["lmd", "nope"]})), "YoStarJP", catalog).unwrap();
        assert_eq!(shop.params["params"]["event_shop"]["blacklist"], json!(["a", "龍門幣"]));
        let (craft, count) = build_task(&entry("MiniGame@MaterialSynthesis@Begin"), &options(json!({"count": 3})), "Official", catalog).unwrap();
        assert_eq!((count, craft.params["maacpfs"].clone()), (3, json!({"count": 3})));
        // 紫票商店: our code's task, with the ticked words and the typed ones, each once; nothing ticked buys everything.
        let (purple, count) = build_task(&entry("MaaCPFS@IntelShop"), &options(json!({})), "Official", catalog).unwrap();
        assert_eq!((count, purple.kind.as_str(), Value::Object(purple.params)), (0, "Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"shop": {"skip": []}}})));
        let (purple, _) = build_task(&entry("MaaCPFS@IntelShop"), &options(json!({"skip": ["skill_summary", "lmd", "合成玉", 3], "custom": " 晶体电路;龙门币; ;RMA70-24 "})), "Bilibili", catalog).unwrap();
        assert_eq!(purple.params["maacpfs"], json!({"shop": {"skip": ["技巧概要", "龙门币", "晶体电路", "RMA70-24"]}}), "a ticked box that is none of the entry's is left out");
        // The boxes in the words of the game's client.
        let (japanese, _) = build_task(&entry("MaaCPFS@IntelShop"), &options(json!({"skip": ["lmd", "battle_record", "skill_summary"], "custom": "合成玉"})), "YoStarJP", catalog).unwrap();
        assert_eq!(japanese.params["maacpfs"], json!({"shop": {"skip": ["龍門幣", "作戦記録", "アーツ学", "合成玉"]}}));
        let (dry, _) = build_task(&entry("MaaCPFS@IntelShop"), &options(json!({"skip": ["lmd"], "dry": true})), "Official", catalog).unwrap();
        assert_eq!(dry.params["maacpfs"], json!({"shop": {"skip": ["龙门币"], "dry": true}}));
        let many = (0..40).map(|number| format!("item{number}")).collect::<Vec<_>>().join(";");
        for (bad, field) in [(json!({"skip": "lmd"}), "options.skip"), (json!({"custom": 5}), "options.custom"), (json!({"custom": many}), "options.custom"), (json!({"custom": "x".repeat(61)}), "options.custom")] {
            assert_eq!(build_task(&entry("MaaCPFS@IntelShop"), &options(bad.clone()), "Official", catalog).unwrap_err().field.as_deref(), Some(field), "{bad}");
        }
        let (plain, count) = build_task(&entry("MiniGame@MaterialSynthesis@Begin"), &options(json!({})), "Official", catalog).unwrap();
        assert_eq!((count, plain.params.contains_key("maacpfs")), (0, false));
        assert_eq!(build_task(&entry("MiniGame@MaterialSynthesis@Begin"), &options(json!({"count": 1000})), "Official", catalog).unwrap_err().field.as_deref(), Some("options.count"));
        let (front, _) = build_task(&entry("MiniGame@SecretFront"), &options(json!({"ending": "B", "event": "x"})), "Official", catalog).unwrap();
        assert_eq!(front.params["task_names"], json!(["MiniGame@SecretFront@Begin@EndingB@x"]));
        let (rogue, _) = build_task(&entry("Roguelike"), &Map::new(), "Official", catalog).unwrap();
        assert_eq!((rogue.kind.as_str(), Value::Object(rogue.params)), ("Roguelike", catalog.task_defaults("Roguelike")));
    }
}
