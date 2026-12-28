//! What a run makes of the list's tasks for the day it runs on, as MAA's GUI does when it hands them to MaaCore: the
//! first open one of 理智作战's 候选关卡, 当前/上次 in place of an event stage that is over, 理智药 that expires this week near
//! the end of an event, and 信用收支's 一日只执行一次 and its OF-1. The settings for it are `local` fields of the forms (`render::sent_params`): MaaCore never sees them.

use std::sync::Arc;

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use super::{
    app::App,
    doc,
    error::{ApiError, ApiResult},
    install,
    log::Level,
    niuza, options,
    profile::Profile,
    render::{game_day, task_label},
};

/// 理智作战: the stages after 关卡指定, the first open one is fought (the GUI's StagePlan).
pub const CANDIDATES: &str = "candidate_stages";
/// 理智作战: 活动结束前 48H 吃当周过期理智药.
pub const EVENT_END: &str = "event_end_medicine";
/// 理智作战: 允许使用源石保存状态; without it 使用源石 counts for one run.
pub const KEEP_STONE: &str = "stone_keep";
/// 理智作战: 过期活动关卡重置为, `current` (当前/上次) or `keep`.
pub const EXPIRED: &str = "expired_stage";
/// 信用收支, by the param it switches off: the setting, its default (the GUI's), what is written in the log, and the
/// steps of MaaCore that say it was done.
const ONCE: [(&str, &str, bool, &str, &[&str]); 2] = [("visit_friends", "visit_friends_once_a_day", false, "friends have been visited", &["VisitLimited", "VisitNextBlack"]), ("credit_fight", "credit_fight_once_a_day", true, "OF-1 has been fought", &["StageDrops-Stars-3"])];
/// `state.json`: task id -> param -> the game day it was last done.
pub const DONE: &str = "mall_done";
const SUB_TASK_COMPLETED: i32 = 20002;

fn candidates(task: &Value) -> Vec<String> {
    task["params"][CANDIDATES].as_array().into_iter().flatten().filter_map(|stage| stage.as_str().map(|stage| stage.trim().to_owned())).filter(|stage| !stage.is_empty()).collect()
}

fn watches_event(task: &Value) -> bool {
    task["params"][EVENT_END] == true
}

fn is_event_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    (4..=5).contains(&bytes.len()) && bytes[..2].iter().all(u8::is_ascii_alphabetic) && bytes[2] == b'-' && bytes[3..].iter().all(u8::is_ascii_digit)
}

/// Whether `stage` can be fought now, by the page's stage list (`options::stage_options`): the rules of its note under
/// the field (`stageNote`). A code the list does not know is open, except two letters and a number (`AD-7`) and an
/// `SSReopen-XX`, which are of an event or a rerun that has ended (as `is_over` has it); without MAA's activity data
/// nobody can tell, so it counts as open.
fn is_open(stage: &str, stages: &Value) -> bool {
    let code = options::stage_code(stage);
    let listed = || stages["options"].as_array().into_iter().flatten();
    let series = || listed().find(|entry| entry["kind"] == "permanent" && entry["value"].as_str().is_some_and(|value| is_event_code(value) && value[..3] == code[..3]));
    match listed().find(|entry| entry["value"] == stage || entry["value"] == code).or_else(|| if is_event_code(code) { series() } else { None }) {
        Some(entry) => entry["open"] == true && entry["usable"] != false,
        None => !(is_event_code(code) || stage.starts_with("SSReopen-")) || stages["activity"] != true,
    }
}

/// Whether `stage` belongs to an event that has ended: a code of an event, or an `SSReopen-XX`, that is no longer listed.
/// Without MAA's activity data nobody can tell. The GUI resets such a stage in its settings; here the setting stays.
fn is_over(stage: &str, stages: &Value) -> bool {
    let code = options::stage_code(stage);
    if stages["activity"] != true || !(is_event_code(code) || stage.starts_with("SSReopen-")) {
        return false;
    }
    let listed = |entry: &Value| entry["value"] == stage || entry["value"] == code || (entry["kind"] == "permanent" && is_event_code(code) && entry["value"].as_str().is_some_and(|value| is_event_code(value) && value[..3] == code[..3]));
    !stages["options"].as_array().into_iter().flatten().any(listed)
}

/// The stage alone, without 候选关卡, whose event is over and that is to become 当前/上次.
fn resets(task: &Value, stages: &Value) -> bool {
    task["params"][EXPIRED] == "current" && candidates(task).is_empty() && is_over(task["params"]["stage"].as_str().unwrap_or_default().trim(), stages)
}

/// Whether this task of the list fights 当前/上次.
fn fights_current(task: &Value, stages: &Value) -> bool {
    task["type"] == "Fight" && task["enabled"] == true && !task["weekdays"].as_array().is_some_and(Vec::is_empty) && (task["params"]["stage"].as_str().unwrap_or_default().trim().is_empty() || resets(task, stages))
}

/// 理智作战 for today: its stage and the expiring 理智药. The lines for the log, or why it has nothing to fight.
fn fight(task: &mut Value, stages: &Value, now: Timestamp) -> Result<Vec<String>, String> {
    let label = task_label(task);
    let mut lines = Vec::new();
    let mut plan = vec![task["params"]["stage"].as_str().unwrap_or_default().trim().to_owned()];
    plan.extend(candidates(task));
    // 关卡指定 alone goes to MaaCore as it is, and an empty one is the current stage: always open.
    if plan.len() > 1 {
        let Some(chosen) = plan.iter().find(|stage| stage.is_empty() || is_open(stage, stages)) else {
            return Err(format!("{label}: none of its stages is open today ({})", plan.join(", ")));
        };
        if *chosen != plan[0] {
            lines.push(format!("{label}: {} is not open today; {chosen} instead", plan[0]));
        }
        task["params"]["stage"] = json!(chosen);
    } else if resets(task, stages) {
        lines.push(format!("{label}: the event of {} is over; the current or last stage instead", plan[0]));
        task["params"]["stage"] = json!("");
    }
    if watches_event(task) {
        let stage = task["params"]["stage"].as_str().unwrap_or_default();
        let time = |value: &Value| value.as_str().and_then(|text| text.parse::<Timestamp>().ok());
        let running: Vec<(&Value, Timestamp)> = stages["options"].as_array().into_iter().flatten().filter(|entry| entry["kind"] == "event" && time(&entry["start"]).is_none_or(|start| start <= now)).filter_map(|entry| Some((entry, time(&entry["expire"]).filter(|expire| now < *expire)?))).collect();
        // The event of the stage that is fought, else the first one, as the GUI takes it.
        if let Some((entry, expire)) = running.iter().find(|(entry, _)| entry["value"] == options::stage_code(stage)).or(running.first())
            && expire.duration_since(now).as_hours() < 48
        {
            // The game's week ends with Sunday: 7 days on Monday, 1 on Sunday.
            let left = 8 - stages["weekday"].as_i64().unwrap_or(7);
            let before = doc::whole(&task["params"]["medicine_expire_days"]).unwrap_or(0);
            if left > before {
                task["params"]["medicine_expire_days"] = json!(left);
                let event = entry["event"].as_str().filter(|name| !name.is_empty()).unwrap_or("the event");
                lines.push(format!("{label}: {event} ends in less than 48 hours; 理智药 that expires within {left} days is used"));
            }
        }
    }
    Ok(lines)
}

/// 信用收支 for today: what it does once a day and has done is switched off for this run; and OF-1 when a 理智作战 of the list
/// (`current`: its name) fights 当前/上次, which would be OF-1 from then on, as MAA's GUI does.
fn mall(task: &mut Value, done: &Value, today: &str, current: Option<&str>) -> Vec<String> {
    let label = task_label(task);
    let id = task["id"].as_str().unwrap_or_default().to_owned();
    let mut lines = Vec::new();
    for (param, setting, usual, what, _) in ONCE {
        let once = task["params"][setting].as_bool().unwrap_or(usual);
        if once && task["params"][param] == true && done[&id][param] == today {
            task["params"][param] = json!(false);
            lines.push(format!("{label}: {what} already today; left out"));
        }
    }
    if let Some(current) = current.filter(|_| task["params"]["credit_fight"] == true) {
        task["params"]["credit_fight"] = json!(false);
        lines.push(format!("{label}: {current} fights the current or last stage; OF-1 left out"));
    }
    lines
}

/// The stage list a run needs to choose from; asked for only when a task has candidates or looks at an event's end.
async fn stage_list(app: &Arc<App>, client_type: &str, now: Timestamp) -> ApiResult<Value> {
    let (app, client) = (app.clone(), client_type.to_owned());
    tokio::task::spawn_blocking(move || {
        let fetched = app.activity.get(false);
        let (names, version) = install::installed(&app.data).map(|installed| (niuza::task_names(&installed.installation), installed.version)).unwrap_or_default();
        options::stage_options(app.catalog.stages.as_slice(), fetched.data.as_ref(), &client, now, &names, &version, &options::DropData::default())
    })
    .await
    .map_err(|_| ApiError::new(500, "the open stages could not be looked up"))
}

/// The tasks as this run gives them to MaaCore, the lines for the log, and what is left out of the run and why.
pub struct Adjusted {
    pub tasks: Vec<Value>,
    pub lines: Vec<String>,
    pub left_out: Vec<String>,
}

/// `all`: the whole list as it is stored, which 信用收支 looks at.
pub async fn adjust(app: &Arc<App>, profile: &Profile, tasks: Vec<Value>, all: &[Value], client_type: &str) -> ApiResult<Adjusted> {
    let now = Timestamp::now();
    let mall_fights = tasks.iter().any(|task| task["type"] == "Mall" && task["params"]["credit_fight"] == true);
    let asks = |task: &Value| task["type"] == "Fight" && (!candidates(task).is_empty() || watches_event(task) || task["params"][EXPIRED] == "current");
    let wanted = tasks.iter().any(asks) || (mall_fights && all.iter().any(asks));
    let stages = if wanted { stage_list(app, client_type, now).await? } else { Value::Null };
    let today = game_day(now, client_type).to_string();
    let done = profile.state.lock().expect("state lock").get(DONE).clone();
    let current = all.iter().find(|task| fights_current(task, &stages)).map(task_label);
    let mut adjusted = Adjusted { tasks: Vec::new(), lines: Vec::new(), left_out: Vec::new() };
    for mut task in tasks {
        match task["type"].as_str() {
            Some("Fight") => match fight(&mut task, &stages, now) {
                Ok(lines) => adjusted.lines.extend(lines),
                Err(why) => {
                    adjusted.left_out.push(why);
                    continue;
                }
            },
            Some("Mall") => adjusted.lines.extend(mall(&mut task, &done, &today, current.as_deref())),
            _ => {}
        }
        adjusted.tasks.push(task);
    }
    Ok(adjusted)
}

/// 使用源石 of the tasks a run has just started with goes back to 0 in the list, unless 允许使用源石保存状态 is ticked: as in
/// MAA's GUI, where the tick is gone after a run. At the start, so that no run that breaks off leaves it on.
pub async fn stone_once(profile: &Profile, tasks: &[Value]) {
    let mut changed = false;
    for task in tasks.iter().filter(|task| task["type"] == "Fight" && task["params"][KEEP_STONE] != true && doc::whole(&task["params"]["stone"]).is_some_and(|stone| stone > 0)) {
        let result = profile.store.lock().await.update_task(task["id"].as_str().unwrap_or_default(), |mut stored| {
            // Another number typed since: the user's own.
            (stored["params"]["stone"] == task["params"]["stone"]).then(|| {
                stored["params"]["stone"] = json!(0);
                stored
            })
        });
        match result {
            Ok(true) => {
                changed = true;
                profile.say(Level::Info, &format!("{}: up to {} 源石 for this run only; the list is back at 0", task_label(task), task["params"]["stone"]));
            }
            Ok(false) => {}
            Err(error) => profile.say(Level::Warn, &format!("{}: 使用源石 could not be set back to 0: {}", task_label(task), error.message)),
        }
    }
    if changed {
        profile.emit("queue", json!({}));
    }
}

/// The param of 信用收支 this callback says has been done.
pub fn mall_step(code: i32, details: &Value) -> Option<&'static str> {
    if code != SUB_TASK_COMPLETED || details["taskchain"] != "Mall" || details["subtask"] != "ProcessTask" {
        return None;
    }
    // `Copilot@StageDrops-Stars-3` and the like: the step's own name comes last.
    let step = details["details"]["task"].as_str()?.rsplit('@').next()?;
    ONCE.iter().find(|(.., steps)| steps.contains(&step)).map(|(param, ..)| *param)
}

/// Keeps that a step of the list's task `id` was done today; days gone by are dropped.
pub fn mall_done(profile: &Profile, id: &str, param: &str, client_type: &str) {
    let today = json!(game_day(Timestamp::now(), client_type).to_string());
    let mut state = profile.state.lock().expect("state lock");
    let mut done: Map<String, Value> = state.get(DONE).as_object().cloned().unwrap_or_default();
    done.retain(|task, steps| task == id || steps.as_object().is_some_and(|steps| steps.values().any(|day| *day == today)));
    let steps = done.entry(id).or_insert_with(|| json!({}));
    if steps[param] != today {
        steps[param] = today;
        state.set(DONE, Value::Object(done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stages(weekday: i64) -> Value {
        json!({"activity": true, "weekday": weekday, "options": [
            {"value": "UR-5", "kind": "event", "open": true, "usable": true, "event": "甲", "start": "2026-12-15T08:00:00Z", "expire": "2026-12-25T20:00:00Z"},
            {"value": "XX-3", "kind": "event", "open": false, "usable": true, "event": "乙", "start": "2026-12-30T08:00:00Z", "expire": "2027-01-10T20:00:00Z"},
            {"value": "CE-6", "kind": "permanent", "open": false},
            {"value": "Annihilation", "kind": "permanent", "open": true},
        ]})
    }

    #[test]
    fn the_first_open_stage_is_fought() {
        let now: Timestamp = "2026-12-23T04:00:00Z".parse().unwrap();
        let run = |stage: &str, more: Value| {
            let mut task = json!({"type": "Fight", "name": "作战", "params": {"stage": stage, "candidate_stages": more}});
            let lines = fight(&mut task, &stages(3), now);
            (task["params"]["stage"].as_str().unwrap().to_owned(), lines)
        };
        assert_eq!(run("UR-5", json!(["1-7"])), ("UR-5".into(), Ok(vec![])));
        assert_eq!(run("AD-7", json!(["CE-6", "CE-5", "", "XX-3", "1-7"])), ("1-7".into(), Ok(vec!["作战: AD-7 is not open today; 1-7 instead".into()])), "ended, closed today, its series too, not begun yet");
        assert_eq!(run("CE-6", json!(["H10-1-HARD"])).0, "H10-1-HARD");
        assert_eq!(run("", json!(["UR-5"])).0, "", "当前/上次 is always open");
        assert_eq!(run("CE-6", json!(["AD-7"])).1, Err("作战: none of its stages is open today (CE-6, AD-7)".into()));
        assert_eq!(run("CE-6", json!([])), ("CE-6".into(), Ok(vec![])), "a stage alone goes to MaaCore as before");
        // A rerun's SSReopen-XX that MAA's data lists no more has ended, as is_over says of it: the candidates have
        // their turn. One that is listed as open is fought.
        assert_eq!(run("SSReopen-AD", json!(["CE-6", "1-7"])), ("1-7".into(), Ok(vec!["作战: SSReopen-AD is not open today; 1-7 instead".into()])));
        assert_eq!(run("SSReopen-AD", json!(["CE-6"])).1, Err("作战: none of its stages is open today (SSReopen-AD, CE-6)".into()));
        let mut rerun = stages(3);
        rerun["options"].as_array_mut().unwrap().push(json!({"value": "SSReopen-AD", "kind": "event", "open": true, "usable": true}));
        assert!(is_open("SSReopen-AD", &rerun) && !is_open("SSReopen-AD", &stages(3)));
        let mut unknown = stages(3);
        unknown["activity"] = json!(false);
        assert!(is_open("AD-7", &unknown) && is_open("SSReopen-AD", &unknown) && !is_open("CE-6", &unknown), "without MAA's data nobody can tell");
    }

    #[test]
    fn the_stage_of_an_event_that_is_over() {
        let now: Timestamp = "2026-12-23T04:00:00Z".parse().unwrap();
        let run = |stage: &str, reset: &str, more: Value| {
            let mut task = json!({"type": "Fight", "name": "作战", "params": {"stage": stage, "expired_stage": reset, "candidate_stages": more}});
            let lines = fight(&mut task, &stages(3), now);
            (task["params"]["stage"].as_str().unwrap().to_owned(), lines)
        };
        assert_eq!(run("AD-7", "current", json!([])), (String::new(), Ok(vec!["作战: the event of AD-7 is over; the current or last stage instead".into()])));
        assert_eq!(run("SSReopen-AD", "current", json!([])).0, "");
        assert_eq!(run("AD-7", "keep", json!([])).0, "AD-7");
        for stage in ["UR-5", "XX-3", "CE-6", "CE-5", "4-10", "Annihilation", "H10-1-HARD"] {
            assert_eq!(run(stage, "current", json!([])), (stage.into(), Ok(vec![])), "running, not begun, closed today, no event at all");
        }
        assert_eq!(run("AD-7", "current", json!(["1-7"])).0, "1-7", "候选关卡 come first");
        let mut unknown = stages(3);
        unknown["activity"] = json!(false);
        assert!(!is_over("AD-7", &unknown));

        // OF-1 of 信用收支 would become the last stage.
        let fights = |task: Value| fights_current(&task, &stages(3));
        assert!(fights(json!({"type": "Fight", "enabled": true, "weekdays": [2], "params": {"stage": ""}})), "whatever the day");
        assert!(fights(json!({"type": "Fight", "enabled": true, "params": {"stage": "AD-7", "expired_stage": "current"}})));
        assert!(!fights(json!({"type": "Fight", "enabled": true, "params": {"stage": "AD-7"}})));
        assert!(!fights(json!({"type": "Fight", "enabled": false, "params": {"stage": ""}})));
        assert!(!fights(json!({"type": "Fight", "enabled": true, "weekdays": [], "params": {"stage": ""}})));
        let mut store = json!({"id": "m", "type": "Mall", "name": "", "params": {"credit_fight": true}});
        assert_eq!(mall(&mut store, &json!({}), "2026-12-23", Some("作战")), ["Mall: 作战 fights the current or last stage; OF-1 left out"]);
        assert_eq!(store["params"]["credit_fight"], false);
        assert!(mall(&mut store, &json!({}), "2026-12-23", Some("作战")).is_empty(), "not ticked: nothing to say");
    }

    #[test]
    fn the_weeks_medicine_at_the_end_of_an_event() {
        let run = |now: &str, weekday: i64, on: bool, before: i64| {
            let mut task = json!({"type": "Fight", "name": "", "params": {"stage": "UR-5", "event_end_medicine": on, "medicine_expire_days": before}});
            let lines = fight(&mut task, &stages(weekday), now.parse().unwrap()).unwrap();
            (task["params"]["medicine_expire_days"].as_i64().unwrap(), lines)
        };
        // The event ends on 2026-12-25 at 20:00 UTC. On a Thursday the week has 4 days left, that one included.
        assert_eq!(run("2026-12-24T04:00:00Z", 4, true, 0), (4, vec!["Fight: 甲 ends in less than 48 hours; 理智药 that expires within 4 days is used".into()]));
        assert_eq!(run("2026-12-23T19:00:00Z", 3, true, 0), (0, vec![]), "49 hours before");
        assert_eq!(run("2026-12-24T04:00:00Z", 1, true, 0).0, 7, "Monday");
        assert_eq!(run("2026-12-24T04:00:00Z", 7, true, 0).0, 1, "Sunday is the week's last day");
        assert_eq!(run("2026-12-24T04:00:00Z", 4, true, 9), (9, vec![]), "无限吃 N 天内过期的理智药 allows more already");
        assert_eq!(run("2026-12-26T04:00:00Z", 6, true, 0), (0, vec![]), "over");
        assert_eq!(run("2026-12-24T04:00:00Z", 4, false, 0), (0, vec![]), "switched off");
    }

    #[test]
    fn once_a_day_in_the_credit_store() {
        let done = json!({"a": {"visit_friends": "2026-12-23", "credit_fight": "2026-12-23"}});
        let run = |params: Value, id: &str, today: &str| {
            let mut task = json!({"id": id, "type": "Mall", "name": "", "params": params});
            let lines = mall(&mut task, &done, today, None).len();
            (task["params"]["visit_friends"] == true, task["params"]["credit_fight"] == true, lines)
        };
        let both = json!({"visit_friends": true, "credit_fight": true});
        assert_eq!(run(both.clone(), "a", "2026-12-23"), (true, false, 1), "as in the GUI: OF-1 once a day unless told otherwise, visits each time");
        assert_eq!(run(json!({"visit_friends": true, "visit_friends_once_a_day": true, "credit_fight": true, "credit_fight_once_a_day": false}), "a", "2026-12-23"), (false, true, 1));
        assert_eq!(run(both.clone(), "a", "2026-12-24"), (true, true, 0), "a new day");
        assert_eq!(run(both, "b", "2026-12-23"), (true, true, 0), "another task, of another account say");
        let step = |task: &str, chain: &str| mall_step(20002, &json!({"taskchain": chain, "subtask": "ProcessTask", "details": {"task": task}}));
        assert_eq!((step("VisitNextBlack", "Mall"), step("Copilot@StageDrops-Stars-3", "Mall"), step("StageDrops-Stars-3", "Fight"), step("VisitNext", "Mall")), (Some("visit_friends"), Some("credit_fight"), None, None));
    }
}
