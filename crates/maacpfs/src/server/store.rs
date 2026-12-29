//! A profile's `config.json` and `queue.json`: defaults, strict validation, atomic writes and content revisions, as
//! maa-webui's `store.py` (its DESIGN sections 3 and 4). The files keep maa-webui's format, so its data folders are
//! taken over as they are.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    doc::{self, join},
    error::{ApiError, ApiResult},
};

pub const CONFIG_VERSION: i64 = 1;
/// 2: the resource stages go by their kind (`stages_by_kind`).
pub const QUEUE_VERSION: i64 = 2;
pub const TIMER_COUNT: usize = 8;

/// MaaCore's task types the list may hold (maa-webui's `constants.TASK_TYPES`).
pub const TASK_TYPES: &[&str] = &["StartUp", "CloseDown", "Fight", "Recruit", "Infrast", "Mall", "Award", "Roguelike", "Copilot", "SSSCopilot", "ParadoxCopilot", "Depot", "OperBox", "Reclamation", "Custom", "SingleStep", "VideoRecognition", "SwitchTheme", "OperProgress", "StrongholdProtocol"];
/// Task types of the web UI itself, turned into MaaCore tasks when a run starts.
pub const OWN_TASK_TYPES: &[&str] = &["StockCraft"];
/// `PC`: the game's own Windows client, by its window; `PlayCover`: the iOS game on a Mac (SPEC 5.1).
pub const CONNECTION_PRESETS: &[&str] = &["ADB", "Waydroid", "PC", "PlayCover"];
pub const TOUCH_MODES: &[&str] = &["ADB", "MiniTouch", "MaaTouch"];
pub const CLIENT_TYPES: &[&str] = &["Official", "Bilibili", "txwy", "YoStarEN", "YoStarJP", "YoStarKR"];
pub const POST_ACTIONS: &[&str] = &["none", "back_home", "exit_game", "exit_container"];
/// 推理后端: MaaCore's choice, or one by name (`GpuDeviceSelector.h`).
pub const GPU_BACKENDS: &[&str] = &["auto", "directml", "webgpu"];
/// 断开后的屏幕状态 of the connection config ARPS, in MaaCore's words.
pub const ARPS_EXITS: &[&str] = &["restore_previous", "keep_on", "turn_off"];
/// 运行时长上限, as far as MAA's GUI lets it go.
const RUN_LIMIT_MINUTES: (i64, i64) = (1, 11451);
pub const UI_LANGS: &[&str] = &["zh", "en"];
pub const UI_THEMES: &[&str] = &["system", "light", "dark"];
pub const UPDATE_INTERVAL_HOURS: (i64, i64) = (1, 168);
/// How long before a timer its notice comes, as in MAA's GUI.
pub const NOTIFY_MINUTES: (i64, i64) = (1, 1439);
/// 截图刷新间隔 of the page's screenshot panel.
pub const SHOT_INTERVAL_SECONDS: (i64, i64) = (1, 60);
/// The GUI's default list, seeded on first start: type and whether it is ticked.
pub const DEFAULT_QUEUE: &[(&str, bool)] = &[("StartUp", true), ("Fight", true), ("Recruit", true), ("Infrast", true), ("Mall", true), ("Award", true), ("Roguelike", false), ("Reclamation", false)];

const TOP_KEYS: &[&str] = &["version", "connection", "instance_options", "static_options", "client_type", "post_action", "post_power", "post_skip_on_error", "timers", "niuza", "updates", "container", "emulator", "window", "playcover", "arps", "run", "recruit_calc", "ui"];
const SECTIONS: &[(&str, &[&str])] = &[
    ("connection", &["preset", "adb_path", "address", "config", "adb_restart", "adb_hard_restart"]),
    ("instance_options", &["touch_mode", "deployment_with_pause", "adb_lite_enabled", "kill_adb_on_exit"]),
    ("static_options", &["gpu_ocr", "gpu_backend"]),
    ("timers", &["force", "notify", "notify_minutes", "items"]),
    ("niuza", &["selected", "selected_battle", "options"]),
    ("updates", &["auto", "interval_hours"]),
    ("container", &["name", "start"]),
    ("emulator", &["mumu_extras", "mumu_touch", "mumu_path", "mumu_bridge", "mumu_index", "mumu_arm", "ld_extras", "ld_path", "ld_index", "program", "args", "wait_seconds"]),
    ("window", &["screencap", "mouse", "keyboard", "mute", "start", "program", "args", "wait_seconds"]),
    ("playcover", &["screencap"]),
    ("arps", &["power_on", "keep_on", "exit"]),
    ("run", &["script_before", "script_before_on", "script_after", "script_after_on", "script_on_battle", "script_on_stop", "limit", "limit_minutes", "limit_post_action", "keep_awake", "keep_screen_on"]),
    ("recruit_calc", &["select", "set_time", "time_3", "time_4", "show_potential"]),
    ("ui", &["lang", "theme", "hide_closed_stages", "shot_interval"]),
];
/// Keys older versions stored: dropped on load instead of failing validation; the API still rejects them.
const LEGACY_KEYS: &[(&str, &[&str])] = &[("static_options", &["cpu_ocr"]), ("niuza", &["startup_first"]), ("container", &["stop", "stop_delay_minutes"])];
/// Values older versions offered: the default instead, on load. `MuMuPro` and `MacPlayTools` were macOS only. `MaaFwAdb`
/// is gone from MAA since v6.24.0-beta.1; MaaCore itself takes MaaTouch for it, which is the default here.
const LEGACY_VALUES: &[(&str, &str, &[&str])] = &[("connection", "preset", &["MuMuPro"]), ("instance_options", "touch_mode", &["MacPlayTools", "MaaFwAdb"])];

/// Settings that name programs, their arguments or folders programs are loaded from: only this machine may change them
/// (SPEC 4.3: commands and paths are never settable from the remote page).
const OWNER_SETTINGS: &[(&str, &str)] = &[("connection", "adb_path"), ("emulator", "program"), ("emulator", "args"), ("emulator", "mumu_path"), ("emulator", "ld_path"), ("window", "program"), ("window", "args"), ("run", "script_before"), ("run", "script_after")];

/// The first of those settings two configs differ in, as `section.key`.
pub fn owner_change(before: &Value, after: &Value) -> Option<String> {
    OWNER_SETTINGS.iter().find(|(section, key)| before[*section][*key] != after[*section][*key]).map(|(section, key)| format!("{section}.{key}"))
}

pub fn is_task_type(kind: &str) -> bool {
    TASK_TYPES.contains(&kind) || OWN_TASK_TYPES.contains(&kind)
}

pub fn default_config() -> Value {
    let timers: Vec<Value> = (0..TIMER_COUNT).map(|index| json!({"enabled": false, "time": format!("{:02}:00", index * 3)})).collect();
    json!({
        "version": CONFIG_VERSION,
        "connection": {"preset": "ADB", "adb_path": "adb", "address": "127.0.0.1:5555", "config": "", "adb_restart": true, "adb_hard_restart": true},
        "instance_options": {"touch_mode": "MaaTouch", "deployment_with_pause": false, "adb_lite_enabled": false, "kill_adb_on_exit": false},
        // `gpu_ocr`: null, OCR on the CPU, or the GPU's index; `gpu_backend`: what computes on it (推理后端).
        "static_options": {"gpu_ocr": null, "gpu_backend": "auto"},
        "client_type": "Official",
        "post_action": "none",
        // 睡眠 or 关机 of the computer, after `post_action`.
        "post_power": "none",
        // 任务出错时跳过: nothing of the two when a task had an error.
        "post_skip_on_error": false,
        "timers": {"force": false, "notify": false, "notify_minutes": 5, "items": timers},
        "niuza": {"selected": "SS@Store@Begin", "selected_battle": "Copilot", "options": {}},
        "updates": {"auto": false, "interval_hours": 24},
        // `name`: the device's container (DESIGN 9.2); null: the default of server.json, "": none.
        "container": {"name": null, "start": false},
        // Windows: the screenshot extras of MuMu and LDPlayer (SPEC 5.2), `ld_index` null: from the address; the program
        // that starts the emulator, its arguments and the longest wait for Android (5.3). `mumu_arm`: the instance of MuMu
        // on ARM the address was picked from, `{"index", "address"}`; it counts while the connection has that address.
        "emulator": {"mumu_extras": false, "mumu_touch": false, "mumu_path": "", "mumu_bridge": false, "mumu_index": 0, "mumu_arm": null, "ld_extras": false, "ld_path": "", "ld_index": null, "program": "", "args": "", "wait_seconds": 120},
        // The game's Windows client (preset PC): MaaCore's methods, by default those that work on it (FramePool,
        // AnchoredTouch, SendMessage); the program that opens it, its arguments and the longest wait for its window.
        "window": {"screencap": 2, "mouse": 1024, "keyboard": 2, "mute": false, "start": false, "program": "", "args": "", "wait_seconds": 60},
        "playcover": {"screencap": super::playcover::SCREENCAPS[0]},
        // The connection config ARPS, for real phones: their screen before, during and after a run, as MAA's GUI has it.
        "arps": {"power_on": true, "keep_on": true, "exit": ARPS_EXITS[0]},
        // 设置 → 运行: the scripts around a run, its time limit, no sleep during it (a Mac was always kept awake).
        "run": {
            "script_before": "",
            "script_before_on": false,
            "script_after": "",
            "script_after_on": false,
            "script_on_battle": false,
            "script_on_stop": false,
            "limit": false,
            "limit_minutes": 240,
            "limit_post_action": true,
            "keep_awake": cfg!(target_os = "macos"),
            "keep_screen_on": true,
        },
        // 公招识别 of 小工具, as MAA's GUI has it at first.
        "recruit_calc": {"select": [3, 4, 5, 6], "set_time": true, "time_3": 540, "time_4": 540, "show_potential": true},
        "ui": {"lang": "zh", "theme": "system", "hide_closed_stages": true, "shot_interval": 3},
    })
}

fn is_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 5 && bytes[2] == b':' && bytes.iter().enumerate().all(|(index, byte)| index == 2 || byte.is_ascii_digit()) && text[..2] < *"24" && bytes[3] <= b'5'
}

fn in_range(value: &Value, (low, high): (i64, i64)) -> bool {
    doc::whole(value).is_some_and(|number| (low..=high).contains(&number))
}

/// Checks a complete config document; the error names the field.
pub fn validate_config(config: &Value) -> ApiResult<()> {
    let top = doc::object(config, "", Some(TOP_KEYS), TOP_KEYS)?;
    if doc::whole(&top["version"]) != Some(CONFIG_VERSION) {
        return Err(ApiError::invalid(format!("version must be {CONFIG_VERSION}"), "version"));
    }
    for (section, keys) in SECTIONS {
        doc::object(&top[*section], section, Some(keys), keys)?;
    }
    let connection = &top["connection"];
    doc::choice(&connection["preset"], "connection.preset", CONNECTION_PRESETS)?;
    for key in ["adb_path", "address", "config"] {
        doc::string(&connection[key], &format!("connection.{key}"))?;
    }
    for key in ["adb_restart", "adb_hard_restart"] {
        doc::boolean(&connection[key], &format!("connection.{key}"))?;
    }
    let instance = &top["instance_options"];
    doc::choice(&instance["touch_mode"], "instance_options.touch_mode", TOUCH_MODES)?;
    for key in ["deployment_with_pause", "adb_lite_enabled", "kill_adb_on_exit"] {
        doc::boolean(&instance[key], &format!("instance_options.{key}"))?;
    }
    let gpu = &top["static_options"]["gpu_ocr"];
    if !gpu.is_null() && !doc::whole(gpu).is_some_and(|index| index >= 0) {
        return Err(ApiError::invalid("static_options.gpu_ocr must be null or a GPU index (integer >= 0)", "static_options.gpu_ocr"));
    }
    doc::choice(&top["static_options"]["gpu_backend"], "static_options.gpu_backend", GPU_BACKENDS)?;
    doc::choice(&top["client_type"], "client_type", CLIENT_TYPES)?;
    doc::choice(&top["post_action"], "post_action", POST_ACTIONS)?;
    doc::choice(&top["post_power"], "post_power", super::power::ACTIONS)?;
    doc::boolean(&top["post_skip_on_error"], "post_skip_on_error")?;

    let timers = &top["timers"];
    doc::boolean(&timers["force"], "timers.force")?;
    doc::boolean(&timers["notify"], "timers.notify")?;
    if !in_range(&timers["notify_minutes"], NOTIFY_MINUTES) {
        let (low, high) = NOTIFY_MINUTES;
        return Err(ApiError::invalid(format!("timers.notify_minutes must be a whole number of minutes from {low} to {high}"), "timers.notify_minutes"));
    }
    let items = timers["items"].as_array().filter(|items| items.len() == TIMER_COUNT).ok_or_else(|| ApiError::invalid(format!("timers.items must be a list of exactly {TIMER_COUNT} entries"), "timers.items"))?;
    for (index, item) in items.iter().enumerate() {
        let path = format!("timers.items.{index}");
        doc::object(item, &path, Some(&["enabled", "time"]), &["enabled", "time"])?;
        doc::boolean(&item["enabled"], &format!("{path}.enabled"))?;
        if !item["time"].as_str().is_some_and(is_time) {
            return Err(ApiError::invalid(format!("{path}.time must be HH:MM"), format!("{path}.time")));
        }
    }

    let niuza = &top["niuza"];
    doc::string(&niuza["selected"], "niuza.selected")?;
    doc::string(&niuza["selected_battle"], "niuza.selected_battle")?;
    for (key, value) in doc::object(&niuza["options"], "niuza.options", None, &[])? {
        doc::object(value, &format!("niuza.options.{key}"), None, &[])?;
    }

    let updates = &top["updates"];
    doc::boolean(&updates["auto"], "updates.auto")?;
    if !in_range(&updates["interval_hours"], UPDATE_INTERVAL_HOURS) {
        let (low, high) = UPDATE_INTERVAL_HOURS;
        return Err(ApiError::invalid(format!("updates.interval_hours must be a whole number of hours from {low} to {high}"), "updates.interval_hours"));
    }
    let container = &top["container"];
    // Only the shape: that a name is one docker lists is checked when the page changes it (DESIGN 9.2).
    let name = &container["name"];
    if !(name.is_null() || name.as_str().is_some_and(|name| name.is_empty() || super::container::is_name(name))) {
        return Err(ApiError::invalid(format!("container.name must be null, empty or a Docker container name (letters, digits, _ . -, starting with a letter or digit, at most {})", super::container::NAME_MAX), "container.name"));
    }
    doc::boolean(&container["start"], "container.start")?;
    let emulator = &top["emulator"];
    for key in ["mumu_extras", "mumu_touch", "mumu_bridge", "ld_extras"] {
        doc::boolean(&emulator[key], &format!("emulator.{key}"))?;
    }
    for key in ["mumu_path", "ld_path", "program", "args"] {
        doc::string(&emulator[key], &format!("emulator.{key}"))?;
    }
    if !doc::whole(&emulator["wait_seconds"]).is_some_and(|seconds| (10..=900).contains(&seconds)) {
        return Err(ApiError::invalid("emulator.wait_seconds must be a whole number of seconds from 10 to 900", "emulator.wait_seconds"));
    }
    if !doc::whole(&emulator["mumu_index"]).is_some_and(|index| (0..=1023).contains(&index)) {
        return Err(ApiError::invalid("emulator.mumu_index must be an instance number from 0", "emulator.mumu_index"));
    }
    if !emulator["mumu_arm"].is_null() {
        let chosen = doc::object(&emulator["mumu_arm"], "emulator.mumu_arm", Some(&["index", "address"]), &["index", "address"])?;
        doc::string(&chosen["address"], "emulator.mumu_arm.address")?;
        if !doc::whole(&chosen["index"]).is_some_and(|index| (0..=1023).contains(&index)) {
            return Err(ApiError::invalid("emulator.mumu_arm.index must be an instance number from 0", "emulator.mumu_arm.index"));
        }
    }
    if !emulator["ld_index"].is_null() && !doc::whole(&emulator["ld_index"]).is_some_and(|index| (0..=1023).contains(&index)) {
        return Err(ApiError::invalid("emulator.ld_index must be null (from the address) or an instance number from 0", "emulator.ld_index"));
    }
    for (key, choices) in [("screencap", super::emulator::SCREENCAP_METHODS), ("mouse", super::emulator::MOUSE_METHODS), ("keyboard", super::emulator::KEYBOARD_METHODS)] {
        if !top["window"][key].as_u64().is_some_and(|value| choices.contains(&value)) {
            return Err(ApiError::invalid(format!("window.{key} must be one of {choices:?}"), format!("window.{key}")));
        }
    }
    doc::choice(&top["playcover"]["screencap"], "playcover.screencap", super::playcover::SCREENCAPS)?;
    for key in ["mute", "start"] {
        doc::boolean(&top["window"][key], &format!("window.{key}"))?;
    }
    for key in ["program", "args"] {
        doc::string(&top["window"][key], &format!("window.{key}"))?;
    }
    if !in_range(&top["window"]["wait_seconds"], (10, 900)) {
        return Err(ApiError::invalid("window.wait_seconds must be a whole number of seconds from 10 to 900", "window.wait_seconds"));
    }
    for key in ["power_on", "keep_on"] {
        doc::boolean(&top["arps"][key], &format!("arps.{key}"))?;
    }
    doc::choice(&top["arps"]["exit"], "arps.exit", ARPS_EXITS)?;
    let run = &top["run"];
    for key in ["script_before", "script_after"] {
        doc::string(&run[key], &format!("run.{key}"))?;
    }
    for key in ["script_before_on", "script_after_on", "script_on_battle", "script_on_stop", "limit", "limit_post_action", "keep_awake", "keep_screen_on"] {
        doc::boolean(&run[key], &format!("run.{key}"))?;
    }
    if !in_range(&run["limit_minutes"], RUN_LIMIT_MINUTES) {
        let (low, high) = RUN_LIMIT_MINUTES;
        return Err(ApiError::invalid(format!("run.limit_minutes must be a whole number of minutes from {low} to {high}"), "run.limit_minutes"));
    }
    let recruit = &top["recruit_calc"];
    let select = recruit["select"].as_array().filter(|levels| levels.iter().all(|level| in_range(level, (3, 6))));
    if select.is_none() {
        return Err(ApiError::invalid("recruit_calc.select must be a list of the levels 3 to 6", "recruit_calc.select"));
    }
    for key in ["set_time", "show_potential"] {
        doc::boolean(&recruit[key], &format!("recruit_calc.{key}"))?;
    }
    for key in ["time_3", "time_4"] {
        if !doc::whole(&recruit[key]).is_some_and(|minutes| (60..=540).contains(&minutes) && minutes % 10 == 0) {
            return Err(ApiError::invalid(format!("recruit_calc.{key} must be 60 to 540 minutes in steps of 10"), format!("recruit_calc.{key}")));
        }
    }
    doc::choice(&top["ui"]["lang"], "ui.lang", UI_LANGS)?;
    doc::choice(&top["ui"]["theme"], "ui.theme", UI_THEMES)?;
    doc::boolean(&top["ui"]["hide_closed_stages"], "ui.hide_closed_stages")?;
    if !in_range(&top["ui"]["shot_interval"], SHOT_INTERVAL_SECONDS) {
        let (low, high) = SHOT_INTERVAL_SECONDS;
        return Err(ApiError::invalid(format!("ui.shot_interval must be a whole number of seconds from {low} to {high}"), "ui.shot_interval"));
    }
    Ok(())
}

/// A stored config with the keys of this version filled in from the defaults, and the legacy keys and values dropped.
/// Other unknown keys stay, and fail validation.
pub fn fill_config(raw: &Value) -> Value {
    let Some(stored) = raw.as_object() else {
        return raw.clone();
    };
    let mut filled = stored.clone();
    for (section, keys) in LEGACY_KEYS {
        if let Some(Value::Object(map)) = filled.get_mut(*section) {
            for key in *keys {
                map.remove(*key);
            }
        }
    }
    for (section, key, gone) in LEGACY_VALUES {
        if let Some(Value::Object(map)) = filled.get_mut(*section)
            && map.get(*key).and_then(Value::as_str).is_some_and(|value| gone.contains(&value))
        {
            map.remove(*key);
        }
    }
    // The switch that stopped the device after a run is gone: 完成后 on 一键长草 does it. It could be on only with a device.
    let device = raw["container"]["name"] != "" || raw["emulator"]["program"].as_str().is_some_and(|program| !program.trim().is_empty());
    if raw["container"]["stop"] == true && device && raw["connection"]["preset"] != "Waydroid" {
        filled.insert("post_action".into(), json!("exit_container"));
    }
    // 0.1.2 and 0.1.3 stored their defaults for the game's Windows client in every config; the first do not work, the
    // second only while nothing covers the game. Whoever does not use that client yet gets today's.
    let old = [json!({"screencap": 16, "mouse": 256, "keyboard": 2}), json!({"screencap": 32, "mouse": 1024, "keyboard": 2})];
    if filled.get("window").is_some_and(|window| old.contains(window)) && raw["connection"]["preset"] != "PC" {
        filled.remove("window");
    }
    // A script used to run whenever its line was filled in. Each has a switch of its own now (MAA v6.24.0-beta.1): a
    // config from before gets it switched on for a line that is filled in, so that what ran goes on running.
    if let Some(Value::Object(run)) = filled.get_mut("run") {
        for key in ["script_before", "script_after"] {
            let on = format!("{key}_on");
            if !run.contains_key(&on) {
                let filled_in = run.get(key).and_then(Value::as_str).is_some_and(|line| !line.trim().is_empty());
                run.insert(on, json!(filled_in));
            }
        }
    }
    let defaults = default_config();
    for (key, default) in defaults.as_object().into_iter().flatten() {
        match (filled.get_mut(key), default) {
            (None, _) => {
                filled.insert(key.clone(), default.clone());
            }
            (Some(Value::Object(section)), Value::Object(default_section)) => {
                for (sub, sub_default) in default_section {
                    section.entry(sub.clone()).or_insert_with(|| sub_default.clone());
                }
            }
            _ => {}
        }
    }
    if let Some(Value::Array(items)) = filled.get_mut("timers").and_then(|timers| timers.get_mut("items"))
        && items.len() < TIMER_COUNT
    {
        let more: Vec<Value> = defaults["timers"]["items"].as_array().into_iter().flatten().skip(items.len()).cloned().collect();
        items.extend(more);
    }
    Value::Object(filled)
}

/// `partial` sections merged into `current`, key by key; `niuza.options` per entry (null removes one); lists replaced.
pub fn merge_config(current: &Value, partial: &Value) -> ApiResult<Value> {
    let partial = doc::object(partial, "", Some(TOP_KEYS), &[])?;
    let mut merged = current.clone();
    for (key, value) in partial {
        match (merged.get_mut(key), value) {
            (Some(Value::Object(section)), Value::Object(changes)) => {
                for (sub, sub_value) in changes {
                    match (key.as_str(), sub.as_str(), sub_value, section.get_mut("options")) {
                        ("niuza", "options", Value::Object(entries), Some(Value::Object(options))) => {
                            for (entry, entry_options) in entries {
                                if entry_options.is_null() {
                                    options.remove(entry);
                                } else {
                                    options.insert(entry.clone(), entry_options.clone());
                                }
                            }
                        }
                        _ => {
                            section.insert(sub.clone(), sub_value.clone());
                        }
                    }
                }
            }
            _ => {
                merged[key] = value.clone();
            }
        }
    }
    validate_config(&merged)?;
    Ok(merged)
}

fn new_task_id(existing: &[String]) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    loop {
        let mut bytes = [0u8; 6];
        getrandom::fill(&mut bytes).expect("the system has random numbers");
        let candidate: String = bytes.iter().map(|byte| ALPHABET[usize::from(*byte) % ALPHABET.len()] as char).collect();
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
}

fn is_task_id(text: &str) -> bool {
    (1..=32).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn weekdays(value: &Value, path: &str) -> ApiResult<Vec<i64>> {
    let message = format!("{path} must be a list of weekday numbers, 1 (Monday) to 7 (Sunday)");
    let days = value.as_array().ok_or_else(|| ApiError::invalid(message, path))?;
    let mut result = Vec::new();
    for (index, day) in days.iter().enumerate() {
        match doc::whole(day) {
            Some(number) if (1..=7).contains(&number) => result.push(number),
            _ => return Err(ApiError::invalid(format!("{path}.{index} must be a weekday number, 1 (Monday) to 7 (Sunday)"), format!("{path}.{index}"))),
        }
    }
    result.sort_unstable();
    result.dedup();
    Ok(result)
}

/// Checks a task list. Missing ids are assigned; missing `name`, `enabled`, `weekdays` and `params` get their defaults.
pub fn validate_tasks(tasks: &Value, path: &str) -> ApiResult<Vec<Value>> {
    let list = tasks.as_array().ok_or_else(|| ApiError::invalid(format!("{path} must be a list"), path))?;
    let mut result: Vec<Value> = Vec::with_capacity(list.len());
    let mut seen: Vec<String> = Vec::new();
    for (index, task) in list.iter().enumerate() {
        let task_path = join(path, index);
        let map = doc::object(task, &task_path, Some(&["id", "type", "name", "enabled", "weekdays", "params"]), &["type"])?;
        let id = match map.get("id") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(id)) if id.is_empty() => String::new(),
            Some(Value::String(id)) if is_task_id(id) => {
                if seen.contains(id) {
                    return Err(ApiError::invalid(format!("duplicate task id '{id}'"), format!("{task_path}.id")));
                }
                seen.push(id.clone());
                id.clone()
            }
            Some(_) => return Err(ApiError::invalid(format!("{task_path}.id must be 1-32 letters, digits, '-' or '_'"), format!("{task_path}.id"))),
        };
        let kind = map["type"].as_str().filter(|kind| is_task_type(kind)).ok_or_else(|| ApiError::invalid(format!("{task_path}.type: unknown task type {}", map["type"]), format!("{task_path}.type")))?;
        let name = doc::string(map.get("name").unwrap_or(&json!("")), &format!("{task_path}.name"))?.to_owned();
        let enabled = doc::boolean(map.get("enabled").unwrap_or(&json!(true)), &format!("{task_path}.enabled"))?;
        let days = weekdays(map.get("weekdays").unwrap_or(&json!([1, 2, 3, 4, 5, 6, 7])), &format!("{task_path}.weekdays"))?;
        let empty = json!({});
        let params = doc::object(map.get("params").unwrap_or(&empty), &format!("{task_path}.params"), None, &[])?;
        result.push(json!({"id": id, "type": kind, "name": name, "enabled": enabled, "weekdays": days, "params": params}));
    }
    for task in &mut result {
        if task["id"] == "" {
            let id = new_task_id(&seen);
            seen.push(id.clone());
            task["id"] = json!(id);
        }
    }
    Ok(result)
}

/// A maa-cli task file (JSON) as list tasks without ids, and warnings for the parts that were left out.
pub fn parse_task_file(text: &Value) -> ApiResult<(Vec<Value>, Vec<String>)> {
    let text = text.as_str().ok_or_else(|| ApiError::invalid("text must be a string", "text"))?;
    let document: Value = serde_json::from_str(text).map_err(|error| ApiError::invalid(format!("text is not valid JSON: {error}"), "text"))?;
    let mut warnings = Vec::new();
    let raw_tasks = match &document {
        Value::Array(tasks) => tasks,
        Value::Object(map) => {
            let tasks = map.get("tasks").and_then(Value::as_array).ok_or_else(|| ApiError::invalid("the task file must have a 'tasks' list", "tasks"))?;
            for key in map.keys().filter(|key| *key != "tasks" && *key != "$schema") {
                warnings.push(format!("top-level key '{key}' ignored"));
            }
            tasks
        }
        _ => return Err(ApiError::invalid("the task file must be a JSON object with a 'tasks' list", "text")),
    };
    let mut tasks = Vec::new();
    for (index, raw) in raw_tasks.iter().enumerate() {
        let path = format!("tasks.{index}");
        let map = raw.as_object().ok_or_else(|| ApiError::invalid(format!("{path} must be an object"), &path))?;
        let kind = map.get("type").and_then(Value::as_str).filter(|kind| TASK_TYPES.contains(kind)).ok_or_else(|| ApiError::invalid(format!("{path}.type: unknown task type {}", map.get("type").unwrap_or(&Value::Null)), format!("{path}.type")))?;
        let name = match map.get("name") {
            None | Some(Value::Null) => String::new(),
            Some(name) => doc::string(name, &format!("{path}.name"))?.to_owned(),
        };
        let params = match map.get("params") {
            None | Some(Value::Null) => Map::new(),
            Some(params) => doc::object(params, &format!("{path}.params"), None, &[])?.clone(),
        };
        let label = format!("task {} ({})", index + 1, if name.is_empty() { kind } else { &name });
        let ignored: Vec<&str> = ["variants", "strategy"].into_iter().filter(|key| map.contains_key(*key)).collect();
        if !ignored.is_empty() {
            warnings.push(format!("{label}: {} ignored; only the base params were imported", ignored.join(" and ")));
        }
        for key in map.keys().filter(|key| !["type", "name", "params", "variants", "strategy"].contains(&key.as_str())) {
            warnings.push(format!("{label}: key '{key}' ignored"));
        }
        tasks.push(json!({"type": kind, "name": name, "enabled": true, "params": params}));
    }
    Ok((tasks, warnings))
}

/// The task whose params a shared 牛杂 entry shows (maa-webui DESIGN 7.4): the list's first of that type.
pub fn shared_task<'a>(tasks: &'a [Value], kind: &str) -> Option<&'a Value> {
    tasks.iter().find(|task| task["type"] == kind)
}

/// For each shared type that `old` has and `new` lacks: entry value -> the params of old's first task of that type.
fn kept_settings(old: &[Value], new: &[Value], shared: &[(String, String)]) -> Map<String, Value> {
    let mut kept = Map::new();
    for (kind, entry) in shared {
        if let Some(first) = shared_task(old, kind)
            && shared_task(new, kind).is_none()
            && first["params"].is_object()
        {
            kept.insert(entry.clone(), first["params"].clone());
        }
    }
    kept
}

fn check_rev(rev: &Value, current: &str) -> ApiResult<()> {
    match rev.as_str() {
        None | Some("") => Err(ApiError::invalid("rev is required", "rev")),
        Some(rev) if rev != current => Err(ApiError::conflict("the document was changed elsewhere; reload and try again").field("rev")),
        Some(_) => Ok(()),
    }
}

/// A config change that was saved: the old and the new config, for whoever must follow it (timers, ...).
#[derive(Debug)]
pub struct ConfigChange {
    pub old: Value,
    pub new: Value,
}

/// The config and the list of one profile, in memory and on disk. The profile keeps it behind a lock.
pub struct Store {
    config_path: PathBuf,
    queue_path: PathBuf,
    config: Value,
    tasks: Vec<Value>,
    /// The list's file could not be used when this was loaded: it is set aside, and the list is the default one.
    list_set_aside: bool,
}

impl Store {
    /// Whether the list's file was set aside at this load, so that the list is the default one and not the user's.
    pub fn list_set_aside(&self) -> bool {
        self.list_set_aside
    }

    /// Loads (or creates) both files. An invalid file is renamed aside and replaced by the defaults; the warnings say so.
    /// `defaults` gives a task type's catalog defaults, for the seeded list.
    pub fn load(folder: &Path, defaults: &dyn Fn(&str) -> Value) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let config_path = folder.join("config.json");
        let queue_path = folder.join("queue.json");
        let config = match doc::read_json(&config_path) {
            Ok(raw) => {
                let filled = fill_config(&raw);
                match validate_config(&filled) {
                    Ok(()) => {
                        if filled != raw {
                            let _ = doc::write_json(&config_path, &filled);
                        }
                        filled
                    }
                    Err(error) => {
                        warnings.push(set_aside(&config_path, &error.to_string()));
                        default_config()
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => default_config(),
            Err(error) => {
                warnings.push(set_aside(&config_path, &error.to_string()));
                default_config()
            }
        };
        if !config_path.exists() {
            let _ = doc::write_json(&config_path, &config);
        }
        let mut store = Self { config_path, queue_path, config, tasks: Vec::new(), list_set_aside: false };
        let mut older = false;
        let raw_tasks = match doc::read_json(&store.queue_path) {
            Ok(document) => match doc::object(&document, "", Some(&["version", "tasks"]), &["tasks"]).and_then(|map| validate_tasks(&map["tasks"], "tasks").map(|tasks| (tasks, map["tasks"].clone()))) {
                Ok((mut tasks, raw)) => {
                    older = doc::whole(&document["version"]).is_none_or(|version| version < QUEUE_VERSION);
                    if older {
                        stages_by_kind(&mut tasks);
                    }
                    store.tasks = tasks;
                    Some(raw)
                }
                Err(error) => {
                    warnings.push(set_aside(&store.queue_path, &error.to_string()));
                    store.list_set_aside = true;
                    None
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                warnings.push(set_aside(&store.queue_path, &error.to_string()));
                store.list_set_aside = true;
                None
            }
        };
        if raw_tasks.is_none() {
            store.tasks = seed_tasks(defaults);
        }
        // Also with nothing to change: the version says that what is typed from now on is meant as it reads.
        if older || raw_tasks.as_ref() != Some(&Value::Array(store.tasks.clone())) {
            let _ = doc::write_json(&store.queue_path, &store.queue_file());
        }
        (store, warnings)
    }

    pub fn config(&self) -> &Value {
        &self.config
    }

    pub fn config_rev(&self) -> String {
        doc::rev(&self.config)
    }

    pub fn config_doc(&self) -> Value {
        json!({"config": self.config, "rev": self.config_rev()})
    }

    /// Merges `partial` into the config when `rev` is the current one (unless `check_rev` is false).
    pub fn update_config(&mut self, partial: &Value, rev: &Value, check: bool) -> ApiResult<Option<ConfigChange>> {
        if check {
            check_rev(rev, &self.config_rev())?;
        }
        let merged = merge_config(&self.config, partial)?;
        self.save_config(merged)
    }

    fn save_config(&mut self, merged: Value) -> ApiResult<Option<ConfigChange>> {
        if merged == self.config {
            return Ok(None);
        }
        doc::write_json(&self.config_path, &merged).map_err(|error| ApiError::new(500, format!("config.json could not be written: {error}")))?;
        let old = std::mem::replace(&mut self.config, merged);
        Ok(Some(ConfigChange { old, new: self.config.clone() }))
    }

    pub fn tasks(&self) -> &[Value] {
        &self.tasks
    }

    pub fn queue_rev(&self) -> String {
        doc::rev(&json!({"tasks": self.tasks}))
    }

    pub fn queue_doc(&self) -> Value {
        json!({"tasks": self.tasks, "rev": self.queue_rev()})
    }

    fn queue_file(&self) -> Value {
        json!({"version": QUEUE_VERSION, "tasks": self.tasks})
    }

    pub fn find_task(&self, id: &str) -> Option<&Value> {
        self.tasks.iter().find(|task| task["id"] == id)
    }

    /// The whole list, when `rev` is the current one. `shared` names, per task type, the 牛杂 entry that shares the
    /// settings of the list's first task of that type (maa-webui DESIGN 7.4).
    pub fn set_tasks(&mut self, tasks: &Value, rev: &Value, shared: &[(String, String)]) -> ApiResult<Option<ConfigChange>> {
        check_rev(rev, &self.queue_rev())?;
        let validated = validate_tasks(tasks, "tasks")?;
        self.write_tasks(validated, shared)
    }

    /// Imported tasks appended to the list, or in its place.
    pub fn import_tasks(&mut self, tasks: Vec<Value>, replace: bool, shared: &[(String, String)]) -> ApiResult<Option<ConfigChange>> {
        let mut combined: Vec<Value> = if replace { Vec::new() } else { self.tasks.clone() };
        combined.extend(tasks.into_iter().map(|mut task| {
            task["id"] = json!("");
            task
        }));
        let validated = validate_tasks(&Value::Array(combined), "tasks")?;
        self.write_tasks(validated, shared)
    }

    /// A change the server makes to one task by itself (the next base plan): `change` gets a copy and returns it changed,
    /// or None. False when there is no such task or nothing changed.
    pub fn update_task(&mut self, id: &str, change: impl FnOnce(Value) -> Option<Value>) -> ApiResult<bool> {
        let Some(index) = self.tasks.iter().position(|task| task["id"] == id) else {
            return Ok(false);
        };
        let Some(changed) = change(self.tasks[index].clone()) else {
            return Ok(false);
        };
        if changed == self.tasks[index] {
            return Ok(false);
        }
        let mut tasks = self.tasks.clone();
        tasks[index] = changed;
        let validated = validate_tasks(&Value::Array(tasks), "tasks")?;
        self.write_tasks(validated, &[])?;
        Ok(true)
    }

    fn write_tasks(&mut self, tasks: Vec<Value>, shared: &[(String, String)]) -> ApiResult<Option<ConfigChange>> {
        let kept = kept_settings(&self.tasks, &tasks, shared);
        let mut change = None;
        if !kept.is_empty() {
            // The list's last task of a shared type is going: its params become the entry's own settings, written before
            // the list, so that they are in one place or the other whatever happens in between.
            let merged = merge_config(&self.config, &json!({"niuza": {"options": kept}}))?;
            change = self.save_config(merged)?;
        }
        let file = json!({"version": QUEUE_VERSION, "tasks": tasks});
        doc::write_json(&self.queue_path, &file).map_err(|error| ApiError::new(500, format!("queue.json could not be written: {error}")))?;
        self.tasks = tasks;
        Ok(change)
    }
}

/// A list from before version 2 names a resource stage as the stage list offered it then, by its highest stage
/// (`CE-6`), which MaaCore took for "the highest I can auto-deploy". Since MAA v6.24.0-beta.1 that is the kind alone
/// (`CE`), and `CE-6` is that one stage and nothing else: the five names become their kinds, once, as MAA's GUI moves
/// its own settings (`ResourceStageMigrationConverter`). 关卡指定 and 候选关卡 of every 理智作战.
fn stages_by_kind(tasks: &mut [Value]) {
    const BEFORE: [(&str, &str); 5] = [("CE-6", "CE"), ("LS-6", "LS"), ("CA-5", "CA"), ("AP-5", "AP"), ("SK-5", "SK")];
    let moved = |stage: &mut Value| {
        if let Some((_, kind)) = BEFORE.iter().find(|(before, _)| stage.as_str() == Some(before)) {
            *stage = json!(kind);
        }
    };
    for task in tasks.iter_mut().filter(|task| task["type"] == "Fight") {
        let Some(params) = task["params"].as_object_mut() else { continue };
        params.get_mut("stage").map(moved);
        params.get_mut("candidate_stages").and_then(Value::as_array_mut).into_iter().flatten().for_each(moved);
    }
}

fn seed_tasks(defaults: &dyn Fn(&str) -> Value) -> Vec<Value> {
    let tasks: Vec<Value> = DEFAULT_QUEUE.iter().map(|(kind, enabled)| json!({"type": kind, "name": "", "enabled": enabled, "params": defaults(kind)})).collect();
    validate_tasks(&Value::Array(tasks), "tasks").unwrap_or_default()
}

/// Renames an invalid file aside (`<name>.invalid-<stamp>`) and says so.
pub(super) fn set_aside(path: &Path, detail: &str) -> String {
    let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target = path.with_file_name(format!("{name}.invalid-{stamp}"));
    let moved = if std::fs::rename(path, &target).is_ok() { format!("; moved to {}", target.file_name().unwrap_or_default().to_string_lossy()) } else { String::new() };
    format!("{name} was invalid ({detail}){moved}; using defaults")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_defaults(_: &str) -> Value {
        json!({})
    }

    #[test]
    fn earlier_modes_for_the_pc_client_are_replaced_until_it_is_used() {
        let mut old = default_config();
        old["window"] = json!({"screencap": 16, "mouse": 256, "keyboard": 2});
        assert_eq!(fill_config(&old)["window"], default_config()["window"]);
        old["window"] = json!({"screencap": 32, "mouse": 1024, "keyboard": 2});
        assert_eq!(fill_config(&old)["window"], default_config()["window"], "0.1.3's");
        old["connection"]["preset"] = json!("PC");
        let modes = |window: &Value| [window["screencap"].clone(), window["mouse"].clone(), window["keyboard"].clone()];
        assert_eq!(modes(&fill_config(&old)["window"]), modes(&old["window"]), "chosen by somebody who uses it");
        old["connection"]["preset"] = json!("ADB");
        old["window"]["keyboard"] = json!(4);
        assert_eq!(modes(&fill_config(&old)["window"]), modes(&old["window"]), "not those defaults");
    }

    /// A config from before the scripts had switches: a line that is filled in keeps running.
    #[test]
    fn a_script_of_an_older_config_stays_switched_on() {
        let mut old = default_config();
        let run = old["run"].as_object_mut().unwrap();
        run.remove("script_before_on");
        run.remove("script_after_on");
        run.insert("script_before".into(), json!("/home/user/1.sh"));
        run.insert("script_after".into(), json!("  "));
        let filled = fill_config(&old);
        assert_eq!((filled["run"]["script_before_on"].clone(), filled["run"]["script_after_on"].clone()), (json!(true), json!(false)));
        assert!(validate_config(&filled).is_ok());
        // Switched off by the user since: it stays off.
        old["run"]["script_before_on"] = json!(false);
        assert_eq!(fill_config(&old)["run"]["script_before_on"], false);
        assert_eq!(default_config()["run"]["script_before_on"], false);
    }

    #[test]
    fn the_stop_after_a_run_of_older_configs_becomes_the_choice_under_after_completion() {
        let mut old = default_config();
        old["container"] = json!({"name": "", "start": true, "stop": true, "stop_delay_minutes": 6});
        let filled = fill_config(&old);
        assert_eq!((filled["container"].clone(), filled["post_action"].clone()), (json!({"name": "", "start": true}), json!("none")), "no container: nothing was stopped");
        validate_config(&filled).unwrap();
        for name in [json!("android-1"), Value::Null] {
            old["container"]["name"] = name;
            old["post_action"] = json!("exit_game");
            assert_eq!(fill_config(&old)["post_action"], "exit_container");
        }
        old["container"]["stop"] = json!(false);
        assert_eq!(fill_config(&old)["post_action"], "exit_game");
        assert!(validate_config(&old).is_err(), "no such setting any more");
    }

    #[test]
    fn the_default_config_is_valid_and_complete() {
        validate_config(&default_config()).unwrap();
        assert_eq!(default_config()["timers"]["items"][7], json!({"enabled": false, "time": "21:00"}));
    }

    #[test]
    fn config_checks_name_the_field() {
        let mut config = default_config();
        config["timers"]["notify_minutes"] = json!(1440);
        assert_eq!(validate_config(&config).unwrap_err().field.as_deref(), Some("timers.notify_minutes"));
        config["timers"]["notify_minutes"] = json!(1439);
        config["timers"]["items"][2]["time"] = json!("24:00");
        assert_eq!(validate_config(&config).unwrap_err().field.as_deref(), Some("timers.items.2.time"));
        let mut config = default_config();
        config["updates"]["interval_hours"] = json!(0);
        assert_eq!(validate_config(&config).unwrap_err().field.as_deref(), Some("updates.interval_hours"));
        let mut config = default_config();
        config["extra"] = json!(1);
        assert_eq!(validate_config(&config).unwrap_err().field.as_deref(), Some("extra"));
        for time in ["00:00", "09:59", "23:59"] {
            assert!(is_time(time), "{time}");
        }
        for time in ["24:00", "9:00", "12:60", "ab:cd", "12-00"] {
            assert!(!is_time(time), "{time}");
        }
    }

    #[test]
    fn old_configs_are_filled_and_cleaned() {
        let mut stored = default_config();
        stored["static_options"]["cpu_ocr"] = json!(true);
        stored["connection"]["preset"] = json!("MuMuPro");
        stored.as_object_mut().unwrap().remove("ui");
        // A setting that came later: the files of before load with its default.
        stored["emulator"].as_object_mut().unwrap().remove("mumu_arm");
        stored["timers"]["items"].as_array_mut().unwrap().truncate(3);
        let filled = fill_config(&stored);
        validate_config(&filled).unwrap();
        assert_eq!(filled["connection"]["preset"], "ADB");
        assert!(filled["emulator"].as_object().unwrap().get("mumu_arm").is_some_and(Value::is_null));
        assert_eq!((filled["ui"]["theme"].as_str(), filled["ui"]["shot_interval"].as_i64()), (Some("system"), Some(3)));
        assert_eq!(filled["timers"]["items"].as_array().unwrap().len(), 8);
    }

    #[test]
    fn a_merge_changes_only_what_it_names() {
        let mut current = default_config();
        current["niuza"]["options"] = json!({"A": {"x": 1}, "B": {"y": 2}});
        let merged = merge_config(&current, &json!({"ui": {"theme": "dark"}, "niuza": {"options": {"A": null, "C": {"z": 3}}}})).unwrap();
        assert_eq!(merged["ui"], json!({"lang": "zh", "theme": "dark", "hide_closed_stages": true, "shot_interval": 3}));
        assert_eq!(merged["niuza"]["options"], json!({"B": {"y": 2}, "C": {"z": 3}}));
        // The instance of MuMu on ARM an address was picked from: both or null.
        let picked = json!({"index": 1, "address": "172.28.1.5:5555"});
        assert_eq!(merge_config(&current, &json!({"emulator": {"mumu_arm": picked.clone()}})).unwrap()["emulator"]["mumu_arm"], picked);
        for (bad, field) in [(json!(1), "emulator.mumu_arm"), (json!({"index": -1, "address": ""}), "emulator.mumu_arm.index"), (json!({"index": 1, "address": 5}), "emulator.mumu_arm.address")] {
            assert_eq!(merge_config(&current, &json!({"emulator": {"mumu_arm": bad}})).unwrap_err().field.as_deref(), Some(field));
        }
        assert_eq!(merge_config(&current, &json!({"ui": {"theme": "pink"}})).unwrap_err().field.as_deref(), Some("ui.theme"));
        for seconds in [json!(0), json!(61), json!(1.5), json!("3")] {
            assert_eq!(merge_config(&current, &json!({"ui": {"shot_interval": seconds}})).unwrap_err().field.as_deref(), Some("ui.shot_interval"));
        }
        assert_eq!(merge_config(&current, &json!({"ui": {"shot_interval": 1}})).unwrap()["ui"]["shot_interval"], 1);
    }

    #[test]
    fn tasks_get_ids_and_defaults() {
        let tasks = validate_tasks(&json!([{"type": "Fight", "weekdays": [7, 1, 1]}, {"id": "ab", "type": "StockCraft"}]), "tasks").unwrap();
        assert_eq!(tasks[0]["weekdays"], json!([1, 7]));
        assert_eq!(tasks[0]["enabled"], true);
        assert_eq!(tasks[0]["id"].as_str().unwrap().len(), 6);
        assert_eq!(tasks[1]["id"], "ab");
        let duplicate = validate_tasks(&json!([{"id": "a", "type": "Fight"}, {"id": "a", "type": "Mall"}]), "tasks").unwrap_err();
        assert_eq!(duplicate.field.as_deref(), Some("tasks.1.id"));
        assert_eq!(validate_tasks(&json!([{"type": "Nope"}]), "tasks").unwrap_err().field.as_deref(), Some("tasks.0.type"));
        assert_eq!(validate_tasks(&json!([{"type": "Fight", "weekdays": [8]}]), "tasks").unwrap_err().field.as_deref(), Some("tasks.0.weekdays.0"));
    }

    #[test]
    fn a_task_file_is_imported_with_warnings() {
        let text = json!(r#"{"tasks": [{"type": "Fight", "params": {"stage": "1-7"}, "variants": []}, {"type": "Award", "x": 1}], "client": 1}"#);
        let (tasks, warnings) = parse_task_file(&text).unwrap();
        assert_eq!(tasks[0], json!({"type": "Fight", "name": "", "enabled": true, "params": {"stage": "1-7"}}));
        assert_eq!(warnings, ["top-level key 'client' ignored", "task 1 (Fight): variants ignored; only the base params were imported", "task 2 (Award): key 'x' ignored"]);
        assert_eq!(parse_task_file(&json!(r#"[{"type": "StockCraft"}]"#)).unwrap_err().field.as_deref(), Some("tasks.0.type"));
    }

    #[test]
    fn the_store_keeps_revisions_and_shared_settings() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, warnings) = Store::load(folder.path(), &no_defaults);
        assert!(warnings.is_empty());
        assert_eq!(store.tasks().len(), DEFAULT_QUEUE.len());
        let rev = json!(store.queue_rev());
        let shared = [("Roguelike".to_owned(), "Roguelike@Entry".to_owned())];
        let mut tasks: Vec<Value> = store.tasks().to_vec();
        tasks[6]["params"] = json!({"theme": "Sami"});
        store.set_tasks(&Value::Array(tasks), &rev, &shared).unwrap();
        let without: Vec<Value> = store.tasks().iter().filter(|task| task["type"] != "Roguelike").cloned().collect();
        let change = store.set_tasks(&Value::Array(without), &json!(store.queue_rev()), &shared).unwrap().unwrap();
        assert_eq!(change.new["niuza"]["options"]["Roguelike@Entry"], json!({"theme": "Sami"}));
        assert_eq!(store.set_tasks(&json!([]), &rev, &shared).unwrap_err().status, 409);

        let (again, _) = Store::load(folder.path(), &no_defaults);
        assert_eq!(again.tasks(), store.tasks());
        assert_eq!(again.config(), store.config());
    }

    /// A list from before version 2: the five names the stage list offered become their kinds, once.
    #[test]
    fn a_list_from_before_the_kinds_of_resource_stages() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("queue.json");
        let tasks = json!([
            {"id": "a", "type": "Fight", "name": "", "enabled": true, "weekdays": [1, 2, 3, 4, 5, 6, 7], "params": {"stage": "CE-6", "candidate_stages": ["AP-5", "CE-5", "1-7", "LS-6", "ca-5"]}},
            {"id": "b", "type": "Fight", "name": "", "enabled": true, "weekdays": [1, 2, 3, 4, 5, 6, 7], "params": {"stage": "SK-5"}},
            {"id": "c", "type": "Custom", "name": "", "enabled": true, "weekdays": [1, 2, 3, 4, 5, 6, 7], "params": {"stage": "CE-6"}},
        ]);
        std::fs::write(&file, json!({"version": 1, "tasks": tasks}).to_string()).unwrap();
        let (store, warnings) = Store::load(folder.path(), &no_defaults);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(store.tasks()[0]["params"], json!({"stage": "CE", "candidate_stages": ["AP", "CE-5", "1-7", "LS", "ca-5"]}));
        assert_eq!((store.tasks()[1]["params"]["stage"].clone(), store.tasks()[2]["params"]["stage"].clone()), (json!("SK"), json!("CE-6")), "only 理智作战");
        let written = doc::read_json(&file).unwrap();
        assert_eq!((written["version"].clone(), written["tasks"][0]["params"]["stage"].clone()), (json!(2), json!("CE")));

        // From then on a name is meant as it reads: CE-6 is that stage.
        std::fs::write(&file, json!({"version": 2, "tasks": tasks}).to_string()).unwrap();
        let (store, _) = Store::load(folder.path(), &no_defaults);
        assert_eq!(store.tasks()[0]["params"]["stage"], "CE-6");
        // A list without such a stage takes the version too.
        std::fs::write(&file, json!({"tasks": [tasks[2].clone()]}).to_string()).unwrap();
        let _ = Store::load(folder.path(), &no_defaults);
        assert_eq!(doc::read_json(&file).unwrap()["version"], 2);
    }

    #[test]
    fn an_invalid_file_is_set_aside() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("config.json"), "{not json").unwrap();
        let (store, warnings) = Store::load(folder.path(), &no_defaults);
        assert_eq!(store.config(), &default_config());
        assert!(warnings[0].starts_with("config.json was invalid ("), "{}", warnings[0]);
        assert!(std::fs::read_dir(folder.path()).unwrap().any(|entry| entry.unwrap().file_name().to_string_lossy().starts_with("config.json.invalid-")));
    }
}
