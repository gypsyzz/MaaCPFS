//! The device's container (maa-webui DESIGN 9.2, its `container.py`, `devices.py` and the container parts of its
//! controller and scheduler): with the device in a Docker container (Redroid), a profile starts it before a run and
//! waits for Android, and stops it some minutes after, as MAA does with an emulator on Windows. The container is chosen
//! under 设置 → 容器 from the ones docker lists that look like an Android device; `server.json` may give a profile a
//! default (`containers`). docker and adb run with argument lists, never a shell; the log never names the container.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use jiff::{ToSpan, ZonedDateTime};
use serde_json::{Value, json};

use super::{
    app::App,
    device::{self, Output},
    error::{ApiError, ApiResult},
    log::Level,
    profile::Profile,
    scheduler,
};

pub const BOOT_TIMEOUT: Duration = Duration::from_secs(180);
pub const SETTLE: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(2);
const LONG_COMMAND: Duration = Duration::from_secs(60);
pub const NAME_MAX: usize = 128;
const ADB_PORT: u16 = 5555;
/// A planned stop is put off when a timer is due this soon after it.
const TIMER_MARGIN_MINUTES: i64 = 10;
pub const NOT_RUNNING: &str = "the device's container is not running; it is started before a run when that option is on under Settings → Container";

/// A Docker container name: letters, digits, `_ . -`, starting with a letter or digit, at most 128.
pub fn is_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    (2..=NAME_MAX).contains(&bytes.len()) && bytes[0].is_ascii_alphanumeric() && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(byte))
}

/// The container in effect: `container.name` when it is not null (`""`: none), else the profile's default.
pub fn effective_name(config: &Value, default: Option<&str>) -> String {
    match &config["container"]["name"] {
        Value::String(name) => name.clone(),
        _ => default.unwrap_or_default().to_owned(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub name: String,
    pub running: bool,
    /// The adb address from its port mapping; empty when it publishes none.
    pub address: String,
}

/// Why docker could not be asked: `missing`, `denied`, `daemon` or `failed`.
fn problem(output: &Output) -> &'static str {
    if output.error.as_deref().is_some_and(|error| !output.timed_out && (error.contains("No such file") || error.contains("not found") || error.contains("cannot find"))) {
        return "missing";
    }
    let text = format!("{}{}", output.stderr, String::from_utf8_lossy(&output.stdout)).to_lowercase();
    if text.contains("permission denied") {
        "denied"
    } else if text.contains("cannot connect to the docker daemon") || text.contains("is the docker daemon running") {
        "daemon"
    } else {
        "failed"
    }
}

pub fn problem_text(problem: &str) -> &'static str {
    match problem {
        "missing" => "docker not found (\"docker\" in server.json)",
        "denied" => "no permission to use docker",
        "daemon" => "docker is not running",
        _ => "the container list could not be read",
    }
}

/// The adb address of a container from its port mapping (`5555/tcp`); host networking means the host's 5555.
fn published_address(document: &Value) -> String {
    let host = &document["HostConfig"];
    if host["NetworkMode"] == "host" {
        return format!("127.0.0.1:{ADB_PORT}");
    }
    for binding in host["PortBindings"][format!("{ADB_PORT}/tcp")].as_array().into_iter().flatten() {
        let text = |value: &Value| value.as_str().map(str::to_owned).unwrap_or_else(|| if value.is_null() { String::new() } else { value.to_string() });
        let (port, ip) = (text(&binding["HostPort"]), text(&binding["HostIp"]));
        let digits = !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
        let Some(port) = digits.then(|| port.parse::<u16>().ok()).flatten().filter(|port| *port >= 1) else { continue };
        if ip.is_empty() || ip == "0.0.0.0" {
            return format!("127.0.0.1:{port}");
        }
        match ip.parse::<std::net::IpAddr>() {
            Ok(address) if address.is_unspecified() => return format!("[::1]:{port}"),
            Ok(std::net::IpAddr::V6(address)) => return format!("[{address}]:{port}"),
            Ok(address) => return format!("{address}:{port}"),
            Err(_) => continue,
        }
    }
    String::new()
}

/// The containers docker lists, and why it could not be asked.
pub type Listing = (Vec<Info>, Option<&'static str>);

/// Containers that look like an Android device (the image names redroid, or port 5555 is published), running or not;
/// or why docker could not be asked.
pub async fn list(docker: &str) -> Listing {
    let Some(program) = device::resolve(docker) else {
        return (Vec::new(), Some("missing"));
    };
    let listed = device::run(&program, &["ps", "-a", "-q", "--no-trunc"]).await;
    if !listed.ok {
        return (Vec::new(), Some(problem(&listed)));
    }
    let ids: Vec<String> = String::from_utf8_lossy(&listed.stdout).lines().map(str::trim).filter(|id| (12..=64).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))).take(200).map(str::to_owned).collect();
    if ids.is_empty() {
        return (Vec::new(), None);
    }
    let mut args = vec!["inspect"];
    args.extend(ids.iter().map(String::as_str));
    let inspected = device::run_for(&program, &args, Duration::from_secs(30)).await;
    if !inspected.ok {
        return (Vec::new(), Some(problem(&inspected)));
    }
    let Ok(Value::Array(documents)) = serde_json::from_slice::<Value>(&inspected.stdout) else {
        return (Vec::new(), Some("failed"));
    };
    let mut found: Vec<Info> = documents
        .iter()
        .filter_map(|document| {
            let name = document["Name"].as_str().unwrap_or_default().trim_start_matches('/').to_owned();
            let image: String = document["Config"]["Image"].as_str().unwrap_or_default().chars().take(120).collect();
            if !is_name(&name) || image.chars().any(char::is_control) {
                return None;
            }
            let address = published_address(document);
            (image.to_lowercase().contains("redroid") || !address.is_empty()).then(|| Info { running: document["State"]["Running"] == true, name, address })
        })
        .collect();
    found.sort_by(|a, b| (!a.running, &a.name).cmp(&(!b.running, &b.name)));
    (found, None)
}

/// Why a start or a wait failed, or that 停止 cut it short.
#[derive(Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    Failed(String),
}

fn scrub(text: &str, name: &str) -> String {
    if name.is_empty() { text.to_owned() } else { text.replace(name, "(container)") }
}

fn failure(what: &str, output: &Output, name: &str) -> Failure {
    if output.timed_out {
        return Failure::Failed(format!("{what} timed out"));
    }
    let text = if output.stderr.trim().is_empty() { String::from_utf8_lossy(&output.stdout).trim().to_owned() } else { output.stderr.trim().to_owned() };
    match text.lines().last() {
        Some(line) => Failure::Failed(format!("{what} failed: {}", scrub(line, name))),
        None => Failure::Failed(format!("{what} failed")),
    }
}

/// The work, given up (its command killed) as soon as a stop is asked for.
pub(super) async fn until<T>(profile: &Profile, work: impl std::future::Future<Output = T>) -> Result<T, Failure> {
    let stopped = async {
        loop {
            if profile.active.lock().expect("active lock").as_ref().is_some_and(|active| active.stop_requested) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    tokio::select! {
        result = work => Ok(result),
        () = stopped => Err(Failure::Cancelled),
    }
}

async fn docker(app: &App, name: &str, args: &[&str], timeout: Duration) -> Result<Output, Failure> {
    let program = device::resolve(&app.settings.docker).ok_or_else(|| Failure::Failed(format!("docker not found or not runnable ({}); set \"docker\" in server.json", app.settings.docker)))?;
    let mut all: Vec<&str> = args.to_vec();
    all.push(name);
    Ok(device::run_for(&program, &all, timeout).await)
}

async fn running(app: &App, name: &str) -> Result<bool, Failure> {
    let output = docker(app, name, &["inspect", "--format", "{{.State.Running}}"], device::COMMAND_TIMEOUT).await?;
    if !output.ok {
        return Err(failure("docker inspect", &output, name));
    }
    Ok(output.text() == "true")
}

/// `adb connect` (network addresses) and `sys.boot_completed` = 1, as the connection test checks it.
pub(super) async fn booted(adb: &std::path::Path, address: &str) -> bool {
    if device::is_network_address(address) {
        device::run(adb, &["connect", address]).await;
    }
    let mut args: Vec<&str> = if address.is_empty() { Vec::new() } else { vec!["-s", address] };
    args.extend(["shell", "getprop", "sys.boot_completed"]);
    let output = device::run(adb, &args).await;
    output.ok && output.text() == "1"
}

fn adb_of(config: &Value) -> (Option<PathBuf>, String) {
    (device::adb_of(config), device::stored_address(config))
}

/// The profile's container in effect (DESIGN 9.2): `container.name`, else its default in server.json.
pub fn name_of(app: &App, profile: &Profile, config: &Value) -> String {
    effective_name(config, app.settings.containers.get(&profile.slug).map(String::as_str))
}

/// A Windows emulator whose program is set (SPEC 5.3).
pub fn has_emulator(config: &Value) -> bool {
    cfg!(windows) && config["connection"]["preset"] == "ADB" && config["emulator"]["program"].as_str().is_some_and(|program| !program.trim().is_empty())
}

/// The device the server starts and stops (DESIGN 9.5): Waydroid with the preset Waydroid (a container is then left
/// alone), else the container when there is one, else a Windows emulator, else none.
pub fn device_of(app: &App, profile: &Profile, config: &Value) -> Option<&'static str> {
    if config["connection"]["preset"] == "Waydroid" {
        Some("waydroid")
    } else if !name_of(app, profile, config).is_empty() {
        Some("container")
    } else if has_emulator(config) {
        Some("emulator")
    } else {
        None
    }
}

/// Makes the device usable before a run: starts the container if it is not running and waits until Android has booted
/// (at most 180 s, then 10 s more when it was started here). Never waits once 停止 is asked for.
pub async fn prepare(app: &App, profile: &Profile, config: &Value, name: &str) -> Result<bool, Failure> {
    let (Some(adb), address) = adb_of(config) else {
        return Err(Failure::Failed("adb not found; set the connection's adb path".into()));
    };
    let lock = match profile.container_lock.try_lock() {
        Ok(lock) => lock,
        Err(_) => {
            profile.say(Level::Info, "container: waiting for the container stop in progress");
            until(profile, profile.container_lock.lock()).await?
        }
    };
    let _lock = lock;
    if name.is_empty() {
        return Err(Failure::Failed("no container is chosen".into()));
    }
    let is_running = until(profile, running(app, name)).await??;
    if is_running && until(profile, booted(&adb, &address)).await? {
        profile.say(Level::Info, "container: running and booted");
        return Ok(false);
    }
    let start = || async {
        let output = until(profile, docker(app, name, &["start"], LONG_COMMAND)).await??;
        if output.ok { Ok(()) } else { Err(failure("docker start", &output, name)) }
    };
    let mut started = !is_running;
    if started {
        profile.say(Level::Info, "container: not running; starting it");
        start().await?;
    }
    profile.say(Level::Info, &format!("container: waiting for Android to boot (at most {} s)", BOOT_TIMEOUT.as_secs()));
    let deadline = Instant::now() + BOOT_TIMEOUT;
    while !until(profile, booted(&adb, &address)).await? {
        if Instant::now() >= deadline {
            return Err(Failure::Failed(format!("Android did not finish booting within {} s", BOOT_TIMEOUT.as_secs())));
        }
        until(profile, tokio::time::sleep(POLL)).await?;
        if !until(profile, running(app, name)).await?? {
            // Stopped by someone else meanwhile: again.
            profile.say(Level::Info, "container: it was stopped meanwhile; starting it again");
            start().await?;
            started = true;
        }
    }
    if started {
        profile.say(Level::Info, &format!("container: booted; waiting another {} s", SETTLE.as_secs()));
        until(profile, tokio::time::sleep(SETTLE)).await?;
    }
    profile.say(Level::Info, "container: ready");
    Ok(started)
}

/// `adb disconnect` first (an adb server keeps retrying a device that is gone), then `docker stop`. False, doing
/// nothing, when a run that uses the device has started meanwhile.
async fn stop(app: &App, profile: &Profile, config: &Value, name: &str) -> Result<Option<String>, String> {
    let _lock = profile.container_lock.lock().await;
    if !no_device_run(profile) {
        return Ok(None);
    }
    if name.is_empty() {
        return Err("no container is chosen".into());
    }
    let (adb, address) = adb_of(config);
    if let Some(adb) = adb
        && device::is_network_address(&address)
    {
        device::run(&adb, &["disconnect", &address]).await;
    }
    let output = docker(app, name, &["stop"], LONG_COMMAND).await.map_err(|failure| match failure {
        Failure::Failed(text) => text,
        Failure::Cancelled => "stopped".into(),
    })?;
    if !output.ok {
        return Err(match failure("docker stop", &output, name) {
            Failure::Failed(text) => text,
            Failure::Cancelled => String::new(),
        });
    }
    Ok(Some("stopped (adb disconnect, docker stop)".into()))
}

/// No run that uses the device is active (an update is not one).
fn no_device_run(profile: &Profile) -> bool {
    let run = profile.run_info();
    run.state == "idle" || run.kind == Some("update")
}

/// For the screenshot panel and the connection test: a clear reason instead of adb's message when the container is
/// off. None when it runs, or when that cannot be told.
pub async fn not_running_note(app: &App, profile: &Profile, config: &Value) -> Option<&'static str> {
    let name = name_of(app, profile, config);
    if device_of(app, profile, config) != Some("container") || profile.container_lock.try_lock().is_err() {
        return None;
    }
    matches!(running(app, &name).await, Ok(false)).then_some(NOT_RUNNING)
}

fn hhmm(time: &ZonedDateTime) -> String {
    time.strftime("%H:%M").to_string()
}

fn iso(time: &ZonedDateTime) -> String {
    time.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

pub fn planned_stop(profile: &Profile) -> Option<ZonedDateTime> {
    profile.state.lock().expect("state lock").get("container_stop_at").as_str().and_then(|text| text.parse::<jiff::Timestamp>().ok()).map(|at| at.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

fn set_plan(profile: &Profile, at: Option<&ZonedDateTime>, exit: Option<&str>) {
    let mut state = profile.state.lock().expect("state lock");
    state.set("container_stop_at", at.map(iso).map(Value::String).unwrap_or(Value::Null));
    state.set("container_stop_exit", exit.map(|exit| json!(exit)).unwrap_or(Value::Null));
}

/// A run that uses the device (`device_of`) has ended: stop it one delay from now, or with `exit` now, for 任务完成后:
/// 退出容器.
pub fn plan_stop(profile: &Profile, config: &Value, device: &str, exit: bool) {
    let now = ZonedDateTime::now();
    if exit {
        set_plan(profile, Some(&now), Some(device));
        let action = if device == "emulator" { "退出模拟器" } else { "退出容器" };
        profile.say(Level::Info, &format!("{device}: stopping it now (任务完成后: {action})"));
        return;
    }
    let delay = config["container"]["stop_delay_minutes"].as_i64().unwrap_or(6);
    let at = now.checked_add(delay.minutes()).unwrap_or(now);
    set_plan(profile, Some(&at), None);
    profile.say(Level::Info, &format!("{device}: stopping it at {} ({delay} min after this run) unless a run starts before", hhmm(&at)));
}

/// A run that uses the device begins (it plans its own stop), or the container setting changed.
pub fn cancel_stop(profile: &Profile, device: &str, reason: &str) {
    if planned_stop(profile).is_none() {
        return;
    }
    let exit = profile.state.lock().expect("state lock").get("container_stop_exit").as_str().map(str::to_owned);
    set_plan(profile, None, None);
    profile.say(Level::Info, &format!("{}: planned stop cancelled, {reason}", exit.as_deref().unwrap_or(device)));
}

/// The scheduler's look at a planned stop.
pub async fn tick(app: &Arc<App>, profile: &Arc<Profile>, now: &ZonedDateTime) {
    let Some(at) = planned_stop(profile) else { return };
    if *now < at || !profile.is_idle() || profile.deferred.lock().expect("deferred lock").is_some() || profile.container_lock.try_lock().is_err() {
        return;
    }
    let config = profile.store.lock().await.config().clone();
    let exit = profile.state.lock().expect("state lock").get("container_stop_exit").as_str().map(str::to_owned);
    let device = exit.clone().unwrap_or_else(|| device_of(app, profile, &config).filter(|device| *device != "waydroid").unwrap_or("container").into());
    if exit.is_none() && config["container"]["stop"] != true {
        set_plan(profile, None, None);
        profile.say(Level::Info, &format!("{device}: stop skipped, stopping after a run has been switched off"));
        return;
    }
    let enabled = profile.state.lock().expect("state lock").timers_enabled();
    let fired: Vec<String> = profile.state.lock().expect("state lock").get("fired").as_array().into_iter().flatten().filter_map(|slot| slot.as_str().map(str::to_owned)).collect();
    if let Some(timer) = scheduler::next_timer(&config, &fired, enabled, now).and_then(|text| text.parse::<jiff::Timestamp>().ok()).map(|at| at.to_zoned_datetime(now.time_zone().clone()))
        && timer <= now.checked_add(TIMER_MARGIN_MINUTES.minutes()).unwrap_or_else(|_| now.clone())
    {
        // Leave the device on for that run, which plans its own stop; should it start nothing, stop after it.
        let later = timer.checked_add(TIMER_MARGIN_MINUTES.minutes()).unwrap_or_else(|_| timer.clone());
        set_plan(profile, Some(&later), exit.as_deref());
        profile.say(Level::Info, &format!("{device}: stop postponed to {}, the timer at {} is due; its run plans its own stop", hhmm(&later), hhmm(&timer)));
        return;
    }
    set_plan(profile, None, None);
    let name = name_of(app, profile, &config);
    let (app, profile) = (app.clone(), profile.clone());
    tokio::spawn(async move {
        let result = if device == "waydroid" {
            let check = profile.clone();
            app.waydroid.stop(device::adb_of(&config), &device::stored_address(&config), move || no_device_run(&check)).await
        } else if device == "emulator" {
            let _lock = profile.container_lock.lock().await;
            if no_device_run(&profile) { super::emulator::stop(&config).await } else { Ok(None) }
        } else {
            stop(&app, &profile, &config, &name).await
        };
        match result {
            Ok(Some(done)) => {
                profile.say(Level::Info, &format!("{device}: {done}"));
                if device == "container" && config["container"]["start"] != true {
                    profile.say(Level::Warn, "container: 运行前启动容器 is off, so a run does not start it again; start it by hand or switch that on under Settings → Container");
                }
            }
            Ok(None) => profile.say(Level::Info, &format!("{device}: stop skipped, a run has started")),
            Err(reason) => profile.say(Level::Error, &format!("{device}: stop failed: {reason}")),
        }
    });
}

/// A stop that came due while the server was not running: one delay after the start instead, with a line.
pub fn after_restart(profile: &Profile, config: &Value) {
    let Some(at) = planned_stop(profile) else { return };
    let now = ZonedDateTime::now();
    if at > now {
        return;
    }
    let delay = config["container"]["stop_delay_minutes"].as_i64().unwrap_or(6);
    let later = now.checked_add(delay.minutes()).unwrap_or(now);
    let exit = profile.state.lock().expect("state lock").get("container_stop_exit").as_str().map(str::to_owned);
    set_plan(profile, Some(&later), exit.as_deref());
    profile.say(Level::Info, &format!("{}: the planned stop was due while the server was not running; stopping it at {}", exit.as_deref().unwrap_or(if has_emulator(config) { "emulator" } else { "container" }), hhmm(&later)));
}

/// `GET /api/containers`: the containers 设置 → 容器 offers, the one in effect, and why docker could not be asked; one
/// answer shared for 3 s.
pub async fn containers(app: &App, profile: &Profile) -> Value {
    let (found, problem) = cached_list(app).await;
    let config = profile.store.lock().await.config().clone();
    let current = name_of(app, profile, &config);
    json!({"current": current, "containers": found.iter().map(|item| json!({"name": item.name, "running": item.running, "address": item.address})).collect::<Vec<_>>(), "problem": problem})
}

async fn cached_list(app: &App) -> Listing {
    let mut cache = app.containers.lock().await;
    if let Some((at, list)) = cache.as_ref()
        && at.elapsed() < Duration::from_secs(3)
    {
        return list.clone();
    }
    let list = list(&app.settings.docker).await;
    *cache = Some((Instant::now(), list.clone()));
    list
}

/// A `PUT /api/config` that changes `container.name`: refused during a run or a start or stop of the container; a new
/// name must be one of the Android containers docker finds now.
pub async fn check_change(app: &App, profile: &Profile, name: &Value) -> ApiResult<()> {
    let allowed = || {
        if !profile.is_idle() {
            return Err(ApiError::conflict("the container cannot be changed while a run is active").field("container.name"));
        }
        if profile.container_lock.try_lock().is_err() {
            return Err(ApiError::conflict("the container cannot be changed while it is being started or stopped").field("container.name"));
        }
        Ok(())
    };
    allowed()?;
    if let Some(name) = name.as_str().filter(|name| !name.is_empty()) {
        let (found, problem) = list(&app.settings.docker).await;
        if let Some(problem) = problem {
            return Err(ApiError::invalid(format!("the container cannot be checked: {}", problem_text(problem)), "container.name"));
        }
        if !found.iter().any(|item| item.name == name) {
            return Err(ApiError::invalid("not one of the Android containers on this machine (an image named redroid, or port 5555/tcp published)", "container.name"));
        }
        allowed()?;
    }
    Ok(())
}

/// After a change of `container.name`: a planned stop was for the one before; the log says what kind of choice it is now.
pub fn changed(profile: &Profile, name: &Value) {
    let exit = profile.state.lock().expect("state lock").get("container_stop_exit").as_str().map(str::to_owned);
    if exit.as_deref().is_none_or(|exit| exit == "container") {
        cancel_stop(profile, "container", "the container setting was changed");
    }
    let now = match name {
        Value::Null => "the default of server.json",
        Value::String(name) if name.is_empty() => "no container",
        _ => "a container from the list",
    };
    profile.say(Level::Info, &format!("container: the container setting was changed; now {now}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_addresses() {
        assert!(is_name("android-1") && is_name("a_b.c"));
        assert!(!is_name("-x") && !is_name("a") && !is_name("a b") && !is_name(&"a".repeat(129)));
        assert_eq!(effective_name(&json!({"container": {"name": null}}), Some("android-1")), "android-1");
        assert_eq!(effective_name(&json!({"container": {"name": ""}}), Some("android-1")), "");
        assert_eq!(published_address(&json!({"HostConfig": {"NetworkMode": "host"}})), "127.0.0.1:5555");
        assert_eq!(published_address(&json!({"HostConfig": {"PortBindings": {"5555/tcp": [{"HostIp": "", "HostPort": "5556"}]}}})), "127.0.0.1:5556");
        assert_eq!(published_address(&json!({"HostConfig": {"PortBindings": {"5555/tcp": [{"HostIp": "::", "HostPort": "5557"}]}}})), "[::1]:5557");
        assert_eq!(published_address(&json!({"HostConfig": {"PortBindings": {"5555/tcp": [{"HostIp": "192.0.2.4", "HostPort": "x"}]}}})), "");
        assert_eq!(scrub("Error: No such container: android-1", "android-1"), "Error: No such container: (container)");
    }
}
