//! A profile's run (maa-webui's `runner.py` and the run part of `controller.py`, DESIGN 8 and 9): one at a time per
//! profile, the installation shared with the other profiles' runs, the engine's lines in the log, 停止 and 暂停, and
//! what follows the end.

use std::{collections::VecDeque, sync::Arc};

use serde_json::{Value, json};
use tokio::time::{Instant, sleep_until};

use super::{
    app::{App, end_setup_hint},
    container, device, emulator,
    error::{ApiError, ApiResult},
    facts::{Move, PermitWatch, RunFacts, base_shift, next_plan, plan_file, plans_left, reached_goal},
    fit, generated,
    install::{self, Held},
    log::Level,
    playcover, power,
    profile::{Profile, RunInfo},
    render::{self, ProfileFolders},
    resource::{self, ItemTable},
    scheduler,
    script::{self, When},
    today, update,
};
use crate::{
    engine::{self, Event, Options, Phase},
    lines,
    mute::Mute,
    platform::KeepAwake,
    pointer::Pointer,
    prepare::Installation,
    protocol::{After, Connection, Task, msg},
};

/// The kinds of run that use the device (an update does not).
pub const DEVICE_KINDS: &[&str] = &["queue", "task", "niuza", "tool"];

/// What a profile holds while a run is active.
pub struct Active {
    pub engine: Option<engine::Run>,
    pub stop_requested: bool,
    /// Stopped by the user, not by a timer or an update: 手动停止时启用上述脚本.
    by_hand: bool,
    _lock: Held,
}

/// How a run ended, for what follows it.
struct End {
    kind: &'static str,
    /// Whether the script after the run is still to come: the scripts are for the whole list, and for 自动战斗 when ticked.
    scripted: bool,
    code: Option<i32>,
    /// Ended by the time limit, and whether 完成后 follows then.
    limited: Option<bool>,
}

/// The kinds of 自动战斗.
const BATTLES: &[&str] = &["Copilot", "SSSCopilot", "ParadoxCopilot"];

fn now_iso() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn level(level: lines::Level) -> Level {
    match level {
        lines::Level::Info => Level::Info,
        lines::Level::Warn => Level::Warn,
        lines::Level::Error => Level::Error,
    }
}

impl Profile {
    /// The run object of the API: the stored state, with the engine's phase and pause while a run is active.
    pub fn run_object(&self) -> Value {
        let mut info = self.run_info();
        let active = self.active.lock().expect("active lock");
        if let Some(active) = active.as_ref() {
            if active.stop_requested && info.state != "idle" {
                info.state = "stopping";
            }
            if let Some(engine) = &active.engine {
                let status = engine.status();
                if matches!(status.phase, Phase::Stopping) {
                    info.state = "stopping";
                }
                if let Some(pause) = status.paused {
                    info.paused = true;
                    info.resume_at = Some(pause.at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string());
                    let left = pause.until.saturating_duration_since(tokio::time::Instant::now()).as_secs_f64();
                    info.resume_in = Some((left * 10.0).round() / 10.0);
                }
            }
        }
        info.to_json()
    }

    fn set_state(&self, change: impl FnOnce(&mut RunInfo)) {
        change(&mut self.run.lock().expect("run lock"));
        self.emit("state", self.run_object());
    }

    pub fn is_idle(&self) -> bool {
        self.active.lock().expect("active lock").is_none()
    }
}

/// What a run starts with: its kind and label, the tasks, and the lines written before it.
pub struct Start {
    pub kind: &'static str,
    pub label: String,
    pub tasks: Vec<Task>,
    /// What of 完成后 MaaCore does once the tasks have ended.
    pub after: Option<After>,
    pub lines: Vec<(Level, String)>,
}

/// Claims the profile and the installation, writes the opening lines and starts the worker in the background.
pub fn start(app: &Arc<App>, profile: &Arc<Profile>, config: &Value, mut start: Start) -> ApiResult<Value> {
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    {
        let mut active = profile.active.lock().expect("active lock");
        if active.is_some() {
            return Err(ApiError::conflict("a run is already active"));
        }
        let lock = app.install.share()?;
        *active = Some(Active { engine: None, stop_requested: false, by_hand: false, _lock: lock });
    }
    // Whatever starts, the computer is needed.
    power::cancel(app);
    profile.set_state(|run| {
        *run = RunInfo { state: "starting", kind: Some(start.kind), label: start.label.clone(), started_at: Some(now_iso()), ..RunInfo::default() };
    });
    for (line_level, text) in &start.lines {
        profile.say(*line_level, text);
    }
    let names: Vec<String> = start.tasks.iter().map(|task| if task.name.is_empty() { task.kind.clone() } else { task.name.clone() }).collect();
    profile.say(Level::Info, &format!("run ({}): {}", start.kind, names.join(", ")));
    let folders = ProfileFolders::of(&profile.folder);
    // The base shifts as the list has them now: the plan file's name before it is made absolute for MaaCore.
    let facts = RunFacts { shifts: start.tasks.iter().filter(|task| task.kind == "Infrast").filter_map(|task| Some((task.id.clone(), base_shift(&Value::Object(task.params.clone()))?))).collect(), ..RunFacts::default() };
    // The recruitment permits are read in a list run or 单次运行 with a Recruit task (牛杂 has none).
    let permits = matches!(start.kind, "queue" | "task") && start.tasks.iter().any(|task| task.kind == "Recruit");
    let options = Options::new(app.program.clone(), folders.state.join("run"));
    let object = profile.run_object();
    let context = Context {
        config: Value::Null,
        mends: VecDeque::new(),
        fit: fit::Check::default(),
        kind: start.kind,
        installation: installed.installation,
        client_type: config["client_type"].as_str().unwrap_or("Official").to_owned(),
        files: folders.files.clone(),
        facts,
        table: None,
        permits: permits.then(PermitWatch::default),
    };
    let (app, profile, mut config, library) = (app.clone(), profile.clone(), config.clone(), installed.library);
    let device = if DEVICE_KINDS.contains(&start.kind) { container::device_of(&app, &profile, &config) } else { None };
    // Only the whole list (Link Start! or a timer) and a run that opens the game itself start the device: any other single
    // task, 牛杂 and 自动战斗 begin at a place in the game that the player has opened, so they go straight to MaaCore (the user's choice, 2026-12-23).
    let opens_game = start.tasks.iter().any(|task| task.kind == "StartUp" && task.params.get("start_game_enabled") == Some(&json!(true)));
    let starts = start.kind == "queue" || opens_game;
    let scripted = start.kind == "queue" || (config["run"]["script_on_battle"] == true && start.kind == "niuza" && start.tasks.iter().any(|task| BATTLES.contains(&task.kind.as_str())));
    let end = End { kind: start.kind, scripted, code: None, limited: None };
    tokio::spawn(async move {
        let awake = (config["run"]["keep_awake"] == true).then(|| KeepAwake::start(config["run"]["keep_screen_on"] == true));
        if scripted && script::run(&profile, &config, When::Before).await.is_err() {
            finish(&app, &profile, end).await;
            return;
        }
        // The device first (DESIGN 9.2, 9.5): started and waited for while the run shows as starting.
        let prepared = match device {
            Some("waydroid") if !starts => {
                config["connection"]["address"] = json!(app.waydroid.address(&device::address_of(&config)).await);
                Ok(())
            }
            Some(_) if !starts => Ok(()),
            Some("waydroid") => app.waydroid.prepare(&profile, device::adb_of(&config), &device::address_of(&config)).await.map(|address| {
                // Waydroid's own address when the settings have none.
                config["connection"]["address"] = json!(address);
            }),
            Some("emulator") if config["container"]["start"] == true && config["emulator"]["program"].as_str().is_some_and(|program| !program.trim().is_empty()) => emulator::prepare(&profile, &config).await,
            Some("emulator") => Ok(()),
            Some(_) if config["container"]["start"] == true => {
                let name = container::name_of(&app, &profile, &config);
                container::prepare(&app, &profile, &config, &name).await.map(|_| ())
            }
            _ if config["connection"]["preset"] == "PC" && starts => emulator::prepare_client(&profile, &config).await,
            // The game under PlayCover is the device: open, or opened when the list starts it.
            _ if playcover::chosen(&config) => {
                let restart = start.tasks.first().is_some_and(|task| task.kind == "CloseDown" && task.id == "restart");
                // Done here: MaaCore could close the game, but not open it again.
                start.tasks.retain(|task| task.id != "restart");
                playcover::prepare(&profile, &config, opens_game, restart).await
            }
            _ => Ok(()),
        };
        let what = match device {
            _ if playcover::chosen(&config) => ("the game", "PlayCover"),
            _ if config["connection"]["preset"] == "PC" => ("the PC client", "PC client"),
            Some("waydroid") => ("Waydroid", "waydroid"),
            Some("emulator") => ("the emulator", "emulator"),
            _ => ("the device's container", "container"),
        };
        match prepared {
            Ok(()) => {}
            Err(container::Failure::Cancelled) => {
                profile.say(Level::Warn, &format!("run stopped while waiting for {}; MaaCore was not started", what.0));
                finish(&app, &profile, end).await;
                return;
            }
            Err(container::Failure::Failed(reason)) => {
                profile.say(Level::Error, &format!("{}: {reason}; MaaCore was not started", what.1));
                finish(&app, &profile, end).await;
                return;
            }
        }
        // The tasks MAA's server changes between releases, as maa-cli fetches them before a run (at most every 10 min).
        if !update::changed_fresh(&app.data) {
            let (data, sources, watched) = (app.data.clone(), app.settings.update_sources.clone(), profile.clone());
            let fetched = tokio::task::spawn_blocking(move || {
                let stopped = || stop_requested(&watched);
                update::Updater { data: &data, sources: &sources, say: &|_, _| {}, stopped: &stopped }.changed_tasks_quick(update::CHANGED_LIMIT)
            })
            .await;
            if let Ok((_, problems)) = fetched
                && !problems.is_empty()
            {
                profile.say(Level::Warn, &format!("the changed tasks could not be fetched ({}); the ones from before are used", problems.join("; ")));
            }
        }
        // Our task files next, from the resource as it is now: the plan loads their folder only when it exists.
        let (installation, client_type, layer) = (context.installation.clone(), context.client_type.clone(), folders.resource.clone());
        let written = tokio::task::spawn_blocking(move || generated::write(&layer, &installation, &client_type, permits)).await;
        let (reading, warning) = written.unwrap_or((false, None));
        let mut context = context;
        if !reading {
            context.permits = None;
        }
        if let Some(warning) = warning {
            profile.say(Level::Warn, &warning);
        }
        // MuMu on ARM may have another address than when it was chosen.
        let address = match device::address_now(&config).await {
            Ok(address) => address,
            Err(reason) => {
                profile.say(Level::Error, &format!("{reason}; MaaCore was not started"));
                finish(&app, &profile, end).await;
                return;
            }
        };
        if config["connection"]["address"].as_str().unwrap_or_default().trim() != address {
            profile.say(Level::Info, &format!("the emulator's address is now {address}"));
            config["connection"]["address"] = json!(address);
        }
        let mut plan = render::plan(&config, library, &context.installation, &folders, start.tasks, start.after, device::adb_for(&config));
        // Link Start! and a timer; a single run, 自动战斗, 牛杂 and the tools are started by hand, on a screen the user sees.
        plan.looks = start.kind == "queue";
        // The screenshot extras of MuMu and LDPlayer (Windows, SPEC 5.2); LDPlayer's asks for its instance's process.
        let ld_pid = match emulator::ldplayer_console(&config).filter(|(console, _)| console.is_file()) {
            Some((console, index)) => emulator::ldplayer_pid(&device::run(&console, &["list2"]).await.text(), index),
            None => None,
        };
        if let Connection::Adb { extras, .. } = &mut plan.connection {
            *extras = emulator::extras(&config, ld_pid);
            context.mends = device::mends(&config).into();
            plan.reconnects = context.mends.len() as u32;
        }
        plan.hold = scripted && script::line(&config, When::After).is_some();
        // The game's Windows client: its window now (SPEC 5.1).
        if let Connection::Window { window, .. } = &mut plan.connection {
            match emulator::game_window(&config) {
                Ok(found) => {
                    *window = found;
                    context.fit.client(&profile, &config, found);
                }
                Err(reason) => {
                    profile.say(Level::Error, &format!("{reason}; MaaCore was not started"));
                    finish(&app, &profile, end).await;
                    return;
                }
            }
        }
        context.config = config;
        drive(&app, &profile, plan, options, context, end, awake).await;
    });
    Ok(object)
}

/// Whether 停止 was asked for the profile's run.
pub fn stop_requested(profile: &Profile) -> bool {
    profile.active.lock().expect("active lock").as_ref().is_some_and(|active| active.stop_requested)
}

/// `POST /api/update` and the automatic update: a run of kind `update` that holds the installation alone (SPEC 4.4).
/// `opening`: a first line (the automatic update says that it is one); `auto`: its result is kept for the settings.
pub fn start_update(app: &Arc<App>, profile: &Arc<Profile>, target: &str, label: &str, opening: Option<&str>, auto: bool) -> ApiResult<Value> {
    if !update::TARGETS.contains(&target) {
        return Err(ApiError::invalid(format!("target must be one of {}", update::TARGETS.join(", ")), "target"));
    }
    {
        let mut active = profile.active.lock().expect("active lock");
        if active.is_some() {
            return Err(ApiError::conflict("a run is already active"));
        }
        let lock = app.install.exclusive()?;
        *active = Some(Active { engine: None, stop_requested: false, by_hand: false, _lock: lock });
    }
    let seq = profile.log.lock().expect("log lock").last_seq();
    profile.set_state(|run| {
        *run = RunInfo { state: "running", kind: Some("update"), label: label.to_owned(), started_at: Some(now_iso()), ..RunInfo::default() };
    });
    if let Some(line) = opening {
        profile.say(Level::Info, line);
    }
    profile.say(Level::Info, &format!("update ({target})"));
    let object = profile.run_object();
    let (app, profile, target) = (app.clone(), profile.clone(), target.to_owned());
    tokio::spawn(async move {
        let (data, sources, worker, which) = (app.data.clone(), app.settings.update_sources.clone(), profile.clone(), target.clone());
        let result = tokio::task::spawn_blocking(move || {
            let say = |level: Level, text: &str| worker.say(level, text);
            let stopped = || stop_requested(&worker);
            let updater = update::Updater { data: &data, sources: &sources, say: &say, stopped: &stopped };
            match which.as_str() {
                "core" => updater.core_target(false),
                "core-vanilla" => updater.core_target(true),
                "hot-update" => updater.hot_update(),
                _ => updater.all(),
            }
        })
        .await;
        let code = match result {
            Ok(Ok(())) => {
                profile.say(Level::Info, &format!("update ({target}): done"));
                Some(0)
            }
            Ok(Err(update::Stop::Stopped)) => {
                profile.say(Level::Warn, "update stopped; what was not finished is left as it was");
                None
            }
            Ok(Err(update::Stop::Failed(reason))) => {
                profile.say(Level::Error, &format!("update failed: {reason}"));
                Some(1)
            }
            Err(_) => {
                profile.say(Level::Error, "update failed: the updater ended abnormally");
                Some(1)
            }
        };
        scheduler::update_ended(&profile, &app.boot, auto, code == Some(0), seq);
        finish(&app, &profile, End { kind: "update", scripted: false, code, limited: None }).await;
        // Every page shows the versions again: the installation is shared.
        for listed in app.listed() {
            listed.emit("versions", json!({}));
        }
    });
    Ok(object)
}

/// What a run needs besides its plan to follow its callbacks.
struct Context {
    kind: &'static str,
    installation: Installation,
    client_type: String,
    files: std::path::PathBuf,
    facts: RunFacts,
    table: Option<ItemTable>,
    /// The Recruit chains, when this run reads the recruitment permits.
    permits: Option<PermitWatch>,
    /// The settings the run started with.
    config: Value,
    /// What is still to be tried when the device does not answer.
    mends: VecDeque<device::Mend>,
    /// Whether MaaCore can work with the game as it is set.
    fit: fit::Check,
}

/// The number of permits the chains of this run give, kept and sent to open pages.
fn take_permits(profile: &Profile, watch: &PermitWatch, last: bool) {
    let Some((count, at)) = watch.result(last) else {
        return;
    };
    let (changed, warning, doc) = {
        let mut permits = profile.permits.lock().expect("permits lock");
        let (changed, warning) = permits.set(count, at);
        (changed, warning, permits.doc())
    };
    if let Some(warning) = warning {
        profile.say(Level::Warn, &warning);
    }
    if changed {
        profile.emit("permits", doc);
    }
}

/// A callback beyond the log: the depot stock, the next base plan, the reached goals of 干员培养.
async fn message(profile: &Profile, context: &mut Context, code: i32, details: &Value) {
    let (changed, warning) = {
        let Context { installation, client_type, table, .. } = context;
        let mut recipes = || table.get_or_insert_with(|| resource::item_table(installation, client_type)).clone();
        profile.depot.lock().expect("depot lock").message(code, details, &mut recipes)
    };
    if let Some(warning) = warning {
        profile.say(Level::Warn, &warning);
    }
    if changed {
        profile.emit("depot", json!({}));
    }
    let (scanned, warning) = profile.operbox.lock().expect("operators lock").message(code, details);
    if let Some(warning) = warning {
        profile.say(Level::Warn, &warning);
    }
    let recognised = context.kind == "tool" && super::toolbox::recruit_message(&mut profile.recruit.lock().expect("recruit lock"), code, details);
    if changed || scanned || recognised {
        profile.emit("toolbox", json!({}));
    }
    if let Some(watch) = context.permits.as_mut()
        && watch.message(code, details)
    {
        take_permits(profile, watch, false);
    }
    if let Some(param) = today::mall_step(code, details)
        && let Some(id) = context.facts.list_task(details)
    {
        today::mall_done(profile, id, param, &context.client_type);
    }
    if let Some((shop, outcome)) = today::award_step(code, details) {
        let name = shop.name;
        match outcome {
            today::Exchange::Complete => {
                // Of a task of the list: kept, so that the shop is not entered again this month.
                let task = match context.facts.list_task(details) {
                    Some(id) => profile.store.lock().await.find_task(id).cloned(),
                    None => None,
                };
                if let Some(task) = task {
                    today::award_exchanged(profile, &task, shop, &context.client_type);
                }
                profile.say(Level::Info, &format!("{name}: the exchange for this month is complete"));
            }
            today::Exchange::Short => profile.say(Level::Warn, &format!("{name}: not enough certificates; the next run goes on with the exchange")),
            today::Exchange::Unread => profile.say(Level::Warn, &format!("{name}: the number of certificates could not be read; nothing is exchanged this time")),
        }
    }
    if let Some(goal) = reached_goal(code, details)
        && let Some(id) = context.facts.list_task(details)
    {
        let left = profile.store.lock().await.update_task(id, |mut task| {
            let plans = plans_left(&task["params"]["plans"], goal).filter(|_| task["type"] == "OperProgress")?;
            task["params"]["plans"] = plans;
            Some(task)
        });
        match left {
            Ok(true) => profile.emit("queue", json!({})),
            Ok(false) => {}
            Err(error) => profile.say(Level::Warn, &format!("Operator progression: a reached goal stays in the list: {}", error.message)),
        }
    }
    if let Some((id, shift)) = context.facts.completed_shift(code, details) {
        match next_plan(&plan_file(&context.files, &context.installation, &shift.filename), &shift) {
            Move::To { index, line } => {
                let moved = profile.store.lock().await.update_task(&id, |mut task| {
                    // Deleted, or changed while the run went on: the user's value stays.
                    if task["type"] != "Infrast" || base_shift(&task["params"]).as_ref() != Some(&shift) {
                        return None;
                    }
                    task["params"]["plan_index"] = json!(index);
                    Some(task)
                });
                match moved {
                    Ok(true) => {
                        profile.say(Level::Info, &line);
                        profile.emit("queue", json!({}));
                    }
                    Ok(false) => {}
                    Err(error) => profile.say(Level::Warn, &format!("base plan: {}", error.message)),
                }
            }
            Move::Warn(text) => profile.say(Level::Warn, &text),
            Move::Nothing => {}
        }
    }
}

/// The line for a 库存合成 that asks for the byproduct bonus when the loaded library is ours but from before it; MAA's own
/// library (0) runs no 库存合成 at all. Only patches of MAA v6.23.5 are that old, and their level is their patch number.
fn bonus_not_checked(asked: bool, level: u32) -> Option<String> {
    let (since, patch) = (crate::worker::BONUS_ONLY_SINCE, level);
    (asked && (1..since).contains(&patch)).then(|| format!("MaaCore's patch {patch} cannot look for the byproduct bonus (patch {since} can): 库存合成 crafts with any operator who has full morale; update MaaCore"))
}

async fn drive(app: &Arc<App>, profile: &Arc<Profile>, plan: crate::protocol::Plan, options: Options, mut context: Context, mut end: End, mut awake: Option<KeepAwake>) {
    let library = plan.library.clone();
    if let Err(error) = std::fs::create_dir_all(&plan.user_dir) {
        profile.say(Level::Error, &format!("cannot make MaaCore's folder {}: {error}", plan.user_dir.display()));
        finish(app, profile, end).await;
        return;
    }
    // Windows: the adb server started here, not by MaaCore, so that it is not in the worker's job object, frozen by
    // 暂停 and ended with the run (SPEC 15).
    #[cfg(windows)]
    if let Connection::Adb { adb_path, .. } = &plan.connection {
        let started = device::run(std::path::Path::new(adb_path), &["start-server"]).await;
        if !started.ok {
            profile.say(Level::Warn, &format!("adb start-server: {}", started.detail()));
        }
    }
    let settings = context.config["run"].clone();
    // 限制单次运行时长, for the whole list, from the moment MaaCore begins.
    let limit = (end.kind == "queue" && settings["limit"] == true).then(|| settings["limit_minutes"].as_u64().unwrap_or(240));
    let mut deadline: Option<Instant> = None;
    let adb = match &plan.connection {
        Connection::Adb { adb_path, address, .. } => Some((std::path::PathBuf::from(adb_path), address.clone())),
        _ => None,
    };
    let mut mute = match &plan.connection {
        Connection::Window { window, .. } if context.config["window"]["mute"] == true => Some(Mute::start(*window)),
        _ => None,
    };
    // AnchoredTouch moves the pointer onto the game.
    let _pointer = match &plan.connection {
        Connection::Window { window, mouse, .. } if *mouse == emulator::ANCHORED_TOUCH => Some(Pointer::start(*window)),
        _ => None,
    };
    // 库存合成 with 仅在有对应加成干员时加工: a library of our patch from before it crafts as it did (the worker leaves the
    // key out for it), which the log says once the library has named its number.
    let bonus_asked = plan.tasks.iter().any(super::stock::asks_bonus);
    let (run, mut events) = match engine::start(plan, options).await {
        Ok(started) => started,
        Err(error) => {
            profile.say(Level::Error, &format!("cannot start the worker: {error}"));
            finish(app, profile, end).await;
            return;
        }
    };
    let stop = {
        let mut active = profile.active.lock().expect("active lock");
        let active = active.as_mut().expect("the run's own slot");
        active.engine = Some(run.clone());
        active.stop_requested
    };
    if stop {
        run.stop();
    }
    profile.set_state(|info| info.state = "running");
    let mut status = run.watch();
    let mut watching = true;
    loop {
        tokio::select! {
            // In this order: what the worker has said is taken in before the time limit is looked at, so a list that
            // ends in the same moment as its limit has ended by itself.
            biased;
            event = events.recv() => match event {
                Some(Event::Line(line)) => profile.say(level(line.level), &line.text),
                Some(Event::Ready { patch, level, .. }) => {
                    // The library's own word, also when its file was exchanged by hand.
                    if library.ends_with(install::patched_file())
                        && let Some(folder) = library.parent()
                    {
                        install::note_patch(folder, patch);
                        install::note_level(folder, level);
                    }
                    if let Some(line) = bonus_not_checked(bonus_asked, level) {
                        profile.say(Level::Warn, &line);
                    }
                }
                Some(Event::Appended { id, task_id }) => {
                    context.facts.appended.insert(task_id, id);
                }
                Some(Event::Connected { .. }) => {
                    context.fit.tell(profile, &context.config);
                    deadline = limit.map(|minutes| Instant::now() + app.settings.limit_minute.saturating_mul(u32::try_from(minutes).unwrap_or(u32::MAX)));
                    if awake.as_mut().is_some_and(KeepAwake::failed) {
                        profile.say(Level::Warn, "this computer cannot be kept awake");
                    }
                }
                Some(Event::NoConnection) => {
                    // Another account's run would lose its connection with the adb server.
                    let shared = app.listed().iter().any(|other| !Arc::ptr_eq(other, profile) && !other.is_idle() && other.run_info().kind.is_some_and(|kind| DEVICE_KINDS.contains(&kind)));
                    let (step, adb, profile, run) = (context.mends.pop_front(), adb.clone(), profile.clone(), run.clone());
                    tokio::spawn(async move {
                        if let (Some(step), Some((adb, address))) = (step, adb) {
                            device::mend(&profile, &adb, &address, step, shared).await;
                        }
                        run.go_on();
                    });
                }
                Some(Event::TasksEnded) => {
                    // The limit is for the tasks (see ALL_TASKS_COMPLETED below).
                    deadline = None;
                    end.scripted = false;
                    let (config, profile, run) = (context.config.clone(), profile.clone(), run.clone());
                    tokio::spawn(async move {
                        let _ = script::run(&profile, &config, When::After).await;
                        run.go_on();
                    });
                }
                Some(Event::Message { code, details }) => {
                    if code == msg::ALL_TASKS_COMPLETED {
                        // 限制单次运行时长 is for the list's tasks. They have ended by themselves: the script after the
                        // run and 完成后 follow as after any list, however long they take, and are not cut short as
                        // if the limit had ended the list (which left 完成后 out, or took it past 任务出错时跳过).
                        deadline = None;
                    }
                    if code == msg::ALL_TASKS_COMPLETED || (code == msg::TASK_CHAIN_START && details["taskchain"] == "CloseDown") {
                        // The game has its sound back before a task or 完成后 closes it: Windows remembers the state.
                        mute.take();
                    }
                    if code == msg::CONNECTION_INFO {
                        context.fit.message(&details);
                    }
                    if code == msg::CONNECTION_INFO
                        && let Some((line_level, text, stops)) = emulator::check_enhancements(&context.config, &details)
                    {
                        profile.say(line_level, text);
                        if stops {
                            run.stop();
                        }
                    }
                    message(profile, &mut context, code, &details).await;
                }
                Some(Event::Ended(ended)) => {
                    // The lines still under way come before the end.
                    while let Ok(event) = events.try_recv() {
                        match event {
                            Event::Line(line) => profile.say(level(line.level), &line.text),
                            Event::Message { code, details } => {
                                if code == msg::CONNECTION_INFO {
                                    context.fit.message(&details);
                                }
                                message(profile, &mut context, code, &details).await;
                            }
                            _ => {}
                        }
                    }
                    context.fit.tell(profile, &context.config);
                    if let Some(watch) = &context.permits {
                        take_permits(profile, watch, true);
                    }
                    mute.take();
                    end.code = ended.code;
                    finish(app, profile, end).await;
                    return;
                }
                None => {
                    finish(app, profile, end).await;
                    return;
                }
            },
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                deadline = None;
                // Ended by then, or being stopped: nothing left to limit.
                if matches!(run.status().phase, Phase::Running) && !stop_requested(profile) {
                    profile.say(Level::Warn, &format!("the run has reached its time limit ({} min), stopping", limit.unwrap_or_default()));
                    let after = settings["limit_post_action"] == true;
                    end.limited = Some(after);
                    mute.take();
                    // As after 停止 by hand, the script comes only when it is ticked for that.
                    let hold = end.scripted && settings["script_on_stop"] == true && script::line(&context.config, When::After).is_some();
                    end.scripted = false;
                    run.finish(hold, after);
                }
            },
            changed = status.changed(), if watching => {
                if changed.is_ok() {
                    profile.emit("state", profile.run_object());
                } else {
                    watching = false;
                }
            }
        }
    }
}

async fn finish(app: &Arc<App>, profile: &Arc<Profile>, end: End) {
    let End { kind, code, limited, scripted } = end;
    let active = profile.active.lock().expect("active lock").take();
    let (stopped, by_hand) = active.map_or((false, false), |active| (active.stop_requested, active.by_hand));
    profile.set_state(|info| {
        info.state = "idle";
        info.exit_code = code;
        info.ended_at = Some(now_iso());
    });
    if !DEVICE_KINDS.contains(&kind) {
        return;
    }
    if code == Some(0) {
        // A run that ended well has reached the device.
        end_setup_hint(profile);
    }
    let config = profile.store.lock().await.config().clone();
    if by_hand && scripted && config["run"]["script_on_stop"] == true {
        let (config, profile) = (config.clone(), profile.clone());
        tokio::spawn(async move { script::run(&profile, &config, When::After).await });
    }
    // 完成后 on 一键长草: only after the whole list (Link Start! or a timer), never after 单次运行, 牛杂 or 自动战斗 (the user's
    // choice, 2026-12-22). And only when MaaCore ended by itself or by the time limit, whatever its exit code: after 停止 or
    // a forced timer the device stays on, as with MAA's GUI. After the time limit only when that is ticked.
    let ended = kind == "queue" && code.is_some() && !stopped && limited != Some(false);
    let power = power::chosen(&config);
    if !ended || (config["post_action"] == "none" && power.is_none()) {
        return;
    }
    // None of it after a task's error, when the user has ticked 任务出错时跳过.
    if limited.is_none() && code != Some(0) && config["post_skip_on_error"] == true {
        profile.say(Level::Warn, "完成后: skipped, the run had an error");
        return;
    }
    if render::after(&config, false).is_some_and(|after| after.home) {
        profile.say(Level::Info, "完成后: back to the home screen");
    }
    let closing = container::device_of(app, profile, &config).filter(|_| config["post_action"] == "exit_container").and_then(|device| container::close(app, profile, config, device));
    if let Some(action) = power {
        let (app, profile) = (app.clone(), profile.clone());
        tokio::spawn(async move {
            if let Some(closing) = closing {
                let _ = closing.await;
            }
            power::after_list(&app, &profile, action).await;
        });
    }
}

/// 停止: the worker is asked to stop; one still starting gives up. `by_hand`: by the user, not by a timer or an update.
pub fn stop(profile: &Profile, by_hand: bool) -> Value {
    let asked = {
        let mut active = profile.active.lock().expect("active lock");
        match active.as_mut() {
            Some(active) if !active.stop_requested => {
                active.stop_requested = true;
                active.by_hand = by_hand;
                Some(active.engine.clone())
            }
            _ => None,
        }
    };
    match asked {
        None => return profile.run_object(),
        Some(Some(engine)) => engine.stop(),
        Some(None) if profile.run_info().kind == Some("update") => profile.say(Level::Warn, "stopping the update"),
        Some(None) => profile.say(Level::Warn, "stopped before the worker started"),
    }
    let object = profile.run_object();
    profile.emit("state", object.clone());
    object
}

/// 暂停 / 继续 (DESIGN 9.8): 409 with the reason when nothing can be paused; 继续 on a run that is not paused changes
/// nothing.
pub async fn pause(profile: &Profile, paused: bool) -> ApiResult<Value> {
    let kind = profile.run_info().kind;
    let decided: Result<engine::Run, Option<&str>> = {
        let active = profile.active.lock().expect("active lock");
        match active.as_ref() {
            None => Err(Some("no task is running")),
            Some(_) if kind == Some("update") => Err(Some("an update cannot be paused")),
            Some(active) if active.stop_requested => Err(Some("the task is being stopped")),
            Some(Active { engine: None, .. }) => Err(Some("MaaCore has not started yet")),
            Some(Active { engine: Some(engine), .. }) => Ok(engine.clone()),
        }
    };
    let engine = match decided {
        Ok(engine) => engine,
        Err(Some(why)) if paused => return Err(ApiError::conflict(format!("cannot pause: {why}"))),
        Err(_) => return Ok(profile.run_object()),
    };
    if paused {
        if engine.status().paused.is_none() {
            engine.pause().await.map_err(|why| ApiError::conflict(format!("cannot pause: {why}")))?;
        }
    } else if engine.status().paused.is_some() {
        engine.resume().await;
    }
    Ok(profile.run_object())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_library_of_ours_is_named_when_the_byproduct_bonus_is_asked_for() {
        assert_eq!(bonus_not_checked(true, 3).unwrap(), "MaaCore's patch 3 cannot look for the byproduct bonus (patch 4 can): 库存合成 crafts with any operator who has full morale; update MaaCore");
        assert!(bonus_not_checked(true, 1).is_some());
        // Not for a library that has it, not for MAA's own (no 库存合成 there), not when nothing asks.
        for (asked, patch) in [(true, 4), (true, 5), (true, 0), (false, 3), (false, 4)] {
            assert_eq!(bonus_not_checked(asked, patch), None, "{asked} {patch}");
        }
    }

    #[test]
    fn levels_map_one_to_one() {
        assert_eq!(level(lines::Level::Warn), Level::Warn);
        assert_eq!(Level::Error.name(), "error");
    }
}
