//! A profile's settings and list to what MaaCore gets (maa-webui's `render.py` and `weekdays.py`, DESIGN sections 5
//! and 6.1): the params a task's form would send, the tasks of the game day, a CloseDown for 完成后, and the plan
//! for the engine. maa-cli's files are gone: the plan goes to the worker as it is (SPEC 3.3).

use std::path::{Path, PathBuf};

use jiff::{Timestamp, ToSpan, tz::Offset};
use serde_json::{Map, Value, json};

use super::{catalog::Catalog, error::ApiError, facts, store::is_task_type};
use crate::{
    prepare::{self, Installation},
    protocol::{After, Connection, InstanceOptions, Mode, Plan, Task},
};

pub const NO_TASK_ENABLED: &str = "no task is enabled";
const WEEKDAY_NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAY_CHANGE_HOUR: i64 = 4;

/// The game server's offset from UTC in hours, per client type.
pub fn server_offset(client_type: &str) -> i64 {
    match client_type {
        "YoStarEN" => -7,
        "YoStarJP" | "YoStarKR" => 9,
        _ => 8,
    }
}

/// The in-game date: the server time of the client type, the day changing at 04:00.
pub fn game_day(now: Timestamp, client_type: &str) -> jiff::civil::Date {
    let offset = Offset::constant(i8::try_from(server_offset(client_type)).unwrap_or(8));
    (now - DAY_CHANGE_HOUR.hours()).to_zoned_datetime(offset.to_time_zone()).date()
}

pub fn task_label(task: &Value) -> String {
    match task["name"].as_str() {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => task["type"].as_str().unwrap_or_default().to_owned(),
    }
}

/// The list as a run starting now sees it: the enabled tasks of the game day, and the enabled others.
pub struct QueuePlan {
    pub day: jiff::civil::Date,
    pub run: Vec<Value>,
    pub skipped: Vec<Value>,
}

impl QueuePlan {
    pub fn weekday(&self) -> i8 {
        self.day.weekday().to_monday_one_offset()
    }

    pub fn day_text(&self) -> String {
        format!("{} (game day {})", WEEKDAY_NAMES[usize::try_from(self.weekday() - 1).unwrap_or(0)], self.day)
    }

    pub fn skipped_line(&self) -> Option<String> {
        (!self.skipped.is_empty()).then(|| format!("not scheduled for {}, skipped: {}", self.day_text(), self.skipped.iter().map(task_label).collect::<Vec<_>>().join(", ")))
    }

    /// 400 when no task is enabled, or none for this game day (with the day for the page).
    pub fn refusal(&self) -> Option<ApiError> {
        if !self.run.is_empty() {
            return None;
        }
        if self.skipped.is_empty() {
            return Some(ApiError::new(400, NO_TASK_ENABLED));
        }
        let mut error = ApiError::new(400, format!("no enabled task is scheduled for {}; nothing was started", self.day_text())).field("weekdays");
        let mut vars = Map::new();
        vars.insert("weekday".into(), json!(self.weekday()));
        vars.insert("game_day".into(), json!(self.day.to_string()));
        error.extra = Some(Box::new(vars));
        Some(error)
    }
}

/// Splits the enabled tasks by whether the game day is among their `weekdays`; only types with `weekly_schedule` are
/// filtered.
pub fn plan_queue(tasks: &[Value], client_type: &str, now: Timestamp, weekly: &[&str]) -> QueuePlan {
    let day = game_day(now, client_type);
    let weekday = i64::from(day.weekday().to_monday_one_offset());
    let off_today = |task: &Value| weekly.contains(&task["type"].as_str().unwrap_or_default()) && !task["weekdays"].as_array().is_none_or(|days| days.iter().any(|day| day.as_i64() == Some(weekday)));
    let enabled: Vec<&Value> = tasks.iter().filter(|task| task["enabled"] == true).collect();
    QueuePlan { day, run: enabled.iter().filter(|task| !off_today(task)).map(|task| (*task).clone()).collect(), skipped: enabled.iter().filter(|task| off_today(task)).map(|task| (*task).clone()).collect() }
}

// Params as the form sends them ------------------------------------------------------------------------------------

/// Equality of JSON values as maa-webui's `json_equal`: true and false never equal 1 and 0, numbers by value.
pub fn json_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| json_equal(x, y)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(key, value)| b.get(key).is_some_and(|other| json_equal(value, other))),
        _ => left == right,
    }
}

/// A dot path (`a.b.3`), every segment an object key.
pub fn get_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(value, |current, part| current.as_object()?.get(part))
}

pub fn set_path(value: &mut Map<String, Value>, path: &str, new: Value) {
    let mut parts: Vec<&str> = path.split('.').collect();
    let last = parts.pop().unwrap_or_default();
    let mut current = value;
    for part in parts {
        if !current.get(part).is_some_and(Value::is_object) {
            current.insert(part.to_owned(), json!({}));
        }
        current = current.get_mut(part).and_then(Value::as_object_mut).expect("an object was just put there");
    }
    current.insert(last.to_owned(), new);
}

/// Deletes a dot path; parents this leaves empty go too.
pub fn remove_path(value: &mut Map<String, Value>, path: &str) -> bool {
    fn remove(map: &mut Map<String, Value>, parts: &[&str]) -> bool {
        match parts {
            [] => false,
            [last] => map.remove(*last).is_some(),
            [first, rest @ ..] => {
                let Some(Value::Object(child)) = map.get_mut(*first) else {
                    return false;
                };
                let removed = remove(child, rest);
                if removed && child.is_empty() {
                    map.remove(*first);
                }
                removed
            }
        }
    }
    remove(value, &path.split('.').collect::<Vec<_>>())
}

fn condition_true(condition: &Value, params: &Value, fields: &[Value]) -> bool {
    let Some(condition) = condition.as_object() else {
        return true;
    };
    if let Some(all) = condition.get("all") {
        return all.as_array().into_iter().flatten().all(|sub| condition_true(sub, params, fields));
    }
    if let Some(any) = condition.get("any") {
        return any.as_array().into_iter().flatten().any(|sub| condition_true(sub, params, fields));
    }
    let Some(key) = condition.get("key").and_then(Value::as_str) else {
        return true;
    };
    let value = get_path(params, key).cloned().unwrap_or_else(|| fields.iter().find(|field| field["key"] == key).map(|field| field["default"].clone()).unwrap_or(Value::Null));
    if let Some(expected) = condition.get("eq") {
        return json_equal(&value, expected);
    }
    if let Some(expected) = condition.get("ne") {
        return !json_equal(&value, expected);
    }
    if let Some(Value::Array(options)) = condition.get("in") {
        return options.iter().any(|option| json_equal(&value, option));
    }
    true
}

fn is_omitted(field: &Value, value: &Value) -> bool {
    match field["omit"].as_str() {
        Some("empty") => value.is_null() || value == "" || value.as_array().is_some_and(Vec::is_empty),
        Some("default") => json_equal(value, &field["default"]),
        _ => false,
    }
}

/// Params with every field that has `from` set from its source: the source's values that are among its options.
fn with_derived(params: &Map<String, Value>, fields: &[Value]) -> Map<String, Value> {
    let mut result = params.clone();
    let whole = Value::Object(params.clone());
    for field in fields {
        let Some(source) = field["from"].as_str().and_then(|from| fields.iter().find(|other| other["key"] == from)) else {
            continue;
        };
        if std::ptr::eq(source, field) {
            continue;
        }
        let key = source["key"].as_str().unwrap_or_default();
        let chosen = get_path(&whole, key).cloned().unwrap_or_else(|| source["default"].clone());
        let chosen = chosen.as_array().cloned().unwrap_or_default();
        let derived: Vec<Value> = field["options"].as_array().into_iter().flatten().filter(|option| chosen.iter().any(|item| json_equal(item, &option["value"]))).map(|option| option["value"].clone()).collect();
        set_path(&mut result, field["key"].as_str().unwrap_or_default(), Value::Array(derived));
    }
    result
}

/// The params a task's form sends: the derived fields set, the fields hidden by `show_if` and the values `omit` drops
/// left out. Conditions and values are read from the params before anything is left out.
pub fn sent_params(params: &Map<String, Value>, fields: &[Value]) -> Map<String, Value> {
    let params = with_derived(params, fields);
    let whole = Value::Object(params.clone());
    let mut result = params;
    for field in fields {
        let key = field["key"].as_str().unwrap_or_default();
        // `local`: a setting for MaaCPFS itself (today.rs).
        let hidden = field["local"] == true || field.get("show_if").is_some_and(|condition| !condition_true(condition, &whole, fields));
        let omitted = get_path(&whole, key).is_some_and(|value| is_omitted(field, value));
        if hidden || omitted {
            remove_path(&mut result, key);
        }
    }
    result
}

/// Why a task would run nothing: a 自定任务 without a task name, a 干员培养 without a plan (MAA's GUI leaves it out too).
pub fn nothing_to_do(task: &Value) -> Option<&'static str> {
    match task["type"].as_str()? {
        "Custom" => {
            let named = task["params"]["task_names"].as_array().is_some_and(|names| names.iter().any(|name| name.as_str().is_some_and(|name| !name.trim().is_empty())));
            (!named).then_some("no task name")
        }
        "OperProgress" => task["params"]["plans"].as_array().is_some_and(Vec::is_empty).then_some("no plans"),
        _ => None,
    }
}

pub fn left_out_note(task: &Value) -> Option<String> {
    nothing_to_do(task).map(|why| format!("{}: {why}, nothing to run; left out of this run", task_label(task)))
}

/// One task of the list as MaaCore gets it (before the client type is added).
pub fn task_entry(task: &Value, catalog: &Catalog) -> Task {
    let params = task["params"].as_object().cloned().unwrap_or_default();
    let fields = catalog.tasks.get(task["type"].as_str().unwrap_or_default()).and_then(|schema| schema["fields"].as_array());
    Task {
        id: task["id"].as_str().unwrap_or_default().to_owned(),
        kind: task["type"].as_str().unwrap_or_default().to_owned(),
        name: task["name"].as_str().unwrap_or_default().to_owned(),
        params: match fields {
            Some(fields) => sent_params(&params, fields),
            None => params,
        },
    }
}

fn close_down(id: &str) -> Task {
    Task { id: id.to_owned(), kind: "CloseDown".into(), name: String::new(), params: Map::new() }
}

/// 完成后 退出明日方舟, or 退出容器 when nothing stops the device.
fn closes_game(config: &Value, device_stops: bool) -> bool {
    config["post_action"] == "exit_game" || (config["post_action"] == "exit_container" && !device_stops)
}

/// Whether the end of the game follows the list by itself instead of being its last task: 任务出错时跳过 has to know how
/// the list went, and the time limit of a run ends the list before that task.
fn closes_after(config: &Value) -> bool {
    config["post_skip_on_error"] == true || config["run"]["limit"] == true
}

/// The part of 完成后 that follows the list (`protocol::After`): 返回主屏幕, not for the PC client or PlayCover, which have
/// none; and the end of the game where it is no task of the list.
pub fn after(config: &Value, device_stops: bool) -> Option<After> {
    let skip_on_error = config["post_skip_on_error"] == true;
    let home = config["post_action"] == "back_home" && !matches!(config["connection"]["preset"].as_str(), Some("PC" | "PlayCover"));
    let close = (closes_after(config) && closes_game(config, device_stops)).then(|| close_down("close-down"));
    (home || close.is_some()).then_some(After { skip_on_error, home, close })
}

/// The tasks of a list run: the given ones (the caller passes those of the game day) in order, without the ones that
/// run nothing (`notes` says which), a 库存合成 task as `stock` makes it, then a CloseDown for 完成后 退出明日方舟
/// (or 退出容器 when nothing stops the device); `restart_game` (a timed start with `timers.force`): a CloseDown first,
/// as the GUI does.
pub fn queue_tasks(config: &Value, tasks: &[Value], catalog: &Catalog, restart_game: bool, device_stops: bool, notes: &mut Vec<String>, stock: &mut dyn FnMut(&Value, &mut Vec<String>) -> Option<Task>) -> Vec<Task> {
    let mut entries = Vec::new();
    for task in tasks.iter().filter(|task| task["enabled"] == true) {
        if let Some(note) = left_out_note(task) {
            notes.push(note);
            continue;
        }
        if task["type"] == super::stock::TASK_TYPE {
            entries.extend(stock(task, notes));
            continue;
        }
        entries.push(task_entry(task, catalog));
    }
    if closes_game(config, device_stops) && !closes_after(config) && entries.last().is_none_or(|task| task.kind != "CloseDown") {
        entries.push(close_down("close-down"));
    }
    if restart_game {
        entries.insert(0, close_down("restart"));
    }
    entries
}

/// Where a profile keeps what a run needs besides its settings: MaaCore's user folder, the plan files of 基建换班, our
/// generated task files.
pub struct ProfileFolders {
    /// MaaCore's user folder: `debug/asst.log` and its caches.
    pub state: PathBuf,
    /// Relative plan files: `files/infrast/<name>`, as maa-cli's config folder had them.
    pub files: PathBuf,
    /// Our task files, loaded last (SPEC 3.1).
    pub resource: PathBuf,
}

impl ProfileFolders {
    pub fn of(profile: &Path) -> Self {
        Self { state: profile.join("state"), files: profile.join("files"), resource: profile.join("generated") }
    }
}

/// The connection config MaaCore takes when none is set, as maa-cli.
fn default_connection_config() -> &'static str {
    if cfg!(target_os = "macos") {
        "CompatMac"
    } else if cfg!(windows) {
        "General"
    } else {
        "CompatPOSIXShell"
    }
}

/// The GPU of 性能设置 as MaaCore's static option takes it: the index (`0`, MaaCore chooses what computes on it), or the
/// backend before it (`webgpu:0`); None: OCR on the CPU.
pub fn gpu_selector(config: &Value) -> Option<String> {
    let options = &config["static_options"];
    options["gpu_ocr"].as_i64().map(|gpu| match options["gpu_backend"].as_str() {
        Some(backend @ ("directml" | "webgpu")) => format!("{backend}:{gpu}"),
        _ => gpu.to_string(),
    })
}

/// A plan file of 基建换班 that comes with MaaCore (`resource/custom_infrast/`), by its name after this prefix: the folder
/// changes with every version.
pub const BUILTIN_PLAN: &str = "builtin:";

/// The plan for the engine: the connection and options of the settings, the resource layers, the tasks completed with
/// what the client type needs.
/// `adb`: the one `device::adb_of` found, which MaaCore then uses too; else the setting as it is.
pub fn plan(config: &Value, library: PathBuf, installation: &Installation, folders: &ProfileFolders, tasks: Vec<Task>, after: Option<After>, adb: Option<PathBuf>) -> Plan {
    let client_type = config["client_type"].as_str().unwrap_or("Official").to_owned();
    let connection = &config["connection"];
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
    let mut config_name = text(&connection["config"]);
    if config_name.is_empty() {
        config_name = if connection["preset"] == "Waydroid" { "Waydroid".into() } else { default_connection_config().into() };
    }
    let adb_path = match (adb, text(&connection["adb_path"])) {
        (Some(found), _) => found.to_string_lossy().into_owned(),
        (None, path) if path.is_empty() => "adb".to_owned(),
        (None, path) => path,
    };
    let instance = &config["instance_options"];
    let flag = |key: &str| instance[key].as_bool();
    let options = InstanceOptions {
        touch_mode: super::emulator::touch_mode(config).or_else(|| instance["touch_mode"].as_str().map(prepare::touch_mode)).map(str::to_owned),
        deployment_with_pause: flag("deployment_with_pause"),
        adb_lite_enabled: flag("adb_lite_enabled"),
        kill_adb_on_exit: flag("kill_adb_on_exit"),
        client_type: Some(client_type.clone()),
    };
    let complete = |mut task: Task| {
        if task.kind == "Infrast"
            && let Some(name) = task.params.get("filename").and_then(Value::as_str).filter(|name| name.starts_with(BUILTIN_PLAN))
        {
            let file = facts::plan_file(&folders.files, installation, name);
            task.params.insert("filename".into(), json!(file.to_string_lossy()));
        }
        // The server of the drop reports is the client type's; a list from before 0.1.9 still names one.
        task.params.remove("server");
        prepare::complete(&mut task, &client_type, &folders.files);
        if task.kind == "Mall" {
            super::mall::localise(&mut task.params, &client_type);
        }
        // MaaCore cannot start the game's Windows client: asked to, 开始唤醒 fails at once (seen 2026-12-22).
        if connection["preset"] == "PC" && task.kind == "StartUp" {
            task.params.insert("start_game_enabled".into(), json!(false));
        }
        task
    };
    Plan {
        mode: Mode::Run,
        library,
        user_dir: folders.state.clone(),
        gpu_ocr: gpu_selector(config),
        resources: installation.layers(
            &client_type,
            match connection["preset"].as_str() {
                Some("PC") => Some("PC"),
                Some("PlayCover") => Some("iOS"),
                _ => None,
            },
            std::slice::from_ref(&folders.resource),
        ),
        options,
        // The game's Windows client: its window is looked up just before the run (`emulator::game_window`).
        connection: if super::playcover::chosen(config) {
            Connection::PlayCover { address: super::playcover::address(config), config: super::playcover::screencap(config).to_owned() }
        } else if connection["preset"] == "PC" {
            let (screencap, mouse, keyboard) = super::emulator::window_methods(config);
            Connection::Window { window: 0, screencap, mouse, keyboard }
        } else {
            Connection::Adb { adb_path, address: text(&connection["address"]), config: config_name, extras: None }
        },
        tasks: tasks.into_iter().map(complete).collect(),
        after: after.map(|after| After { close: after.close.map(complete), ..after }),
        hold: false,
        reconnects: 0,
        looks: false,
    }
}

/// Whether a type is one MaaCore or this program knows (a list may hold one an older version wrote).
pub fn known(kind: &str) -> bool {
    is_task_type(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::store::default_config;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn the_game_day_changes_at_four_on_the_server() {
        assert_eq!(game_day(at("2026-12-21T19:59:00Z"), "Official").to_string(), "2026-12-21", "03:59 in China");
        assert_eq!(game_day(at("2026-12-21T20:00:00Z"), "Official").to_string(), "2026-12-22");
        assert_eq!(game_day(at("2026-12-22T10:59:00Z"), "YoStarEN").to_string(), "2026-12-21", "03:59 at UTC-7");
        assert_eq!(game_day(at("2026-12-21T19:00:00Z"), "YoStarJP").to_string(), "2026-12-22", "04:00 at UTC+9");
    }

    #[test]
    fn the_weekly_plan_leaves_out_the_tasks_of_other_days() {
        let tasks = vec![
            json!({"id": "a", "type": "Fight", "name": "", "enabled": true, "weekdays": [2], "params": {}}),
            json!({"id": "b", "type": "Mall", "name": "买", "enabled": true, "weekdays": [2], "params": {}}),
            json!({"id": "c", "type": "Fight", "name": "剿灭", "enabled": true, "weekdays": [1], "params": {}}),
            json!({"id": "d", "type": "Award", "name": "", "enabled": false, "weekdays": [1, 2, 3, 4, 5, 6, 7], "params": {}}),
        ];
        // 2026-12-22 is a Tuesday.
        let plan = plan_queue(&tasks, "Official", at("2026-12-22T04:00:00Z"), &["Fight"]);
        assert_eq!(plan.run.iter().map(|task| task["id"].clone()).collect::<Vec<_>>(), [json!("a"), json!("b")], "Mall has no weekly schedule");
        assert_eq!(plan.skipped_line().unwrap(), "not scheduled for Tuesday (game day 2026-12-22), skipped: 剿灭");
        let nothing = plan_queue(&tasks[2..], "Official", at("2026-12-22T04:00:00Z"), &["Fight"]);
        let refusal = nothing.refusal().unwrap();
        assert_eq!(refusal.body(), json!({"error": "no enabled task is scheduled for Tuesday (game day 2026-12-22); nothing was started", "field": "weekdays", "weekday": 2, "game_day": "2026-12-22"}));
        assert_eq!(plan_queue(&tasks[3..], "Official", at("2026-12-22T04:00:00Z"), &[]).refusal().unwrap().message, NO_TASK_ENABLED);
    }

    #[test]
    fn params_as_the_form_sends_them() {
        let fields = vec![
            json!({"key": "mode", "kind": "select", "default": "a"}),
            json!({"key": "only_b", "kind": "int", "default": 0, "show_if": {"key": "mode", "eq": "b"}}),
            json!({"key": "note", "kind": "string", "default": "", "omit": "empty"}),
            json!({"key": "deep.level", "kind": "int", "default": 3, "omit": "default"}),
            json!({"key": "picked", "kind": "multi", "default": [], "options": [{"value": "x"}, {"value": "y"}, {"value": "z"}]}),
            json!({"key": "copy", "kind": "multi", "default": [], "from": "picked", "options": [{"value": "z"}, {"value": "x"}]}),
        ];
        let params = json!({"mode": "a", "only_b": 5, "note": "", "deep": {"level": 3.0}, "picked": ["x", "z"], "copy": ["y"]});
        let sent = sent_params(params.as_object().unwrap(), &fields);
        assert_eq!(Value::Object(sent), json!({"mode": "a", "picked": ["x", "z"], "copy": ["z", "x"]}));
        assert!(json_equal(&json!(1), &json!(1.0)));
        assert!(!json_equal(&json!(true), &json!(1)));
    }

    #[test]
    fn close_down_for_the_end_and_a_forced_start() {
        let catalog = Catalog::get();
        let mut config = default_config();
        config["post_action"] = json!("exit_game");
        let tasks =
            vec![json!({"id": "a", "type": "Award", "name": "", "enabled": true, "params": {}}), json!({"id": "b", "type": "Custom", "name": "空", "enabled": true, "params": {"task_names": [" "]}}), json!({"id": "c", "type": "OperProgress", "name": "", "enabled": true, "params": {"plans": []}})];
        let mut notes = Vec::new();
        let entries = queue_tasks(&config, &tasks, catalog, true, false, &mut notes, &mut |_, _| None);
        assert_eq!(entries.iter().map(|task| task.kind.as_str()).collect::<Vec<_>>(), ["CloseDown", "Award", "CloseDown"]);
        assert_eq!(notes, ["空: no task name, nothing to run; left out of this run", "OperProgress: no plans, nothing to run; left out of this run"]);
        config["post_action"] = json!("exit_container");
        assert_eq!(queue_tasks(&config, &tasks, catalog, false, true, &mut notes, &mut |_, _| None).len(), 1, "the device is stopped instead");
    }

    #[test]
    fn the_plan_of_a_list() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("core/resource")).unwrap();
        let installation = Installation { library: folder.path().join("core"), core: folder.path().join("core"), hot: folder.path().join("hot"), changed: folder.path().join("changed") };
        let folders = ProfileFolders::of(&folder.path().join("p"));
        let mut config = default_config();
        config["static_options"]["gpu_ocr"] = json!(0);
        let task = Task { id: "a".into(), kind: "Fight".into(), name: String::new(), params: Map::new() };
        // The game's Windows client: attached by its window, never started by 开始唤醒.
        let start = |config: &Value| {
            let task = Task { id: "s".into(), kind: "StartUp".into(), name: String::new(), params: json!({"start_game_enabled": true}).as_object().unwrap().clone() };
            plan(config, "lib".into(), &installation, &folders, vec![task], None, None)
        };
        assert_eq!(start(&config).tasks[0].params["start_game_enabled"], true);
        let mut pc = config.clone();
        pc["connection"]["preset"] = json!("PC");
        let attached = start(&pc);
        assert_eq!(attached.tasks[0].params["start_game_enabled"], false);
        assert!(matches!(attached.connection, Connection::Window { window: 0, screencap: 2, mouse: 1024, keyboard: 2 }));
        // Each platform's own resources, when they are there.
        std::fs::create_dir_all(folder.path().join("core/resource/platform_diff/PC/resource")).unwrap();
        std::fs::create_dir_all(folder.path().join("core/resource/platform_diff/iOS/resource")).unwrap();
        assert_eq!(start(&config).resources, [folder.path().join("core")]);
        assert_eq!(start(&pc).resources.last(), Some(&folder.path().join("core/resource/platform_diff/PC")));
        // The PC client of an overseas server: its own after them.
        std::fs::create_dir_all(folder.path().join("core/resource/platform_diff/PC/global/YoStarJP/resource")).unwrap();
        let mut japanese_pc = pc.clone();
        japanese_pc["client_type"] = json!("YoStarJP");
        assert_eq!(start(&japanese_pc).resources.last(), Some(&folder.path().join("core/resource/platform_diff/PC/global/YoStarJP")));
        assert_eq!(start(&pc).resources.last(), Some(&folder.path().join("core/resource/platform_diff/PC")), "not for the Chinese clients");
        // The iOS game under PlayCover.
        let mut mac = config.clone();
        mac["connection"] = json!({"preset": "PlayCover", "adb_path": "adb", "address": " [localhost:1717] ", "config": ""});
        let played = start(&mac);
        assert_eq!(played.resources.last(), Some(&folder.path().join("core/resource/platform_diff/iOS")));
        assert!(matches!(&played.connection, Connection::PlayCover { address, config } if address == "localhost:1717" && config == "MacBGR"));
        let config_before = config.clone();
        let plan = plan(&config, "lib".into(), &installation, &folders, vec![task], None, None);
        assert_eq!(plan.gpu_ocr.as_deref(), Some("0"));
        let changed = |section: &str, change: Value| {
            let mut config = config.clone();
            change.as_object().unwrap().iter().for_each(|(key, value)| config[section][key] = value.clone());
            config
        };
        let made = |config: &Value| super::plan(config, "lib".into(), &installation, &folders, Vec::new(), None, None);
        assert_eq!(made(&changed("static_options", json!({"gpu_backend": "webgpu"}))).gpu_ocr.as_deref(), Some("webgpu:0"));
        assert_eq!(made(&changed("static_options", json!({"gpu_backend": "webgpu", "gpu_ocr": null}))).gpu_ocr, None, "the CPU");
        // MuMu's own touch.
        let mut mumu = changed("connection", json!({"config": "MuMuEmulator12"}));
        mumu["emulator"]["mumu_touch"] = json!(true);
        assert_eq!(made(&mumu).options.touch_mode.as_deref(), Some("maatouch"), "only with the screenshot enhancement");
        mumu["emulator"]["mumu_extras"] = json!(true);
        assert_eq!(made(&mumu).options.touch_mode.as_deref(), Some("MumuExtras"));
        let mut phone = changed("connection", json!({"config": "ARPS"}));
        phone["instance_options"]["touch_mode"] = json!("MiniTouch");
        assert_eq!(made(&phone).options.touch_mode.as_deref(), Some("minitouch"));
        assert_eq!(plan.options.touch_mode.as_deref(), Some("maatouch"));
        assert_eq!(plan.resources, [folder.path().join("core")]);
        assert_eq!(Value::Object(plan.tasks[0].params.clone()), json!({"client_type": "Official", "server": "CN"}));
        // A list from before 0.1.9 names a server and a client type of its own: the settings count.
        let mut japanese = config_before.clone();
        japanese["client_type"] = json!("YoStarJP");
        let old = Task { id: "o".into(), kind: "Recruit".into(), name: String::new(), params: json!({"server": "CN"}).as_object().unwrap().clone() };
        assert_eq!(super::plan(&japanese, "lib".into(), &installation, &folders, vec![old], None, None).tasks[0].params["server"], "JP");
        let Connection::Adb { address, config, adb_path, .. } = plan.connection else { panic!() };
        assert_eq!((address.as_str(), adb_path.as_str()), ("127.0.0.1:5555", "adb"));
        assert_eq!(config, default_connection_config());
    }
}
