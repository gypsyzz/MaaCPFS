//! The tray icon (SPEC 6): open, open in the browser, the local settings, the state of each profile, switch off all
//! timers, start with the system, quit. The profiles' states come from the server every few seconds; the menu is
//! made again when they change.

use std::time::Duration;

use serde_json::{Value, json};
use tauri::{
    AppHandle, Manager,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

use crate::{Server, agent, texts::get};

const ID: &str = "maacpfs";
const EVERY: Duration = Duration::from_secs(5);

/// One profile as the tray shows it.
#[derive(Clone, PartialEq)]
struct Line {
    text: String,
}

/// The profiles' lines, or None when the server does not answer.
fn profiles(base: &str) -> Option<(Vec<Line>, bool)> {
    let mut answer = agent(Duration::from_secs(3)).get(format!("{base}/api/instances")).call().ok().filter(|answer| answer.status() == 200)?;
    let list: Value = serde_json::from_str(&answer.body_mut().read_to_string().ok()?).ok()?;
    let mut running = false;
    let lines = list
        .as_array()?
        .iter()
        .map(|profile| {
            let name = profile["name"].as_str().unwrap_or_default();
            let state = profile["state"].as_str().unwrap_or("idle");
            let text = if state != "idle" {
                running = true;
                let label = profile["label"].as_str().filter(|label| !label.is_empty()).unwrap_or(get("running"));
                format!("{name} · {label}")
            } else if profile["enabled"] == false {
                format!("{name} · {}", get("timers_are_off"))
            } else if let Some(at) = profile["next_timer"].as_str().and_then(|at| at.parse::<jiff::Timestamp>().ok()) {
                let local = at.to_zoned_datetime(jiff::tz::TimeZone::system());
                let today = jiff::ZonedDateTime::now().date() == local.date();
                format!("{name} · {} {}", get("next"), local.strftime(if today { "%H:%M" } else { "%m-%d %H:%M" }))
            } else {
                format!("{name} · {}", get("idle"))
            };
            Line { text }
        })
        .collect();
    Some((lines, running))
}

fn menu(app: &AppHandle, lines: Option<&[Line]>, running: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let own = app.state::<Server>().own;
    let mut items: Vec<Box<dyn IsMenuItem<tauri::Wry>>> = vec![
        Box::new(MenuItem::with_id(app, "open", get("open"), true, None::<&str>)?),
        Box::new(MenuItem::with_id(app, "browser", get("browser"), true, None::<&str>)?),
        Box::new(MenuItem::with_id(app, "settings", get("settings"), true, None::<&str>)?),
        Box::new(PredefinedMenuItem::separator(app)?),
    ];
    match lines {
        None => items.push(Box::new(MenuItem::with_id(app, "state", get("no_server"), false, None::<&str>)?)),
        Some([]) => items.push(Box::new(MenuItem::with_id(app, "state", get("no_profiles"), false, None::<&str>)?)),
        Some(lines) => {
            for (index, line) in lines.iter().enumerate() {
                items.push(Box::new(MenuItem::with_id(app, format!("profile-{index}"), &line.text, false, None::<&str>)?));
            }
        }
    }
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    items.push(Box::new(MenuItem::with_id(app, "timers_off", get("timers_off"), lines.is_some_and(|lines| !lines.is_empty()), None::<&str>)?));
    items.push(Box::new(PredefinedMenuItem::separator(app)?));
    items.push(Box::new(CheckMenuItem::with_id(app, "autostart", get("autostart"), true, autostart, None::<&str>)?));
    let quit = if !own {
        get("quit_service")
    } else if running {
        get("quit_running")
    } else {
        get("quit")
    };
    items.push(Box::new(MenuItem::with_id(app, "quit", quit, true, None::<&str>)?));
    let references: Vec<&dyn IsMenuItem<tauri::Wry>> = items.iter().map(|item| item.as_ref()).collect();
    Menu::with_items(app, &references)
}

/// The tray icon is made by Tauri from `tauri.conf.json` (`app.trayIcon`), which is also how its bundler knows to put
/// the tray's library into the AppImage; here it gets its menu and what a click does.
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(ID) else {
        return Ok(());
    };
    tray.set_menu(Some(menu(app, None, false)?))?;
    tray.on_menu_event(on_menu);
    tray.on_tray_icon_event(|tray, event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            crate::show(tray.app_handle());
        }
    });
    Ok(())
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "open" => crate::show(app),
        "browser" => {
            let base = app.state::<Server>().base();
            let _ = app.opener().open_url(format!("{base}/"), None::<&str>);
        }
        "settings" => crate::open_settings(app),
        "timers_off" => {
            let base = app.state::<Server>().base();
            std::thread::spawn(move || timers_off(&base));
        }
        "autostart" => {
            let autolaunch = app.autolaunch();
            let _ = if autolaunch.is_enabled().unwrap_or(false) { autolaunch.disable() } else { autolaunch.enable() };
        }
        "quit" => crate::quit(app),
        _ => {}
    }
}

/// Every profile's timers off, as each profile's switch does.
fn timers_off(base: &str) {
    let agent = agent(Duration::from_secs(5));
    let Ok(mut answer) = agent.get(format!("{base}/api/instances")).call() else { return };
    let list: Value = answer.body_mut().read_to_string().ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    for profile in list.as_array().into_iter().flatten().filter(|profile| profile["enabled"] == true) {
        let body = json!({"slug": profile["slug"], "enabled": false}).to_string();
        let _ = agent.post(format!("{base}/api/instances/enabled")).header("X-MAA-WebUI", "1").header("Content-Type", "application/json").send(body);
    }
}

/// What the menu shows: the profiles' lines (None: no answer), a run active, the start with the system, the language.
type Shown = (Option<Vec<Line>>, bool, bool, Option<&'static str>);

/// Keeps the profiles' lines current: the menu is made again when they change.
pub fn watch(app: AppHandle) {
    let mut shown: Option<Shown> = None;
    loop {
        // The language of 设置 → 界面 first: the profiles' lines are worded in it.
        let lang = maacpfs::server::page::machine_ui(&app.state::<Server>().data).0;
        crate::texts::choose(lang);
        let base = app.state::<Server>().base();
        let found = profiles(&base);
        let autostart = app.autolaunch().is_enabled().unwrap_or(false);
        let now = (found.as_ref().map(|(lines, _)| lines.clone()), found.as_ref().is_some_and(|(_, running)| *running), autostart, lang);
        if shown.as_ref() != Some(&now) {
            let (lines, running) = (now.0.clone(), now.1);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let (Some(tray), Ok(menu)) = (handle.tray_by_id(ID), menu(&handle, lines.as_deref(), running)) {
                    let _ = tray.set_menu(Some(menu));
                }
            });
            shown = Some(now);
        }
        std::thread::sleep(EVERY);
    }
}
