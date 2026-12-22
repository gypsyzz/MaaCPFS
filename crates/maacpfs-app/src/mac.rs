//! What the app needs on a Mac beside the rest: the menu bar, without which ⌘C and ⌘V do nothing in the window and ⌘Q
//! would end the server in the middle of a run, and no App Nap, which would hold up the timers while no window shows.

use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
use tauri::{
    AppHandle,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
};

use crate::texts::get;

/// The items with an id (`settings`, `quit`) are handled where the tray's are (tray.rs): its handler gets every menu's.
pub fn set_up(app: &AppHandle) -> tauri::Result<()> {
    stay_awake();
    let line = || PredefinedMenuItem::separator(app);
    let about = Submenu::with_items(
        app,
        "MaaCPFS",
        true,
        &[
            &PredefinedMenuItem::about(app, Some(get("about")), None)?,
            &line()?,
            &MenuItem::with_id(app, "settings", get("settings"), true, Some("Cmd+,"))?,
            &line()?,
            &PredefinedMenuItem::hide(app, Some(get("hide")))?,
            &PredefinedMenuItem::hide_others(app, Some(get("hide_others")))?,
            &PredefinedMenuItem::show_all(app, Some(get("show_all")))?,
            &line()?,
            &MenuItem::with_id(app, "quit", get("quit_app"), true, Some("Cmd+Q"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        get("edit"),
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(get("undo")))?,
            &PredefinedMenuItem::redo(app, Some(get("redo")))?,
            &line()?,
            &PredefinedMenuItem::cut(app, Some(get("cut")))?,
            &PredefinedMenuItem::copy(app, Some(get("copy")))?,
            &PredefinedMenuItem::paste(app, Some(get("paste")))?,
            &PredefinedMenuItem::select_all(app, Some(get("select_all")))?,
        ],
    )?;
    let window = Submenu::with_items(app, get("window"), true, &[&PredefinedMenuItem::minimize(app, Some(get("minimize")))?, &PredefinedMenuItem::close_window(app, Some(get("close")))?])?;
    app.set_menu(Menu::with_items(app, &[&about, &edit, &window])?)?;
    Ok(())
}

/// For as long as the app runs; the Mac itself may still sleep when its user lets it (a run keeps it awake,
/// `platform::KeepAwake`).
fn stay_awake() {
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("MaaCPFS runs timers and serves its page"));
    std::mem::forget(activity);
}
