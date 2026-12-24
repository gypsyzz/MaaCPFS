//! Notifications of the system (the desktop's service on Linux, a toast on Windows, the notification centre on a Mac), and
//! the popup window for what keeps MaaCore from working.

use std::sync::atomic::{AtomicBool, Ordering};

/// Shows one, on a thread of its own: some systems answer only once it is gone. Without a service nothing happens.
pub fn show(title: String, text: String) {
    std::thread::spawn(move || {
        let mut notification = notify_rust::Notification::new();
        notification.summary(&title).body(&text).appname("MaaCPFS");
        dress(&mut notification);
        if let Err(error) = notification.show() {
            eprintln!("no notification: {error}");
        }
    });
}

/// A window of its own, apart from the app's, which may be hidden. One at a time: while one is not answered, timed runs
/// through the night would only pile up more.
pub fn popup(app: &tauri::AppHandle, title: &str, text: &str) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if !OPEN.swap(true, Ordering::SeqCst) {
        window(app, title, text, || OPEN.store(false, Ordering::SeqCst));
    }
}

/// Above every other window: the game's client may fill the screen.
#[cfg(windows)]
fn window(_app: &tauri::AppHandle, title: &str, text: &str, closed: fn()) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (title, text) = (wide(title), wide(text));
    std::thread::spawn(move || {
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND) };
        closed();
    });
}

#[cfg(not(windows))]
fn window(app: &tauri::AppHandle, title: &str, text: &str, closed: fn()) {
    use tauri_plugin_dialog::{DialogExt as _, MessageDialogKind};
    app.dialog().message(text).title(title).kind(MessageDialogKind::Warning).show(move |_| closed());
}

/// The app's icon: the AppImage's own file, else the installed one by its name.
#[cfg(target_os = "linux")]
fn dress(notification: &mut notify_rust::Notification) {
    let own = std::env::var_os("APPDIR").map(|folder| std::path::Path::new(&folder).join("usr/share/icons/hicolor/128x128/apps/maacpfs-app.png")).filter(|file| file.is_file());
    notification.icon(&own.map_or_else(|| "maacpfs-app".into(), |file| file.to_string_lossy().into_owned()));
}

/// Windows shows a toast only for a program it knows by an id.
#[cfg(windows)]
fn dress(notification: &mut notify_rust::Notification) {
    maacpfs::platform::register_app_id(ID, "MaaCPFS");
    notification.app_id(ID);
}

/// As this app, not as the terminal or the Finder.
#[cfg(target_os = "macos")]
fn dress(_notification: &mut notify_rust::Notification) {
    let _ = notify_rust::set_application(ID);
}

/// The app's identifier, as in `tauri.conf.json`.
#[cfg(not(target_os = "linux"))]
const ID: &str = "io.github.gypsyzz.maacpfs";
