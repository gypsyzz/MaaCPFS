//! Waydroid as the device (maa-webui DESIGN 9.5, its `waydroid.py`): with the preset Waydroid the server starts its
//! session before a run that uses the device, waits for Android, and stops it only for 完成后: 退出容器. One
//! Waydroid session belongs to the desktop user, so it is one object of the server with one lock, shared by every
//! profile. `waydroid session start` stays in the foreground while the session lives and must outlive the run and a
//! restart of the server: it runs as the user unit `maacpfs-waydroid`, else as a process of the server.

use std::{
    net::Ipv4Addr,
    path::PathBuf,
    process::Stdio,
    sync::Mutex,
    time::{Duration, Instant},
};

use tokio::sync::Mutex as AsyncMutex;

use super::{
    container::{Failure, until},
    device::{self, Output},
    log::Level,
    profile::Profile,
};

const ADB_PORT: u16 = 5555;
pub const UNIT: &str = "maacpfs-waydroid";
/// From the start of the wait to a booted Android, the wait for the address included.
pub const BOOT_TIMEOUT: Duration = Duration::from_secs(180);
const SETTLE: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(1500);
/// A running status is used this long: the screenshot panel asks every 3 s.
const STATUS_TTL: Duration = Duration::from_secs(30);
const UNAUTHORIZED_NOTE: Duration = Duration::from_secs(5);
const LONG_COMMAND: Duration = Duration::from_secs(60);
pub const OUTPUT_FILE: &str = "waydroid-session.log";
const LIKELY_CAUSE: &str = "likely cause: nobody is logged in to the desktop, and Waydroid needs a Wayland session";
const UNAUTHORIZED_LINE: &str = "waydroid: adb is not allowed to debug Android yet: accept the prompt Allow USB debugging? in the Waydroid window (tick Always allow); still waiting";
pub const STARTING: &str = "Waydroid is being started or stopped";
const ACTIVE: [&str; 4] = ["active", "activating", "deactivating", "reloading"];

/// What `waydroid status` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The program could be run.
    pub installed: bool,
    /// Not `Waydroid is not initialized, run "waydroid init"`.
    pub initialized: bool,
    /// `Session: RUNNING`.
    pub running: bool,
    /// `<IP address>:5555` while the session runs and its IP is known (UNKNOWN for the first seconds).
    pub address: String,
}

impl Default for Status {
    fn default() -> Self {
        Self { installed: true, initialized: true, running: false, address: String::new() }
    }
}

/// `waydroid status` as Waydroid 1.6 prints it (`Session:\tRUNNING`, `IP address:\t192.168.240.112`, …).
pub fn parse_status(text: &str) -> Status {
    if text.to_lowercase().contains("not initialized") {
        return Status { initialized: false, ..Status::default() };
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let key = key.trim().to_lowercase();
        if !fields.iter().any(|(known, _)| *known == key) {
            fields.push((key, value.trim().to_owned()));
        }
    }
    let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str()).unwrap_or_default();
    let running = field("session").eq_ignore_ascii_case("RUNNING");
    let address = if running { field("ip address").parse::<Ipv4Addr>().map(|ip| format!("{ip}:{ADB_PORT}")).unwrap_or_default() } else { String::new() };
    Status { running, address, ..Status::default() }
}

/// Why the device cannot answer while Waydroid is off; a run starts it, the screenshot and the connection test never do.
pub fn off_text(status: &Status) -> &'static str {
    if !status.installed {
        "waydroid not found or not runnable"
    } else if !status.initialized {
        "Waydroid is not initialized (waydroid init)"
    } else {
        "Waydroid is not running; Link Start! starts it"
    }
}

fn last_line(output: &Output) -> String {
    let text = if output.stderr.trim().is_empty() { output.text() } else { output.stderr.trim().to_owned() };
    text.lines().last().map(|line| line.trim().chars().take(200).collect()).unwrap_or_default()
}

/// A session start under way: the user unit (its state through systemctl, its output through journalctl), or a process
/// of the server whose output goes to a file.
enum Start {
    Unit { systemctl: PathBuf, journalctl: PathBuf },
    Process,
}

pub struct Waydroid {
    program: String,
    systemd_run: String,
    output_file: PathBuf,
    /// Starts and the stop never overlap, nor two starts: a run that begins during either waits for it.
    pub lock: AsyncMutex<()>,
    cached: Mutex<Option<(Instant, Status)>>,
    /// The session process without a user unit, reaped when it ends.
    process: Mutex<Option<std::process::Child>>,
}

impl Waydroid {
    pub fn new(program: String, systemd_run: String, output_file: PathBuf) -> Self {
        Self { program, systemd_run, output_file, lock: AsyncMutex::new(()), cached: Mutex::new(None), process: Mutex::new(None) }
    }

    pub fn busy(&self) -> bool {
        self.lock.try_lock().is_err()
    }

    /// `waydroid status`. A running session with an address is remembered for 30 s; `fresh` asks again.
    pub async fn status(&self, fresh: bool) -> Status {
        if let Some(child) = self.process.lock().expect("waydroid lock").as_mut()
            && child.try_wait().ok().flatten().is_some()
        {
            *self.process.lock().expect("waydroid lock") = None;
        }
        if !fresh && let Some((_, status)) = self.cached.lock().expect("waydroid lock").as_ref().filter(|(at, _)| at.elapsed() < STATUS_TTL) {
            return status.clone();
        }
        let status = match device::resolve(&self.program) {
            None => Status { installed: false, ..Status::default() },
            Some(program) => {
                let output = device::run(&program, &["status"]).await;
                if output.error.is_some() && !output.timed_out { Status { installed: false, ..Status::default() } } else { parse_status(&format!("{}\n{}", output.text(), output.stderr)) }
            }
        };
        *self.cached.lock().expect("waydroid lock") = (status.running && !status.address.is_empty()).then(|| (Instant::now(), status.clone()));
        status
    }

    /// adb did not reach the remembered address: ask `waydroid status` again next time.
    pub fn forget(&self) {
        *self.cached.lock().expect("waydroid lock") = None;
    }

    /// The address to talk to Waydroid on: the one in the settings as it is, `<IP address>:5555` from its status when
    /// that is empty.
    pub async fn address(&self, stored: &str) -> String {
        if stored.is_empty() { self.status(false).await.address } else { stored.to_owned() }
    }

    /// `adb connect`, then the device's state: `booted`, `booting`, `unauthorized` (Waydroid's USB debugging prompt has
    /// not been accepted) or `absent`.
    async fn reach(adb: &std::path::Path, address: &str) -> &'static str {
        let connect = device::run(adb, &["connect", address]).await;
        let state = device::run(adb, &["-s", address, "get-state"]).await;
        if state.ok && state.text() == "device" {
            let boot = device::run(adb, &["-s", address, "shell", "getprop", "sys.boot_completed"]).await;
            return if boot.ok && boot.text() == "1" { "booted" } else { "booting" };
        }
        let said = format!("{} {} {}", connect.text(), state.text(), state.stderr).to_lowercase();
        if said.contains("unauthorized") || said.contains("failed to authenticate") { "unauthorized" } else { "absent" }
    }

    /// Makes Waydroid usable and returns its adb address: starts its session when it is not running, then waits for
    /// the address (unless the settings have one, used as it is), `adb connect` and `sys.boot_completed` = 1 (at most
    /// 180 s in all, then 10 s more when it was started here). Never waits once 停止 is asked for.
    pub async fn prepare(&self, profile: &Profile, adb: Option<PathBuf>, stored: &str) -> Result<String, Failure> {
        let failed = |text: String| Failure::Failed(text);
        let Some(adb) = adb else {
            return Err(failed("adb not found; set the connection's adb path".into()));
        };
        let _lock = match self.lock.try_lock() {
            Ok(lock) => lock,
            Err(_) => {
                profile.say(Level::Info, "waydroid: waiting for the Waydroid start or stop in progress");
                until(profile, self.lock.lock()).await?
            }
        };
        let status = until(profile, self.status(true)).await?;
        if !status.installed {
            return Err(failed(format!("waydroid not found or not runnable ({})", self.program)));
        }
        if !status.initialized {
            return Err(failed("Waydroid is not initialized; run \"waydroid init\" first".into()));
        }
        let mut address = if stored.is_empty() { status.address.clone() } else { stored.to_owned() };
        if !address.is_empty() && until(profile, Self::reach(&adb, &address)).await? == "booted" {
            profile.say(Level::Info, &format!("waydroid: running and booted ({address})"));
            return Ok(address);
        }
        let mut start = None;
        if !status.running {
            profile.say(Level::Info, "waydroid: not running; starting it");
            start = Some(until(profile, self.start(profile)).await??);
        }
        profile.say(Level::Info, &format!("waydroid: waiting for Android to boot (at most {} s)", BOOT_TIMEOUT.as_secs()));
        let deadline = Instant::now() + BOOT_TIMEOUT;
        let (mut unauthorized_since, mut told, mut seen): (Option<Instant>, bool, String) = (None, false, String::new());
        loop {
            if address.is_empty() {
                address = until(profile, self.status(true)).await?.address;
            }
            if !address.is_empty() {
                seen = address.clone();
            }
            let state = if address.is_empty() { "absent" } else { until(profile, Self::reach(&adb, &address)).await? };
            if state == "booted" {
                break;
            }
            if state == "absent" {
                // Else asked again: its address changes when Waydroid restarts.
                address = stored.to_owned();
            }
            if state == "unauthorized" {
                let since = *unauthorized_since.get_or_insert_with(Instant::now);
                if !told && since.elapsed() >= UNAUTHORIZED_NOTE {
                    told = true;
                    profile.say(Level::Warn, UNAUTHORIZED_LINE);
                }
            } else {
                unauthorized_since = None;
            }
            if state == "absent"
                && let Some(start) = &start
                && let Some(ended) = until(profile, self.ended(start)).await?
            {
                return Err(failed(format!("its session ended before Android was up ({ended}); {LIKELY_CAUSE}")));
            }
            if Instant::now() >= deadline {
                let limit = BOOT_TIMEOUT.as_secs();
                return Err(failed(match state {
                    "unauthorized" => format!("adb was not allowed to debug Android within {limit} s: accept the prompt Allow USB debugging? in the Waydroid window"),
                    "booting" => format!("Android did not finish booting within {limit} s"),
                    _ if !stored.is_empty() => format!("adb did not reach Android at {stored}, the address under Settings → Connection, within {limit} s; leave that empty to use Waydroid's own"),
                    _ if !seen.is_empty() => format!("adb did not reach Android at {seen} within {limit} s"),
                    _ => format!("Waydroid gave no IP address within {limit} s"),
                }));
            }
            until(profile, tokio::time::sleep(POLL)).await?;
        }
        if stored.is_empty() {
            *self.cached.lock().expect("waydroid lock") = Some((Instant::now(), Status { running: true, address: address.clone(), ..Status::default() }));
        }
        if start.is_some() {
            profile.say(Level::Info, &format!("waydroid: booted; waiting another {} s", SETTLE.as_secs()));
            until(profile, tokio::time::sleep(SETTLE)).await?;
        }
        profile.say(Level::Info, &format!("waydroid: ready ({address})"));
        Ok(address)
    }

    /// `systemctl --user is-active` of the session's unit; empty when that cannot be told.
    async fn unit_state(systemctl: &std::path::Path) -> String {
        let output = device::run(systemctl, &["--user", "is-active", &format!("{UNIT}.service")]).await;
        if output.error.is_some() { String::new() } else { output.text().lines().next().unwrap_or_default().trim().to_owned() }
    }

    /// The session as a user unit of its own (the user manager has the desktop's WAYLAND_DISPLAY); without systemd-run,
    /// or when it fails, a process in a session of its own whose output goes to a file in the data folder.
    async fn start(&self, profile: &Profile) -> Result<Start, Failure> {
        let program = device::resolve(&self.program).ok_or_else(|| Failure::Failed(format!("waydroid not found or not runnable ({})", self.program)))?;
        let program_text = program.display().to_string();
        let mut reason = format!("{} not found", self.systemd_run);
        if let Some(systemd_run) = device::resolve(&self.systemd_run) {
            let folder = systemd_run.parent().map(PathBuf::from).unwrap_or_default();
            let (systemctl, journalctl) = (folder.join("systemctl"), folder.join("journalctl"));
            if ACTIVE.contains(&Self::unit_state(&systemctl).await.as_str()) {
                profile.say(Level::Info, &format!("waydroid: its session is being started already ({UNIT}); waiting for it"));
                return Ok(Start::Unit { systemctl, journalctl });
            }
            let output = device::run(&systemd_run, &["--user", "--collect", &format!("--unit={UNIT}"), &program_text, "session", "start"]).await;
            if output.ok {
                return Ok(Start::Unit { systemctl, journalctl });
            }
            reason = format!("systemd-run failed: {}", Some(last_line(&output)).filter(|line| !line.is_empty()).unwrap_or_else(|| output.detail()));
        }
        profile.say(Level::Warn, &format!("waydroid: no user unit ({reason}); starting it as a process of this server, its output in {OUTPUT_FILE}"));
        if let Some(folder) = self.output_file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let output = std::fs::File::create(&self.output_file).map_err(|error| Failure::Failed(format!("cannot write {OUTPUT_FILE}: {error}")))?;
        let errors = output.try_clone().map_err(|error| Failure::Failed(format!("cannot write {OUTPUT_FILE}: {error}")))?;
        let mut command = std::process::Command::new(&program);
        command.args(["session", "start"]).stdin(Stdio::null()).stdout(output).stderr(errors);
        crate::platform::leave_appimage(&mut command);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let child = command.spawn().map_err(|error| Failure::Failed(format!("cannot run {program_text}: {error}")))?;
        *self.process.lock().expect("waydroid lock") = Some(child);
        Ok(Start::Process)
    }

    /// None while the start is under way (or when that cannot be told), else its last line of output.
    async fn ended(&self, start: &Start) -> Option<String> {
        match start {
            Start::Process => {
                let code = self.process.lock().expect("waydroid lock").as_mut().map(|child| child.try_wait());
                let code = match code {
                    Some(Ok(Some(code))) => code,
                    None => return Some("the session process has ended".into()),
                    _ => return None,
                };
                let tail = std::fs::read_to_string(&self.output_file).ok().and_then(|text| text.lines().map(str::trim).rfind(|line| !line.is_empty()).map(|line| line.chars().take(200).collect::<String>()));
                Some(tail.unwrap_or_else(|| format!("exit code {}", code.code().unwrap_or(-1))))
            }
            Start::Unit { systemctl, journalctl } => {
                let state = Self::unit_state(systemctl).await;
                if state.is_empty() || ACTIVE.contains(&state.as_str()) {
                    return None;
                }
                let journal = device::run(journalctl, &["--user", "-u", UNIT, "-n", "5", "-o", "cat"]).await;
                let lines: Vec<String> = if journal.ok { journal.text().lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect() } else { Vec::new() };
                Some(lines.last().map(|line| line.chars().take(200).collect()).unwrap_or_else(|| format!("the unit {UNIT} has ended")))
            }
        }
    }

    /// For 完成后: 退出容器 only: `adb disconnect`, then `waydroid session stop`. What was done, or None, doing
    /// nothing, when `wanted()` says no once the stop has its turn (a run has started meanwhile).
    pub async fn stop(&self, adb: Option<PathBuf>, stored: &str, wanted: impl Fn() -> bool) -> Result<Option<String>, String> {
        let _lock = self.lock.lock().await;
        if !wanted() {
            return Ok(None);
        }
        let status = self.status(true).await;
        let Some(program) = device::resolve(&self.program).filter(|_| status.running) else {
            return Ok(Some("not running; nothing to stop".into()));
        };
        let address = if stored.is_empty() { status.address.clone() } else { stored.to_owned() };
        if let Some(adb) = adb
            && !address.is_empty()
        {
            device::run(&adb, &["disconnect", &address]).await;
        }
        let output = device::run_for(&program, &["session", "stop"], LONG_COMMAND).await;
        self.forget();
        if !output.ok {
            return Err(format!("waydroid session stop failed: {}", Some(last_line(&output)).filter(|line| !line.is_empty()).unwrap_or_else(|| output.detail())));
        }
        Ok(Some("stopped (adb disconnect, waydroid session stop)".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        let running = parse_status("Session:\tRUNNING\nContainer:\tRUNNING\nVendor type:\tMAINLINE\nIP address:\t192.168.240.112\nSession user:\tuser(1000)\n");
        assert_eq!((running.running, running.address.as_str()), (true, "192.168.240.112:5555"));
        let unknown = parse_status("Session:\tRUNNING\nIP address:\tUNKNOWN\n");
        assert_eq!((unknown.running, unknown.address.as_str()), (true, ""));
        assert!(!parse_status("Session:\tSTOPPED\nVendor type:\tMAINLINE\n").running);
        let fresh = parse_status("[gbinder] ...\nWaydroid is not initialized, run \"waydroid init\"\n");
        assert!(!fresh.initialized);
        assert_eq!(off_text(&fresh), "Waydroid is not initialized (waydroid init)");
        assert_eq!(off_text(&Status { installed: false, ..Status::default() }), "waydroid not found or not runnable");
    }
}
