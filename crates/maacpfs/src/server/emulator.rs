//! Windows emulators (SPEC 5.2, 5.3), after MAA's GUI at v6.23.5 (`WinAdapter.cs`, `MuMuArmConnection.cs`, `EmulatorHelper.cs`, the
//! connection extras of `MuMu12Extra.cs` and `LDPlayerExtra.cs`, the addresses of `ConnectSettingsUserControlModel.cs`):
//! which emulator runs and where its adb is, its usual addresses, the instance number an address stands for, the
//! screenshot extras MaaCore takes for MuMu and LDPlayer, and how each emulator is stopped. The tables and rules are
//! plain functions, tested on every system; looking at processes and windows is Windows only.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::protocol::Extras;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emulator {
    BlueStacks,
    LDPlayer,
    Nox,
    MuMu,
    /// MuMu for Windows on ARM, another program than MuMu 12.
    MuMuArm,
    MEmu,
    /// 应用宝.
    Androws,
}

impl Emulator {
    pub const ALL: [Self; 7] = [Self::BlueStacks, Self::LDPlayer, Self::Nox, Self::MuMu, Self::MuMuArm, Self::MEmu, Self::Androws];

    /// The name the page shows.
    pub fn name(self) -> &'static str {
        match self {
            Self::BlueStacks => "BlueStacks",
            Self::LDPlayer => "LDPlayer",
            Self::Nox => "Nox",
            Self::MuMu => "MuMu",
            Self::MuMuArm => "MuMu (ARM)",
            Self::MEmu => "MEmu",
            Self::Androws => "Androws",
        }
    }

    /// MaaCore's connection config for it (`resource/config.json`).
    pub fn config(self) -> &'static str {
        match self {
            Self::BlueStacks => "BlueStacks",
            Self::LDPlayer => "LDPlayer",
            Self::Nox => "Nox",
            Self::MuMu => "MuMuEmulator12",
            Self::MuMuArm => "MuMuArm",
            Self::MEmu => "XYAZ",
            Self::Androws => "Androws",
        }
    }

    pub fn from_config(config: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|emulator| emulator.config() == config)
    }

    /// Its processes, by name without `.exe`; Androws is found by its installation (`running`).
    fn processes(self) -> &'static [&'static str] {
        match self {
            Self::BlueStacks => &["HD-Player"],
            Self::LDPlayer => &["dnplayer"],
            Self::Nox => &["Nox"],
            Self::MuMu => &["MuMuPlayer", "MuMuNxDevice"],
            Self::MuMuArm => &["nemux-shell-winui"],
            Self::MEmu => &["MEmu"],
            Self::Androws => &[],
        }
    }

    /// The emulator a process is, by the process's file name (case and `.exe` aside).
    pub fn from_process(file: &str) -> Option<Self> {
        let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
        Self::ALL.into_iter().find(|emulator| emulator.processes().iter().any(|name| name.eq_ignore_ascii_case(stem)))
    }

    /// Where its adb lies, from the folder of its process, in MAA's order.
    fn adb_places(self) -> &'static [&'static str] {
        match self {
            Self::BlueStacks => &["HD-Adb.exe", "Engine/ProgramFiles/HD-Adb.exe"],
            Self::LDPlayer | Self::MEmu | Self::MuMuArm | Self::Androws => &["adb.exe"],
            Self::Nox => &["nox_adb.exe"],
            Self::MuMu => &["../../../nx_main/adb.exe", "../vmonitor/bin/adb_server.exe", "../../MuMu/emulator/nemu/vmonitor/bin/adb_server.exe", "adb.exe"],
        }
    }

    /// Its own adb, beside the program of its running process.
    pub fn adb_beside(self, program: &Path) -> Option<PathBuf> {
        let folder = program.parent()?;
        self.adb_places().iter().map(|place| lexical(&folder.join(place))).find(|path| path.is_file())
    }

    /// The addresses its instances usually have, the first instance first; MuMu's on ARM have none, each says its own.
    pub fn addresses(self) -> &'static [&'static str] {
        match self {
            Self::BlueStacks => &["127.0.0.1:5555", "127.0.0.1:5556", "127.0.0.1:5565", "127.0.0.1:5575", "127.0.0.1:5585", "127.0.0.1:5595", "127.0.0.1:5554"],
            Self::MuMu => &["127.0.0.1:16384", "127.0.0.1:16416", "127.0.0.1:16448", "127.0.0.1:16480", "127.0.0.1:16512", "127.0.0.1:16544", "127.0.0.1:16576"],
            Self::LDPlayer => &["emulator-5554", "emulator-5556", "emulator-5558", "emulator-5560", "127.0.0.1:5555", "127.0.0.1:5557", "127.0.0.1:5559", "127.0.0.1:5561"],
            Self::Nox => &["127.0.0.1:62001", "127.0.0.1:59865"],
            Self::MEmu => &["127.0.0.1:21503"],
            Self::Androws => &["127.0.0.1:5555"],
            Self::MuMuArm => &[],
        }
    }

    /// Of the addresses adb lists, the kind this emulator goes by: one instance is often there twice, MuMu's as
    /// `127.0.0.1:16384` and as `emulator-5554` (seen 2026-12-22). All of them when none is of that kind.
    pub fn own_kind(self, ready: Vec<String>) -> Vec<String> {
        let serial = self.addresses().first().is_some_and(|address| address.starts_with("emulator-"));
        let (own, other): (Vec<_>, Vec<_>) = ready.into_iter().partition(|address| address.starts_with("emulator-") == serial);
        if own.is_empty() { other } else { own }
    }

    /// Of the addresses found for 应用宝, those that are its own: it is looked for whenever it is installed, running or
    /// not, and every adb asks the same server, which lists the other emulators' devices too. `taken`: the adb ports of
    /// the emulators listed before it. Any other emulator is known to run, and keeps what was found.
    pub fn not_of_others(self, ready: Vec<String>, taken: &[u16]) -> Vec<String> {
        if self != Self::Androws {
            return ready;
        }
        ready.into_iter().filter(|address| self.addresses().contains(&address.as_str()) && !local_port(address).is_some_and(|port| taken.contains(&port))).collect()
    }

    /// What is offered for this emulator of the addresses found for it (`own_kind`), after noting the adb port of every
    /// one in `taken`: both names of one instance are its own, so that 应用宝 is not offered MuMu's `emulator-5554` as
    /// its `127.0.0.1:5555`.
    pub fn claim(self, ready: Vec<String>, taken: &mut Vec<u16>) -> Vec<String> {
        taken.extend(ready.iter().filter_map(|address| local_port(address)));
        self.own_kind(ready)
    }

    /// The instance an address stands for, as MAA's GUI works it out; none for BlueStacks, which is stopped by its
    /// window, and for those without a console of their own.
    pub fn index(self, address: &str) -> Option<u32> {
        let port = |text: &str| text.parse::<u32>().ok();
        let tcp = address.rsplit_once(':').and_then(|(_, text)| port(text));
        let serial = address.strip_prefix("emulator-").and_then(port);
        match self {
            Self::MuMu => match (tcp, serial) {
                (Some(port), _) if port >= 16384 => {
                    // port = 16384 + (index % 32) * 32 + (index / 32) * 4 (MAA's pull request 17112).
                    let k = (port - 16384) / 4;
                    Some(((k & 7) << 5) | (k >> 3))
                }
                (Some(7555), _) => Some(0),
                (Some(port), _) if port >= 5555 => Some((port - 5555) / 2),
                (_, Some(port)) if port >= 5554 => Some((port - 5554) / 2),
                _ => None,
            },
            Self::LDPlayer => match (tcp, serial) {
                (Some(port), _) if port >= 5555 => Some((port - 5555) / 2),
                (_, Some(port)) if port >= 5554 => Some((port - 5554) / 2),
                _ => None,
            },
            Self::Nox => match tcp {
                Some(62001) => Some(0),
                Some(port) if port > 62024 => Some(port - 62024),
                _ => None,
            },
            Self::MEmu => tcp.filter(|port| *port >= 21503).map(|port| (port - 21503) / 10),
            Self::BlueStacks | Self::MuMuArm | Self::Androws => None,
        }
    }

    /// The emulator's own console that stops one instance, from the folder of its running process: the places to
    /// look, and the arguments.
    pub fn stop_command(self, program: &Path, index: u32) -> Option<(Vec<PathBuf>, Vec<String>)> {
        let folder = program.parent()?;
        let (places, arguments): (Vec<PathBuf>, Vec<String>) = match self {
            Self::MuMu => {
                let install = mumu_install(program)?;
                (vec![install.join("nx_main/MuMuManager.exe"), install.join("shell/MuMuManager.exe")], vec!["control".into(), "-v".into(), index.to_string(), "shutdown".into()])
            }
            Self::LDPlayer => (vec![folder.join("ldconsole.exe")], vec!["quit".into(), "--index".into(), index.to_string()]),
            Self::Nox => (vec![folder.join("NoxConsole.exe")], vec!["quit".into(), format!("-index:{index}")]),
            Self::MEmu => (vec![folder.join("memuc.exe")], vec!["stop".into(), "-i".into(), index.to_string()]),
            Self::BlueStacks | Self::MuMuArm | Self::Androws => return None,
        };
        Some((places.iter().map(|place| lexical(place)).collect(), arguments))
    }
}

/// MuMu's install folder from its running program: `nx_device\12.0\shell\MuMuNxDevice.exe` three folders up,
/// `shell\MuMuPlayer.exe` one up.
pub fn mumu_install(program: &Path) -> Option<PathBuf> {
    let shell = program.parent()?;
    let up = if program.file_name().is_some_and(|name| name.eq_ignore_ascii_case("MuMuNxDevice.exe")) { 3 } else { 1 };
    shell.ancestors().nth(up).map(Path::to_path_buf)
}

/// The number of a running instance of MuMu on ARM, from its command line (`--VmIndex 0`, quotes anywhere).
pub fn mumu_arm_index(command_line: &str) -> Option<u32> {
    let words: Vec<&str> = command_line.split(|c: char| c.is_whitespace() || c == '"').filter(|word| !word.is_empty()).collect();
    words.windows(2).find(|pair| pair[0] == "--VmIndex")?[1].parse().ok()
}

/// The adb address of a running instance of MuMu on ARM: `vms\vm0.madoa\misc\state.json` beside the program's folder has
/// it. It can change at every start.
pub fn mumu_arm_address(program: &Path, index: u32) -> Option<String> {
    let state = program.parent()?.parent()?.join("vms").join(format!("vm{index}.madoa")).join("misc").join("state.json");
    let state: Value = serde_json::from_slice(&std::fs::read(state).ok()?).ok()?;
    let host: std::net::IpAddr = state["AdbHost"].as_str()?.parse().ok()?;
    let port = state["AdbPort"].as_u64().and_then(|port| u16::try_from(port).ok()).filter(|port| *port > 0)?;
    (!host.is_unspecified()).then(|| std::net::SocketAddr::new(host, port).to_string())
}

/// The address to use now for MuMu on ARM. `chosen`: the number of the instance the user picked, `running`: the instances
/// that name their address. The chosen one is followed to its new address, and no other one is ever used in its place:
/// two users may have an instance each. Without a number the only running one is taken, as MAA's GUI does, else the
/// stored address.
fn address_now(stored: &str, chosen: Option<u32>, running: &[(Option<u32>, String)]) -> Result<String, String> {
    let Some(number) = chosen else {
        return Ok(match running {
            [(_, only)] => only.clone(),
            _ => stored.to_owned(),
        });
    };
    if let Some((_, address)) = running.iter().find(|(index, _)| *index == Some(number)) {
        return Ok(address.clone());
    }
    if running.iter().any(|(_, address)| address == stored) {
        return Err(format!("instance {number} of MuMu is not running, and another one has its address now"));
    }
    Ok(stored.to_owned())
}

/// The number of the instance of MuMu on ARM the address was picked from (`emulator.mumu_arm`), as long as the settings
/// still have that address.
fn chosen_instance(config: &Value) -> Option<u32> {
    let chosen = &config["emulator"]["mumu_arm"];
    let stored = config["connection"]["address"].as_str().unwrap_or_default().trim();
    chosen["index"].as_u64().filter(|_| chosen["address"] == stored).and_then(|index| u32::try_from(index).ok())
}

/// Whether the device's address has to be looked up each time: MuMu on ARM has another one after a start.
pub fn moves(config: &Value) -> bool {
    Emulator::from_config(adb_config(config)) == Some(Emulator::MuMuArm)
}

/// The address of MuMu on ARM as it is now, or why there is none. Looks through the running processes, so not for an
/// async thread: `device::address_now` is.
pub fn current_address(config: &Value) -> Result<String, String> {
    let stored = config["connection"]["address"].as_str().unwrap_or_default().trim();
    let running: Vec<_> = running().into_iter().filter_map(|found| Some((found.instance, found.address?))).collect();
    address_now(stored, chosen_instance(config), &running)
}

/// A path with `.` and `..` worked out, without asking the file system.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The devices `adb devices` lists as ready.
pub fn adb_devices(output: &str) -> Vec<String> {
    output.lines().skip_while(|line| !line.starts_with("List of devices")).skip(1).filter_map(|line| line.split_once('\t')).filter(|(_, state)| state.trim() == "device").map(|(serial, _)| serial.trim().to_owned()).collect()
}

/// Whether a device adb lists can be an emulator of this machine: a phone on USB or an address elsewhere is not.
pub fn is_emulator_address(address: &str) -> bool {
    local_port(address).is_some()
}

/// The adb port on this machine an address stands for: of a loopback address, or of `emulator-<console port>`, whose
/// adb port is the next one.
pub fn local_port(address: &str) -> Option<u16> {
    if let Some(console) = address.strip_prefix("emulator-") {
        return console.parse::<u16>().ok()?.checked_add(1);
    }
    let (host, port) = address.rsplit_once(':')?;
    matches!(host, "127.0.0.1" | "localhost").then(|| port.parse().ok()).flatten()
}

/// Those of an emulator's usual addresses whose adb port something listens on: its running instances. Asked all at
/// once and briefly: Windows takes two seconds to say that nobody listens.
pub async fn answering(addresses: &[&str]) -> Vec<String> {
    let asked: Vec<_> = addresses
        .iter()
        .filter_map(|address| Some(((*address).to_owned(), local_port(address)?)))
        .map(|(address, port)| {
            tokio::spawn(async move {
                let answer = tokio::time::timeout(std::time::Duration::from_millis(500), tokio::net::TcpStream::connect(("127.0.0.1", port))).await;
                matches!(answer, Ok(Ok(_))).then_some(address)
            })
        })
        .collect();
    let mut found = Vec::new();
    for one in asked {
        found.extend(one.await.ok().flatten());
    }
    found
}

/// The process that listens on a local port, from `netstat -ano -p TCP`.
pub fn listening_pid(netstat: &str, port: u16) -> Option<u32> {
    netstat.lines().map(str::split_whitespace).find_map(|mut words| {
        let (protocol, local, _, state, pid) = (words.next()?, words.next()?, words.next()?, words.next()?, words.next()?);
        (protocol.eq_ignore_ascii_case("TCP") && state == "LISTENING" && local.rsplit_once(':').is_some_and(|(_, text)| text == port.to_string())).then(|| pid.parse().ok()).flatten()
    })
}

/// The process of LDPlayer's instance `index`, from `ldconsole list2` (index, title, window, bound window, running,
/// process id, ...).
pub fn ldplayer_pid(list2: &str, index: u32) -> Option<u32> {
    list2.lines().map(|line| line.split(',').collect::<Vec<_>>()).find(|parts| parts.len() >= 6 && parts[0].trim().parse() == Ok(index)).and_then(|parts| parts[5].trim().parse().ok())
}

/// BlueStacks under Hyper-V moves its adb port at every start: the address from `bluestacks.conf`, by the key of
/// its first image unless one is given.
pub fn bluestacks_address(conf: &str, key: Option<&str>) -> Option<String> {
    let key = match key {
        Some(key) => key.to_owned(),
        None => {
            let images = conf.lines().find(|line| line.starts_with("bst.installed_images"))?;
            let first = images.split('"').nth(1)?.split(',').next()?;
            format!("bst.instance.{first}.status.adb_port")
        }
    };
    conf.lines().find(|line| line.starts_with(&key)).and_then(|line| line.split('"').nth(1)).filter(|port| !port.is_empty()).map(|port| format!("127.0.0.1:{port}"))
}

/// The screenshot extras for MaaCore (`AsstSetConnectionExtras`) from the profile's `emulator` settings, when the
/// connection config is MuMu's or LDPlayer's and they are switched on. `ld_pid`: LDPlayer's process of that instance.
pub fn extras(config: &Value, ld_pid: Option<u32>) -> Option<Extras> {
    let settings = &config["emulator"];
    let connection = &config["connection"];
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
    let mut fields = Map::new();
    // Real phones (设置 → 连接配置 ARPS): their screen before, during and after the run.
    if text(&connection["config"]) == ARPS {
        let phone = &config["arps"];
        let settings = json!({"power_on_if_screen_off": phone["power_on"] != false, "keep_screen_on": phone["keep_on"] != false, "exit_power_mode": phone["exit"].as_str().unwrap_or("restore_previous")});
        return Some(Extras { name: ARPS.into(), settings: settings.as_object().cloned().unwrap_or_default() });
    }
    let name = match Emulator::from_config(&text(&connection["config"]))? {
        Emulator::MuMu if settings["mumu_extras"] == true => {
            fields.insert("path".into(), json!(text(&settings["mumu_path"])));
            fields.insert("touch".into(), json!(settings["mumu_touch"] == true));
            // MuMu finds the game's display by its package, by the client type.
            fields.insert("client_type".into(), json!(config["client_type"].as_str().unwrap_or("Official")));
            if settings["mumu_bridge"] == true {
                fields.insert("index".into(), json!(settings["mumu_index"].as_u64().unwrap_or(0)));
            }
            "MuMuEmulator12"
        }
        Emulator::LDPlayer if settings["ld_extras"] == true => {
            let index = settings["ld_index"].as_u64().map(|index| index as u32).or_else(|| Emulator::LDPlayer.index(&text(&connection["address"]))).unwrap_or(0);
            fields.insert("path".into(), json!(text(&settings["ld_path"])));
            fields.insert("index".into(), json!(index));
            fields.insert("pid".into(), json!(ld_pid.unwrap_or(0)));
            "LDPlayer"
        }
        _ => return None,
    };
    Some(Extras { name: name.into(), settings: fields })
}

/// MaaCore's connection config for real phones, screenshots and power control by its own program on the device.
pub const ARPS: &str = "ARPS";

/// The connection config in use; none for the PC client and PlayCover, whatever an adb device had before.
fn adb_config(config: &Value) -> &str {
    let connection = &config["connection"];
    if matches!(connection["preset"].as_str(), Some("PC" | "PlayCover")) { "" } else { connection["config"].as_str().unwrap_or_default().trim() }
}

/// The touch mode the connection settings call for instead of the one that is set: MuMu's own with 触控增强, and never
/// MaaFwAdb with ARPS, which does not work with it.
pub fn touch_mode(config: &Value) -> Option<&'static str> {
    let name = adb_config(config);
    if Emulator::from_config(name) == Some(Emulator::MuMu) && config["emulator"]["mumu_extras"] == true && config["emulator"]["mumu_touch"] == true {
        return Some("MumuExtras");
    }
    (name == ARPS && config["instance_options"]["touch_mode"] == "MaaFwAdb").then_some("maatouch")
}

/// What MaaCore says about the way it takes screenshots and touches, when it is not the one the settings ask for: the
/// line, and whether the run ends there, as it does in MAA's GUI for a phone whose screen MaaCPFS was to look after.
pub fn check_enhancements(config: &Value, message: &Value) -> Option<(super::log::Level, &'static str, bool)> {
    use super::log::Level;
    let (settings, details) = (&config["emulator"], &message["details"]);
    let name = adb_config(config);
    match message["what"].as_str()? {
        "FastestWayToScreencap" => {
            let method = details["method"].as_str()?;
            match Emulator::from_config(name) {
                _ if name == ARPS && method != ARPS => Some((Level::Error, "ARPS is not in effect", true)),
                Some(Emulator::MuMu) if settings["mumu_extras"] == true && method != "MumuExtras" => Some((Level::Warn, "MuMu's screenshot enhancement is not in effect", false)),
                Some(Emulator::LDPlayer) if settings["ld_extras"] == true && method != "LDExtras" => Some((Level::Warn, "LDPlayer's screenshot enhancement is not in effect", false)),
                _ => None,
            }
        }
        "MuMuExtrasInputStatus" if details["available"] == true => Some((Level::Info, "MuMu's touch enhancement is in effect", false)),
        "MuMuExtrasInputStatus" if details["deferred"] != true => Some((Level::Warn, "MuMu's touch enhancement is not in effect", false)),
        _ => None,
    }
}

/// Ends the adb servers of this adb by force (连接失败后尝试关闭并重启 ADB 进程).
pub async fn kill_adb(adb: &Path) {
    #[cfg(windows)]
    {
        let adb = adb.to_owned();
        let _ = tokio::task::spawn_blocking(move || system::kill_program(&adb)).await;
    }
    #[cfg(not(windows))]
    {
        let user = unsafe { libc::getuid() }.to_string();
        let name = adb.file_name().map_or_else(|| "adb".into(), |name| name.to_string_lossy().into_owned());
        super::device::run(Path::new("pkill"), &["-KILL", "-U", &user, "-f", &format!("{name} .*fork-server server")]).await;
    }
}

/// LDPlayer's instance for the extras, when they are on: its console and number.
pub fn ldplayer_console(config: &Value) -> Option<(PathBuf, u32)> {
    let settings = &config["emulator"];
    if settings["ld_extras"] != true || config["connection"]["config"].as_str() != Some("LDPlayer") {
        return None;
    }
    let address = config["connection"]["address"].as_str().unwrap_or_default();
    let index = settings["ld_index"].as_u64().map(|index| index as u32).or_else(|| Emulator::LDPlayer.index(address)).unwrap_or(0);
    Some((Path::new(settings["ld_path"].as_str().unwrap_or_default()).join("ldconsole.exe"), index))
}

/// The game's own Windows client (SPEC 5.1 `window`): the title of its window for the client type, as MAA's GUI looks
/// for it.
pub fn game_window_title(client_type: &str) -> &'static str {
    match client_type {
        "YoStarEN" => "Arknights",
        "YoStarJP" => "アークナイツ",
        "YoStarKR" => "명일방주",
        _ => "明日方舟",
    }
}

/// The class of a Unity game's window. Yostar's launcher has the game's title but is no Unity program: attached to instead
/// of the game on a real PC (JP client, 2026-12-24), as MAA's GUI, which looks at the title only, would too.
#[cfg_attr(not(windows), allow(dead_code))]
const GAME_WINDOW_CLASS: &str = "UnityWndClass";

/// AnchoredTouch of [`MOUSE_METHODS`].
pub const ANCHORED_TOUCH: u64 = 1024;

/// The methods the GUI offers for the window, by MaaCore's numbers, our default first: FramePool (WGC), PrintWindow,
/// ScreenDC, DesktopDup of the window; AnchoredTouch, PostMessage with the cursor's position, Seize, PostMessage with the window's
/// position; SendMessage, PostMessage, Seize. The GUI's own defaults (PrintWindow, PostMessage with the window's
/// position) do not work on the game's client as it is: it ignores those clicks, and its announcement is another
/// window, which PrintWindow does not see. FramePool with AnchoredTouch works and leaves the pointer alone; ScreenDC too,
/// but it copies the screen, so whatever covers the game is what it sees (tried on a real PC, 2026-12-22).
pub const SCREENCAP_METHODS: &[u64] = &[2, 16, 32, 8];
pub const MOUSE_METHODS: &[u64] = &[ANCHORED_TOUCH, 64, 1, 256];
pub const KEYBOARD_METHODS: &[u64] = &[2, 4, 1];

/// The methods a run attaches with: the profile's `window` settings; with the window's position for the mouse the
/// picture is PrintWindow's, as the GUI enforces.
pub fn window_methods(config: &Value) -> (u64, u64, u64) {
    let settings = &config["window"];
    let pick = |key: &str, choices: &[u64]| settings[key].as_u64().filter(|value| choices.contains(value)).unwrap_or(choices[0]);
    let mouse = pick("mouse", MOUSE_METHODS);
    let screencap = if mouse == 256 { 16 } else { pick("screencap", SCREENCAP_METHODS) };
    (screencap, mouse, pick("keyboard", KEYBOARD_METHODS))
}

/// The game's window for a run, or why there is none: Windows only, with administrator rights (MAA's GUI asks for
/// them: the game takes no input from a program with fewer rights than its own), and the window open.
pub fn game_window(config: &Value) -> Result<u64, String> {
    if !cfg!(windows) {
        return Err("the game's Windows client works only on Windows".into());
    }
    if !system::elevated() {
        return Err("attaching to the game's window needs MaaCPFS to run as administrator, as MAA's GUI does".into());
    }
    let title = game_window_title(config["client_type"].as_str().unwrap_or("Official"));
    system::game_windows(title).first().copied().ok_or_else(|| format!("the game's window \"{title}\" is not open"))
}

/// Where a program made with Unity keeps its settings in the user's registry: under its maker's and its own name, which
/// stand in `<program>_Data/app.info`, a line each. So it is found for the client of every region.
#[cfg(any(windows, test))]
fn settings_key(program: &Path) -> Option<String> {
    let folder = format!("{}_Data", program.file_stem()?.to_string_lossy());
    let info = std::fs::read(program.with_file_name(folder).join("app.info")).ok()?;
    let info = String::from_utf8_lossy(&info);
    let mut lines = info.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|line| !line.is_empty() && !line.contains('\\'));
    Some(format!(r"Software\{}\{}", lines.next()?, lines.next()?))
}

/// Whether a run may open the game's Windows client (启动设置, PC 客户端连接失败时尝试启动客户端): switched on, with its program.
fn client_program(config: &Value) -> Option<&str> {
    let settings = &config["window"];
    settings["program"].as_str().map(str::trim).filter(|program| !program.is_empty() && settings["start"] == true)
}

/// Before a run on the game's Windows client: when its window is not there, its program is started and the window waited
/// for. MAA's GUI waits its seconds to the end; here they are the most it may take.
pub async fn prepare_client(profile: &super::profile::Profile, config: &Value) -> Result<(), super::container::Failure> {
    use super::{container::Failure, container::until, log::Level};
    let title = game_window_title(config["client_type"].as_str().unwrap_or("Official"));
    let there = || !system::game_windows(title).is_empty();
    // Without administrator rights the run cannot attach to it anyway; `game_window` says so.
    let Some(program) = client_program(config).filter(|_| system::elevated() && !there()).map(str::to_owned) else { return Ok(()) };
    let arguments = config["window"]["args"].as_str().unwrap_or_default().trim().to_owned();
    profile.say(Level::Info, format!("PC client: not open; starting {program} {arguments}").trim_end());
    let starting = program.clone();
    let started = until(profile, tokio::task::spawn_blocking(move || system::start(Path::new(&starting), &arguments))).await?;
    started.map_err(std::io::Error::other).and_then(|started| started).map_err(|error| Failure::Failed(format!("cannot start {program}: {error}")))?;
    let wait = config["window"]["wait_seconds"].as_u64().unwrap_or(60);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    while !there() {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::Failed(format!("its window did not open within {wait} s")));
        }
        until(profile, tokio::time::sleep(std::time::Duration::from_secs(1))).await?;
    }
    // The window is there before the game draws anything in it.
    until(profile, tokio::time::sleep(std::time::Duration::from_secs(5))).await?;
    profile.say(Level::Info, "PC client: open");
    Ok(())
}

/// The connection test's steps for the game's Windows client.
pub fn window_test(config: &Value) -> Value {
    let title = game_window_title(config["client_type"].as_str().unwrap_or("Official"));
    let elevated = system::elevated();
    let found = system::game_windows(title);
    let steps = [
        json!({"name": "admin", "ok": elevated, "detail": if elevated { "MaaCPFS runs as administrator" } else { "MaaCPFS must run as administrator to attach to the game's window" }}),
        json!({"name": "window", "ok": !found.is_empty(), "detail": if found.is_empty() { format!("no open window titled \"{title}\"") } else { format!("\"{title}\" found") }}),
    ];
    json!({"ok": elevated && !found.is_empty() && cfg!(windows), "steps": steps})
}

/// The processes of a Mac app, by `ps -axo pid=,args=`: those whose program lies in its bundle.
pub fn app_processes(ps: &str, app: &str) -> Vec<u32> {
    let inside = format!("{}/Contents/", app.trim_end_matches('/'));
    ps.lines().filter_map(|line| line.trim_start().split_once(' ')).filter(|(_, program)| program.trim_start().starts_with(&inside)).filter_map(|(pid, _)| pid.parse().ok()).collect()
}

/// A Mac app asked to quit: SIGTERM to its processes, which needs no permission of macOS, unlike Apple Events.
async fn quit_app(app: &str) -> Result<Option<String>, String> {
    let listed = || async { app_processes(&super::device::run(Path::new("/bin/ps"), &["-axo", "pid=,args="]).await.text(), app) };
    let running = listed().await;
    if running.is_empty() {
        return Err(format!("no process of {app} is running"));
    }
    for pid in &running {
        system::kill(*pid);
    }
    for _ in 0..40 {
        if listed().await.is_empty() {
            return Ok(Some(format!("{app} was closed")));
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Err(format!("{app} did not close within 20 s"))
}

/// The emulator a profile's settings name: by its connection config, else by its program's file name.
pub fn emulator_of(config: &Value) -> Option<Emulator> {
    Emulator::from_config(config["connection"]["config"].as_str().unwrap_or_default()).or_else(|| {
        // The file name after either separator: a Windows path, also where it is read elsewhere (the tests).
        let program = config["emulator"]["program"].as_str().unwrap_or_default().trim();
        program.rsplit(['/', '\\']).next().and_then(Emulator::from_process)
    })
}

/// Whether the profile's device is an emulator of this machine, which can be closed and started: known by its connection
/// config or by its program, at an address of this machine. With adb over the network it is not, whatever the config
/// says: closing must never end an emulator here for a device elsewhere. MuMu's bridge mode has an address of its own.
pub fn is_here(config: &Value) -> bool {
    // On a Mac an emulator is an app, known by its path alone.
    let emulator = emulator_of(config).filter(|_| !cfg!(target_os = "macos"));
    let program = config["emulator"]["program"].as_str().is_some_and(|program| !program.trim().is_empty());
    let bridged = emulator == Some(Emulator::MuMu) && config["emulator"]["mumu_bridge"] == true;
    // MuMu on ARM too, and it runs on no other machine than this one.
    (emulator.is_some() || program) && (bridged || emulator == Some(Emulator::MuMuArm) || is_emulator_address(config["connection"]["address"].as_str().unwrap_or_default().trim()))
}

/// The arguments the program is started with: those of the settings; without any, MuMu's own program gets the instance
/// the address stands for. MuMu's window stays open when an instance is closed, and starting its program again without
/// a number opens none (seen 2026-12-22 with MuMuNxMain.exe). A shortcut brings its own arguments.
fn start_arguments(config: &Value) -> String {
    let settings = &config["emulator"];
    let typed = settings["args"].as_str().unwrap_or_default().trim();
    let file = settings["program"].as_str().unwrap_or_default().trim().rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
    if !typed.is_empty() || !file.starts_with("mumu") || !file.ends_with(".exe") {
        return typed.to_owned();
    }
    instance_of(Emulator::MuMu, config).map(|index| format!("-v {index}")).unwrap_or_default()
}

/// The instance of the settings: MuMu's number when its bridge mode is on, else what the address stands for.
fn instance_of(emulator: Emulator, config: &Value) -> Option<u32> {
    if emulator == Emulator::MuMu && config["emulator"]["mumu_bridge"] == true {
        return config["emulator"]["mumu_index"].as_u64().map(|index| index as u32);
    }
    emulator.index(config["connection"]["address"].as_str().unwrap_or_default().trim())
}

const BOOT_POLL: std::time::Duration = std::time::Duration::from_secs(3);

/// Before a run (SPEC 5.3, the GUI's 启动设置): when the device does not answer, the emulator's program is started
/// with its arguments, and the run waits until Android has booted, at most `wait_seconds`. Stopped runs stop waiting.
pub async fn prepare(profile: &super::profile::Profile, config: &Value) -> Result<(), super::container::Failure> {
    use super::{container::Failure, container::until, log::Level};
    let Some(adb) = super::device::adb_for(config) else {
        return Err(Failure::Failed("adb not found; set the connection's adb path".into()));
    };
    // The address is asked for each time: MuMu on ARM gets its own while it starts.
    let booted = async || match super::device::address_now(config).await {
        Ok(address) => super::container::booted(&adb, &address).await,
        Err(_) => false,
    };
    // One that is being closed after the run before is waited for, then started again.
    let _lock = until(profile, profile.container_lock.lock()).await?;
    if until(profile, booted()).await? {
        profile.say(Level::Info, "emulator: running and booted");
        return Ok(());
    }
    let program = config["emulator"]["program"].as_str().unwrap_or_default().trim().to_owned();
    if program.is_empty() {
        return Err(Failure::Failed("the emulator's program is not set".into()));
    }
    let extra = start_arguments(config);
    profile.say(Level::Info, format!("emulator: not answering; starting {program} {extra}").trim_end());
    // Off the async threads: Windows may ask for administrator rights first.
    let starting = program.clone();
    let started = until(profile, tokio::task::spawn_blocking(move || system::start(Path::new(&starting), &extra))).await?;
    started.map_err(std::io::Error::other).and_then(|started| started).map_err(|error| Failure::Failed(format!("cannot start {program}: {error}")))?;
    let wait = config["emulator"]["wait_seconds"].as_u64().unwrap_or(120);
    profile.say(Level::Info, &format!("emulator: waiting for Android to boot (at most {wait} s)"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    while !until(profile, booted()).await? {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::Failed(format!("Android did not finish booting within {wait} s")));
        }
        until(profile, tokio::time::sleep(BOOT_POLL)).await?;
    }
    profile.say(Level::Info, "emulator: ready");
    Ok(())
}

/// For 完成后: 退出: `adb disconnect`, then the emulator's own console stops its instance (MuMu,
/// LDPlayer, Nox, MEmu); BlueStacks and the rest by asking their window to close; else the process that listens on the
/// address's port is ended, as MAA's GUI does.
pub async fn stop(config: &Value) -> Result<Option<String>, String> {
    let address = super::device::address_now(config).await?;
    if let Some(adb) = super::device::adb_for(config)
        && super::device::is_network_address(&address)
    {
        super::device::run(&adb, &["disconnect", &address]).await;
    }
    if cfg!(target_os = "macos") {
        return quit_app(config["emulator"]["program"].as_str().unwrap_or_default().trim()).await;
    }
    let emulator = emulator_of(config);
    if let Some(emulator) = emulator {
        let index = instance_of(emulator, config);
        let program = running().into_iter().find(|found| found.emulator == emulator).map(|found| found.program);
        if let (Some(index), Some(program)) = (index, program)
            && let Some((places, words)) = emulator.stop_command(&program, index)
            && let Some(console) = places.into_iter().find(|place| place.is_file())
        {
            let arguments: Vec<&str> = words.iter().map(String::as_str).collect();
            let output = super::device::run_for(&console, &arguments, std::time::Duration::from_secs(60)).await;
            if output.ok {
                return Ok(Some(format!("stopped ({} {})", console.display(), words.join(" "))));
            }
        }
    }
    // Only this emulator's window: another one may be running for somebody else.
    if emulator == Some(Emulator::BlueStacks)
        && let Some(pid) = system::close_window_of(&["BlueStacks App Player", "BlueStacks"])
    {
        return Ok(Some(format!("its window was asked to close (process {pid})")));
    }
    let Some(port) = local_port(&address) else {
        return Err(format!("the emulator could not be stopped: {address} is not an address of this machine"));
    };
    let netstat = super::device::run(Path::new("netstat"), &["-ano", "-p", "TCP"]).await;
    match listening_pid(&netstat.text(), port) {
        Some(pid) if system::kill(pid) => Ok(Some(format!("the process listening on port {port} ({pid}) was ended"))),
        _ => Err(match emulator {
            Some(emulator) => format!("{} could not be stopped: no console, window or process on port {port} found", emulator.name()),
            None => format!("the emulator could not be stopped: no window or process on port {port} found"),
        }),
    }
}

/// Windows' error number when the user did not allow a start with administrator rights (`ERROR_CANCELLED`).
pub const DECLINED: i32 = 1223;

/// A running emulator, as `GET /api/emulators` lists it.
pub struct Found {
    pub emulator: Emulator,
    pub program: PathBuf,
    pub adb: Option<PathBuf>,
    /// The number of the instance and the address it names itself (MuMu on ARM).
    pub instance: Option<u32>,
    pub address: Option<String>,
}

impl Found {
    /// The install folder the screenshot extras ask for: MuMu's, or the folder of LDPlayer's program.
    pub fn install(&self) -> Option<PathBuf> {
        match self.emulator {
            Emulator::MuMu => mumu_install(&self.program),
            Emulator::LDPlayer => self.program.parent().map(Path::to_path_buf),
            _ => None,
        }
    }
}

/// The emulators running now, one entry per program and adb (several instances share both), and Androws when it is
/// installed: it runs as administrator, so its process does not say where its adb is.
pub fn running() -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for (pid, name, program) in system::processes() {
        let (Some(emulator), Some(program)) = (Emulator::from_process(&name), program) else { continue };
        let adb = emulator.adb_beside(&program);
        let instance = if emulator == Emulator::MuMuArm { system::command_line(pid).and_then(|line| mumu_arm_index(&line)) } else { None };
        let address = instance.and_then(|index| mumu_arm_address(&program, index));
        if !found.iter().any(|other| other.emulator == emulator && other.program == program && other.instance == instance && other.address == address) {
            found.push(Found { emulator, program, adb, instance, address });
        }
    }
    if let Some(adb) = system::androws_adb() {
        found.push(Found { emulator: Emulator::Androws, program: adb.clone(), adb: Some(adb), instance: None, address: None });
    }
    found
}

pub use system::{close_window_of, elevated, game_settings, kill, processes, start_elevated};

#[cfg(windows)]
mod system {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess},
        },
        UI::WindowsAndMessaging::{EnumWindows, FindWindowW, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE},
    };

    fn text(wide: &[u16]) -> String {
        let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    fn program_of(pid: u32) -> Option<PathBuf> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; 32768];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size) != 0;
            CloseHandle(process);
            ok.then(|| PathBuf::from(OsString::from_wide(&buffer[..size as usize])))
        }
    }

    /// Every process: its id, its file name, and its program's path when this user may read it.
    pub fn processes() -> Vec<(u32, String, Option<PathBuf>)> {
        let mut list = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return list;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let name = text(&entry.szExeFile);
                list.push((entry.th32ProcessID, name, None));
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        for (pid, name, program) in &mut list {
            if super::Emulator::from_process(name).is_some() {
                *program = program_of(*pid);
            }
        }
        list
    }

    /// How a process was started: its command line, with the rights of `program_of`.
    pub fn command_line(pid: u32) -> Option<String> {
        use windows_sys::{
            Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation},
            Win32::Foundation::UNICODE_STRING,
        };
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            // A UNICODE_STRING, its text behind it; at most 64 KiB of text. `u64` for its alignment.
            let mut buffer = vec![0u64; (65536 + 64) / 8];
            let mut size = 0u32;
            let status = NtQueryInformationProcess(process, ProcessCommandLineInformation, buffer.as_mut_ptr().cast(), size_of_val(&buffer[..]) as u32, &mut size);
            CloseHandle(process);
            if status < 0 {
                return None;
            }
            let line = &*buffer.as_ptr().cast::<UNICODE_STRING>();
            if line.Buffer.is_null() {
                return None;
            }
            Some(String::from_utf16_lossy(std::slice::from_raw_parts(line.Buffer, line.Length as usize / 2)))
        }
    }

    /// The adb of 应用宝 where its installation says it is.
    pub fn androws_adb() -> Option<PathBuf> {
        let folder = PathBuf::from(machine_text(r"SOFTWARE\Tencent\Androws", "InstallPath")?);
        let adb = folder.join("Application").join(machine_text(r"SOFTWARE\Tencent\Androws\Androws", "Version")?).join("adb.exe");
        adb.is_file().then_some(adb)
    }

    /// A text of the machine's registry; None when it is missing or empty.
    fn machine_text(key: &str, name: &str) -> Option<String> {
        use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let mut buffer = vec![0u16; 1024];
        let mut size = size_of_val(&buffer[..]) as u32;
        let answer = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut size) };
        (answer == 0).then(|| text(&buffer)).filter(|text| !text.is_empty())
    }

    /// What the game of this window has saved under 设置, as its engine keeps it: bytes in the user's registry, by the name
    /// `common_setting` with a number behind it. `otherwise`: the place to look when the program does not say its own.
    pub fn game_settings(window: u64, otherwise: Option<&str>) -> Option<String> {
        use windows_sys::Win32::{
            Foundation::ERROR_NO_MORE_ITEMS,
            System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY, RegCloseKey, RegEnumValueW, RegOpenKeyExW},
        };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window as usize as HWND, &mut pid) };
        let place = program_of(pid).as_deref().and_then(super::settings_key).or_else(|| otherwise.map(str::to_owned))?;
        let path: Vec<u16> = place.encode_utf16().chain([0]).collect();
        let mut key: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            return None;
        }
        let mut found = None;
        let mut data = vec![0u8; 256 * 1024];
        for index in 0..10_000 {
            let mut name = [0u16; 256];
            let (mut name_length, mut kind, mut size) = (name.len() as u32, 0u32, data.len() as u32);
            let answer = unsafe { RegEnumValueW(key, index, name.as_mut_ptr(), &mut name_length, std::ptr::null(), &mut kind, data.as_mut_ptr(), &mut size) };
            if answer == ERROR_NO_MORE_ITEMS {
                break;
            }
            if answer == 0 && kind == REG_BINARY && text(&name).starts_with("common_setting_h") {
                found = Some(String::from_utf8_lossy(&data[..size as usize]).into_owned());
                break;
            }
        }
        unsafe { RegCloseKey(key) };
        found
    }

    /// Ends every process of this program.
    pub fn kill_program(program: &std::path::Path) {
        let name = program.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for (pid, found, _) in processes() {
            if found.eq_ignore_ascii_case(&name) && program_of(pid).is_some_and(|path| path.as_os_str().eq_ignore_ascii_case(program.as_os_str())) {
                kill(pid);
            }
        }
    }

    /// Asks the window with one of these titles to close, as its close button does; the process that owns it.
    pub fn close_window_of(titles: &[&str]) -> Option<u32> {
        for title in titles {
            let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
            unsafe {
                let window: HWND = FindWindowW(std::ptr::null(), wide.as_ptr());
                if window.is_null() {
                    continue;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(window, &mut pid);
                PostMessageW(window, WM_CLOSE, 0 as WPARAM, 0 as LPARAM);
                return Some(pid);
            }
        }
        None
    }

    /// The visible windows of a Unity game with exactly this title, by handle.
    pub fn game_windows(title: &str) -> Vec<u64> {
        struct Search {
            title: Vec<u16>,
            found: Vec<u64>,
        }
        unsafe extern "system" fn each(window: HWND, search: LPARAM) -> i32 {
            let search = unsafe { &mut *(search as *mut Search) };
            if unsafe { IsWindowVisible(window) } == 0 {
                return 1;
            }
            let mut buffer = [0u16; 512];
            let length = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
            if length > 0 && buffer[..length as usize] == search.title[..] {
                let length = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
                if String::from_utf16_lossy(&buffer[..length.max(0) as usize]) == super::GAME_WINDOW_CLASS {
                    search.found.push(window as usize as u64);
                }
            }
            1
        }
        let mut search = Search { title: title.encode_utf16().collect(), found: Vec::new() };
        unsafe { EnumWindows(Some(each), &raw mut search as LPARAM) };
        search.found
    }

    /// Whether this program runs with administrator rights (an elevated token).
    pub fn elevated() -> bool {
        use windows_sys::Win32::{
            Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
            System::Threading::{GetCurrentProcess, OpenProcessToken},
        };
        unsafe {
            let mut token = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
            let mut size = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, (&raw mut elevation).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut size) != 0;
            CloseHandle(token);
            ok && elevation.TokenIsElevated != 0
        }
    }

    /// Opens a program or a shortcut (`.lnk`) with its arguments as typed, as Explorer does (MAA's GUI too): no command
    /// line of `cmd`, whose quoting and special characters are its own.
    pub fn start(program: &std::path::Path, arguments: &str) -> std::io::Result<()> {
        open(program, arguments, None)
    }

    /// The same with administrator rights: Windows asks the user first, and this returns once they have answered
    /// (`super::DECLINED` when they said no).
    pub fn start_elevated(program: &std::path::Path, arguments: &str) -> std::io::Result<()> {
        open(program, arguments, Some("runas"))
    }

    fn open(program: &std::path::Path, arguments: &str, verb: Option<&str>) -> std::io::Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let file: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
        let words: Vec<u16> = arguments.encode_utf16().chain([0]).collect();
        let verb: Option<Vec<u16>> = verb.map(|verb| verb.encode_utf16().chain([0]).collect());
        let folder: Vec<u16> = program.parent().unwrap_or(program).as_os_str().encode_wide().chain([0]).collect();
        // Above 32: started; else an error number of its own.
        let answer = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ref().map_or(std::ptr::null(), |verb| verb.as_ptr()), file.as_ptr(), words.as_ptr(), folder.as_ptr(), SW_SHOWNORMAL) } as usize;
        if answer > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }

    pub fn kill(pid: u32) -> bool {
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return false;
            }
            let done = TerminateProcess(process, 1) != 0;
            CloseHandle(process);
            done
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::path::PathBuf;

    pub fn command_line(_pid: u32) -> Option<String> {
        None
    }

    pub fn androws_adb() -> Option<PathBuf> {
        None
    }

    pub fn processes() -> Vec<(u32, String, Option<PathBuf>)> {
        Vec::new()
    }

    pub fn close_window_of(_titles: &[&str]) -> Option<u32> {
        None
    }

    pub fn kill(pid: u32) -> bool {
        i32::try_from(pid).is_ok_and(|pid| pid > 1 && unsafe { libc::kill(pid, libc::SIGTERM) } == 0)
    }

    pub fn game_windows(_title: &str) -> Vec<u64> {
        Vec::new()
    }

    pub fn game_settings(_window: u64, _otherwise: Option<&str>) -> Option<String> {
        None
    }

    /// A Mac app opened as from the Finder, with its extra arguments split at spaces.
    pub fn start(program: &std::path::Path, arguments: &str) -> std::io::Result<()> {
        if !cfg!(target_os = "macos") {
            return Err(std::io::Error::other("emulators are started on Windows and macOS only"));
        }
        let mut command = std::process::Command::new("/usr/bin/open");
        command.arg(program);
        if !arguments.is_empty() {
            command.arg("--args").args(arguments.split_whitespace());
        }
        let output = command.output()?;
        if output.status.success() { Ok(()) } else { Err(std::io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned())) }
    }

    pub fn start_elevated(_program: &std::path::Path, _arguments: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("only on Windows"))
    }

    pub fn elevated() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_client_keeps_its_settings() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("Arknights.exe");
        let info = |text: &str| {
            std::fs::create_dir_all(folder.path().join("Arknights_Data")).unwrap();
            std::fs::write(folder.path().join("Arknights_Data/app.info"), text).unwrap();
            settings_key(&program)
        };
        assert_eq!(settings_key(&program), None, "no such file");
        // As they are on a real PC, the CN and the JP client.
        assert_eq!(info("HyperGryph\nArknights").unwrap(), r"Software\HyperGryph\Arknights");
        assert_eq!(info("Yostar\nArknights_JP").unwrap(), r"Software\Yostar\Arknights_JP");
        assert_eq!(info("\u{feff}Maker Ltd.\r\nアークナイツ\r\n").unwrap(), r"Software\Maker Ltd.\アークナイツ");
        assert_eq!(info("Maker"), None);
    }

    #[test]
    fn emulators_by_process_and_config() {
        assert_eq!(Emulator::from_process("MuMuNxDevice.exe"), Some(Emulator::MuMu));
        assert_eq!(Emulator::from_process("hd-player.EXE"), Some(Emulator::BlueStacks));
        assert_eq!(Emulator::from_process("dnplayer"), Some(Emulator::LDPlayer));
        assert_eq!(Emulator::from_process("explorer.exe"), None);
        assert_eq!(Emulator::from_config("XYAZ"), Some(Emulator::MEmu));
        assert_eq!(Emulator::from_config("General"), None);
        assert_eq!((Emulator::from_process("nemux-shell-winui.exe"), Emulator::from_config("Androws")), (Some(Emulator::MuMuArm), Some(Emulator::Androws)));
    }

    #[test]
    fn mumu_on_arm_says_its_address_itself() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("nx_main/nemux-shell-winui.exe");
        let misc = folder.path().join("vms/vm2.madoa/misc");
        std::fs::create_dir_all(&misc).unwrap();
        let address = |state: Value, line: &str| {
            std::fs::write(misc.join("state.json"), state.to_string()).unwrap();
            mumu_arm_index(line).and_then(|index| mumu_arm_address(&program, index))
        };
        let good = json!({"AdbHost": "172.28.1.5", "AdbPort": 5555, "Other": true});
        assert_eq!(address(good.clone(), "\"C:\\MuMu\\nemux-shell-winui.exe\" --VmIndex 2").as_deref(), Some("172.28.1.5:5555"));
        assert_eq!(address(good.clone(), "nemux-shell-winui.exe \"--start --VmIndex 2\"").as_deref(), Some("172.28.1.5:5555"), "all of it in quotes");
        assert_eq!(address(good.clone(), "nemux-shell-winui.exe --VmIndex 1"), None, "another instance's file is not read");
        assert_eq!(address(good, "nemux-shell-winui.exe"), None);
        assert_eq!(address(json!({"AdbHost": "::1", "AdbPort": 5555}), "x --VmIndex 2").as_deref(), Some("[::1]:5555"));
        for bad in [json!({"AdbHost": "0.0.0.0", "AdbPort": 5555}), json!({"AdbHost": "172.28.1.5", "AdbPort": 0}), json!({"AdbHost": "172.28.1.5", "AdbPort": 70000}), json!({"AdbHost": "", "AdbPort": 5555}), json!([])] {
            assert_eq!(address(bad.clone(), "x --VmIndex 2"), None, "{bad}");
        }
    }

    #[test]
    fn the_address_of_now() {
        let now = |chosen: Option<u32>, running: &[(u32, &str)]| address_now("172.28.1.5:5555", chosen, &running.iter().map(|(index, address)| (Some(*index), (*address).to_owned())).collect::<Vec<_>>());
        let is = |address: &str| Ok(address.to_owned());
        // Typed by hand: as MAA's GUI.
        assert_eq!(now(None, &[(0, "172.28.9.7:5555")]), is("172.28.9.7:5555"), "a new one since the last start");
        assert_eq!(now(None, &[(0, "172.28.9.7:5555"), (1, "172.28.1.5:5555")]), is("172.28.1.5:5555"));
        assert_eq!(now(None, &[]), is("172.28.1.5:5555"));
        // Picked from the list: that instance and no other, whichever run.
        assert_eq!(now(Some(1), &[(0, "172.28.1.5:5555"), (1, "172.28.9.7:5555")]), is("172.28.9.7:5555"), "the two have changed places");
        assert_eq!(now(Some(1), &[(0, "172.28.9.7:5555")]), is("172.28.1.5:5555"), "not another user's");
        assert!(now(Some(1), &[(0, "172.28.1.5:5555")]).unwrap_err().contains("instance 1 of MuMu is not running"));
        assert_eq!(now(Some(1), &[]), is("172.28.1.5:5555"));
    }

    #[test]
    fn the_chosen_instance_counts_for_its_address_only() {
        let config = |name: &str, address: &str, chosen: Value| json!({"connection": {"preset": "ADB", "config": name, "address": address}, "emulator": {"mumu_arm": chosen}});
        let two = json!({"index": 2, "address": "172.28.1.5:5555"});
        assert_eq!(chosen_instance(&config("MuMuArm", " 172.28.1.5:5555 ", two.clone())), Some(2));
        assert_eq!(chosen_instance(&config("MuMuArm", "172.28.1.6:5555", two.clone())), None, "another address was typed since");
        assert_eq!(chosen_instance(&config("MuMuArm", "172.28.1.5:5555", Value::Null)), None);
        assert!(moves(&config("MuMuArm", "172.28.1.5:5555", two.clone())) && !moves(&config("General", "127.0.0.1:5555", two)));
    }

    #[test]
    fn instance_numbers_as_maa_works_them_out() {
        assert_eq!(Emulator::MuMu.index("127.0.0.1:16384"), Some(0));
        assert_eq!(Emulator::MuMu.index("127.0.0.1:16416"), Some(1));
        assert_eq!(Emulator::MuMu.index("127.0.0.1:16448"), Some(2));
        assert_eq!(Emulator::MuMu.index("127.0.0.1:7555"), Some(0));
        assert_eq!(Emulator::MuMu.index("127.0.0.1:5557"), Some(1));
        assert_eq!(Emulator::LDPlayer.index("emulator-5556"), Some(1));
        assert_eq!(Emulator::LDPlayer.index("127.0.0.1:5559"), Some(2));
        assert_eq!(Emulator::Nox.index("127.0.0.1:62001"), Some(0));
        assert_eq!(Emulator::Nox.index("127.0.0.1:62025"), Some(1));
        assert_eq!(Emulator::MEmu.index("127.0.0.1:21513"), Some(1));
        assert_eq!(Emulator::BlueStacks.index("127.0.0.1:5555"), None);
        assert_eq!(Emulator::MuMu.index("somewhere"), None);
    }

    #[test]
    fn places_from_the_program() {
        let program = Path::new("/C/Program Files/Netease/MuMu/nx_device/12.0/shell/MuMuNxDevice.exe");
        assert_eq!(mumu_install(program), Some(PathBuf::from("/C/Program Files/Netease/MuMu")));
        assert_eq!(mumu_install(Path::new("/D/MuMu/shell/MuMuPlayer.exe")), Some(PathBuf::from("/D/MuMu")));
        let (places, arguments) = Emulator::MuMu.stop_command(program, 2).unwrap();
        assert_eq!(places[0], PathBuf::from("/C/Program Files/Netease/MuMu/nx_main/MuMuManager.exe"));
        assert_eq!(arguments, ["control", "-v", "2", "shutdown"]);
        assert_eq!(Emulator::Nox.stop_command(Path::new("/N/bin/Nox.exe"), 1).unwrap().1, ["quit", "-index:1"]);
        assert_eq!(Emulator::BlueStacks.stop_command(Path::new("/B/HD-Player.exe"), 0), None);
        assert_eq!(lexical(Path::new("/a/b/c/../../../x/adb.exe")), PathBuf::from("/x/adb.exe"));
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("nx_main")).unwrap();
        std::fs::write(folder.path().join("nx_main/adb.exe"), "").unwrap();
        let program = folder.path().join("nx_device/12.0/shell/MuMuNxDevice.exe");
        assert_eq!(Emulator::MuMu.adb_beside(&program), Some(folder.path().join("nx_main/adb.exe")));
    }

    #[test]
    fn what_the_programs_say() {
        assert_eq!(adb_devices("* daemon started successfully\nList of devices attached\n127.0.0.1:16384\tdevice\nemulator-5554\toffline\n\n"), ["127.0.0.1:16384"]);
        let netstat = "\nActive Connections\n\n  Proto  Local Address          Foreign Address        State           PID\n  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1072\n  TCP    127.0.0.1:16384        0.0.0.0:0              LISTENING       9120\n  TCP    127.0.0.1:16384        127.0.0.1:50212        ESTABLISHED     9120\n";
        assert_eq!(listening_pid(netstat, 16384), Some(9120));
        assert_eq!(listening_pid(netstat, 5555), None);
        assert_eq!((local_port("127.0.0.1:16384"), local_port("emulator-5554")), (Some(16384), Some(5555)));
        assert_eq!((local_port("192.168.1.20:5555"), local_port("NX809J0123")), (None, None), "a device elsewhere, a phone on USB");
        assert_eq!(ldplayer_pid("0,LDPlayer,0,0,0,-1,-1\n1,LDPlayer-1,1312,2080,1,6788,7012,960,540,240\n", 1), Some(6788));
        let conf = "bst.installed_images=\"Rvc64,Pie64\"\nbst.instance.Rvc64.status.adb_port=\"5625\"\nbst.instance.Pie64.status.adb_port=\"5635\"\n";
        assert_eq!(bluestacks_address(conf, None), Some("127.0.0.1:5625".into()));
        assert_eq!(bluestacks_address(conf, Some("bst.instance.Pie64.status.adb_port")), Some("127.0.0.1:5635".into()));
    }

    #[test]
    fn the_emulator_of_the_settings() {
        assert_eq!(emulator_of(&json!({"connection": {"config": "General"}, "emulator": {"program": "D:\\LDPlayer9\\dnplayer.exe"}})), Some(Emulator::LDPlayer));
        assert_eq!(emulator_of(&json!({"connection": {"config": "Nox"}, "emulator": {"program": ""}})), Some(Emulator::Nox));
        assert_eq!(emulator_of(&json!({"connection": {"config": "General"}, "emulator": {"program": "C:\\x\\game.lnk"}})), None);
    }

    #[tokio::test]
    async fn only_the_instances_that_run_are_offered() {
        let running = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let of = |listener: &std::net::TcpListener| listener.local_addr().unwrap().port();
        let (first, second) = (format!("127.0.0.1:{}", of(&running)), format!("127.0.0.1:{}", of(&gone)));
        let serial = format!("emulator-{}", of(&running) - 1);
        drop(gone);
        assert_eq!(answering(&[&second, &first, &serial, "192.0.2.10:5555"]).await, [first, serial]);
    }

    #[test]
    fn the_processes_of_a_mac_app() {
        let ps =
            "    1 /sbin/launchd\n  612 /Applications/BlueStacks.app/Contents/MacOS/BlueStacks --instance 1\n  640 /Applications/BlueStacks.app/Contents/Frameworks/x y\n  700 /Applications/BlueStacks.app.old/Contents/MacOS/BlueStacks\n  701 /usr/bin/grep /Applications/BlueStacks.app/Contents/\n";
        assert_eq!(app_processes(ps, "/Applications/BlueStacks.app/"), [612, 640]);
        assert!(app_processes(ps, "/Applications/MuMu.app").is_empty());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn only_an_emulator_of_this_machine_is_closed() {
        let config = |name: &str, address: &str, program: &str, bridge: bool| json!({"connection": {"config": name, "address": address}, "emulator": {"program": program, "mumu_bridge": bridge}});
        assert!(is_here(&config("MuMuEmulator12", "127.0.0.1:16384", "", false)), "known without a program");
        assert!(is_here(&config("", "emulator-5554", "D:\\x\\any.lnk", false)), "known by its program");
        assert!(!is_here(&config("", "127.0.0.1:5555", "", false)), "nothing says that it is an emulator");
        assert!(!is_here(&config("MuMuEmulator12", "192.168.1.20:5555", "D:\\MuMu\\MuMuNxMain.exe", false)), "adb over the network");
        assert!(is_here(&config("MuMuEmulator12", "192.168.1.20:5555", "", true)), "MuMu's bridge mode");
        assert!(!is_here(&config("LDPlayer", "192.168.1.20:5555", "", true)));
        assert!(is_here(&config("MuMuArm", "172.28.1.5:5555", "", false)), "MuMu on ARM has a network of its own");
    }

    #[test]
    fn one_instance_is_offered_once_and_started_by_its_number() {
        let ready = |list: &[&str]| list.iter().map(|address| (*address).to_owned()).collect::<Vec<_>>();
        assert_eq!(Emulator::MuMu.own_kind(ready(&["127.0.0.1:16384", "emulator-5554"])), ["127.0.0.1:16384"]);
        assert_eq!(Emulator::MuMu.own_kind(ready(&["emulator-5554"])), ["emulator-5554"]);
        assert_eq!(Emulator::LDPlayer.own_kind(ready(&["127.0.0.1:5555", "emulator-5554"])), ["emulator-5554"]);
        assert_eq!(Emulator::Androws.own_kind(ready(&["127.0.0.1:5555", "emulator-5554"])), ["127.0.0.1:5555"]);
        // 应用宝 is looked for whenever it is installed: what the adb server knows of the others is not offered as its.
        assert_eq!(Emulator::Androws.not_of_others(ready(&["127.0.0.1:16384", "emulator-5554", "127.0.0.1:5555"]), &[16384]), ["127.0.0.1:5555"]);
        assert!(Emulator::Androws.not_of_others(ready(&["127.0.0.1:16384", "127.0.0.1:5555"]), &[16384, 5555]).is_empty(), "BlueStacks has it");
        assert_eq!(Emulator::Nox.not_of_others(ready(&["127.0.0.1:62001"]), &[62001]), ["127.0.0.1:62001"]);
        // MuMu's first instance listens on 5555 as well (`emulator-5554`): that is not 应用宝 answering.
        let mut taken = Vec::new();
        assert_eq!(Emulator::MuMu.claim(ready(&["127.0.0.1:16384", "emulator-5554"]), &mut taken), ["127.0.0.1:16384"]);
        assert_eq!(taken, [16384, 5555]);
        assert!(Emulator::Androws.not_of_others(ready(&["127.0.0.1:5555"]), &taken).is_empty());
        let mut config = json!({"connection": {"address": "127.0.0.1:16416"}, "emulator": {"program": "C:\\MuMu\\nx_main\\MuMuNxMain.exe", "args": "", "mumu_bridge": false, "mumu_index": 4}});
        assert_eq!(start_arguments(&config), "-v 1");
        config["emulator"]["mumu_bridge"] = json!(true);
        assert_eq!(start_arguments(&config), "-v 4");
        config["emulator"]["args"] = json!(" -v 7 ");
        assert_eq!(start_arguments(&config), "-v 7", "typed ones are kept");
        config["emulator"] = json!({"program": "C:\\Desktop\\MuMu.lnk", "args": ""});
        assert_eq!(start_arguments(&config), "", "a shortcut has its own");
        config["emulator"]["program"] = json!("D:\\LDPlayer9\\dnplayer.exe");
        assert_eq!(start_arguments(&config), "");
    }

    #[test]
    fn the_game_window_and_its_methods() {
        assert_eq!(game_window_title("YoStarJP"), "アークナイツ");
        assert_eq!(game_window_title("Bilibili"), "明日方舟");
        assert_eq!(window_methods(&json!({})), (2, 1024, 2), "the modes that work");
        assert_eq!(window_methods(&json!({"window": {"screencap": 2, "mouse": 256, "keyboard": 4}})), (16, 256, 4), "PrintWindow with the window's position");
        assert_eq!(window_methods(&json!({"window": {"screencap": 32, "mouse": 64, "keyboard": 9}})), (32, 64, 2), "an unknown method: the default");
        if !cfg!(windows) {
            assert_eq!(game_window(&json!({})), Err("the game's Windows client works only on Windows".to_owned()));
            assert_eq!(window_test(&json!({}))["ok"], false);
        }
    }

    #[test]
    fn the_emulators_enhancements_are_its_own() {
        let mut config = json!({"connection": {"preset": "ADB", "config": "MuMuEmulator12"}, "emulator": {"mumu_extras": true, "mumu_touch": true}});
        let said = json!({"what": "FastestWayToScreencap", "details": {"method": "FramePool", "cost": 9}});
        assert_eq!(check_enhancements(&config, &said).map(|(_, text, stops)| (text, stops)), Some(("MuMu's screenshot enhancement is not in effect", false)));
        assert_eq!(touch_mode(&config), Some("MumuExtras"));
        config["connection"]["preset"] = json!("PC");
        assert!(check_enhancements(&config, &said).is_none(), "still set for the emulator used before");
        assert_eq!(touch_mode(&config), None);
        let phone = json!({"connection": {"preset": "ADB", "config": "ARPS"}});
        assert!(check_enhancements(&phone, &said).unwrap().2, "a phone's run ends");
    }

    #[test]
    fn the_client_is_opened_only_when_asked_to() {
        let config = |start: bool, program: &str| json!({"window": {"start": start, "program": program}});
        assert_eq!(client_program(&config(true, " C:\\game.lnk ")), Some("C:\\game.lnk"));
        assert_eq!(client_program(&config(false, "C:\\game.lnk")), None);
        assert_eq!(client_program(&config(true, " ")), None);
        assert_eq!(client_program(&json!({})), None);
    }

    #[test]
    fn the_screenshot_extras() {
        let mut config = json!({"client_type": "Bilibili", "connection": {"config": "MuMuEmulator12", "address": "127.0.0.1:16416"}, "emulator": {"mumu_extras": true, "mumu_path": "C:\\MuMu", "mumu_bridge": false, "mumu_index": 3, "ld_extras": false, "ld_path": "", "ld_index": null}});
        let mumu = extras(&config, None).unwrap();
        assert_eq!((mumu.name.as_str(), Value::Object(mumu.settings)), ("MuMuEmulator12", json!({"path": "C:\\MuMu", "touch": false, "client_type": "Bilibili"})));
        config["emulator"]["mumu_bridge"] = json!(true);
        assert_eq!(extras(&config, None).unwrap().settings["index"], 3);
        config["emulator"]["mumu_extras"] = json!(false);
        assert!(extras(&config, None).is_none(), "off");
        config["connection"] = json!({"config": "LDPlayer", "address": "emulator-5556"});
        config["emulator"]["ld_extras"] = json!(true);
        config["emulator"]["ld_path"] = json!("D:\\LDPlayer9");
        let ld = extras(&config, Some(6788)).unwrap();
        assert_eq!((ld.name.as_str(), Value::Object(ld.settings)), ("LDPlayer", json!({"path": "D:\\LDPlayer9", "index": 1, "pid": 6788})));
        assert_eq!(ldplayer_console(&config), Some((PathBuf::from("D:\\LDPlayer9").join("ldconsole.exe"), 1)));
    }
}
