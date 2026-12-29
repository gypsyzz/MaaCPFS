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

/// A shop of 凭证交易所 that 领取奖励 buys in once a month (MAA v6.24.0-beta.1).
pub struct Shop {
    /// Its name in the log.
    pub name: &'static str,
    key: &'static str,
    /// The form's tick for it.
    switch: &'static str,
    /// What is bought there: the params of MaaCore, each ticked at first.
    wants: &'static [&'static str],
    /// How MaaCore's steps for it begin: `…Completed` when nothing ticked is left to buy this month, `…Underfunded`
    /// when the certificates did not reach.
    step: &'static str,
}

/// In the order MaaCore goes through them. 红票商店 has one thing to buy, so its tick is MaaCore's param itself.
const SHOPS: [Shop; 3] = [
    Shop { name: "绿票商店", key: "green", switch: "green_ticket_store", wants: &["green_ticket_floor1", "green_ticket_floor2_headhunting_permit", "green_ticket_floor2_recruitment_permit"], step: "MonthlyGreenTicket" },
    Shop { name: "黄票商店", key: "yellow", switch: "yellow_ticket_store", wants: &["yellow_ticket_headhunting_permit", "yellow_ticket_module_data_block"], step: "MonthlyYellowTicket" },
    Shop { name: "红票商店", key: "red", switch: "red_ticket_module_data_block", wants: &[], step: "MonthlyRedTicket" },
];
/// `state.json`: task id -> shop -> `{"day": the game day its exchange was complete, "wants": what was ticked then}`.
pub const EXCHANGED: &str = "award_exchanged";

/// What MaaCore said about a shop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    /// Nothing ticked is left to buy this month.
    Complete,
    /// Not enough certificates for the rest.
    Short,
    /// The number of certificates could not be read (黄票商店), so nothing was bought.
    Unread,
}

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

/// The entry of the page's stage list (`options::stage_options`) that decides for `stage`, as the note under the field
/// has it (`stageNote`): its own; for a resource stage with a number (`CE-5`) the one of its kind (`CE`); for another
/// code of two letters and a number a permanent stage with the same letters (`OF-2` beside `OF-1`); and a stage of the
/// same event, for a stage of it that the list does not name (`UR-3` beside `UR-7`, where MaaCore finds the stages its
/// own way) and for the event's `SSReopen-XX`.
fn entry_of<'a>(stage: &str, stages: &'a Value) -> Option<&'a Value> {
    let code = options::stage_code(stage);
    let listed = || stages["options"].as_array().into_iter().flatten();
    if let Some(entry) = listed().find(|entry| entry["value"] == stage || entry["value"] == code) {
        return Some(entry);
    }
    if let Some(kind) = options::resource_kind(code) {
        return listed().find(|entry| entry["kind"] == "permanent" && entry["value"] == kind);
    }
    let letters = if is_event_code(code) {
        &code[..2]
    } else if stage.starts_with("SSReopen-") && stage.len() == 11 && stage.is_char_boundary(9) {
        &stage[9..]
    } else {
        return None;
    };
    let same = |entry: &&Value| entry["value"].as_str().is_some_and(|value| is_event_code(value) && value[..2].eq_ignore_ascii_case(letters));
    if is_event_code(code)
        && let Some(entry) = listed().find(|entry| entry["kind"] == "permanent" && same(entry))
    {
        return Some(entry);
    }
    if is_event_code(code) && stages["own_way"] != true {
        return None;
    }
    // A rerun that MaaCore refuses (`options::no_rerun`): the event's stages do not speak for it.
    if !is_event_code(code) && stages["no_rerun"].as_array().is_some_and(|refused| refused.iter().any(|refused| refused.as_str().is_some_and(|refused| refused.eq_ignore_ascii_case(letters)))) {
        return None;
    }
    // The event's stages share its times; one that is open and usable speaks for the others.
    let of_event = || listed().filter(|entry| entry["kind"] == "event" && same(entry));
    of_event().find(|entry| entry["open"] == true && entry["usable"] != false).or_else(|| of_event().next())
}

/// Whether `stage` can be fought now, by the page's stage list. A code the list has nothing for (`entry_of`) is open,
/// except two letters and a number (`AD-7`) and an `SSReopen-XX`, which are of an event or a rerun that has ended (as
/// `is_over` has it); without MAA's activity data nobody can tell, so it counts as open.
fn is_open(stage: &str, stages: &Value) -> bool {
    let code = options::stage_code(stage);
    match entry_of(stage, stages) {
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
    entry_of(stage, stages).is_none()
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
fn fight(task: &mut Value, stages: &Value, now: Timestamp, own_way: bool) -> Result<Vec<String>, String> {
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
    // A MaaCore from before its own way to the stages knows a resource stage by the name of its highest stage only
    // (`CE-6`), which the list offered until then; the kind alone would be refused.
    if !own_way && let Some((kind, highest)) = options::RESOURCE_KINDS.iter().find(|(kind, _)| task["params"]["stage"].as_str().is_some_and(|stage| stage.trim().eq_ignore_ascii_case(kind))) {
        task["params"]["stage"] = json!(format!("{kind}-{highest}"));
        lines.push(format!("{label}: the installed MaaCore is older than {} and does not know {kind}; {kind}-{highest} instead (更新 MaaCore)", options::OWN_WAY_SINCE));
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

/// What is ticked for a shop, in the order of its `wants`; a tick the list never saved is on, as the form shows it.
fn shop_wants(task: &Value, shop: &Shop) -> Vec<bool> {
    shop.wants.iter().map(|key| task["params"][*key] != false).collect()
}

/// 领取奖励 for today: a shop of the monthly exchange whose exchange was complete this game month, with the same things
/// ticked, is left out; ticking something else brings it back within the month, as in MAA's GUI.
fn award(task: &mut Value, exchanged: &Value, today: &str) -> Vec<String> {
    let label = task_label(task);
    let id = task["id"].as_str().unwrap_or_default().to_owned();
    let month = |day: &str| day.get(..7).map(str::to_owned);
    let mut lines = Vec::new();
    for shop in &SHOPS {
        if task["params"][shop.switch] != true {
            continue;
        }
        let wants = shop_wants(task, shop);
        let record = &exchanged[&id][shop.key];
        if record["day"].as_str().is_some_and(|day| month(day).is_some() && month(day) == month(today)) && record["wants"] == json!(wants) {
            task["params"][shop.switch] = json!(false);
            lines.push(format!("{label}: {} is exchanged for this month; left out", shop.name));
            continue;
        }
        // Written out: MaaCore takes a missing one for not ticked.
        for (key, want) in shop.wants.iter().zip(wants) {
            task["params"][*key] = json!(want);
        }
    }
    lines
}

/// The shop of the monthly exchange a callback is about, and what MaaCore says of it.
pub fn award_step(code: i32, details: &Value) -> Option<(&'static Shop, Exchange)> {
    if code != SUB_TASK_COMPLETED || details["taskchain"] != "Award" || details["subtask"] != "ProcessTask" {
        return None;
    }
    let step = details["details"]["task"].as_str()?;
    SHOPS.iter().find_map(|shop| {
        let outcome = match step.strip_prefix(shop.step)? {
            "Completed" => Exchange::Complete,
            "Underfunded" => Exchange::Short,
            "BalanceUnrecognized" => Exchange::Unread,
            _ => return None,
        };
        Some((shop, outcome))
    })
}

/// Keeps that the exchange in `shop` is complete for this game month, for the list's task as it is ticked now. Records
/// of months gone by are dropped.
pub fn award_exchanged(profile: &Profile, task: &Value, shop: &Shop, client_type: &str) {
    let today = game_day(Timestamp::now(), client_type).to_string();
    let Some(id) = task["id"].as_str() else { return };
    let mut state = profile.state.lock().expect("state lock");
    let mut all: Map<String, Value> = state.get(EXCHANGED).as_object().cloned().unwrap_or_default();
    for shops in all.values_mut() {
        if let Some(shops) = shops.as_object_mut() {
            shops.retain(|_, record| record["day"].as_str().is_some_and(|day| day.get(..7) == today.get(..7)));
        }
    }
    all.retain(|task, shops| task == id || shops.as_object().is_some_and(|shops| !shops.is_empty()));
    all.entry(id).or_insert_with(|| json!({}))[shop.key] = json!({"day": today, "wants": shop_wants(task, shop)});
    state.set(EXCHANGED, Value::Object(all));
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
    // Without an installed MaaCore the run fails before any stage matters.
    let own_way = !tasks.iter().any(|task| task["type"] == "Fight") || install::installed(&app.data).is_none_or(|installed| options::own_way(&installed.version));
    let (done, exchanged) = {
        let state = profile.state.lock().expect("state lock");
        (state.get(DONE).clone(), state.get(EXCHANGED).clone())
    };
    let current = all.iter().find(|task| fights_current(task, &stages)).map(task_label);
    let mut adjusted = Adjusted { tasks: Vec::new(), lines: Vec::new(), left_out: Vec::new() };
    for mut task in tasks {
        match task["type"].as_str() {
            Some("Fight") => match fight(&mut task, &stages, now, own_way) {
                Ok(lines) => adjusted.lines.extend(lines),
                Err(why) => {
                    adjusted.left_out.push(why);
                    continue;
                }
            },
            Some("Mall") => adjusted.lines.extend(mall(&mut task, &done, &today, current.as_deref())),
            Some("Award") => adjusted.lines.extend(award(&mut task, &exchanged, &today)),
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
        json!({"activity": true, "own_way": true, "weekday": weekday, "options": [
            {"value": "UR-5", "kind": "event", "open": true, "usable": true, "event": "甲", "start": "2026-12-15T08:00:00Z", "expire": "2026-12-25T20:00:00Z"},
            {"value": "XX-3", "kind": "event", "open": false, "usable": true, "event": "乙", "start": "2026-12-30T08:00:00Z", "expire": "2027-01-10T20:00:00Z"},
            {"value": "CE", "kind": "permanent", "open": false},
            {"value": "LS", "kind": "permanent", "open": true},
            {"value": "OF-1", "kind": "permanent", "open": true, "hidden": true},
            {"value": "Annihilation", "kind": "permanent", "open": true},
        ]})
    }

    #[test]
    fn the_first_open_stage_is_fought() {
        let now: Timestamp = "2026-12-23T04:00:00Z".parse().unwrap();
        let run = |stage: &str, more: Value| {
            let mut task = json!({"type": "Fight", "name": "作战", "params": {"stage": stage, "candidate_stages": more}});
            let lines = fight(&mut task, &stages(3), now, true);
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

    /// A resource stage follows its kind, whatever its number; a stage of a running event that the list does not name
    /// is open where MaaCore finds the stages its own way, and so is the event's SSReopen-XX.
    #[test]
    fn the_kinds_of_resource_stages_and_the_other_stages_of_an_event() {
        let list = stages(3);
        for (stage, open) in [("CE", false), ("CE-6", false), ("ce-1", false), ("LS", true), ("LS-6", true), ("LS-3", true), ("OF-1", true), ("OF-2", true)] {
            assert_eq!(is_open(stage, &list), open, "{stage}");
        }
        // No resource stages: two letters and a number, so stages of an event that has ended.
        for stage in ["CE-7", "LS-0", "LS-06", "SK-6"] {
            assert!(!is_open(stage, &list) && is_over(stage, &list), "{stage}");
        }
        assert!(is_open("UR-3", &list) && is_open("ur-12", &list) && is_open("SSReopen-UR", &list) && !is_over("UR-3", &list));
        assert!(!is_open("XX-1", &list) && !is_over("XX-1", &list), "its event has not begun");
        // A rerun that MaaCore refuses is not open, whatever the event's stages say.
        let mut refused = stages(3);
        refused["no_rerun"] = json!(["UR"]);
        assert!(!is_open("SSReopen-UR", &refused) && !is_open("SSReopen-ur", &refused) && is_open("UR-3", &refused));
        let mut before = stages(3);
        before["own_way"] = json!(false);
        assert!(!is_open("UR-3", &before) && is_over("UR-3", &before), "that MaaCore needs a task of the stage's own name");
        assert!(is_open("UR-5", &before) && is_open("SSReopen-UR", &before) && is_open("LS-3", &before));
    }

    /// A MaaCore from before its own way gets the name of the kind's highest stage, the only one it has a task for.
    #[test]
    fn an_older_maacore_gets_the_highest_stage_by_name() {
        let now: Timestamp = "2026-12-23T04:00:00Z".parse().unwrap();
        let run = |stage: &str, own_way: bool| {
            let mut task = json!({"type": "Fight", "name": "作战", "params": {"stage": stage}});
            let lines = fight(&mut task, &Value::Null, now, own_way).unwrap();
            (task["params"]["stage"].as_str().unwrap().to_owned(), lines.len())
        };
        assert_eq!(run("CE", false), ("CE-6".into(), 1));
        assert_eq!((run("ap", false).0, run("LS", false).0, run("CA", false).0, run("SK", false).0), ("AP-5".into(), "LS-6".into(), "CA-5".into(), "SK-5".into()));
        for stage in ["CE-5", "1-7", "", "PR-A-1", "UR-7"] {
            assert_eq!(run(stage, false), (stage.into(), 0), "{stage}");
        }
        assert_eq!(run("CE", true), ("CE".into(), 0));
    }

    #[test]
    fn the_stage_of_an_event_that_is_over() {
        let now: Timestamp = "2026-12-23T04:00:00Z".parse().unwrap();
        let run = |stage: &str, reset: &str, more: Value| {
            let mut task = json!({"type": "Fight", "name": "作战", "params": {"stage": stage, "expired_stage": reset, "candidate_stages": more}});
            let lines = fight(&mut task, &stages(3), now, true);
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

    /// 领取奖励's monthly exchange: what MaaCore gets for each shop, and a shop that is done for the month.
    #[test]
    fn the_monthly_exchange_of_the_certificate_shops() {
        let fields = crate::server::catalog::Catalog::get().to_api()["tasks"]["Award"]["fields"].as_array().unwrap().clone();
        let run = |params: Value, exchanged: Value| {
            let mut task = json!({"id": "a1", "type": "Award", "name": "", "params": params});
            let lines = award(&mut task, &exchanged, "2026-12-29");
            let sent = crate::server::render::sent_params(task["params"].as_object().unwrap(), &fields);
            let shops: Map<String, Value> = sent.into_iter().filter(|(key, _)| key.contains("ticket")).collect();
            (Value::Object(shops), lines)
        };
        assert_eq!(run(json!({"award": true}), json!({})), (json!({}), vec![]), "nothing ticked: MaaCore buys nothing");
        // Ticked, the rest never saved: as the form shows it, everything of that shop.
        let all_green = json!({"green_ticket_floor1": true, "green_ticket_floor2_headhunting_permit": true, "green_ticket_floor2_recruitment_permit": true});
        assert_eq!(run(json!({"green_ticket_store": true}), json!({})), (all_green.clone(), vec![]));
        // The second floor opens when the first is bought out: without the first, nothing of the second is asked for.
        assert_eq!(run(json!({"green_ticket_store": true, "green_ticket_floor1": false, "green_ticket_floor2_recruitment_permit": true}), json!({})).0, json!({"green_ticket_floor1": false}));
        assert_eq!(run(json!({"green_ticket_store": true, "green_ticket_floor2_headhunting_permit": false}), json!({})).0, json!({"green_ticket_floor1": true, "green_ticket_floor2_headhunting_permit": false, "green_ticket_floor2_recruitment_permit": true}));
        assert_eq!(run(json!({"yellow_ticket_store": true, "yellow_ticket_module_data_block": false, "red_ticket_module_data_block": true}), json!({})).0, json!({"yellow_ticket_headhunting_permit": true, "yellow_ticket_module_data_block": false, "red_ticket_module_data_block": true}));
        // Switched off again: the ticks below it stay in the list and do not reach MaaCore.
        assert_eq!(run(json!({"green_ticket_store": false, "green_ticket_floor1": true, "yellow_ticket_headhunting_permit": true}), json!({})).0, json!({}));

        // Complete this month with the same things ticked: left out. Another month, or other ticks: it has its turn.
        let done = |day: &str, wants: Value| json!({"a1": {"green": {"day": day, "wants": wants}, "red": {"day": day, "wants": []}}, "other": {"yellow": {"day": day, "wants": [true, true]}}});
        let ticked = json!({"green_ticket_store": true, "yellow_ticket_store": true, "red_ticket_module_data_block": true});
        let (sent, lines) = run(ticked.clone(), done("2026-12-03", json!([true, true, true])));
        assert_eq!(sent, json!({"yellow_ticket_headhunting_permit": true, "yellow_ticket_module_data_block": true}), "黄票商店 was complete for another task only");
        assert_eq!(lines, ["Award: 绿票商店 is exchanged for this month; left out", "Award: 红票商店 is exchanged for this month; left out"]);
        assert_eq!(run(ticked.clone(), done("2026-11-30", json!([true, true, true]))).1, Vec::<String>::new(), "last month");
        let (sent, lines) = run(ticked, done("2026-12-03", json!([true, false, true])));
        assert_eq!((sent["green_ticket_floor2_headhunting_permit"].clone(), lines), (json!(true), vec!["Award: 红票商店 is exchanged for this month; left out".to_owned()]), "something more is ticked now");

        let step = |task: &str| award_step(SUB_TASK_COMPLETED, &json!({"taskchain": "Award", "subtask": "ProcessTask", "details": {"task": task}})).map(|(shop, outcome)| (shop.name, outcome));
        assert_eq!(step("MonthlyGreenTicketCompleted"), Some(("绿票商店", Exchange::Complete)));
        assert_eq!(step("MonthlyYellowTicketUnderfunded"), Some(("黄票商店", Exchange::Short)));
        assert_eq!(step("MonthlyYellowTicketBalanceUnrecognized"), Some(("黄票商店", Exchange::Unread)));
        assert_eq!(step("MonthlyRedTicketCompleted"), Some(("红票商店", Exchange::Complete)));
        assert_eq!((step("MonthlyRedTicket"), step("AwardBegin"), step("GreenTicketCompleted")), (None, None, None));
        assert!(award_step(SUB_TASK_COMPLETED, &json!({"taskchain": "Mall", "subtask": "ProcessTask", "details": {"task": "MonthlyRedTicketCompleted"}})).is_none());
    }

    #[test]
    fn the_weeks_medicine_at_the_end_of_an_event() {
        let run = |now: &str, weekday: i64, on: bool, before: i64| {
            let mut task = json!({"type": "Fight", "name": "", "params": {"stage": "UR-5", "event_end_medicine": on, "medicine_expire_days": before}});
            let lines = fight(&mut task, &stages(weekday), now.parse().unwrap(), true).unwrap();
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
