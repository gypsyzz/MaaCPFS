//! The device through adb outside MaaCore (maa-webui's `connection.py`, `screenshot.py`, `touch.py`, DESIGN 9.3): the
//! connection test, the screenshot panel's picture, and its taps, swipes and back key. The adb is the profile's
//! `connection.adb_path`, the one MaaCore uses too.

use std::{
    path::PathBuf,
    process::Stdio,
    sync::OnceLock,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::process::Command;

use super::{
    doc,
    error::{ApiError, ApiResult},
};

pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const DURATION_MS: (i64, i64) = (50, 3000);
pub const NO_PICTURE: &str = "no screenshot has been taken yet; take one first (positions are checked against its size)";

pub struct Output {
    pub ok: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub error: Option<String>,
    pub timed_out: bool,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_owned()
    }

    /// The last line of what it said, or why it did not run.
    pub fn detail(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        let text = self.text();
        let text = if text.is_empty() { self.stderr.trim().to_owned() } else { text };
        text.lines().last().map(str::to_owned).unwrap_or_else(|| "no output".into())
    }
}

/// adb's file name on this system.
pub const ADB_FILE: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

static TOOLS: OnceLock<PathBuf> = OnceLock::new();

/// Where the server keeps the programs it downloaded (Google's adb): `<data>/tools`. Set once, at its start.
pub fn set_tools(folder: PathBuf) {
    let _ = TOOLS.set(folder);
}

/// Google's adb as the server downloaded it (Windows and macOS), when it is there.
pub fn downloaded_adb() -> Option<PathBuf> {
    let file = TOOLS.get()?.join("platform-tools").join(ADB_FILE);
    file.is_file().then_some(file)
}

/// A program on the PATH, or a path to one.
pub fn resolve(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let is_file = |path: &std::path::Path| path.is_file();
    if name.contains('/') || name.contains('\\') {
        let path = PathBuf::from(name);
        return is_file(&path).then_some(path);
    }
    let names: Vec<String> = if cfg!(windows) { vec![format!("{name}.exe"), name.to_owned()] } else { vec![name.to_owned()] };
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|folder| names.iter().map(move |name| folder.join(name))).find(|path| is_file(path))
}

pub async fn run(program: &std::path::Path, args: &[&str]) -> Output {
    run_for(program, args, COMMAND_TIMEOUT).await
}

/// A program with its arguments (never a shell), killed after `timeout` or when the future is dropped.
pub async fn run_for(program: &std::path::Path, args: &[&str], timeout: Duration) -> Output {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    crate::platform::leave_appimage(command.as_std_mut());
    // A console program started by the app: no console window on Windows.
    #[cfg(windows)]
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    match tokio::time::timeout(timeout, command.output()).await {
        Ok(Ok(output)) => Output { ok: output.status.success(), stdout: output.stdout, stderr: String::from_utf8_lossy(&output.stderr).into_owned(), error: None, timed_out: false },
        Ok(Err(error)) => Output { ok: false, stdout: Vec::new(), stderr: String::new(), error: Some(error.to_string()), timed_out: false },
        Err(_) => Output { ok: false, stdout: Vec::new(), stderr: String::new(), error: Some(format!("no answer within {} s", timeout.as_secs())), timed_out: true },
    }
}

/// What is tried when MaaCore gets no connection, one after the other, each followed by one more try (as MAA's GUI does).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mend {
    /// `adb disconnect`.
    Reconnect,
    /// 连接失败后尝试重启 ADB Server.
    RestartServer,
    /// 连接失败后尝试关闭并重启 ADB 进程.
    KillServer,
}

/// The steps the settings allow.
pub fn mends(config: &Value) -> Vec<Mend> {
    let connection = &config["connection"];
    let mut steps = Vec::new();
    if is_network_address(&address_of(config)) {
        steps.push(Mend::Reconnect);
    }
    steps.extend((connection["adb_restart"] == true).then_some(Mend::RestartServer));
    steps.extend((connection["adb_hard_restart"] == true).then_some(Mend::KillServer));
    steps
}

/// One of the steps. `shared`: another account's run uses this computer's adb server, which then stays as it is.
pub async fn mend(profile: &super::profile::Profile, adb: &std::path::Path, address: &str, step: Mend, shared: bool) {
    use super::log::Level;
    if step == Mend::Reconnect {
        profile.say(Level::Warn, "no connection; trying to reconnect");
        run(adb, &["disconnect", address]).await;
        return;
    }
    if shared {
        profile.say(Level::Warn, "no connection; adb is not restarted, another account's run uses it");
        return;
    }
    if step == Mend::RestartServer {
        profile.say(Level::Warn, "no connection; restarting the adb server");
        run(adb, &["kill-server"]).await;
    } else {
        profile.say(Level::Warn, "no connection; ending adb by force and starting it again");
        super::emulator::kill_adb(adb).await;
    }
    run(adb, &["start-server"]).await;
}

/// `host:port`: an address `adb connect` takes.
pub fn is_network_address(address: &str) -> bool {
    let Some((host, port)) = address.rsplit_once(':') else {
        return false;
    };
    let host_ok = if host.starts_with('[') { host.ends_with(']') && host.len() > 2 && host[1..host.len() - 1].chars().all(|c| c.is_ascii_hexdigit() || c == ':') } else { !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') };
    host_ok && !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())
}

fn serial(address: &str) -> Vec<&str> {
    if address.is_empty() { Vec::new() } else { vec!["-s", address] }
}

fn adb_name(config: &Value) -> String {
    config["connection"]["adb_path"].as_str().map(str::trim).filter(|path| !path.is_empty()).unwrap_or("adb").to_owned()
}

/// The connection's adb, else `adb` from the PATH, else the one the server downloaded (for the containers' checks).
pub fn adb_of(config: &Value) -> Option<std::path::PathBuf> {
    resolve(&adb_name(config)).or_else(|| resolve("adb")).or_else(downloaded_adb)
}

/// The adb of MaaCore's run, the connection test and the screenshot panel: a path that was set, and only that; for
/// the plain `adb`, the PATH's, else the one the server downloaded.
pub fn adb_for(config: &Value) -> Option<std::path::PathBuf> {
    match adb_name(config).as_str() {
        "adb" => resolve("adb").or_else(downloaded_adb),
        name => resolve(name),
    }
}

/// The address in the settings, as it is.
pub fn address_of(config: &Value) -> String {
    config["connection"]["address"].as_str().unwrap_or_default().trim().to_owned()
}

/// The address to connect to: the one in the settings; that of MuMu on ARM as its instance has it now, or why there is
/// none. That one is looked up off the async threads: it goes through the running processes.
pub async fn address_now(config: &Value) -> Result<String, String> {
    if !super::emulator::moves(config) {
        return Ok(address_of(config));
    }
    let config = config.clone();
    tokio::task::spawn_blocking(move || super::emulator::current_address(&config)).await.unwrap_or_else(|error| Err(format!("the emulator's address could not be looked up: {error}")))
}

/// adb found, then `adb connect` (network addresses), the device's state, `sys.boot_completed`; stops at the first
/// failure.
pub async fn test(config: &Value, address: &str) -> Value {
    let (adb_name, address) = (adb_name(config), address.to_owned());
    let mut steps = Vec::new();
    let mut step = |name: &str, ok: bool, detail: String| {
        steps.push(json!({"name": name, "ok": ok, "detail": detail}));
        ok
    };
    let Some(adb) = adb_for(config) else {
        step("adb", false, format!("{adb_name} not found"));
        return json!({"ok": false, "steps": steps});
    };
    step("adb", true, adb.display().to_string());
    if is_network_address(&address) {
        let result = run(&adb, &["connect", &address]).await;
        let output = result.text();
        let lower = output.to_lowercase();
        let ok = result.ok && output.contains("connected to") && !lower.contains("failed") && !lower.contains("unable");
        if !step("connect", ok, if output.is_empty() { result.detail() } else { output }) {
            return json!({"ok": false, "steps": steps});
        }
    } else {
        step("connect", true, "not a network address; skipped adb connect".into());
    }
    let mut args = serial(&address);
    args.push("get-state");
    let result = run(&adb, &args).await;
    let state = result.text();
    if !step("device", result.ok && state == "device", if result.ok { state } else { result.detail() }) {
        return json!({"ok": false, "steps": steps});
    }
    let mut args = serial(&address);
    args.extend(["shell", "getprop", "sys.boot_completed"]);
    let result = run(&adb, &args).await;
    let booted = result.text();
    let ok = result.ok && booted == "1";
    let detail = if result.ok { format!("sys.boot_completed={}", if booted.is_empty() { "(empty)" } else { &booted }) } else { result.detail() };
    if !step("boot_completed", ok, detail) {
        return json!({"ok": false, "steps": steps});
    }
    json!({"ok": true, "steps": steps})
}

/// Width and height from a PNG's IHDR chunk.
pub fn png_size(data: &[u8]) -> Option<(i64, i64)> {
    if data.len() < 24 || !data.starts_with(PNG_MAGIC) || &data[12..16] != b"IHDR" {
        return None;
    }
    let number = |bytes: &[u8]| i64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    Some((number(&data[16..20]), number(&data[20..24])))
}

/// A profile's screenshots: requests within a second share a picture, unless an input action has ended since.
#[derive(Default)]
pub struct Shots {
    last: Option<(Instant, String, Vec<u8>)>,
    /// The size of the last picture: touch positions are checked against it.
    pub size: Option<(i64, i64)>,
    input_at: Option<Instant>,
}

impl Shots {
    pub async fn capture(&mut self, config: &Value, address: &str) -> ApiResult<Vec<u8>> {
        let (adb_name, address) = (adb_name(config), address.to_owned());
        let adb = adb_for(config).ok_or_else(|| ApiError::new(503, format!("{adb_name} not found")))?;
        if let Some((at, shot_address, png)) = &self.last
            && *shot_address == address
            && at.elapsed() < Duration::from_secs(1)
            && self.input_at.is_none_or(|input| *at > input)
        {
            return Ok(png.clone());
        }
        let started = Instant::now();
        let mut args = serial(&address);
        args.extend(["exec-out", "screencap", "-p"]);
        let mut result = run(&adb, &args).await;
        if !(result.ok && result.stdout.starts_with(PNG_MAGIC)) && is_network_address(&address) {
            run(&adb, &["connect", &address]).await;
            result = run(&adb, &args).await;
        }
        if !result.ok {
            return Err(ApiError::new(503, format!("screencap failed: {}", if result.stderr.trim().is_empty() { result.detail() } else { result.stderr.trim().lines().last().unwrap_or_default().to_owned() })));
        }
        if !result.stdout.starts_with(PNG_MAGIC) {
            return Err(ApiError::new(503, "screencap did not return a PNG image"));
        }
        self.size = png_size(&result.stdout);
        self.last = Some((started, address, result.stdout.clone()));
        Ok(result.stdout)
    }

    /// `adb shell <words>`; the words come from `input_words` only.
    pub async fn input(&mut self, config: &Value, address: &str, words: &[String]) -> ApiResult<()> {
        let (adb_name, address) = (adb_name(config), address.to_owned());
        let adb = adb_for(config).ok_or_else(|| ApiError::new(503, format!("{adb_name} not found")))?;
        let mut args = serial(&address);
        args.push("shell");
        args.extend(words.iter().map(String::as_str));
        let result = run(&adb, &args).await;
        self.input_at = Some(Instant::now());
        if !result.ok {
            return Err(ApiError::new(503, format!("adb input failed: {}", if result.stderr.trim().is_empty() { result.detail() } else { result.stderr.trim().lines().last().unwrap_or_default().to_owned() })));
        }
        Ok(())
    }
}

/// The words after `adb shell` for a `POST /api/touch` body: `input tap X Y`, `input swipe X1 Y1 X2 Y2 MS` or
/// `input keyevent 4`, from fixed words and checked integers only. Positions must lie inside the last picture.
pub fn input_words(body: &Value, size: Option<(i64, i64)>) -> ApiResult<Vec<String>> {
    let fields: &[&str] = match body["action"].as_str() {
        Some("tap") => &["x", "y"],
        Some("swipe") => &["x1", "y1", "x2", "y2", "duration_ms"],
        Some("key") => &["key"],
        _ => return Err(ApiError::invalid("action must be tap, swipe or key", "action")),
    };
    let action = body["action"].as_str().unwrap_or_default();
    for name in body.as_object().into_iter().flat_map(|map| map.keys()) {
        if name != "action" && !fields.contains(&name.as_str()) {
            return Err(ApiError::invalid(format!("unknown field {name} for {action}"), name.clone()));
        }
    }
    for name in fields {
        if body.get(*name).is_none() {
            return Err(ApiError::invalid(format!("{name} is required for {action}"), *name));
        }
    }
    if action == "key" {
        if body["key"] != "back" {
            return Err(ApiError::invalid("key must be back", "key"));
        }
        return Ok(vec!["input".into(), "keyevent".into(), "4".into()]);
    }
    let mut numbers = Vec::new();
    for name in fields {
        numbers.push(doc::whole(&body[*name]).ok_or_else(|| ApiError::invalid(format!("{name} must be an integer"), *name))?);
    }
    if action == "swipe" && !(DURATION_MS.0..=DURATION_MS.1).contains(&numbers[4]) {
        return Err(ApiError::invalid(format!("duration_ms must be from {} to {}", DURATION_MS.0, DURATION_MS.1), "duration_ms"));
    }
    let (width, height) = size.ok_or_else(|| ApiError::conflict(NO_PICTURE))?;
    for (name, value) in fields.iter().zip(&numbers) {
        if *name == "duration_ms" {
            continue;
        }
        let limit = if name.starts_with('x') { width } else { height };
        if !(0..limit).contains(value) {
            return Err(ApiError::invalid(format!("{name} must be from 0 to {} (the screenshot is {width}x{height})", limit - 1), *name));
        }
    }
    let mut words = vec!["input".to_owned(), action.to_owned()];
    words.extend(numbers.iter().map(i64::to_string));
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_bodies_become_fixed_words() {
        let size = Some((1280, 720));
        assert_eq!(input_words(&json!({"action": "tap", "x": 10, "y": 719}), size).unwrap(), ["input", "tap", "10", "719"]);
        assert_eq!(input_words(&json!({"action": "swipe", "x1": 0, "y1": 0, "x2": 100, "y2": 100, "duration_ms": 300}), size).unwrap(), ["input", "swipe", "0", "0", "100", "100", "300"]);
        assert_eq!(input_words(&json!({"action": "key", "key": "back"}), size).unwrap(), ["input", "keyevent", "4"]);
        assert_eq!(input_words(&json!({"action": "tap", "x": 1280, "y": 0}), size).unwrap_err().message, "x must be from 0 to 1279 (the screenshot is 1280x720)");
        assert_eq!(input_words(&json!({"action": "tap", "x": "1; reboot", "y": 0}), size).unwrap_err().field.as_deref(), Some("x"));
        assert_eq!(input_words(&json!({"action": "tap", "x": 1, "y": 1, "z": 1}), size).unwrap_err().field.as_deref(), Some("z"));
        assert_eq!(input_words(&json!({"action": "key", "key": "home"}), size).unwrap_err().message, "key must be back");
        assert_eq!(input_words(&json!({"action": "tap", "x": 1, "y": 1}), None).unwrap_err().status, 409);
        assert_eq!(input_words(&json!({"action": "swipe", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "duration_ms": 10}), size).unwrap_err().field.as_deref(), Some("duration_ms"));
    }

    #[test]
    fn addresses_and_pictures() {
        for address in ["127.0.0.1:5555", "phone.lan:5555", "[::1]:5555"] {
            assert!(is_network_address(address), "{address}");
        }
        for address in ["emulator-5554", "127.0.0.1", ":5555", "a b:1"] {
            assert!(!is_network_address(address), "{address}");
        }
        let mut png = PNG_MAGIC.to_vec();
        png.extend([0, 0, 0, 13]);
        png.extend(b"IHDR");
        png.extend(1280u32.to_be_bytes());
        png.extend(720u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((1280, 720)));
    }
}
