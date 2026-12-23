//! 完成后: 睡眠 and 关机, for the whole computer. As in MAA's GUI (`RunPostActionsCoreAsync`) they come after everything else, a
//! minute later, and can be cancelled until then; and only when no other account runs (its 无其他 MAA 时, here always).

use std::{process::Command, sync::Arc, time::Duration};

use serde_json::{Value, json};
use tokio::{sync::Notify, time::Instant};

use super::{app::App, error::ApiError, log::Level, profile::Profile};

/// The values of `post_power`.
pub const ACTIONS: &[&str] = &["none", "sleep", "shutdown"];
/// How long it can be cancelled, as in MAA's GUI.
pub const WAIT: Duration = Duration::from_secs(60);

/// What is about to happen to the computer.
pub struct Pending {
    action: &'static str,
    at: Instant,
    cancel: Arc<Notify>,
}

impl Pending {
    pub fn to_json(&self) -> Value {
        json!({"action": self.action, "seconds": self.at.saturating_duration_since(Instant::now()).as_secs_f64().ceil()})
    }
}

/// What the settings ask for; none for `none`.
pub fn chosen(config: &Value) -> Option<&'static str> {
    ACTIONS[1..].iter().copied().find(|action| config["post_power"] == *action)
}

fn tell(app: &App) {
    for profile in app.listed() {
        profile.emit("power", json!({}));
    }
}

/// The names of the accounts that run, or whose timer's run is waiting.
fn busy(app: &App) -> Vec<String> {
    app.listed().iter().filter(|profile| !profile.is_idle() || profile.deferred.lock().expect("deferred lock").is_some()).map(|profile| profile.name()).collect()
}

/// The list of `profile` has ended and its 完成后 is done.
pub async fn after_list(app: &Arc<App>, profile: &Profile, action: &'static str) {
    let others = busy(app);
    if !others.is_empty() {
        profile.say(Level::Info, &format!("the computer stays on, others are running: {}", others.join(", ")));
        return;
    }
    let (wait, cancel) = (app.settings.power_wait, Arc::new(Notify::new()));
    {
        let mut pending = app.power.lock().expect("power lock");
        if pending.is_some() {
            return;
        }
        *pending = Some(Pending { action, at: Instant::now() + wait, cancel: cancel.clone() });
    }
    profile.say(Level::Warn, &format!("the computer {} in {} s", if action == "sleep" { "goes to sleep" } else { "shuts down" }, wait.as_secs()));
    tell(app);
    let cancelled = tokio::select! {
        () = tokio::time::sleep(wait) => false,
        () = cancel.notified() => true,
    };
    *app.power.lock().expect("power lock") = None;
    tell(app);
    if cancelled || !busy(app).is_empty() {
        profile.say(Level::Info, "cancelled: the computer stays on");
        return;
    }
    let program = app.settings.power_program.clone();
    let done = tokio::task::spawn_blocking(move || run(program.as_deref(), action)).await;
    if let Err(why) = done.unwrap_or_else(|_| Err("ended abnormally".into())) {
        profile.say(Level::Error, &format!("the computer stays on: {why}"));
    }
}

/// 取消, or a run that starts; whether there was something to cancel.
pub fn cancel(app: &App) -> bool {
    app.power.lock().expect("power lock").as_ref().map(|pending| pending.cancel.notify_one()).is_some()
}

/// `POST /api/power/cancel`.
pub fn cancel_request(app: &App) -> Result<Value, ApiError> {
    if cancel(app) { Ok(json!({"power": null})) } else { Err(ApiError::conflict("nothing to cancel")) }
}

/// The program of `server.json` in place of the system's own (the tests have one). A debug build does nothing else: it
/// runs on the computer it is written on.
fn run(program: Option<&str>, action: &str) -> Result<(), String> {
    let command = match program {
        Some(program) => {
            let mut command = Command::new(program);
            command.arg(action);
            command
        }
        None if cfg!(debug_assertions) => return Err("a debug build does not touch it".into()),
        None => match system(action) {
            Some(command) => command,
            None => return asleep(),
        },
    };
    finish(command)
}

fn finish(mut command: Command) -> Result<(), String> {
    crate::platform::leave_appimage(&mut command);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    let output = command.stdin(std::process::Stdio::null()).output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(if said.is_empty() { format!("{}", output.status) } else { said })
}

/// The system's own command; none where the system is asked directly (`asleep`).
fn system(action: &str) -> Option<Command> {
    let words: &[&str] = match (std::env::consts::OS, action) {
        ("windows", "sleep") => return None,
        ("windows", _) => &["shutdown", "/s", "/t", "0"],
        ("macos", "sleep") => &["/usr/bin/pmset", "sleepnow"],
        ("macos", _) => &["/usr/bin/osascript", "-e", "tell application \"System Events\" to shut down"],
        (_, "sleep") => &["systemctl", "suspend"],
        _ => &["systemctl", "poweroff"],
    };
    let mut command = Command::new(words[0]);
    command.args(&words[1..]);
    Some(command)
}

#[cfg(windows)]
fn asleep() -> Result<(), String> {
    // Not hibernation, and waking events allowed, as MAA's GUI asks for it.
    if unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 1, 0) != 0 } { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}

#[cfg(not(windows))]
fn asleep() -> Result<(), String> {
    Err("no way to sleep".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_settings_ask_for() {
        assert_eq!(chosen(&json!({"post_power": "none"})), None);
        assert_eq!(chosen(&json!({})), None);
        assert_eq!(chosen(&json!({"post_power": "shutdown"})), Some("shutdown"));
    }

    #[test]
    fn a_debug_build_leaves_the_computer_alone() {
        assert!(run(None, "shutdown").unwrap_err().contains("debug build"));
    }
}
