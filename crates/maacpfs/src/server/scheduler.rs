//! The timers (maa-webui's `scheduler.py`, DESIGN 4 and 12.4): eight times a day per profile, each start once per day
//! and time (`fired` in `state.json`), the timer switch, `timers.force` (stop what runs, close the game first), and a
//! timer that falls into an update waits for it, at most 30 minutes. A notice some minutes before (`timers.notify`), for
//! the page and the app. Every profile is looked at on its own (the user's choice, 2026-12-27): a look that takes long
//! or fails holds up no other profile's timers.

use std::{sync::Arc, time::Duration};

use jiff::{ToSpan, ZonedDateTime, civil};
use serde_json::{Value, json};

use super::{
    app::{App, start_queue_with},
    install,
    log::Level,
    profile::Profile,
    render,
};

/// How often the timers are looked at.
pub const INTERVAL: Duration = Duration::from_secs(20);
/// How long a timer waits for an update.
pub const DEFER_LIMIT_MINUTES: i64 = 30;
const KEEP_SLOTS: usize = 64;

fn slot(day: civil::Date, hhmm: &str) -> String {
    format!("{day}T{hhmm}")
}

/// The enabled times of a config, each once, in order.
pub fn enabled_times(config: &Value) -> Vec<String> {
    let mut times: Vec<String> = config["timers"]["items"].as_array().into_iter().flatten().filter(|item| item["enabled"] == true).filter_map(|item| item["time"].as_str().map(str::to_owned)).collect();
    times.sort();
    times.dedup();
    times
}

fn iso(time: &ZonedDateTime) -> String {
    time.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// The next enabled slot that has not fired; None while the timers are switched off.
pub fn next_timer(config: &Value, fired: &[String], enabled: bool, now: &ZonedDateTime) -> Option<String> {
    if !enabled {
        return None;
    }
    let minute = now.datetime().with().second(0).subsec_nanosecond(0).build().ok()?;
    let mut best: Option<civil::DateTime> = None;
    for hhmm in enabled_times(config) {
        let (hour, minutes) = hhmm.split_once(':')?;
        let mut candidate = minute.with().hour(hour.parse().ok()?).minute(minutes.parse().ok()?).build().ok()?;
        if candidate < minute || fired.contains(&slot(candidate.date(), &hhmm)) {
            candidate = candidate.checked_add(1.day()).ok()?;
        }
        if best.is_none_or(|best| candidate < best) {
            best = Some(candidate);
        }
    }
    best.and_then(|best| best.to_zoned_datetime(now.time_zone().clone()).ok()).map(|time| iso(&time))
}

fn fired(profile: &Profile) -> Vec<String> {
    profile.state.lock().expect("state lock").get("fired").as_array().into_iter().flatten().filter_map(|slot| slot.as_str().map(str::to_owned)).collect()
}

/// `next_timer` of a profile now.
pub async fn next_of(profile: &Profile) -> Option<String> {
    let config = profile.store.lock().await.config().clone();
    let enabled = profile.state.lock().expect("state lock").timers_enabled();
    next_timer(&config, &fired(profile), enabled, &ZonedDateTime::now())
}

/// The timer switch (DESIGN 12.4), kept in state.json: off drops a timer waiting for an update; a run goes on.
pub fn set_enabled(profile: &Profile, enabled: bool) {
    let changed = {
        let mut state = profile.state.lock().expect("state lock");
        let changed = state.timers_enabled() != enabled;
        state.set("timers_enabled", json!(enabled));
        changed
    };
    if !changed {
        return;
    }
    profile.say(Level::Info, if enabled { "timers switched on" } else { "timers switched off: timed runs do not start; starting by hand works as before" });
    if !enabled && let Some((hhmm, _)) = profile.deferred.lock().expect("deferred lock").take() {
        profile.say(Level::Warn, &format!("timer {hhmm}: dropped, timers are switched off"));
    }
    profile.emit("enabled", json!({"enabled": enabled}));
}

/// Whether an update holds the installation for another profile than this one.
fn updating_elsewhere(app: &App, profile: &Profile) -> bool {
    app.install.updating() && profile.run_info().kind != Some("update")
}

/// 定时执行前发送系统通知: a timer that comes up in `minutes`. The page shows it as it comes, the app by asking for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    slot: String,
    timer: usize,
    time: String,
    minutes: i64,
}

impl Notice {
    /// The notice due this minute, as MAA's GUI has it: for the timer that starts `notify_minutes` from now.
    fn due(config: &Value, now: &ZonedDateTime) -> Option<Self> {
        let timers = &config["timers"];
        let minutes = timers["notify_minutes"].as_i64().filter(|_| timers["notify"] == true)?;
        let start = now.checked_add(minutes.minutes()).ok()?;
        let time = start.strftime("%H:%M").to_string();
        let timer = timers["items"].as_array()?.iter().position(|item| item["enabled"] == true && item["time"] == json!(time))? + 1;
        Some(Self { slot: slot(start.date(), &time), timer, time, minutes })
    }

    /// `id`: the same for as long as it is the same timer of the same day.
    pub fn to_json(&self) -> Value {
        json!({"id": self.slot, "timer": self.timer, "time": self.time, "minutes": self.minutes})
    }
}

/// The notice when it is due, once; gone when its time has come.
fn tick_notice(profile: &Profile, config: &Value, now: &ZonedDateTime) {
    let mut shown = profile.notice.lock().expect("notice lock");
    if shown.as_ref().is_some_and(|notice| notice.slot <= slot(now.date(), &now.strftime("%H:%M").to_string())) {
        *shown = None;
    }
    let Some(notice) = Notice::due(config, now) else { return };
    // During a run the timer is skipped, unless it stops the run.
    let starts = profile.is_idle() || config["timers"]["force"] == true;
    if !starts || !profile.state.lock().expect("state lock").timers_enabled() || shown.as_ref().is_some_and(|shown| shown.slot == notice.slot) || fired(profile).contains(&notice.slot) {
        return;
    }
    profile.say(Level::Info, &format!("timer {}: starts in {} min", notice.time, notice.minutes));
    profile.emit("timer_soon", notice.to_json());
    *shown = Some(notice);
}

/// One look at one profile: a deferred timer, then the notice of a later one and the current slot, then the automatic
/// update.
async fn look(app: &Arc<App>, profile: &Arc<Profile>, now: &ZonedDateTime) {
    tick_deferred(app, profile, now).await;
    tick_timer(app, profile, now).await;
    tick_update(app, profile, now).await;
}

/// Starts a look at every profile, each as a task of its own with the same reading of the clock. A look can take long (a
/// forced timer waits up to a minute for its run to end, a list's start asks for the open stages) and one may fail: no
/// other profile waits for it or ends with it. A profile whose look before is still going on is left out of this one.
fn start_looks(app: &Arc<App>, now: &ZonedDateTime) -> Vec<tokio::task::JoinHandle<()>> {
    let mut looks = Vec::new();
    for profile in app.listed() {
        let Ok(turn) = profile.looking.clone().try_lock_owned() else { continue };
        let (app, now) = (app.clone(), now.clone());
        looks.push(tokio::spawn(async move {
            // Given back when the look has ended, also when it has failed.
            let _turn = turn;
            look(&app, &profile, &now).await;
        }));
    }
    looks
}

/// One look at every profile, until each has ended; one that failed has said so on the error output.
pub async fn tick(app: &Arc<App>, now: &ZonedDateTime) {
    for look in start_looks(app, now) {
        let _ = look.await;
    }
}

async fn tick_timer(app: &Arc<App>, profile: &Arc<Profile>, now: &ZonedDateTime) {
    let config = profile.store.lock().await.config().clone();
    tick_notice(profile, &config, now);
    let hhmm = now.strftime("%H:%M").to_string();
    if !enabled_times(&config).contains(&hhmm) {
        return;
    }
    let key = slot(now.date(), &hhmm);
    {
        let mut state = profile.state.lock().expect("state lock");
        let mut slots: Vec<Value> = state.get("fired").as_array().cloned().unwrap_or_default();
        if slots.iter().any(|fired| fired == &json!(key)) {
            return;
        }
        slots.push(json!(key));
        let excess = slots.len().saturating_sub(KEEP_SLOTS);
        slots.drain(..excess);
        state.set("fired", Value::Array(slots));
    }
    fire(app, profile, &hhmm, now, None).await;
}

/// Every timed start goes through here: a slot that came due, or a deferred timer whose update has ended (`resumed`:
/// its deadline) or that found another run started meanwhile.
async fn fire(app: &Arc<App>, profile: &Arc<Profile>, hhmm: &str, now: &ZonedDateTime, resumed: Option<ZonedDateTime>) {
    if !profile.state.lock().expect("state lock").timers_enabled() {
        // The slot counts as fired already, so switching on a moment later does not start it.
        profile.say(Level::Info, &format!("timer {hhmm}: skipped, timers are switched off"));
        return;
    }
    let (config, tasks) = {
        let store = profile.store.lock().await;
        (store.config().clone(), store.tasks().to_vec())
    };
    let plan = render::plan_queue(&tasks, config["client_type"].as_str().unwrap_or("Official"), now.timestamp(), &app.catalog.weekly_types());
    if plan.run.is_empty() {
        match plan.refusal() {
            Some(refusal) if !plan.skipped.is_empty() => profile.say(Level::Warn, &format!("timer {hhmm}: {}", refusal.message)),
            _ => profile.say(Level::Error, &format!("timer {hhmm}: {}", render::NO_TASK_ENABLED)),
        }
        return;
    }
    let force = config["timers"]["force"] == true;
    let deadline = resumed.clone().unwrap_or_else(|| now.checked_add(DEFER_LIMIT_MINUTES.minutes()).unwrap_or_else(|_| now.clone()));
    let idle = profile.is_idle();
    if idle && updating_elsewhere(app, profile) {
        defer(profile, hhmm, deadline, true);
        return;
    }
    if !idle {
        if profile.run_info().kind == Some("update") {
            // Never interrupt an update, not even with timers.force: start the list once it has ended.
            defer(profile, hhmm, deadline, false);
            return;
        }
        if !force {
            profile.say(Level::Warn, &format!("timer {hhmm}: skipped, a run is active"));
            return;
        }
        profile.say(Level::Warn, &format!("timer {hhmm}: stopping the current run to start the task queue"));
        super::run::stop(profile, false);
        wait_idle(profile).await;
    }
    let lead = if resumed.is_some() { "the update has ended; " } else { "" };
    let action = if force { "closing the game, then starting the task queue" } else { "starting the task queue" };
    profile.say(Level::Info, &format!("timer {hhmm}: {lead}{action}"));
    if let Err(error) = start_queue_with(app, profile, force).await {
        if error.message == install::UPDATING {
            // An update began just now: wait for it like for any update.
            defer(profile, hhmm, deadline, true);
        } else if error.field.as_deref() == Some("weekdays") {
            profile.say(Level::Warn, &format!("timer {hhmm}: {}", error.message));
        } else {
            profile.say(Level::Error, &format!("timer {hhmm}: {}", error.message));
        }
    }
}

/// Until the run has ended, at most a minute.
pub async fn wait_idle(profile: &Profile) {
    for _ in 0..600 {
        if profile.is_idle() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// One deferred timer at a time (a later one replaces it); it starts the list when the update has ended.
fn defer(profile: &Profile, hhmm: &str, deadline: ZonedDateTime, elsewhere: bool) {
    *profile.deferred.lock().expect("deferred lock") = Some((hhmm.to_owned(), deadline));
    let what = if elsewhere { "the MaaCore installation is being updated" } else { "an update is running" };
    profile.say(Level::Warn, &format!("timer {hhmm}: {what}; the task queue starts when it ends (waiting at most {DEFER_LIMIT_MINUTES} min)"));
}

async fn tick_deferred(app: &Arc<App>, profile: &Arc<Profile>, now: &ZonedDateTime) {
    let Some((hhmm, deadline)) = profile.deferred.lock().expect("deferred lock").clone() else {
        return;
    };
    let idle = profile.is_idle();
    if idle && !updating_elsewhere(app, profile) {
        profile.deferred.lock().expect("deferred lock").take();
        fire(app, profile, &hhmm, now, Some(deadline)).await;
    } else if !idle && profile.run_info().kind != Some("update") {
        // Another run started before this tick: the timer's ordinary busy rules apply.
        profile.deferred.lock().expect("deferred lock").take();
        fire(app, profile, &hhmm, now, None).await;
    } else if *now >= deadline {
        profile.deferred.lock().expect("deferred lock").take();
        profile.say(Level::Warn, &format!("timer {hhmm}: dropped, the update is still running after {DEFER_LIMIT_MINUTES} min"));
    }
}

/// The scheduler, until the server ends. It waits for no look: the next ones start `INTERVAL` later whatever the ones
/// before are doing.
pub async fn run(app: Arc<App>) {
    loop {
        start_looks(&app, &ZonedDateTime::now());
        tokio::time::sleep(INTERVAL).await;
    }
}

// Automatic updates (maa-webui DESIGN 10) ---------------------------------------------------------------------------

fn now_second() -> String {
    iso(&ZonedDateTime::now())
}

fn parse_time(value: &Value) -> Option<ZonedDateTime> {
    value.as_str()?.parse::<jiff::Timestamp>().ok().map(|at| at.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

/// `next_update` in the state: the anchor plus the interval, null while automatic updates are off.
pub fn next_update(profile: &Profile, config: &Value) -> Option<String> {
    if config["updates"]["auto"] != true {
        return None;
    }
    let anchor = parse_time(profile.state.lock().expect("state lock").get("update_anchor"))?;
    let hours = config["updates"]["interval_hours"].as_i64().unwrap_or(24);
    anchor.checked_add(hours.hours()).ok().map(|due| iso(&due))
}

/// `maa_update_failed` in the state: the last automatic update failed and no update has succeeded since.
pub fn maa_update_failed(profile: &Profile) -> bool {
    let state = profile.state.lock().expect("state lock");
    let last = state.get("last_auto_update");
    if last["ok"] != false {
        return false;
    }
    match (parse_time(&last["at"]), parse_time(state.get("last_update_ok_at"))) {
        (Some(at), Some(ok)) => ok < at,
        _ => true,
    }
}

/// Switching automatic updates on sets a new anchor, switching them off drops it; on without an anchor (an older
/// state.json, a config edited by hand) starts counting now.
pub fn updates_switched(profile: &Profile, config: &Value) {
    let mut state = profile.state.lock().expect("state lock");
    let auto = config["updates"]["auto"] == true;
    let anchored = !state.get("update_anchor").is_null();
    if auto && !anchored {
        state.set("update_anchor", json!(now_second()));
    } else if !auto && anchored {
        state.set("update_anchor", Value::Null);
    }
}

/// An update run has ended: after an automatic one the anchor moves to now and its result is kept; after any that
/// succeeded, when.
pub fn update_ended(profile: &Profile, boot: &str, auto: bool, ok: bool, seq: u64) {
    let failed_before = maa_update_failed(profile);
    {
        let mut state = profile.state.lock().expect("state lock");
        if ok {
            state.set("last_update_ok_at", json!(now_second()));
        }
        if auto {
            let started = profile.run_info().started_at.clone().unwrap_or_else(now_second);
            state.set("update_anchor", json!(now_second()));
            state.set("last_auto_update", json!({"at": started, "ok": ok, "boot": boot, "seq": seq}));
        }
    }
    if failed_before != maa_update_failed(profile) {
        profile.emit("webui", json!({}));
    }
}

/// The automatic update when it is due, the profile idle and no timer deferred; while another profile uses the
/// installation it waits, with one line for the whole wait.
async fn tick_update(app: &Arc<App>, profile: &Arc<Profile>, now: &ZonedDateTime) {
    let config = profile.store.lock().await.config().clone();
    if config["updates"]["auto"] != true {
        return;
    }
    let anchor = parse_time(profile.state.lock().expect("state lock").get("update_anchor"));
    let Some(anchor) = anchor else {
        updates_switched(profile, &config);
        return;
    };
    let hours = config["updates"]["interval_hours"].as_i64().unwrap_or(24);
    if anchor.checked_add(hours.hours()).is_ok_and(|due| *now < due) || !profile.is_idle() || profile.deferred.lock().expect("deferred lock").is_some() {
        return;
    }
    // The program's release check, beside the due update and never holding it up; at most once per interval.
    let checker = app.clone();
    tokio::spawn(async move { super::app::check_release(&checker, Some(Duration::from_secs(hours.max(1) as u64 * 3600))).await });
    let line = format!("automatic update: every {hours} h, MaaCore and the resources");
    match super::run::start_update(app, profile, "all", "auto", Some(&line), true) {
        Ok(_) => profile.update_waiting.store(false, std::sync::atomic::Ordering::SeqCst),
        Err(error) if error.status == 409 && error.message != "a run is already active" => {
            if !profile.update_waiting.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let reason = error.message.split(';').next().unwrap_or_default().to_owned();
                profile.say(Level::Warn, &format!("automatic update: waiting, {reason}"));
            }
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::store::default_config;

    fn at(text: &str) -> ZonedDateTime {
        format!("{text}[Asia/Shanghai]").parse().unwrap()
    }

    #[test]
    fn the_next_timer_skips_fired_slots_and_wraps_to_tomorrow() {
        let mut config = default_config();
        for (index, time) in [(0, "04:02"), (1, "10:32"), (2, "15:50")] {
            config["timers"]["items"][index] = json!({"enabled": true, "time": time});
        }
        assert_eq!(enabled_times(&config), ["04:02", "10:32", "15:50"]);
        let now = at("2026-12-22T11:45:10+08:00");
        assert_eq!(next_timer(&config, &[], true, &now).as_deref(), Some("2026-12-22T15:50:00+08:00"));
        assert_eq!(next_timer(&config, &["2026-12-22T15:50".into()], true, &now).as_deref(), Some("2026-12-23T04:02:00+08:00"));
        assert_eq!(next_timer(&config, &[], true, &at("2026-12-22T15:50:30+08:00")).as_deref(), Some("2026-12-22T15:50:00+08:00"), "this minute, not fired yet");
        assert_eq!(next_timer(&config, &[], false, &now), None);
        assert_eq!(next_timer(&default_config(), &[], true, &now), None);
    }

    #[test]
    fn a_notice_comes_its_minutes_before_the_timer() {
        let mut config = default_config();
        config["timers"]["items"][1] = json!({"enabled": false, "time": "00:03"});
        config["timers"]["items"][2] = json!({"enabled": true, "time": "00:03"});
        let now = at("2026-12-22T23:58:40+08:00");
        assert_eq!(Notice::due(&config, &now), None, "off by default");
        config["timers"]["notify"] = json!(true);
        assert_eq!(Notice::due(&config, &now).unwrap().to_json(), json!({"id": "2026-12-23T00:03", "timer": 3, "time": "00:03", "minutes": 5}), "over midnight, the one that is on");
        assert_eq!(Notice::due(&config, &at("2026-12-22T23:57:59+08:00")), None);
        config["timers"]["notify_minutes"] = json!(1439);
        assert_eq!(Notice::due(&config, &at("2026-12-22T00:04:00+08:00")).unwrap().slot, "2026-12-23T00:03");
    }
}
