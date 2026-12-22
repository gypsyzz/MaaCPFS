//! A profile's run (maa-webui's `runner.py` and the run part of `controller.py`, DESIGN 8 and 9): one at a time per
//! profile, the installation shared with the other profiles' runs, the engine's lines in the log, 停止 and 暂停, and
//! what follows the end.

use std::sync::Arc;

use serde_json::Value;

use super::{
    app::{App, end_setup_hint},
    error::{ApiError, ApiResult},
    install::{self, Held},
    log::Level,
    profile::{Profile, RunInfo},
    render::{self, ProfileFolders},
};
use crate::{
    engine::{self, Event, Options, Phase},
    lines,
    protocol::Task,
};

/// The kinds of run that use the device (an update does not).
pub const DEVICE_KINDS: &[&str] = &["queue", "task", "niuza"];

/// What a profile holds while a run is active.
pub struct Active {
    pub engine: Option<engine::Run>,
    pub stop_requested: bool,
    _lock: Held,
}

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
    pub lines: Vec<(Level, String)>,
}

/// Claims the profile and the installation, writes the opening lines and starts the worker in the background.
pub fn start(app: &Arc<App>, profile: &Arc<Profile>, config: &Value, start: Start) -> ApiResult<Value> {
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    {
        let mut active = profile.active.lock().expect("active lock");
        if active.is_some() {
            return Err(ApiError::conflict("a run is already active"));
        }
        let lock = app.install.share()?;
        *active = Some(Active { engine: None, stop_requested: false, _lock: lock });
    }
    profile.set_state(|run| {
        *run = RunInfo { state: "starting", kind: Some(start.kind), label: start.label.clone(), started_at: Some(now_iso()), ..RunInfo::default() };
    });
    for (line_level, text) in &start.lines {
        profile.say(*line_level, text);
    }
    let names: Vec<String> = start.tasks.iter().map(|task| if task.name.is_empty() { task.kind.clone() } else { task.name.clone() }).collect();
    profile.say(Level::Info, &format!("run ({}): {}", start.kind, names.join(", ")));
    let folders = ProfileFolders::of(&profile.folder);
    let plan = render::plan(config, installed.library, &installed.installation, &folders, start.tasks);
    let options = Options::new(app.program.clone(), folders.state.join("run"));
    let object = profile.run_object();
    let (app, profile, kind) = (app.clone(), profile.clone(), start.kind);
    tokio::spawn(async move { drive(&app, &profile, kind, plan, options).await });
    Ok(object)
}

async fn drive(app: &Arc<App>, profile: &Arc<Profile>, kind: &'static str, plan: crate::protocol::Plan, options: Options) {
    if let Err(error) = std::fs::create_dir_all(&plan.user_dir) {
        profile.say(Level::Error, &format!("cannot make MaaCore's folder {}: {error}", plan.user_dir.display()));
        finish(app, profile, kind, None);
        return;
    }
    let (run, mut events) = match engine::start(plan, options).await {
        Ok(started) => started,
        Err(error) => {
            profile.say(Level::Error, &format!("cannot start the worker: {error}"));
            finish(app, profile, kind, None);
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
            event = events.recv() => match event {
                Some(Event::Line(line)) => profile.say(level(line.level), &line.text),
                Some(Event::Ended(ended)) => {
                    // The lines still under way come before the end.
                    while let Ok(Event::Line(line)) = events.try_recv() {
                        profile.say(level(line.level), &line.text);
                    }
                    finish(app, profile, kind, ended.code);
                    return;
                }
                Some(_) => {}
                None => {
                    finish(app, profile, kind, None);
                    return;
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

fn finish(_app: &Arc<App>, profile: &Arc<Profile>, kind: &'static str, code: Option<i32>) {
    profile.active.lock().expect("active lock").take();
    profile.set_state(|info| {
        info.state = "idle";
        info.exit_code = code;
        info.ended_at = Some(now_iso());
    });
    if DEVICE_KINDS.contains(&kind) && code == Some(0) {
        // A run that ended well has reached the device.
        end_setup_hint(profile);
    }
}

/// 停止: the worker is asked to stop; one still starting gives up.
pub fn stop(profile: &Profile) -> Value {
    let asked = {
        let mut active = profile.active.lock().expect("active lock");
        match active.as_mut() {
            Some(active) if !active.stop_requested => {
                active.stop_requested = true;
                Some(active.engine.clone())
            }
            _ => None,
        }
    };
    match asked {
        None => return profile.run_object(),
        Some(Some(engine)) => engine.stop(),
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
    fn levels_map_one_to_one() {
        assert_eq!(level(lines::Level::Warn), Level::Warn);
        assert_eq!(Level::Error.name(), "error");
    }
}
