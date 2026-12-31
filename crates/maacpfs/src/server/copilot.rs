//! 抄作业 (maa-webui DESIGN 7.3, its `copilot.py`): the 作业 codes of prts.plus, the 作业 files of a profile
//! (`copilot/<number>.json`), what the page shows of a 作业, and the task each of the three entries runs. Only a code's
//! number reaches a URL or a file name; everything prts.plus answers is untrusted: its shape is checked strictly, and
//! the summary for the page has bounded lengths.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime},
};

use serde_json::{Map, Value, json};

use super::{
    app::App,
    doc,
    error::{ApiError, ApiResult},
    install,
    log::Level,
    profile::Profile,
    render::{get_path, sent_params, set_path},
    requirements, resource,
    run::{self, Start},
};
use crate::prepare::Installation;

pub const DEFAULT_URL: &str = "https://prts.maa.plus";
const MAX_ID: i64 = 2_147_483_647;
pub const MAX_JOBS: usize = 50;
const MAX_ANSWER: u64 = 2 * 1024 * 1024;
const MAX_TILE_FILE: u64 = 8 * 1024 * 1024;
const FETCH_AT_ONCE: usize = 4;
const MAX_FILES: usize = 200;
const KEEP_SECONDS: u64 = 3600;
/// Beside the 作业 files: the copies a run reads.
const READY: &str = "ready";
const TITLE_MAX: usize = 120;
const DETAILS_MAX: usize = 600;
const NAME_MAX: usize = 40;
const OPERS_MAX: usize = 24;
const GROUPS_MAX: usize = 12;
const LIST_MAX: usize = 12;
const TYPES: [&str; 3] = ["Copilot", "SSSCopilot", "ParadoxCopilot"];

fn entry_label(kind: &str) -> &'static str {
    match kind {
        "SSSCopilot" => "保全派驻",
        "ParadoxCopilot" => "悖论模拟",
        _ => "理智作业",
    }
}

/// A load or a run the page explains in its own words: `code` names the case, `vars` what the words need.
fn error(status: u16, code: &str, message: impl Into<String>, vars: Value) -> ApiError {
    let mut error = ApiError::new(status, message).field("code").code(code);
    error.vars = vars.as_object().cloned().map(Box::new);
    error
}

/// (`job` or `set`, number) of a code, in the forms the GUI accepts: prts://s<id> and s<id> a set, prts://<id>,
/// maa://<id> and <id> a 作业, maa://<id>s an older set; the prefixes in any case.
pub fn parse_code(text: &Value) -> ApiResult<(&'static str, i64)> {
    let bad = || error(400, "bad_code", "not a 作业 code: use prts://12345 for a 作业 or prts://s12345 for a set (the 复制神秘代码 button of prts.plus)", json!({}));
    let text = text.as_str().filter(|text| text.len() <= 200).ok_or_else(bad)?.trim();
    let lower = text.to_ascii_lowercase();
    let (set, old, rest) = if let Some(rest) = lower.strip_prefix("prts://s") {
        (true, false, rest)
    } else if let Some(rest) = lower.strip_prefix("prts://") {
        (false, false, rest)
    } else if let Some(rest) = lower.strip_prefix("maa://") {
        (false, true, rest)
    } else if let Some(rest) = lower.strip_prefix('s') {
        (true, false, rest)
    } else {
        (false, false, lower.as_str())
    };
    let (digits, old_set) = match rest.strip_suffix('s') {
        Some(digits) => (digits, true),
        None => (rest, false),
    };
    if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|byte| byte.is_ascii_digit()) || (old_set && !old) {
        return Err(bad());
    }
    let number: i64 = digits.parse().map_err(|_| bad())?;
    if !(1..=MAX_ID).contains(&number) {
        return Err(bad());
    }
    Ok((if set || old_set { "set" } else { "job" }, number))
}

pub fn job_id(value: &Value) -> Option<i64> {
    doc::whole(value).filter(|number| (1..=MAX_ID).contains(number))
}

fn is_sss(content: &Map<String, Value>) -> bool {
    content.iter().any(|(key, value)| key.eq_ignore_ascii_case("type") && value == "SSS")
}

/// The 作业 itself, when it looks like one: an object with a stage, and the battle's actions unless it is 保全派驻.
fn check_content(content: Value) -> Result<Map<String, Value>, String> {
    let Value::Object(content) = content else {
        return Err("the 作业 is not a JSON object".into());
    };
    if !content.get("stage_name").and_then(Value::as_str).is_some_and(|stage| !stage.trim().is_empty() && stage.len() <= 200) {
        return Err("the 作业 names no stage".into());
    }
    if !is_sss(&content) && !content.get("actions").is_some_and(Value::is_array) {
        return Err("the 作业 has no actions".into());
    }
    for key in ["opers", "groups"] {
        if content.get(key).is_some_and(|value| !value.is_array()) {
            return Err(format!("the 作业's {key} is not a list"));
        }
    }
    if content.get("doc").is_some_and(|value| !value.is_object()) {
        return Err("the 作业's doc is not an object".into());
    }
    Ok(content)
}

fn job_from_answer(answer: &Value) -> Result<Map<String, Value>, String> {
    let content = answer["data"]["content"].as_str().ok_or("the answer holds no 作业")?;
    let parsed: Value = serde_json::from_str(content).map_err(|_| "the 作业 is not JSON")?;
    check_content(parsed)
}

fn set_from_answer(answer: &Value) -> Result<(String, String, Vec<i64>), String> {
    let data = &answer["data"];
    let ids = data["copilot_ids"].as_array().ok_or("the answer holds no list of 作业 numbers")?;
    let mut numbers: Vec<i64> = Vec::new();
    for item in ids {
        let number = job_id(item).ok_or("the answer holds no list of 作业 numbers")?;
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    Ok((data["name"].as_str().unwrap_or_default().to_owned(), data["description"].as_str().unwrap_or_default().to_owned(), numbers))
}

/// Text for the page: a string, line ends made plain, at most `limit` characters.
pub fn clip(value: &Value, limit: usize) -> String {
    let Some(text) = value.as_str() else {
        return String::new();
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim();
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let cut: String = text.chars().take(limit - 1).collect();
    format!("{}…", cut.trim_end())
}

fn opers(items: &Value, limit: usize) -> Vec<Value> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["name"].as_str().is_some_and(|name| !name.trim().is_empty()))
        .take(limit)
        .map(|item| {
            let skill = doc::whole(&item["skill"]).filter(|skill| (0..=3).contains(skill));
            json!({"name": clip(&item["name"], NAME_MAX), "skill": skill})
        })
        .collect()
}

/// A stage of the installed resource: its code, name and id.
#[derive(Clone, Debug, Default)]
pub struct StageInfo {
    pub code: String,
    pub name: Option<String>,
    pub stage_id: Option<String>,
}

/// Which entry runs a 作业, as the GUI tells them apart: 保全派驻 by its type, 悖论模拟 by a stage id `mem_…`.
fn kind_of(content: &Map<String, Value>, stage: Option<&StageInfo>) -> &'static str {
    if is_sss(content) {
        return "SSSCopilot";
    }
    let stage_id = stage.and_then(|stage| stage.stage_id.clone()).filter(|id| !id.is_empty()).unwrap_or_else(|| content.get("stage_name").and_then(Value::as_str).unwrap_or_default().to_owned());
    if stage_id.starts_with("mem_") { "ParadoxCopilot" } else { "Copilot" }
}

/// What the page shows of a 作业 (plain text, bounded).
fn summary(number: i64, content: &Map<String, Value>, stage: Option<&StageInfo>, operator: Option<(String, String)>) -> Value {
    let empty = json!({});
    let doc = content.get("doc").filter(|doc| doc.is_object()).unwrap_or(&empty);
    let difficulty = content.get("difficulty").and_then(doc::whole).filter(|level| (0..=3).contains(level)).unwrap_or(0);
    let mut result = json!({
        "id": number,
        "kind": kind_of(content, stage),
        "title": clip(&doc["title"], TITLE_MAX),
        "details": clip(&doc["details"], DETAILS_MAX),
        "stage": {
            "name": clip(content.get("stage_name").unwrap_or(&Value::Null), NAME_MAX),
            "code": stage.map(|stage| clip(&json!(stage.code), NAME_MAX)).unwrap_or_default(),
            "title": stage.and_then(|stage| stage.name.clone()).map(|name| clip(&json!(name), NAME_MAX)).unwrap_or_default(),
            "known": stage.is_some(),
        },
        "difficulty": difficulty,
        "opers": opers(content.get("opers").unwrap_or(&Value::Null), OPERS_MAX),
        "groups": content.get("groups").and_then(Value::as_array).into_iter().flatten().filter(|group| group["name"].is_string()).take(GROUPS_MAX).map(|group| json!({"name": clip(&group["name"], NAME_MAX), "opers": opers(&group["opers"], LIST_MAX)})).collect::<Vec<_>>(),
    });
    if is_sss(content) {
        let tool_men: Vec<Value> = content.get("tool_men").and_then(Value::as_object).into_iter().flatten().take(LIST_MAX).filter_map(|(role, count)| doc::whole(count).map(|count| json!({"role": clip(&json!(role), NAME_MAX), "count": count}))).collect();
        let equipment: Vec<Value> = content.get("equipment").and_then(Value::as_array).into_iter().flatten().take(LIST_MAX).filter(|item| item.is_string()).map(|item| json!(clip(item, NAME_MAX))).collect();
        result["sss"] = json!({"buff": clip(content.get("buff").unwrap_or(&Value::Null), NAME_MAX), "strategy": clip(content.get("strategy").unwrap_or(&Value::Null), NAME_MAX), "tool_men": tool_men, "equipment": equipment});
    }
    if let Some((zh, en)) = operator {
        result["operator"] = json!({"zh": clip(&json!(zh), NAME_MAX), "en": clip(&json!(en), NAME_MAX)});
    }
    result
}

fn mtime(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// A folder's file names, kept with the folder's modification time.
type Listings = Mutex<HashMap<PathBuf, (SystemTime, Vec<String>)>>;

/// The stage of a 作业 as maa-cli finds it: a file of `Arknights-Tile-Pos/` whose name starts with the stage id, the
/// last resource folder that has one winning; within a folder the stage's own file before a variant. The listings are
/// kept while their folder does not change.
pub fn find_stage(installation: &Installation, stage_name: &str) -> Option<StageInfo> {
    static LISTINGS: OnceLock<Listings> = OnceLock::new();
    if stage_name.is_empty() {
        return None;
    }
    let listings = LISTINGS.get_or_init(Mutex::default);
    let mut hit: Option<PathBuf> = None;
    for folder in resource::dirs(installation).into_iter().map(|folder| folder.join("Arknights-Tile-Pos")) {
        let Some((modified, _)) = mtime(&folder) else { continue };
        let names = {
            let mut cache = listings.lock().expect("tile listing lock");
            if cache.get(&folder).is_none_or(|(at, _)| *at != modified) {
                let mut names: Vec<String> = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.ends_with("json")).collect();
                names.sort();
                cache.insert(folder.clone(), (modified, names));
            }
            cache[&folder].1.iter().filter(|name| name.starts_with(stage_name)).cloned().collect::<Vec<_>>()
        };
        if names.is_empty() {
            continue;
        }
        let own = names.iter().find(|name| name.starts_with(&format!("{stage_name}-")) || name.starts_with(&format!("{stage_name}.")));
        hit = Some(folder.join(own.unwrap_or(&names[0])));
    }
    let hit = hit?;
    if std::fs::metadata(&hit).ok()?.len() > MAX_TILE_FILE {
        return None;
    }
    let tile = doc::read_json(&hit).ok()?;
    Some(StageInfo { code: tile["code"].as_str()?.to_owned(), name: tile["name"].as_str().map(str::to_owned), stage_id: tile["stageId"].as_str().map(str::to_owned) })
}

/// The operator a 悖论模拟 作业 is for: its stage id is `mem_<code name>_<n>`, the code name from battle_data.json's
/// `char_<number>_<code name>`.
fn paradox_operator(installation: &Installation, stage: Option<&StageInfo>, content: &Map<String, Value>) -> Option<(String, String)> {
    let stage_id = stage.and_then(|stage| stage.stage_id.clone()).filter(|id| !id.is_empty()).unwrap_or_else(|| content.get("stage_name").and_then(Value::as_str).unwrap_or_default().to_owned());
    if !stage_id.starts_with("mem_") || stage_id.chars().count() <= 6 {
        return None;
    }
    let code: String = stage_id.chars().skip(4).take(stage_id.chars().count() - 6).collect();
    let files: Vec<PathBuf> = resource::dirs(installation).iter().map(|folder| folder.join("battle_data.json")).collect();
    let data = files.iter().rev().find_map(|file| doc::read_json(file).ok())?;
    let mut keys: Vec<&String> = data["chars"].as_object()?.keys().collect();
    keys.sort();
    keys.into_iter().find_map(|key| {
        let (_, rest) = key.strip_prefix("char_")?.split_once('_')?;
        let character = &data["chars"][key.as_str()];
        let name = character["name"].as_str().filter(|name| !name.is_empty())?;
        (rest == code).then(|| (name.to_owned(), character["name_en"].as_str().filter(|name| !name.is_empty()).unwrap_or(name).to_owned()))
    })
}

/// The 作业 rows of an entry's options: `jobs`, rows of {"id", "raid"?}.
pub fn jobs_of(options: &Map<String, Value>, task_type: &str) -> ApiResult<Vec<(i64, bool)>> {
    let jobs = match options.get("jobs") {
        None | Some(Value::Null) => return Err(ApiError::invalid("no 作业 is loaded: paste a code from prts.plus and load it", "options.jobs")),
        Some(Value::Array(items)) if items.is_empty() => return Err(ApiError::invalid("no 作业 is loaded: paste a code from prts.plus and load it", "options.jobs")),
        Some(Value::Array(items)) if items.len() <= MAX_JOBS => items,
        Some(_) => return Err(ApiError::invalid(format!("options.jobs must be a list of at most {MAX_JOBS} 作业"), "options.jobs")),
    };
    let mut rows = Vec::new();
    for (index, row) in jobs.iter().enumerate() {
        let path = format!("options.jobs.{index}");
        let Some(map) = row.as_object().filter(|map| map.keys().all(|key| key == "id" || key == "raid")) else {
            return Err(ApiError::invalid(format!("{path} must be {{\"id\": <作业 number>, \"raid\": true|false}}"), path));
        };
        let id = job_id(map.get("id").unwrap_or(&Value::Null)).ok_or_else(|| ApiError::invalid(format!("{path} must be {{\"id\": <作业 number>, \"raid\": true|false}}"), &path))?;
        let raid = match map.get("raid") {
            None => false,
            Some(Value::Bool(raid)) => *raid,
            Some(_) => return Err(ApiError::invalid(format!("{path}.raid must be true or false"), format!("{path}.raid"))),
        };
        rows.push((id, raid && task_type == "Copilot"));
    }
    if task_type == "SSSCopilot" && rows.len() > 1 {
        return Err(ApiError::invalid("保全派驻 runs one 作业", "options.jobs"));
    }
    Ok(rows)
}

/// The params of the task (DESIGN 7.3): the options with their fields' defaults, pruned as every form's, then the 作业:
/// one is `filename`; several (or one 自动战斗 with 突袭) `copilot_list` items `{"id", "filename", "is_raid"}`, or
/// 悖论模拟's `list` of `{"id", "filename"}`.
pub fn task_params(task_type: &str, options: &Map<String, Value>, fields: &[Value], files: &HashMap<i64, PathBuf>) -> ApiResult<Map<String, Value>> {
    let jobs = jobs_of(options, task_type)?;
    let mut opts: Map<String, Value> = options.iter().filter(|(key, _)| *key != "jobs").map(|(key, value)| (key.clone(), value.clone())).collect();
    for field in fields {
        let key = field["key"].as_str().unwrap_or_default();
        if !key.is_empty() && get_path(&Value::Object(opts.clone()), key).is_none() {
            set_path(&mut opts, key, field.get("default").cloned().unwrap_or(Value::Null));
        }
    }
    let mut params = sent_params(&opts, fields);
    let path = |id: i64| json!(files.get(&id).map(|file| file.to_string_lossy().into_owned()).unwrap_or_default());
    if task_type == "ParadoxCopilot" {
        if jobs.len() == 1 {
            params.insert("filename".into(), path(jobs[0].0));
        } else {
            params.insert("list".into(), Value::Array(jobs.iter().enumerate().map(|(index, (id, _))| json!({"id": index, "filename": path(*id)})).collect()));
        }
        return Ok(params);
    }
    if task_type == "SSSCopilot" || (jobs.len() == 1 && !jobs[0].1) {
        params.insert("filename".into(), path(jobs[0].0));
        return Ok(params);
    }
    // MaaCore reads it for one 作业 only.
    params.remove("loop_times");
    params.insert("copilot_list".into(), Value::Array(jobs.iter().enumerate().map(|(index, (id, raid))| json!({"id": index, "filename": path(*id), "is_raid": raid})).collect()));
    Ok(params)
}

/// Every 作业 a stored option names, and every file of the folder a task of the list names by path.
pub fn referenced_ids(niuza_options: &Value, tasks: &[Value]) -> Vec<i64> {
    let mut found: Vec<i64> = niuza_options.as_object().into_iter().flatten().flat_map(|(_, options)| options["jobs"].as_array().cloned().unwrap_or_default()).filter_map(|row| job_id(&row["id"])).collect();
    for task in tasks {
        let text = task["params"].to_string();
        for (at, _) in text.match_indices("copilot") {
            let rest = &text[at + "copilot".len()..];
            let rest = rest.trim_start_matches(['/', '\\']);
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if rest[digits.len()..].starts_with(".json")
                && let Some(number) = job_id(&json!(digits.parse::<i64>().unwrap_or(0)))
            {
                found.push(number);
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The 作业 files of a profile and prts.plus.
pub struct Copilots {
    folder: PathBuf,
    url: String,
    write: Mutex<()>,
}

impl Copilots {
    pub fn new(folder: PathBuf, url: String) -> Self {
        Self { folder, url, write: Mutex::new(()) }
    }

    pub fn path(&self, number: i64) -> PathBuf {
        self.folder.join(format!("{number}.json"))
    }

    /// The copy of a 作业 that a run reads, its operators' requirements completed.
    fn ready_path(&self, number: i64) -> PathBuf {
        self.folder.join(READY).join(format!("{number}.json"))
    }

    /// One answer of prts.plus, its `status_code` 200 checked.
    fn get(&self, url: &str, number: i64, what: &str) -> ApiResult<Value> {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).timeout_connect(Some(Duration::from_secs(10))).max_redirects(0).http_status_as_error(false).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).build();
        let mut response = match ureq::Agent::new_with_config(config).get(url).header("Accept", "application/json").call() {
            Ok(response) => response,
            Err(ureq::Error::Timeout(_)) => return Err(error(504, "network", "prts.plus did not answer in time", json!({}))),
            Err(other) => return Err(error(502, "network", format!("cannot reach prts.plus ({})", other.to_string().split(':').next().unwrap_or_default()), json!({}))),
        };
        let status = response.status().as_u16();
        let set = what == "set";
        if status == 404 {
            return Err(error(404, "not_found", format!("prts.plus has no {what} {number}"), json!({"id": number, "set": set})));
        }
        if status != 200 {
            return Err(error(502, "invalid", format!("prts.plus answered HTTP {status}"), json!({"id": number})));
        }
        let body = response.body_mut().with_config().limit(MAX_ANSWER).read_to_vec().map_err(|_| error(502, "invalid", format!("prts.plus's answer for {what} {number} is larger than {} MiB", MAX_ANSWER / 1024 / 1024), json!({"id": number})))?;
        let answer: Value = serde_json::from_slice(&body).map_err(|_| error(502, "invalid", format!("prts.plus's answer for {what} {number} is not JSON"), json!({"id": number})))?;
        let code = &answer["status_code"];
        if code == 404 || (code == 200 && answer["data"].is_null()) {
            return Err(error(404, "not_found", format!("prts.plus has no {what} {number}"), json!({"id": number, "set": set})));
        }
        if code != 200 {
            let shown: String = code.to_string().chars().take(20).collect();
            return Err(error(502, "invalid", format!("prts.plus's answer for {what} {number} is not a 作业 (status_code {shown})"), json!({"id": number})));
        }
        Ok(answer)
    }

    fn fetch_job(&self, number: i64) -> ApiResult<Map<String, Value>> {
        let answer = self.get(&format!("{}/copilot/get/{number}", self.url), number, "作业")?;
        job_from_answer(&answer).map_err(|reason| error(502, "invalid", format!("prts.plus's 作业 {number} is not usable: {reason}"), json!({"id": number})))
    }

    fn check_url(&self) -> ApiResult<()> {
        if self.url.is_empty() {
            return Err(error(503, "not_configured", "no address of prts.plus is set (copilot_url in server.json)", json!({})));
        }
        Ok(())
    }

    fn store(&self, number: i64, content: &Map<String, Value>) -> ApiResult<()> {
        let _one = self.write.lock().expect("copilot write lock");
        doc::write_atomic(&self.path(number), Value::Object(content.clone()).to_string().as_bytes()).map_err(|error| ApiError::new(500, format!("cannot keep 作业 {number}: {error}")))
    }

    /// A stored 作业, or None when it is missing or not usable.
    pub fn read(&self, number: i64) -> Option<Map<String, Value>> {
        let path = self.path(number);
        if std::fs::metadata(&path).ok()?.len() > MAX_ANSWER {
            return None;
        }
        check_content(serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?).ok()
    }

    pub fn describe(&self, installation: Option<&Installation>, number: i64, content: &Map<String, Value>) -> Value {
        let stage_name = content.get("stage_name").and_then(Value::as_str).unwrap_or_default();
        let stage = installation.and_then(|installation| find_stage(installation, stage_name));
        let operator = match (installation, kind_of(content, stage.as_ref())) {
            (Some(installation), "ParadoxCopilot") => paradox_operator(installation, stage.as_ref(), content),
            _ => None,
        };
        summary(number, content, stage.as_ref(), operator)
    }

    pub fn summaries(&self, installation: Option<&Installation>, numbers: &[i64]) -> Value {
        let items: Map<String, Value> = numbers.iter().map(|number| (number.to_string(), self.read(*number).map(|content| self.describe(installation, *number, &content)).unwrap_or(Value::Null))).collect();
        json!({"items": items})
    }

    /// Above 200 files, the ones `keep` does not name and older than an hour go.
    pub fn prune(&self, keep: &[i64]) -> usize {
        let names: Vec<String> =
            std::fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.strip_suffix(".json").is_some_and(|stem| job_id(&json!(stem.parse::<i64>().unwrap_or(0))).is_some() && !stem.starts_with('0'))).collect();
        if names.len() <= MAX_FILES {
            return 0;
        }
        let mut removed = 0;
        for name in names {
            let number: i64 = name.trim_end_matches(".json").parse().unwrap_or(0);
            let path = self.folder.join(&name);
            let old = mtime(&path).is_some_and(|(modified, _)| modified.elapsed().is_ok_and(|age| age.as_secs() > KEEP_SECONDS));
            if !keep.contains(&number) && old && std::fs::remove_file(&path).is_ok() {
                let _ = std::fs::remove_file(self.ready_path(number));
                removed += 1;
            }
        }
        removed
    }

    fn check_kind(task_type: &str, kinds: &[(i64, String)]) -> ApiResult<()> {
        let mut distinct: Vec<&str> = kinds.iter().map(|(_, kind)| kind.as_str()).collect();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct == [task_type] {
            return Ok(());
        }
        if distinct.len() == 1 {
            let right = distinct[0];
            return Err(error(400, "wrong_kind", format!("this 作业 is for {} ({right}), not {}", entry_label(right), entry_label(task_type)), json!({"entry": right, "id": kinds[0].0})));
        }
        Err(error(400, "mixed_set", "the set mixes 作业 of different kinds; a battle list takes one kind", json!({})))
    }

    /// Downloads what a code names, checks that it is for this entry, keeps its files. Blocking.
    pub fn load(&self, installation: Option<&Installation>, task_type: &str, code: &Value) -> ApiResult<Value> {
        let (kind, number) = parse_code(code)?;
        if kind == "set" && task_type == "SSSCopilot" {
            return Err(error(400, "set_not_supported", "保全派驻 runs one 作业: a set cannot be used here", json!({})));
        }
        self.check_url()?;
        let mut about = None;
        let mut skipped = Vec::new();
        let contents: Vec<(i64, Map<String, Value>)> = if kind == "job" {
            vec![(number, self.fetch_job(number)?)]
        } else {
            let answer = self.get(&format!("{}/set/get?id={number}", self.url), number, "set")?;
            let (name, description, ids) = set_from_answer(&answer).map_err(|reason| error(502, "invalid", format!("prts.plus's set {number} is not usable: {reason}"), json!({"id": number})))?;
            if ids.is_empty() {
                return Err(error(400, "empty_set", format!("the set {number} holds no 作业"), json!({"id": number})));
            }
            if ids.len() > MAX_JOBS {
                return Err(error(400, "too_many", format!("the set holds {} 作业; a battle list takes at most {MAX_JOBS}", ids.len()), json!({"count": ids.len(), "max": MAX_JOBS})));
            }
            let mut fetched: Vec<(i64, ApiResult<Map<String, Value>>)> = Vec::new();
            for chunk in ids.chunks(FETCH_AT_ONCE) {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = chunk.iter().map(|item| (*item, scope.spawn(move || self.fetch_job(*item)))).collect();
                    for (item, handle) in handles {
                        fetched.push((item, handle.join().unwrap_or_else(|_| Err(ApiError::new(500, "a download failed")))));
                    }
                });
            }
            let mut found = Vec::new();
            for (item, result) in fetched {
                match result {
                    Ok(content) => found.push((item, content)),
                    // Deleted from prts.plus since it was put into the set; the GUI goes on too.
                    Err(failure) if failure.code.as_deref() == Some("not_found") => skipped.push(item),
                    Err(failure) => return Err(failure),
                }
            }
            if found.is_empty() {
                return Err(error(404, "not_found", format!("none of the 作业 of set {number} is on prts.plus any more"), json!({"id": number, "set": true})));
            }
            about = Some((name, description));
            found
        };
        let described: Vec<(i64, Value)> = contents.iter().map(|(item, content)| (*item, self.describe(installation, *item, content))).collect();
        Self::check_kind(task_type, &described.iter().map(|(item, summary)| (*item, summary["kind"].as_str().unwrap_or_default().to_owned())).collect::<Vec<_>>())?;
        let mut rows = Vec::new();
        for (item, summary) in &described {
            let difficulty = summary["difficulty"].as_i64().unwrap_or(0);
            if task_type != "Copilot" {
                rows.push(json!({"id": item}));
            } else if kind == "job" {
                rows.push(json!({"id": item, "raid": difficulty == 2}));
            } else {
                if difficulty & 1 != 0 || difficulty & 2 == 0 {
                    rows.push(json!({"id": item, "raid": false}));
                }
                if difficulty & 2 != 0 {
                    rows.push(json!({"id": item, "raid": true}));
                }
            }
        }
        if rows.len() > MAX_JOBS {
            return Err(error(400, "too_many", format!("the set gives {} battles; a battle list takes at most {MAX_JOBS}", rows.len()), json!({"count": rows.len(), "max": MAX_JOBS})));
        }
        for (item, content) in &contents {
            self.store(*item, content)?;
        }
        let items: Map<String, Value> = described.into_iter().map(|(item, summary)| (item.to_string(), summary)).collect();
        let set = about.map(|(name, description)| json!({"id": number, "name": clip(&json!(name), TITLE_MAX), "description": clip(&json!(description), DETAILS_MAX)})).unwrap_or(Value::Null);
        Ok(json!({"kind": kind, "jobs": rows, "items": items, "set": set, "skipped": skipped}))
    }

    /// The files of a run's 作业; one that is gone is downloaded again; every one must still be of the entry's kind.
    /// 理智作业 and 保全派驻, where MaaCore makes the squad: the run reads a copy with the operators' requirements completed
    /// (`requirements::complete`), written anew at every start; with the files come the lines about it for the log.
    pub fn files(&self, installation: Option<&Installation>, task_type: &str, numbers: &[i64]) -> ApiResult<(HashMap<i64, PathBuf>, Vec<String>)> {
        let mut files = HashMap::new();
        let mut kinds = Vec::new();
        let mut lines = Vec::new();
        let known = (task_type != "ParadoxCopilot").then(|| requirements::rarities(installation));
        for number in numbers {
            if files.contains_key(number) {
                continue;
            }
            let content = match self.read(*number) {
                Some(content) => content,
                None => {
                    self.check_url()?;
                    let content = self.fetch_job(*number)?;
                    self.store(*number, &content)?;
                    content
                }
            };
            kinds.push((*number, self.describe(installation, *number, &content)["kind"].as_str().unwrap_or_default().to_owned()));
            let path = match &known {
                Some(known) => {
                    let mut ready = content;
                    let changed = requirements::complete(&mut ready, known);
                    if !changed.is_empty() {
                        lines.push(format!("作业 {number}: the 精英 stage is completed from the other requirements: {}", changed.iter().map(|(name, stage)| format!("{name} 精{stage}")).collect::<Vec<_>>().join(", ")));
                    }
                    let path = self.ready_path(*number);
                    let _one = self.write.lock().expect("copilot write lock");
                    doc::write_atomic(&path, Value::Object(ready).to_string().as_bytes()).map_err(|error| ApiError::new(500, format!("cannot write the copy of 作业 {number} for the run: {error}")))?;
                    path
                }
                None => self.path(*number),
            };
            files.insert(*number, std::path::absolute(&path).unwrap_or(path));
        }
        Self::check_kind(task_type, &kinds)?;
        Ok((files, lines))
    }
}

/// `POST /api/copilot/load`: `{"entry", "code"}` exactly.
pub async fn load(app: &Arc<App>, profile: &Arc<Profile>, body: &Value) -> ApiResult<Value> {
    if let Some(name) = body.as_object().into_iter().flat_map(|map| map.keys()).find(|name| *name != "entry" && *name != "code") {
        return Err(ApiError::invalid(format!("unknown field {name}"), name.clone()));
    }
    let entry = copilot_entry(app, &body["entry"])?;
    let (copilots, installation, code, kind) = (profile.copilots.clone(), install::installed(&app.data).map(|installed| installed.installation), body["code"].clone(), entry["task_type"].as_str().unwrap_or_default().to_owned());
    let result = tokio::task::spawn_blocking(move || copilots.load(installation.as_ref(), &kind, &code)).await.map_err(|_| ApiError::new(500, "the download failed"))??;
    let (options, tasks) = {
        let store = profile.store.lock().await;
        (store.config()["niuza"]["options"].clone(), store.tasks().to_vec())
    };
    let mut keep = referenced_ids(&options, &tasks);
    keep.extend(result["items"].as_object().into_iter().flatten().filter_map(|(key, _)| key.parse::<i64>().ok()));
    let copilots = profile.copilots.clone();
    let _ = tokio::task::spawn_blocking(move || copilots.prune(&keep)).await;
    Ok(result)
}

fn copilot_entry(app: &App, value: &Value) -> ApiResult<Value> {
    value.as_str().and_then(|value| app.catalog.entry(value)).filter(|entry| entry["build"] == "copilot").cloned().ok_or_else(|| ApiError::invalid(format!("entry must be one of the 抄作业 entries ({})", TYPES.join(", ")), "entry"))
}

/// `GET /api/copilot/summary?ids=1,2`.
pub async fn summaries(app: &Arc<App>, profile: &Arc<Profile>, ids: Option<&str>) -> ApiResult<Value> {
    let mut numbers: Vec<i64> = Vec::new();
    for part in ids.filter(|text| !text.is_empty()).map(|text| text.split(',').collect::<Vec<_>>()).unwrap_or_default() {
        let number = (part.len() <= 10 && !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())).then(|| part.parse::<i64>().ok()).flatten().filter(|number| (1..=MAX_ID).contains(number));
        let number = number.ok_or_else(|| ApiError::invalid("ids must be 作业 numbers separated by commas", "ids"))?;
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    if numbers.is_empty() || numbers.len() > MAX_JOBS {
        return Err(ApiError::invalid("ids must name 1 to 50 作业", "ids"));
    }
    let (copilots, installation) = (profile.copilots.clone(), install::installed(&app.data).map(|installed| installed.installation));
    tokio::task::spawn_blocking(move || copilots.summaries(installation.as_ref(), &numbers)).await.map_err(|_| ApiError::new(500, "the summaries failed"))
}

/// A 抄作业 entry's run (DESIGN 7.3): the options are saved first, as for every entry, so a refused run keeps what the
/// page had; then the files of its 作业 (a missing one downloaded again) and the task of its type.
pub async fn start(app: &Arc<App>, profile: &Arc<Profile>, entry: &Value, options: &Map<String, Value>) -> ApiResult<Value> {
    let task_type = entry["task_type"].as_str().unwrap_or_default().to_owned();
    let value = entry["value"].as_str().unwrap_or_default().to_owned();
    let selected = if entry["page"] == "battle" { "selected_battle" } else { "selected" };
    let config = {
        let mut store = profile.store.lock().await;
        let saved = store.update_config(&json!({"niuza": {selected: value, "options": {value.as_str(): options}}}), &Value::Null, false)?;
        saved.map(|change| change.new).unwrap_or_else(|| store.config().clone())
    };
    let jobs = jobs_of(options, &task_type)?;
    let numbers: Vec<i64> = jobs.iter().map(|(id, _)| *id).collect();
    let (copilots, installation, kind) = (profile.copilots.clone(), install::installed(&app.data).map(|installed| installed.installation), task_type.clone());
    let (files, lines) = tokio::task::spawn_blocking(move || copilots.files(installation.as_ref(), &kind, &numbers)).await.map_err(|_| ApiError::new(500, "the 作业 files could not be read"))?.map_err(|failure| failure.field("options.jobs"))?;
    let fields: Vec<Value> = entry["fields"].as_array().cloned().unwrap_or_default();
    let params = task_params(&task_type, options, &fields, &files)?;
    let task = crate::protocol::Task { id: format!("niuza-{value}"), kind: task_type, name: String::new(), params };
    run::start(app, profile, &config, Start { kind: "niuza", label: value, tasks: vec![task], after: None, lines: lines.into_iter().map(|line| (Level::Info, line)).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        for (code, expected) in [("prts://12345", ("job", 12345)), ("PRTS://S77", ("set", 77)), ("s9", ("set", 9)), ("maa://5", ("job", 5)), ("maa://5s", ("set", 5)), (" 42 ", ("job", 42))] {
            assert_eq!(parse_code(&json!(code)).unwrap(), expected, "{code}");
        }
        for code in ["prts://5s", "x12", "0", "99999999999", "", "prts://"] {
            assert_eq!(parse_code(&json!(code)).unwrap_err().code.as_deref(), Some("bad_code"), "{code}");
        }
    }

    #[test]
    fn contents_and_summaries() {
        assert_eq!(check_content(json!({"stage_name": "1-7"})).unwrap_err(), "the 作业 has no actions");
        assert!(check_content(json!({"stage_name": "x", "Type": "SSS"})).is_ok());
        let content = check_content(json!({"stage_name": "mem_amiya_1", "actions": [], "difficulty": 2, "doc": {"title": "t".repeat(130)}, "opers": [{"name": "阿米娅", "skill": 9}]})).unwrap();
        let shown = summary(7, &content, None, Some(("阿米娅".into(), "Amiya".into())));
        assert_eq!(shown["kind"], "ParadoxCopilot");
        assert_eq!(shown["title"].as_str().unwrap().chars().count(), 120);
        assert_eq!(shown["opers"], json!([{"name": "阿米娅", "skill": null}]));
        assert_eq!(shown["operator"], json!({"zh": "阿米娅", "en": "Amiya"}));
        assert_eq!(clip(&json!("a\r\nb"), 10), "a\nb");
    }

    #[test]
    fn params_of_the_three_entries() {
        let files: HashMap<i64, PathBuf> = [(1, PathBuf::from("/c/1.json")), (2, PathBuf::from("/c/2.json"))].into();
        let options = |value: Value| value.as_object().unwrap().clone();
        let one = task_params("Copilot", &options(json!({"jobs": [{"id": 1}], "loop_times": 2})), &[], &files).unwrap();
        assert_eq!(Value::Object(one), json!({"loop_times": 2, "filename": "/c/1.json"}));
        let list = task_params("Copilot", &options(json!({"jobs": [{"id": 1, "raid": true}, {"id": 2}], "loop_times": 2})), &[], &files).unwrap();
        assert_eq!(Value::Object(list), json!({"copilot_list": [{"id": 0, "filename": "/c/1.json", "is_raid": true}, {"id": 1, "filename": "/c/2.json", "is_raid": false}]}));
        let paradox = task_params("ParadoxCopilot", &options(json!({"jobs": [{"id": 1}, {"id": 2}]})), &[], &files).unwrap();
        assert_eq!(paradox["list"][1], json!({"id": 1, "filename": "/c/2.json"}));
        assert_eq!(task_params("SSSCopilot", &options(json!({"jobs": [{"id": 1}, {"id": 2}]})), &[], &files).unwrap_err().message, "保全派驻 runs one 作业");
        assert_eq!(jobs_of(&options(json!({})), "Copilot").unwrap_err().field.as_deref(), Some("options.jobs"));
        assert_eq!(referenced_ids(&json!({"Copilot": {"jobs": [{"id": 3}]}}), &[json!({"params": {"filename": "/x/copilot/12.json"}})]), [3, 12]);
    }

    #[test]
    fn a_run_reads_the_completed_copy() {
        let folder = tempfile::tempdir().unwrap();
        let copilots = Copilots::new(folder.path().join("copilot"), String::new());
        let read = |path: &Path| serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap();
        let job = json!({"stage_name": "1-7", "actions": [], "opers": [{"name": "维什戴尔", "skill": 1, "requirements": {"level": 90}}, {"name": "陈", "skill": 3}], "groups": [{"name": "奶", "opers": [{"name": "闪灵", "skill": 2, "requirements": {"elite": 1, "skill_level": 10}}]}]});
        copilots.store(7, job.as_object().unwrap()).unwrap();
        copilots.store(8, json!({"stage_name": "mem_amiya_1", "actions": [], "opers": [{"name": "阿米娅", "skill": 3}]}).as_object().unwrap()).unwrap();

        // 理智作业: the copy, with a line for what is compared from now on; not for the stage that only repeats the skill.
        let (files, lines) = copilots.files(None, "Copilot", &[7, 7]).unwrap();
        assert_eq!(files[&7], std::path::absolute(folder.path().join("copilot/ready/7.json")).unwrap());
        assert_eq!(lines, ["作业 7: the 精英 stage is completed from the other requirements: 维什戴尔 精2, 闪灵 精2"]);
        let ready = read(&files[&7]);
        assert_eq!((&ready["opers"][0]["requirements"], &ready["opers"][1]["requirements"], &ready["groups"][0]["opers"][0]["requirements"]), (&json!({"level": 90, "elite": 2}), &json!({"elite": 2}), &json!({"elite": 2, "skill_level": 10})));
        assert_eq!(read(&copilots.path(7)), job, "the 作业 as prts.plus gave it stays");
        // 悖论模拟 makes no squad: the 作业 itself.
        let (files, lines) = copilots.files(None, "ParadoxCopilot", &[8]).unwrap();
        assert_eq!((files[&8].clone(), lines.is_empty(), folder.path().join("copilot/ready/8.json").exists()), (std::path::absolute(copilots.path(8)).unwrap(), true, false));
        assert_eq!(copilots.files(None, "Copilot", &[8]).unwrap_err().code.as_deref(), Some("wrong_kind"));
    }
}
