//! Our task files, generated for every run from the resource installed at that moment and loaded after every other
//! layer (SPEC 3.1), as maa-webui generates them (its `waits.py` and `permits.py`, DESIGN 5 and 9.7):
//!
//! - the longer waits for the game's server: the steps that tap something which changes the account on the server and
//!   then only look for the next screen look longer for it;
//! - the reading of the recruitment permits: on the 公开招募 page, which every Recruit task passes, MaaCore reads the
//!   number in the top row without a tap of its own;
//! - the 获得物资 popup of the mail, closed where MAA's own steps only look for the way home (not in maa-webui);
//! - MAA's own fixes of its task files that came after the package installed, word for word, each only while the
//!   installed task is still as it was before the fix (`FIXES`; the user's choice, 2026-12-29);
//! - MAA's swipes along the support list, moved up from the screen's lower edge (`support_swipes`; the user's choice,
//!   2026-12-31).
//!
//! The tasks are merged as MaaCore's TaskData does it, so a step that an update changes is followed by itself, and one
//! that no longer qualifies is left out. maa-cli loaded the client's own folders after the web UI's file; ours load
//! last, so nothing overrides them.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::resource;
use crate::prepare::Installation;

pub type Tasks = Map<String, Value>;

/// One look is MaaCore's task delay and a screenshot, about 0.7 s, so about 30 s.
pub const WAIT_LOOKS: i64 = 40;
/// The steps that get a longer wait (MaaCore v6.23.4: 21 looks, about 14 s, or fewer where its code asks for fewer).
pub const STEPS: &[&str] = &[
    "MiniGame@MaterialSynthesis@Start",
    "VisitNext",
    "VisitNextOcr",
    "OperProgress@LevelUpPageConfirm",
    "OperProgress@EliteUpPageConfirm",
    "GreenTicket@Store@Purchase",
    "GreenTicket@Store@SecondFloorPurchase",
    "YellowTicket@Store@Purchase",
    "RedTicket@Store@Purchase",
    "SS@Store@Purchase",
    "RA@Store@Purchase",
    "OrundumActivitiesConfirm",
    "MiningActivityConfirm",
    "SpecialAccessActivitiesConfirm",
    "SignInEventClaim",
];
pub const WAIT_PREFIX: &str = "MaaCPFSWait-";
const TAPS: [&str; 2] = ["ClickSelf", "ClickRect"];
/// MaaCore's own waits for the band ("正在提交", the loading triangle); a step with one needs nothing.
const BANDS: [&str; 2] = ["LoadingText", "LoadingIcon"];
const MAX_DEPTH: usize = 64;

pub const RECRUIT_BEGIN: &str = "RecruitBegin";
pub const RECRUIT_FLAG: &str = "RecruitFlag";
/// MaaCore's own base task for numbers; the reading inherits it, hot updates included.
pub const NUMBER: &str = "NumberOcrReplace";
/// 开始招募 on a slot's tags: each tap starts a recruitment and uses one permit.
pub const RECRUIT_CONFIRM: &str = "RecruitConfirm";
pub const PERMITS_PAGE: &str = "MaaCPFSPermitsPage";
pub const PERMITS_COUNT: &str = "MaaCPFSPermitsCount";
pub const PERMITS_END: &str = "MaaCPFSPermitsEnd";
/// The number in the page's top row at 1280x720.
const PERMITS_ROI: [i64; 4] = [760, 10, 140, 60];
/// What decides what an OcrDetect task recognises; the page step takes RecruitFlag's as they are.
const RECOGNITION: [&str; 12] = ["algorithm", "text", "roi", "fullMatch", "isAscii", "withoutDet", "useRaw", "binThreshold", "ocrReplace", "replaceFull", "orderBy", "cache"];
/// Fields of the number's base task that would make the reading do more than read.
const FLOW: [&str; 6] = ["sub", "subErrorIgnored", "onErrorNext", "exceededNext", "reduceOtherTimes", "maxTimes"];

/// Taken for "all mail collected" by its icon, which can show a moment before the 获得物资 popup opens (seen on the PC
/// client, 2026-12-24): its next steps do not know the popup, and 领取奖励 ended there.
pub const MAIL_DONE: &str = "ReceivedAllMail";
/// Closes that popup in the 信用商店: found by the icon above its title, tapped at the button below.
pub const ITEMS_POPUP: &str = "CreditShop-Bought";
pub const MAIL_ITEMS: &str = "MaaCPFSMailItems";

/// MAA's swipes along the support list of 借助战: each starts and ends at y 680 of 720, in the strip where a device
/// with a hidden navigation bar keeps it (a redroid container: the lowest 96 rows at density 320). There the swipe
/// makes the bar slide in over the game, and MaaCore recognises no support unit under it, so nobody is borrowed (seen
/// 2026-12-31).
pub const SUPPORT_SWIPES: [&str; 3] = ["SupportList-MoveToHead", "SupportList-MoveRight", "SupportList-MoveLeft"];
/// From this row down a swipe counts as one along the lower edge.
const EDGE_FROM: i64 = 600;
/// Where such a swipe goes instead, on the cards of the list, which scrolls the same from there (tried on a device).
pub const SWIPE_ROW: i64 = 420;

/// One of MAA's fixes: the field of one task as MAA corrected it.
struct Fix {
    /// The client type whose own layers have the task; None for all.
    client: Option<&'static str>,
    task: &'static str,
    key: &'static str,
    /// The corrected field, from the task as installed (its fields with those it inherits); None when the task has the
    /// fix already or does not look as the fix expects.
    fixed: fn(&Map<String, Value>) -> Option<Value>,
}

/// MAA's own fixes of its task files, made after the package installed (v6.24.0-beta.1) and taken as MAA made them,
/// until an installed package of MAA has them; MAA's data is otherwise MAA's to fix, and nothing else of it is changed.
/// Each is left out by itself as soon as the installed resource has it; delete its entry once MAA's package does.
const FIXES: &[Fix] = &[
    // MAA #19836, 生息演算: 丰饶灌木林 read as 饶潜木.
    Fix { client: None, task: "Tales@RA@ClickShrubberyGalore", key: "ocrReplace", fixed: |task| replace_added(task.get("ocrReplace")?, [".*灌木.*", "丰饶灌木林"], ["^饶潜木$", "丰饶灌木林"]) },
    // MAA's commit "increase StageGuidance match threshold", 自动肉鸽 界园: 指点迷津.
    Fix { client: None, task: "JieGarden@Roguelike@StageGuidance", key: "templThreshold", fixed: |task| (task.get("method") == Some(&json!("HSVCount")) && !task.contains_key("templThreshold")).then(|| json!(0.9)) },
    // MAA #19832, 自动肉鸽 on the Korean client: 坎诺特.
    Fix { client: Some("YoStarKR"), task: "BlackFlow@Roguelike@EnteredPageClassification", key: "ocrReplace", fixed: |task| replace_changed(task.get("ocrReplace")?, [".*캔.$", "坎诺特"], [".*캔.?$", "坎诺特"]) },
];

/// A task name as it stands in a list; anything else is an expression (#self, A#next, A*3, A+B, ...).
fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|character| character.is_whitespace() || ",(){}#*+^".contains(character))
}

fn json_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            json_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "json") {
            found.push(path);
        }
    }
}

/// The tasks of one `resource` folder as MaaCore reads them: every .json under `tasks/`, else `tasks.json`.
pub fn read_layer(folder: &Path) -> Result<Tasks, String> {
    let mut files = Vec::new();
    if folder.join("tasks").is_dir() {
        json_files(&folder.join("tasks"), &mut files);
        files.sort();
    } else if folder.join("tasks.json").is_file() {
        files.push(folder.join("tasks.json"));
    }
    let mut found = Tasks::new();
    for file in files {
        let bytes = std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        let document: Value = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).map_err(|error| format!("{}: {error}", file.display()))?;
        let Value::Object(tasks) = document else {
            return Err(format!("{}: not an object of tasks", file.display()));
        };
        if !tasks.values().all(Value::is_object) {
            return Err(format!("{}: not an object of tasks", file.display()));
        }
        found.extend(tasks);
    }
    Ok(found)
}

/// A later layer over the earlier ones, as MaaCore's TaskData::lazy_parse: a task with `baseTask` replaces the earlier
/// one (`#none` drops the key), any other replaces only the fields it names.
pub fn merge(tasks: &mut Tasks, layer: Tasks) {
    for (name, task) in layer {
        let Value::Object(task) = task else { continue };
        if task.contains_key("baseTask") {
            let kept: Map<String, Value> = task.into_iter().filter(|(key, value)| !(key == "baseTask" && value == "#none")).collect();
            tasks.insert(name, Value::Object(kept));
        } else {
            let mut merged = tasks.get(&name).and_then(Value::as_object).cloned().unwrap_or_default();
            merged.extend(task);
            tasks.insert(name, Value::Object(merged));
        }
    }
}

/// The task a task inherits from and the prefix it adds: its `baseTask`, else for `A@B` the first part after an `@`
/// that is a task of its own.
pub fn base_of(tasks: &Tasks, name: &str) -> Option<(String, String)> {
    if let Some(base) = tasks.get(name).and_then(|task| task["baseTask"].as_str()) {
        return Some((base.to_owned(), String::new()));
    }
    name.match_indices('@').map(|(at, _)| at).find(|at| tasks.contains_key(&name[at + 1..])).map(|at| (name[at + 1..].to_owned(), name[..at].to_owned()))
}

/// TaskData::append_prefix: `prefix@name`, except for names that already have the prefix as one of their parts.
pub fn with_prefix(names: Vec<String>, prefix: &str) -> Vec<String> {
    let prefix = prefix.strip_suffix('@').unwrap_or(prefix);
    if prefix.is_empty() {
        return names;
    }
    names
        .into_iter()
        .map(|name| {
            let parts: Vec<&str> = name.split('@').collect();
            if parts[..parts.len() - 1].contains(&prefix) {
                name
            } else if name.is_empty() || name.starts_with('#') {
                format!("{prefix}{name}")
            } else {
                format!("{prefix}@{name}")
            }
        })
        .collect()
}

/// A list field (`next`, `onErrorNext`) as MaaCore gives it to the task: its own, else its base's with the prefix.
pub fn task_list(tasks: &Tasks, name: &str, key: &str) -> Result<Vec<String>, String> {
    fn walk(tasks: &Tasks, name: &str, key: &str, depth: usize) -> Result<Vec<String>, String> {
        if depth > MAX_DEPTH {
            return Err(format!("{name}: its base tasks go round in a circle"));
        }
        if let Some(value) = tasks.get(name).and_then(|task| task.get(key)) {
            let list = value.as_array().filter(|items| items.iter().all(Value::is_string)).ok_or_else(|| format!("{name}: {key} is not a list of task names"))?;
            return Ok(list.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect());
        }
        match base_of(tasks, name) {
            None => Ok(Vec::new()),
            Some((base, prefix)) => Ok(with_prefix(walk(tasks, &base, key, depth + 1)?, &prefix)),
        }
    }
    walk(tasks, name, key, 0)
}

/// Any other field: its own, else its base's, else MaaCore's default.
pub fn field(tasks: &Tasks, name: &str, key: &str, default: Value) -> Result<Value, String> {
    let mut name = name.to_owned();
    for _ in 0..MAX_DEPTH {
        if let Some(value) = tasks.get(&name).and_then(|task| task.get(key)) {
            return Ok(value.clone());
        }
        match base_of(tasks, &name) {
            Some((base, _)) => name = base,
            None => return Ok(default),
        }
    }
    Err(format!("{name}: its base tasks go round in a circle"))
}

fn waits_for_band(tasks: &Tasks, name: &str) -> bool {
    let mut name = name.to_owned();
    for _ in 0..MAX_DEPTH {
        if BANDS.contains(&name.as_str()) {
            return true;
        }
        match base_of(tasks, &name) {
            Some((base, _)) => name = base,
            None => return false,
        }
    }
    false
}

/// Why a step gets no longer wait, None when it qualifies.
fn wait_problem(tasks: &Tasks, step: &str, names: &[&str]) -> Result<Option<String>, String> {
    if !tasks.contains_key(step) {
        return Ok(Some("not in the resource".into()));
    }
    if !TAPS.iter().any(|tap| field(tasks, step, "action", json!("DoNothing")).map(|action| action == *tap).unwrap_or(false)) {
        return Ok(Some("it no longer taps".into()));
    }
    let nexts = task_list(tasks, step, "next")?;
    if nexts.is_empty() {
        return Ok(Some("no next screen to look for".into()));
    }
    for name in &nexts {
        if !plain_name(name) {
            return Ok(Some(format!("{name} in its next is an expression")));
        }
        if !tasks.contains_key(name) && base_of(tasks, name).is_none() {
            return Ok(Some(format!("{name} in its next is not a task")));
        }
        if field(tasks, name, "algorithm", json!("MatchTemplate"))? == "JustReturn" {
            return Ok(Some(format!("{name} in its next is no recognition (JustReturn)")));
        }
        if field(tasks, name, "action", json!("DoNothing"))? == "Stop" {
            return Ok(Some(format!("{name} in its next stops the chain")));
        }
        if waits_for_band(tasks, name) {
            return Ok(Some(format!("it waits for the game's band itself ({name})")));
        }
    }
    if let Some(name) = task_list(tasks, step, "onErrorNext")?.iter().find(|name| !plain_name(name)) {
        return Ok(Some(format!("{name} in its onErrorNext is an expression")));
    }
    if names.iter().any(|name| tasks.contains_key(*name)) {
        return Ok(Some(format!("{} is a task of the resource already", names.join(" or "))));
    }
    Ok(None)
}

/// The overrides and wait tasks for the steps that qualify. A step's `next` becomes its own next tasks plus a first look
/// that sets the loop's count back (MaaCore counts a task's runs per ProcessTask, and one ProcessTask can tap a step many
/// times), then up to `looks - 1` more looks; each look takes the step's own next screens first, so the wait ends as soon
/// as one shows. The step's `onErrorNext` goes along, because MaaCore takes it from the task that ran last.
pub fn waits(tasks: &Tasks, looks: i64) -> Tasks {
    let mut generated = Tasks::new();
    for step in STEPS {
        let first = format!("{WAIT_PREFIX}{}", step.replace('@', "-"));
        let looped = format!("{first}-Loop");
        let problem = match wait_problem(tasks, step, &[&first, &looped]) {
            Ok(problem) => problem.or_else(|| generated.contains_key(&first).then(|| format!("{first} is generated twice"))),
            Err(reason) => Some(reason),
        };
        if problem.is_some() {
            continue;
        }
        let (Ok(nexts), Ok(errors)) = (task_list(tasks, step, "next"), task_list(tasks, step, "onErrorNext")) else {
            continue;
        };
        let with = |last: &str| {
            let mut list = nexts.clone();
            list.push(last.to_owned());
            list
        };
        generated.insert((*step).to_owned(), json!({"next": with(&first)}));
        let mut first_task = json!({"algorithm": "JustReturn", "reduceOtherTimes": [format!("{looped}*{}", looks - 1)], "next": with(&looped)});
        let mut loop_task = json!({"algorithm": "JustReturn", "maxTimes": looks - 1, "next": with(&looped), "exceededNext": nexts});
        if !errors.is_empty() {
            first_task["onErrorNext"] = json!(errors);
            loop_task["onErrorNext"] = json!(errors);
        }
        generated.insert(first, first_task);
        generated.insert(looped, loop_task);
    }
    generated
}

fn is_doc(key: &str) -> bool {
    key == "doc" || key == "Doc" || key.ends_with("_doc") || key.ends_with("_Doc")
}

/// A task's fields with those it inherits, without `baseTask` and documentation.
fn effective(tasks: &Tasks, name: &str) -> Result<Map<String, Value>, String> {
    let mut chain = Vec::new();
    let mut current = name.to_owned();
    for depth in 0..=MAX_DEPTH {
        if depth == MAX_DEPTH {
            return Err(format!("{current}: its base tasks go round in a circle"));
        }
        chain.push(tasks.get(&current).and_then(Value::as_object).cloned().unwrap_or_default());
        match base_of(tasks, &current) {
            Some((base, _)) => current = base,
            None => break,
        }
    }
    let mut fields = Map::new();
    for task in chain.into_iter().rev() {
        fields.extend(task);
    }
    Ok(fields.into_iter().filter(|(key, _)| key != "baseTask" && !is_doc(key)).collect())
}

/// Why no reading of the permits is generated, None when it is.
fn permits_problem(tasks: &Tasks) -> Result<Option<String>, String> {
    if !tasks.contains_key(RECRUIT_BEGIN) {
        return Ok(Some(format!("{RECRUIT_BEGIN} is not in the resource")));
    }
    if task_list(tasks, RECRUIT_BEGIN, "next")?.iter().filter(|name| *name == RECRUIT_FLAG).count() != 1 {
        return Ok(Some(format!("{RECRUIT_FLAG} is not once in the next of {RECRUIT_BEGIN}")));
    }
    if !tasks.contains_key(RECRUIT_FLAG) {
        return Ok(Some(format!("{RECRUIT_FLAG} is not in the resource")));
    }
    let flag = effective(tasks, RECRUIT_FLAG)?;
    if flag.get("algorithm") != Some(&json!("OcrDetect")) || flag.get("action") != Some(&json!("Stop")) {
        return Ok(Some(format!("{RECRUIT_FLAG} is not an OcrDetect that stops")));
    }
    if !flag.get("text").and_then(Value::as_array).is_some_and(|text| !text.is_empty() && text.iter().all(|item| item.as_str().is_some_and(|item| !item.is_empty()))) {
        return Ok(Some(format!("{RECRUIT_FLAG} has no text to look for")));
    }
    let mut extra: Vec<&String> = flag.keys().filter(|key| !RECOGNITION.contains(&key.as_str()) && *key != "action").collect();
    extra.sort();
    if !extra.is_empty() {
        return Ok(Some(format!("{RECRUIT_FLAG} has fields the page step would not take: {}", extra.iter().map(|key| key.as_str()).collect::<Vec<_>>().join(", "))));
    }
    if !tasks.contains_key(NUMBER) {
        return Ok(Some(format!("{NUMBER} is not in the resource")));
    }
    let number = effective(tasks, NUMBER)?;
    if number.get("algorithm") != Some(&json!("OcrDetect")) || number.get("text").unwrap_or(&json!([])) != &json!([]) {
        return Ok(Some(format!("{NUMBER} does not read any number")));
    }
    let mut flow: Vec<&str> = FLOW.iter().copied().filter(|key| number.contains_key(*key)).collect();
    flow.sort_unstable();
    if !flow.is_empty() {
        return Ok(Some(format!("{NUMBER} has {}", flow.join(", "))));
    }
    if let Some(taken) = [PERMITS_PAGE, PERMITS_COUNT, PERMITS_END].iter().find(|name| tasks.contains_key(**name)) {
        return Ok(Some(format!("{taken} is a task of the resource already")));
    }
    Ok(None)
}

/// RecruitBegin's next with RecruitFlag replaced, at its place, by a page step that recognises the page exactly as
/// RecruitFlag does but does nothing; it leads to the reading, which does nothing either, then to RecruitFlag, so the
/// chain goes on as before. Nothing when the resource is not as expected.
pub fn permits(tasks: &Tasks) -> Tasks {
    if !matches!(permits_problem(tasks), Ok(None)) {
        return Tasks::new();
    }
    let (Ok(flag), Ok(nexts)) = (effective(tasks, RECRUIT_FLAG), task_list(tasks, RECRUIT_BEGIN, "next")) else {
        return Tasks::new();
    };
    let mut page: Map<String, Value> = RECOGNITION.iter().filter_map(|key| flag.get(*key).map(|value| ((*key).to_owned(), value.clone()))).collect();
    page.insert("action".into(), json!("DoNothing"));
    page.insert("next".into(), json!([PERMITS_COUNT, RECRUIT_FLAG, PERMITS_END]));
    let begin: Vec<String> = nexts.into_iter().map(|name| if name == RECRUIT_FLAG { PERMITS_PAGE.to_owned() } else { name }).collect();
    let mut generated = Tasks::new();
    generated.insert(RECRUIT_BEGIN.into(), json!({"next": begin}));
    generated.insert(PERMITS_PAGE.into(), Value::Object(page));
    generated.insert(PERMITS_COUNT.into(), json!({"baseTask": NUMBER, "roi": PERMITS_ROI, "action": "DoNothing", "next": [RECRUIT_FLAG, PERMITS_END]}));
    generated.insert(PERMITS_END.into(), json!({"algorithm": "JustReturn", "action": "Stop"}));
    generated
}

/// The popup of the mail's items as the last thing MAIL_DONE looks for, and after it what MAIL_DONE looks for itself.
/// Nothing when the resource has no such steps, or MAIL_DONE goes on in any case or knows the popup by now.
pub fn mail(tasks: &Tasks) -> Tasks {
    let Ok(nexts) = task_list(tasks, MAIL_DONE, "next") else { return Tasks::new() };
    let taps = field(tasks, ITEMS_POPUP, "action", Value::Null).is_ok_and(|action| action == "ClickRect");
    let icon = |name: &str| field(tasks, name, "template", Value::Null).unwrap_or_default();
    let known = |name: &String| field(tasks, name, "algorithm", Value::Null).is_ok_and(|algorithm| algorithm == "JustReturn") || (icon(name) != Value::Null && icon(name) == icon(ITEMS_POPUP));
    if nexts.is_empty() || !taps || icon(ITEMS_POPUP) == Value::Null || tasks.contains_key(MAIL_ITEMS) || nexts.iter().any(known) {
        return Tasks::new();
    }
    let popup = [MAIL_ITEMS.to_owned()];
    let (after, looked_for) = ([&popup[..], &nexts].concat(), [&nexts, &popup[..]].concat());
    let mut generated = Tasks::new();
    generated.insert(MAIL_ITEMS.into(), json!({"baseTask": ITEMS_POPUP, "next": after}));
    generated.insert(MAIL_DONE.into(), json!({"next": looked_for}));
    generated
}

/// An `ocrReplace` list with `entry` right after `after`; None when `after` is not in it or `entry`'s pattern is.
fn replace_added(list: &Value, after: [&str; 2], entry: [&str; 2]) -> Option<Value> {
    let mut list = list.as_array()?.clone();
    if list.iter().any(|item| item[0] == entry[0]) {
        return None;
    }
    let at = list.iter().position(|item| *item == json!(after))?;
    list.insert(at + 1, json!(entry));
    Some(Value::Array(list))
}

/// An `ocrReplace` list with `old` changed into `new` in its place; None when `old` is not in it.
fn replace_changed(list: &Value, old: [&str; 2], new: [&str; 2]) -> Option<Value> {
    let mut list = list.as_array()?.clone();
    let at = list.iter().position(|item| *item == json!(old))?;
    list[at] = json!(new);
    Some(Value::Array(list))
}

/// For each of MAA's fixes that the installed task still lacks, the task with only the corrected field: with no
/// `baseTask`, MaaCore merges it into the installed task.
pub fn fixes(tasks: &Tasks, client_type: &str) -> Tasks {
    let mut generated = Tasks::new();
    for fix in FIXES {
        if fix.client.is_some_and(|client| client != client_type) || !tasks.contains_key(fix.task) {
            continue;
        }
        if let Some(value) = effective(tasks, fix.task).ok().as_ref().and_then(fix.fixed) {
            generated.insert(fix.task.to_owned(), Value::Object(Map::from_iter([(fix.key.to_owned(), value)])));
        }
    }
    generated
}

/// The swipes of SUPPORT_SWIPES that still run along the lower edge, with both their ends moved up to SWIPE_ROW; with
/// no `baseTask`, MaaCore merges the two fields into the installed task. Nothing for one that is gone, is no swipe, or
/// lies elsewhere by now.
pub fn support_swipes(tasks: &Tasks) -> Tasks {
    let mut generated = Tasks::new();
    for name in SUPPORT_SWIPES {
        let Some(task) = tasks.contains_key(name).then(|| effective(tasks, name).ok()).flatten() else { continue };
        if task.get("action") != Some(&json!("Swipe")) {
            continue;
        }
        let moved = |key: &str| {
            let rect: Vec<i64> = task.get(key)?.as_array()?.iter().map(Value::as_i64).collect::<Option<_>>()?;
            (rect.len() == 4 && rect[1] >= EDGE_FROM).then(|| json!([rect[0], SWIPE_ROW, rect[2], rect[3]]))
        };
        if let (Some(from), Some(to)) = (moved("specificRect"), moved("rectMove")) {
            generated.insert(name.to_owned(), json!({"specificRect": from, "rectMove": to}));
        }
    }
    generated
}

/// The tasks as MaaCore has them for the client type: the resource folders in its order, then the client's own.
pub fn load(installation: &Installation, client_type: &str) -> Result<Tasks, String> {
    let folders = resource::dirs(installation);
    let mut layers = folders.clone();
    if !matches!(client_type, "Official" | "Bilibili" | "") {
        layers.extend(folders.iter().map(|folder| folder.join("global").join(client_type).join("resource")));
    }
    let mut tasks = Tasks::new();
    for layer in layers {
        merge(&mut tasks, read_layer(&layer)?);
    }
    Ok(tasks)
}

/// Writes the files of a run into the profile's layer (`generated/resource/tasks/`), removes the ones it does not get,
/// and the folders when they are left empty. Returns the warning for the log, when the resource could not be read.
pub fn write(layer: &Path, installation: &Installation, client_type: &str, with_permits: bool) -> (bool, Option<String>) {
    let folder = layer.join("resource/tasks");
    let (generated, warning) = match load(installation, client_type) {
        Ok(tasks) => ([("waits.json", waits(&tasks, WAIT_LOOKS)), ("mail.json", mail(&tasks)), ("permits.json", if with_permits { permits(&tasks) } else { Tasks::new() }), ("fixes.json", fixes(&tasks, client_type)), ("swipes.json", support_swipes(&tasks))], None),
        Err(reason) => (
            [("waits.json", Tasks::new()), ("mail.json", Tasks::new()), ("permits.json", Tasks::new()), ("fixes.json", Tasks::new()), ("swipes.json", Tasks::new())],
            Some(format!("cannot read the resource's tasks, so this run does not wait longer for the game's server nor read the recruitment permits: {reason}")),
        ),
    };
    let mut reading = false;
    for (name, tasks) in generated {
        let file = folder.join(name);
        if tasks.is_empty() {
            let _ = std::fs::remove_file(&file);
            continue;
        }
        reading |= name == "permits.json";
        let text = serde_json::to_string_pretty(&Value::Object(tasks)).unwrap_or_default();
        if let Err(error) = super::doc::write_atomic(&file, text.as_bytes()) {
            return (false, Some(format!("cannot write {}: {error}", file.display())));
        }
    }
    let _ = std::fs::remove_dir(&folder);
    let _ = std::fs::remove_dir(layer.join("resource"));
    (reading, warning)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tasks(value: Value) -> Tasks {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn layers_merge_as_maacore_s() {
        let mut merged = tasks(json!({"A": {"algorithm": "OcrDetect", "text": ["x"], "next": ["B"]}, "B": {"action": "ClickSelf"}}));
        merge(&mut merged, tasks(json!({"A": {"next": ["C"]}, "B": {"baseTask": "#none", "roi": [1, 2, 3, 4]}})));
        assert_eq!(merged["A"], json!({"algorithm": "OcrDetect", "text": ["x"], "next": ["C"]}));
        assert_eq!(merged["B"], json!({"roi": [1, 2, 3, 4]}));
    }

    #[test]
    fn the_mail_s_popup_is_closed() {
        let resource = json!({
            "ReceivedAllMail": {"method": "HSVCount", "next": ["ReceivedAllMail@LoadingText", "Home@ReturnButtons#next"]},
            "LoadingText": {"algorithm": "OcrDetect"},
            "CreditShop-Bought": {"template": "ItemObtainedIcon.png", "action": "ClickRect", "next": ["CreditShop-Bought", "Stop"]},
        });
        let made = mail(&tasks(resource.clone()));
        assert_eq!(made[MAIL_DONE], json!({"next": ["ReceivedAllMail@LoadingText", "Home@ReturnButtons#next", "MaaCPFSMailItems"]}));
        assert_eq!(made[MAIL_ITEMS], json!({"baseTask": "CreditShop-Bought", "next": ["MaaCPFSMailItems", "ReceivedAllMail@LoadingText", "Home@ReturnButtons#next"]}));
        // MAA closes it by itself one day, by the icon or whatever is on the screen; or the steps are gone.
        let changed = |change: &dyn Fn(&mut Value)| {
            let mut resource = resource.clone();
            change(&mut resource);
            mail(&tasks(resource))
        };
        assert!(changed(&|all| all["ReceivedAllMail"]["next"] = json!(["CloseMail"])).len() == 2, "a name of no task is left as it is");
        for change in [
            &(|all: &mut Value| (all["CloseMail"], all["ReceivedAllMail"]["next"]) = (json!({"baseTask": "CreditShop-Bought"}), json!(["CloseMail"]))) as &dyn Fn(&mut Value),
            &|all: &mut Value| (all["CloseMail"], all["ReceivedAllMail"]["next"]) = (json!({"algorithm": "JustReturn"}), json!(["CloseMail"])),
            &|all: &mut Value| all["ReceivedAllMail"] = json!({}),
            &|all: &mut Value| drop(all.as_object_mut().unwrap().remove("CreditShop-Bought")),
            &|all: &mut Value| all["CreditShop-Bought"]["action"] = json!("ClickSelf"),
        ] {
            assert!(changed(change).is_empty());
        }
    }

    #[test]
    fn bases_and_prefixes() {
        let all = tasks(json!({"Store@Purchase": {"action": "ClickSelf", "next": ["Store@Got", "#self", "Got"]}, "Got": {}, "Store@Got": {}, "Shop": {"baseTask": "Store@Purchase"}}));
        assert_eq!(base_of(&all, "SS@Store@Purchase"), Some(("Store@Purchase".into(), "SS".into())));
        assert_eq!(task_list(&all, "SS@Store@Purchase", "next").unwrap(), ["SS@Store@Got", "SS#self", "SS@Got"]);
        assert_eq!(task_list(&all, "Shop", "next").unwrap(), ["Store@Got", "#self", "Got"]);
        assert_eq!(field(&all, "SS@Store@Purchase", "action", json!("DoNothing")).unwrap(), "ClickSelf");
        assert_eq!(with_prefix(vec!["SS@Got".into()], "SS@"), ["SS@Got"]);
        let circle = tasks(json!({"A": {"baseTask": "B"}, "B": {"baseTask": "A"}}));
        assert!(task_list(&circle, "A", "next").unwrap_err().contains("go round in a circle"));
    }

    #[test]
    fn a_step_that_qualifies_waits_longer() {
        let all = tasks(json!({
            "VisitNext": {"action": "ClickSelf", "next": ["VisitNextBlack", "CreditFull"], "onErrorNext": ["Back"]},
            "VisitNextBlack": {"algorithm": "MatchTemplate"}, "CreditFull": {"algorithm": "OcrDetect"}, "Back": {},
            "VisitNextOcr": {"action": "ClickSelf", "next": ["Stopper"]}, "Stopper": {"action": "Stop"},
            "OrundumActivitiesConfirm": {"action": "ClickSelf", "next": ["X@LoadingText"]}, "LoadingText": {}, "X@LoadingText": {},
        }));
        let generated = waits(&all, 40);
        assert_eq!(generated.keys().collect::<Vec<_>>(), ["VisitNext", "MaaCPFSWait-VisitNext", "MaaCPFSWait-VisitNext-Loop"]);
        assert_eq!(generated["VisitNext"], json!({"next": ["VisitNextBlack", "CreditFull", "MaaCPFSWait-VisitNext"]}));
        assert_eq!(generated["MaaCPFSWait-VisitNext"], json!({"algorithm": "JustReturn", "reduceOtherTimes": ["MaaCPFSWait-VisitNext-Loop*39"], "next": ["VisitNextBlack", "CreditFull", "MaaCPFSWait-VisitNext-Loop"], "onErrorNext": ["Back"]}));
        assert_eq!(generated["MaaCPFSWait-VisitNext-Loop"]["maxTimes"], 39);
        assert_eq!(generated["MaaCPFSWait-VisitNext-Loop"]["exceededNext"], json!(["VisitNextBlack", "CreditFull"]));
    }

    #[test]
    fn the_permit_reading_replaces_the_flag_in_its_place() {
        let all = tasks(json!({
            "RecruitBegin": {"next": ["RecruitNow", "RecruitFlag", "Other"]},
            "RecruitFlag": {"algorithm": "OcrDetect", "action": "Stop", "text": ["公开招募"], "roi": [0, 0, 300, 200], "doc": "the page"},
            "NumberOcrReplace": {"algorithm": "OcrDetect", "ocrReplace": [["O", "0"]]},
        }));
        let generated = permits(&all);
        assert_eq!(generated["RecruitBegin"], json!({"next": ["RecruitNow", "MaaCPFSPermitsPage", "Other"]}));
        assert_eq!(generated["MaaCPFSPermitsPage"], json!({"algorithm": "OcrDetect", "text": ["公开招募"], "roi": [0, 0, 300, 200], "action": "DoNothing", "next": ["MaaCPFSPermitsCount", "RecruitFlag", "MaaCPFSPermitsEnd"]}));
        assert_eq!(generated["MaaCPFSPermitsCount"]["baseTask"], "NumberOcrReplace");
        let mut changed = all.clone();
        changed["NumberOcrReplace"]["maxTimes"] = json!(3);
        assert!(permits(&changed).is_empty());
        assert_eq!(permits_problem(&changed).unwrap().unwrap(), "NumberOcrReplace has maxTimes");
    }

    #[test]
    fn the_support_list_s_swipes_leave_the_lower_edge() {
        // As MAA v6.24.0-beta.1 has them (tasks/Copilot/formation.json).
        let before = json!({
            "SupportList-MoveToHead": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [200, 680, 1, 1], "rectMove": [500, 680, 1, 1], "specialParams": [150, 1, 20, 0], "postDelay": 500},
            "SupportList-MoveRight": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [500, 680, 1, 1], "rectMove": [200, 680, 1, 1], "specialParams": [150, 1, 20, 0], "postDelay": 500},
            "SupportList-MoveLeft": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [200, 680, 1, 1], "rectMove": [500, 680, 1, 1], "specialParams": [150, 1, 20, 0], "postDelay": 500},
            "SupportList-DetailPanel-SelectModule-MoveRight": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [1081, 500, 1, 1], "rectMove": [741, 500, 1, 1]},
        });
        let made = support_swipes(&tasks(before.clone()));
        assert_eq!(
            Value::Object(made.clone()),
            json!({
                "SupportList-MoveToHead": {"specificRect": [200, 420, 1, 1], "rectMove": [500, 420, 1, 1]},
                "SupportList-MoveRight": {"specificRect": [500, 420, 1, 1], "rectMove": [200, 420, 1, 1]},
                "SupportList-MoveLeft": {"specificRect": [200, 420, 1, 1], "rectMove": [500, 420, 1, 1]},
            })
        );
        // MaaCore merges them into the installed tasks, which keep the rest.
        let mut merged = tasks(before.clone());
        merge(&mut merged, made);
        assert_eq!(merged["SupportList-MoveRight"], json!({"algorithm": "JustReturn", "action": "Swipe", "specificRect": [500, 420, 1, 1], "rectMove": [200, 420, 1, 1], "specialParams": [150, 1, 20, 0], "postDelay": 500}));
        assert!(support_swipes(&merged).is_empty(), "nothing more once they lie on the cards");
        // One that MAA moved, took away or made something else is left alone; the others still go.
        type Change<'a> = &'a dyn Fn(&mut Value);
        let cases: [Change; 6] = [
            &|all: &mut Value| all["SupportList-MoveRight"]["specificRect"] = json!([500, 400, 1, 1]),
            &|all: &mut Value| all["SupportList-MoveRight"]["rectMove"] = json!([200, 599, 1, 1]),
            &|all: &mut Value| all["SupportList-MoveRight"]["action"] = json!("ClickRect"),
            &|all: &mut Value| all["SupportList-MoveRight"]["rectMove"] = json!([200, 680, 1]),
            &|all: &mut Value| drop(all["SupportList-MoveRight"].as_object_mut().unwrap().remove("rectMove")),
            &|all: &mut Value| drop(all.as_object_mut().unwrap().remove("SupportList-MoveRight")),
        ];
        for change in cases {
            let mut resource = before.clone();
            change(&mut resource);
            assert_eq!(support_swipes(&tasks(resource)).keys().collect::<Vec<_>>(), ["SupportList-MoveToHead", "SupportList-MoveLeft"]);
        }
        assert!(support_swipes(&Tasks::new()).is_empty());
    }

    #[test]
    fn maa_s_later_fixes_only_while_the_installed_task_lacks_them() {
        let (shrubs, guidance, classification) = ("Tales@RA@ClickShrubberyGalore", "JieGarden@Roguelike@StageGuidance", "BlackFlow@Roguelike@EnteredPageClassification");
        let before = json!({
            "Tales@RA@ClickShrubberyGalore": {"doc": "模板任务", "algorithm": "OcrDetect", "text": ["丰饶灌木林"], "ocrReplace": [[".*灌木.*", "丰饶灌木林"], ["x", "y"]], "action": "ClickSelf"},
            "JieGarden@Roguelike@StageGuidance": {"Doc": "指点迷津 粉色系", "baseTask": "JieGarden@Roguelike@Stage", "method": "HSVCount", "next": ["Next"]},
            "Roguelike@Stage": {"roi": [0, 0, 1280, 720]},
            "BlackFlow@Roguelike@EnteredPageClassification": {"ocrReplace": [["[^가-힣]", ""], [".*캔.$", "坎诺特"], ["메커니스트", "机械师"]]},
        });
        let made = fixes(&tasks(before.clone()), "YoStarKR");
        assert_eq!(
            Value::Object(made.clone()),
            json!({
                "Tales@RA@ClickShrubberyGalore": {"ocrReplace": [[".*灌木.*", "丰饶灌木林"], ["^饶潜木$", "丰饶灌木林"], ["x", "y"]]},
                "JieGarden@Roguelike@StageGuidance": {"templThreshold": 0.9},
                "BlackFlow@Roguelike@EnteredPageClassification": {"ocrReplace": [["[^가-힣]", ""], [".*캔.?$", "坎诺特"], ["메커니스트", "机械师"]]},
            })
        );
        // MaaCore merges them into the installed tasks, which keep the rest.
        let mut merged = tasks(before.clone());
        merge(&mut merged, made);
        assert_eq!(merged[guidance], json!({"Doc": "指点迷津 粉色系", "baseTask": "JieGarden@Roguelike@Stage", "method": "HSVCount", "next": ["Next"], "templThreshold": 0.9}));
        assert_eq!(merged[shrubs]["text"], json!(["丰饶灌木林"]));
        // The Korean client's fix only for the Korean client.
        assert_eq!(fixes(&tasks(before.clone()), "YoStarJP").keys().collect::<Vec<_>>(), [shrubs, guidance]);
        assert_eq!(fixes(&tasks(before.clone()), "Official").keys().collect::<Vec<_>>(), [shrubs, guidance]);
        // With MAA's fixes installed, nothing; nor for tasks that are gone or look different.
        let changed = |change: &dyn Fn(&mut Value)| {
            let mut resource = before.clone();
            change(&mut resource);
            fixes(&tasks(resource), "YoStarKR")
        };
        let fixed = changed(&|all| {
            all[shrubs]["ocrReplace"] = json!([[".*灌木.*", "丰饶灌木林"], ["^饶潜木$", "丰饶灌木林"]]);
            all[guidance]["templThreshold"] = json!(0.9);
            all[classification]["ocrReplace"] = json!([["[^가-힣]", ""], [".*캔.?$", "坎诺特"]]);
        });
        assert!(fixed.is_empty(), "{fixed:?}");
        assert!(changed(&|all| *all = json!({})).is_empty());
        type Change<'a> = &'a dyn Fn(&mut Value);
        let cases: [(&str, Change); 9] = [
            (shrubs, &|all: &mut Value| drop(all.as_object_mut().unwrap().remove("Tales@RA@ClickShrubberyGalore"))),
            (shrubs, &|all: &mut Value| all["Tales@RA@ClickShrubberyGalore"]["ocrReplace"] = json!([["夢方.?な", "豊かな"]])),
            (shrubs, &|all: &mut Value| drop(all["Tales@RA@ClickShrubberyGalore"].as_object_mut().unwrap().remove("ocrReplace"))),
            (guidance, &|all: &mut Value| drop(all.as_object_mut().unwrap().remove("JieGarden@Roguelike@StageGuidance"))),
            (guidance, &|all: &mut Value| all["JieGarden@Roguelike@StageGuidance"]["templThreshold"] = json!(0.95)),
            (guidance, &|all: &mut Value| all["Roguelike@Stage"]["templThreshold"] = json!(0.8)),
            (guidance, &|all: &mut Value| all["JieGarden@Roguelike@StageGuidance"]["method"] = json!("RGBCount")),
            (classification, &|all: &mut Value| drop(all.as_object_mut().unwrap().remove("BlackFlow@Roguelike@EnteredPageClassification"))),
            (classification, &|all: &mut Value| all["BlackFlow@Roguelike@EnteredPageClassification"]["ocrReplace"] = json!([[".*캔.+$", "坎诺特"]])),
        ];
        for (task, change) in cases {
            let made = changed(change);
            assert!(!made.contains_key(task) && made.len() == 2, "{task}: {made:?}");
        }
    }
}
