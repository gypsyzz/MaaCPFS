//! The app (SPEC 6): a window on the server's page and a tray icon. It uses the server that answers on this machine's
//! port (a systemd user unit, say) or runs one itself, in this process. Started with arguments it is the command line
//! (`serve`, `config`, the `worker` the server starts, …), so that one program does both.
//!
//! Closing the window leaves the app in the tray and the server running; Quit in the tray ends both (a server run by
//! a service keeps running).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod mac;
mod notify;
mod texts;
mod tray;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::Value;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent, webview::DownloadEvent};

/// The argument of a start with the system: the app starts in the tray.
pub const HIDDEN: &str = "--hidden";
/// Set for the program started after the app's own update: the process id of the old one, to wait for.
const AFTER_UPDATE: &str = "MAACPFS_AFTER_UPDATE";
/// The same for the program started with administrator rights, which gets no environment of ours: `--after=<process id>`,
/// and the data folder, `--data=<folder>`, as the administrator may be another account with folders of its own.
const AFTER: &str = "--after=";
const DATA: &str = "--data=";

/// How the app was started: what its own arguments say.
#[derive(Debug, Default, PartialEq)]
struct Start {
    hidden: bool,
    after: Option<u32>,
    data: Option<PathBuf>,
}

/// The app's arguments; none when there is any other one: then this is the command line.
fn start_of(arguments: &[std::ffi::OsString]) -> Option<Start> {
    let mut start = Start::default();
    for argument in arguments {
        let argument = argument.to_str()?;
        if argument == HIDDEN {
            start.hidden = true;
        } else if let Some(pid) = argument.strip_prefix(AFTER) {
            start.after = Some(pid.parse().ok()?);
        } else {
            start.data = Some(PathBuf::from(argument.strip_prefix(DATA).filter(|folder| !folder.is_empty())?));
        }
    }
    Some(start)
}

/// The arguments for the program started with administrator rights in place of this one.
#[cfg(any(windows, test))]
fn elevated_arguments(pid: u32, data: &Path, hidden: bool) -> String {
    format!("{AFTER}{pid} \"{DATA}{}\"{}", data.display(), if hidden { format!(" {HIDDEN}") } else { String::new() })
}

fn main() -> ExitCode {
    maacpfs::platform::keep_image_to_ourselves();
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let Some(start) = start_of(&arguments) else {
        maacpfs::platform::attach_parent_console();
        return match maacpfs::cli::main() {
            Ok(code) => code,
            Err(error) => {
                eprintln!("Error: {error:#}");
                ExitCode::FAILURE
            }
        };
    };
    utf8_text();
    if let Some(pid) = start.after {
        maacpfs::platform::wait_for_exit(pid, Duration::from_secs(30));
    }
    wait_for_old();
    run(start);
    ExitCode::SUCCESS
}

/// GTK converts the text typed or pasted into the window by the locale's character set. Started without one (from a
/// bare shell or a service, no LANG), every Chinese character arrived as `\uXXXX`, GLib's fallback (seen 2026-12-22).
/// A UTF-8 character set then, whatever the language.
fn utf8_text() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    if locale.is_some_and(|value| value.to_lowercase().replace('-', "").contains("utf8")) {
        return;
    }
    // SAFETY: at the start, before any thread. LC_ALL would override LC_CTYPE.
    unsafe {
        std::env::remove_var("LC_ALL");
        std::env::set_var("LC_CTYPE", "C.UTF-8");
    }
}

/// After the app's own update the old program may still be ending: one app at a time.
fn wait_for_old() {
    let Some(pid) = std::env::var(AFTER_UPDATE).ok().and_then(|pid| pid.parse::<u32>().ok()) else { return };
    // SAFETY: only for this process, before any thread of the app.
    unsafe { std::env::remove_var(AFTER_UPDATE) };
    maacpfs::platform::wait_for_exit(pid, Duration::from_secs(30));
}

/// The server the app shows.
pub struct Server {
    pub data: PathBuf,
    /// Its address as the window opens it, `http://127.0.0.1:<port>`.
    pub base: Mutex<String>,
    /// Run in this process (else by a service): ended with the app.
    pub own: bool,
    pub quitting: AtomicBool,
}

impl Server {
    pub fn base(&self) -> String {
        self.base.lock().expect("base lock").clone()
    }

    pub fn token(&self) -> String {
        std::fs::read_to_string(self.data.join(maacpfs::server::local::TOKEN_FILE)).unwrap_or_default().trim().to_owned()
    }
}

/// The address of the server of this data folder, from `server.json`: loopback when it listens on every address.
fn base_of(data: &Path) -> String {
    let settings = maacpfs::server::app::ServerSettings::load(&data.join("server.json"));
    let host = match settings.host.parse::<std::net::IpAddr>() {
        Ok(address) if address.is_unspecified() || address.is_loopback() => "127.0.0.1".to_owned(),
        Ok(std::net::IpAddr::V6(address)) => format!("[{address}]"),
        _ if settings.host == "localhost" => "127.0.0.1".to_owned(),
        _ => settings.host.clone(),
    };
    format!("http://{host}:{}", settings.port)
}

pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into()
}

/// A MaaCPFS server answers there.
fn answers(base: &str) -> bool {
    agent(Duration::from_secs(2)).get(format!("{base}/api/session")).call().ok().filter(|answer| answer.status() == 200).and_then(|mut answer| answer.body_mut().read_to_string().ok()).and_then(|text| serde_json::from_str::<Value>(&text).ok()).is_some_and(|session| session.get("password").is_some())
}

fn wait_until_answers(base: &str, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if answers(base) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Runs the server in this process, again after a restart for changed settings. Ends the app when it stops; starts
/// the new program when the program's own update replaced this one.
fn serve_here(app: AppHandle, data: PathBuf) {
    std::thread::spawn(move || {
        let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
        // For the name of the first user, when no language is chosen.
        maacpfs::server::app::SYSTEM_ENGLISH.store(texts::system_english(), Ordering::Relaxed);
        loop {
            let ended = tokio::runtime::Runtime::new().map_err(anyhow::Error::from).and_then(|runtime| runtime.block_on(maacpfs::server::serve(&data, None, None, None)));
            match ended {
                Ok(true) if maacpfs::server::selfupdate::progress(&data)["step"] == "restart" && maacpfs::server::selfupdate::progress(&data)["status"] == "running" => {
                    let hidden = app.get_webview_window("main").is_none_or(|window| !window.is_visible().unwrap_or(false));
                    if let Some(setup) = maacpfs::server::selfupdate::installer_waiting(&data) {
                        // Windows, installed: the installer ends what is left of this app, replaces it and starts it.
                        if let Err(error) = maacpfs::server::selfupdate::run_installer(&setup, hidden) {
                            eprintln!("cannot start the installer: {error}");
                        }
                    } else if let Some(bundle) = program.as_deref().filter(|_| cfg!(target_os = "macos")).and_then(maacpfs::server::selfupdate::bundle_of) {
                        // Opened as from the Finder, so that macOS sees the app and its permissions, not a child of the old one.
                        let mut command = std::process::Command::new("/usr/bin/open");
                        command.arg("-n").arg(bundle).arg("--args").arg(format!("{AFTER}{}", std::process::id()));
                        if hidden {
                            command.arg(HIDDEN);
                        }
                        if let Err(error) = command.status() {
                            eprintln!("cannot start the new program: {error}");
                        }
                    } else if let Some(program) = &program {
                        let mut command = std::process::Command::new(program);
                        maacpfs::platform::leave_appimage(&mut command);
                        command.env(AFTER_UPDATE, std::process::id().to_string());
                        if hidden {
                            command.arg(HIDDEN);
                        }
                        if let Err(error) = command.spawn() {
                            eprintln!("cannot start the new program: {error}");
                        }
                    }
                    app.exit(0);
                    return;
                }
                Ok(true) => {
                    // New settings: the same server again, perhaps on another port.
                    let base = base_of(&data);
                    let server = app.state::<Server>();
                    let moved = *server.base.lock().expect("base lock") != base;
                    *server.base.lock().expect("base lock") = base.clone();
                    if moved {
                        // The window follows once the server (started by the next turn of this loop) answers there.
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if wait_until_answers(&base, Duration::from_secs(20)) {
                                navigate(&app, &base);
                            }
                        });
                    }
                }
                Ok(false) => {
                    app.exit(0);
                    return;
                }
                Err(error) => {
                    let base = app.state::<Server>().base();
                    eprintln!("the server stopped: {error:#}");
                    show_error(&app, &format!("{base}: {error:#}"));
                    return;
                }
            }
        }
    });
}

fn navigate(app: &AppHandle, base: &str) {
    if let (Some(window), Ok(url)) = (app.get_webview_window("main"), format!("{base}/").parse()) {
        let _ = window.navigate(url);
    }
}

fn show_error(app: &AppHandle, error: &str) {
    let encoded: String = error.bytes().map(|byte| if byte.is_ascii_alphanumeric() { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect();
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(window) = app.get_webview_window("main") {
            // The app's own files: tauri://localhost, on Windows http://tauri.localhost.
            let origin = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };
            if let Ok(url) = format!("{origin}/index.html?error={encoded}").parse() {
                let _ = window.navigate(url);
            }
            let _ = window.show();
        }
    });
}

/// An address of the server or of the app's own files: the window may go there. Anything else (a link to GitHub, say)
/// opens in the system's browser.
fn inside(url: &tauri::Url, server: &str) -> bool {
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    let own = matches!(url.scheme(), "tauri") || url.host_str() == Some("tauri.localhost");
    let served = url.origin().ascii_serialization() == server;
    own || served || (matches!(url.scheme(), "http") && loopback)
}

fn in_browser(app: &AppHandle, url: &tauri::Url) {
    use tauri_plugin_opener::OpenerExt as _;
    if matches!(url.scheme(), "http" | "https") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

/// Whether the title bar says that MaaCPFS runs as administrator: when the server, which is what reaches the game's window, is
/// this program. A server of another program has rights of its own, and there the page says it.
pub fn admin_in_title(app: &AppHandle) -> bool {
    app.state::<Server>().own && maacpfs::server::emulator::elevated()
}

/// The main window's title; with administrator rights as the title of MAA's GUI has it, `MAA (管理员)`.
pub fn title(admin: bool) -> String {
    if admin { format!("MaaCPFS ({})", texts::get("admin")) } else { "MaaCPFS".to_owned() }
}

/// A window on the server: new windows (`target=_blank`) and addresses elsewhere go to the system's browser.
pub fn on_server<'a>(app: &'a AppHandle, label: &str, url: WebviewUrl) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let (for_windows, for_navigation) = (app.clone(), app.clone());
    WebviewWindowBuilder::new(app, label, url)
        // 从剪贴板读取 on the page; the window opens nothing but our own pages (`inside`).
        .enable_clipboard_access()
        // The page leaves out the icon and the name that the title bar shows, and the administrator's mark when the title
        // has it (web/src/lib/appwindow.ts).
        .initialization_script(if admin_in_title(app) { "window.MAACPFS_APP = true; window.MAACPFS_ADMIN = true;" } else { "window.MAACPFS_APP = true;" })
        .on_new_window(move |url, _features| {
            in_browser(&for_windows, &url);
            tauri::webview::NewWindowResponse::Deny
        })
        .on_navigation(move |url| {
            let server = for_navigation.state::<Server>().base();
            if inside(url, &server) {
                return true;
            }
            in_browser(&for_navigation, url);
            false
        })
        .on_download({
            // The place of each file under way: macOS does not name it again at the end.
            let places = Mutex::new(HashMap::new());
            move |window, event| {
                let mut places = places.lock().expect("downloads lock");
                match event {
                    DownloadEvent::Requested { url, destination } => {
                        let paths = window.app_handle().path();
                        let Ok(folder) = paths.download_dir().or_else(|_| paths.home_dir()) else { return true };
                        let _ = std::fs::create_dir_all(&folder);
                        let name = destination.file_name().map_or_else(|| "MaaCPFS".into(), |name| name.to_string_lossy().into_owned());
                        *destination = free_place(&folder, &name);
                        places.insert(url.to_string(), destination.clone());
                    }
                    DownloadEvent::Finished { url, success, .. } => {
                        // The file manager shows where it went; it may take its time to open.
                        if let Some(file) = places.remove(url.as_str()).filter(|_| success) {
                            std::thread::spawn(move || tauri_plugin_opener::reveal_item_in_dir(file));
                        }
                    }
                    _ => {}
                }
                true
            }
        })
}

/// A path in the folder that no file has yet: `name.json`, `name (1).json` and so on.
fn free_place(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or((name, String::new()), |(stem, extension)| (stem, format!(".{extension}")));
    (0..).map(|count| folder.join(if count == 0 { name.to_owned() } else { format!("{stem} ({count}){extension}") })).find(|place| !place.exists()).expect("numbers do not end")
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The local settings in a window of their own (SPEC 6), the token in the address's fragment, which no request sends.
pub fn open_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("local") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let server = app.state::<Server>();
    let Ok(url) = format!("{}/local/#token={}", server.base(), server.token()).parse() else { return };
    let _ = on_server(app, "local", WebviewUrl::External(url)).title(texts::get("settings_title")).inner_size(820.0, 760.0).min_inner_size(420.0, 480.0).build();
}

/// Quit: a server of this app ends gracefully first (its runs stop), and its end ends the app.
pub fn quit(app: &AppHandle) {
    let server = app.state::<Server>();
    if !server.own || server.quitting.swap(true, Ordering::SeqCst) {
        app.exit(0);
        return;
    }
    let (base, token, app) = (server.base(), server.token(), app.clone());
    std::thread::spawn(move || {
        let asked = agent(Duration::from_secs(5)).post(format!("{base}/local/api/quit")).header("Authorization", format!("Bearer {token}")).header("X-MAA-WebUI", "1").send_empty();
        // The server's end ends the app; this only when it does not answer.
        std::thread::sleep(if asked.is_ok() { Duration::from_secs(30) } else { Duration::ZERO });
        app.exit(0);
    });
}

/// 以管理员身份重启 on the page: this program again with administrator rights, its window as this one's.
#[cfg(windows)]
fn offer_elevation(app: &AppHandle, data: &Path) {
    let (app, data) = (app.clone(), data.to_owned());
    maacpfs::server::app::set_elevate(std::sync::Arc::new(move || {
        let hidden = app.get_webview_window("main").is_none_or(|window| !window.is_visible().unwrap_or(false));
        maacpfs::server::emulator::start_elevated(&std::env::current_exe()?, &elevated_arguments(std::process::id(), &data, hidden))
    }));
}

fn run(start: Start) {
    let hidden = start.hidden;
    let data = start.data.unwrap_or_else(maacpfs::server::default_data);
    texts::choose(maacpfs::server::page::machine_ui(&data).0);
    let base = base_of(&data);
    let own = !answers(&base);
    let builder = tauri::Builder::default();
    #[cfg(not(windows))]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    let built = builder
        .plugin(tauri_plugin_single_instance::init(|app, _arguments, _folder| show(app)))
        .plugin(tauri_plugin_autostart::Builder::new().app_name("MaaCPFS").args([HIDDEN]).build())
        .plugin(tauri_plugin_opener::init())
        .manage(Server { data: data.clone(), base: Mutex::new(base.clone()), own, quitting: AtomicBool::new(false) })
        .on_window_event(|window, event| {
            // The main window hides: the app stays in the tray, the server keeps running.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            on_server(&handle, "main", WebviewUrl::App("index.html".into())).title(title(admin_in_title(&handle))).inner_size(1280.0, 860.0).min_inner_size(400.0, 480.0).visible(!hidden).build()?;
            tray::build(&handle)?;
            #[cfg(target_os = "macos")]
            mac::set_up(&handle)?;
            if own {
                #[cfg(windows)]
                offer_elevation(&handle, &data);
                serve_here(handle.clone(), data.clone());
            }
            let base = base.clone();
            std::thread::spawn(move || {
                if wait_until_answers(&base, Duration::from_secs(30)) {
                    navigate(&handle, &base);
                } else if !own {
                    show_error(&handle, &format!("{base} does not answer"));
                }
                tray::watch(handle);
            });
            Ok(())
        })
        .build(tauri::generate_context!());
    match built {
        Ok(app) => app.run(|_app, event| match event {
            // Only Quit ends the app, not the last window closing.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // A click on the Dock icon, or the app opened again.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show(_app),
            _ => {}
        }),
        Err(error) => eprintln!("the app cannot start: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(arguments: &[&str]) -> Option<Start> {
        start_of(&arguments.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn a_download_never_replaces_a_file() {
        let folder = std::env::temp_dir().join(format!("maacpfs-downloads-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for expected in ["a.b.json", "a.b (1).json", "a.b (2).json"] {
            let place = free_place(&folder, "a.b.json");
            assert_eq!(place, folder.join(expected));
            std::fs::write(place, "").unwrap();
        }
        std::fs::write(folder.join(".hidden"), "").unwrap();
        assert_eq!(free_place(&folder, ".hidden"), folder.join(".hidden (1)"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_app_or_the_command_line() {
        assert_eq!(start(&[]), Some(Start::default()));
        assert_eq!(start(&["--hidden"]), Some(Start { hidden: true, ..Start::default() }));
        assert_eq!(start(&["--after=4711", "--data=C:\\My Games\\MaaCPFS\\data"]), Some(Start { hidden: false, after: Some(4711), data: Some("C:\\My Games\\MaaCPFS\\data".into()) }));
        for line in [&["serve"][..], &["--version"], &["--hidden", "serve"], &["--after=x"], &["--data="], &["serve", "--data", "x"]] {
            assert_eq!(start(line), None, "{line:?}: the command line's");
        }
    }

    #[test]
    fn the_title_says_administrator() {
        texts::choose(Some("zh"));
        assert_eq!(title(false), "MaaCPFS");
        assert_eq!(title(true), "MaaCPFS (管理员)");
    }

    #[test]
    fn the_arguments_for_the_program_as_administrator() {
        assert_eq!(elevated_arguments(7, Path::new("/a b/data"), true), "--after=7 \"--data=/a b/data\" --hidden");
        assert_eq!(elevated_arguments(7, Path::new("/a/data"), false), "--after=7 \"--data=/a/data\"");
    }
}
