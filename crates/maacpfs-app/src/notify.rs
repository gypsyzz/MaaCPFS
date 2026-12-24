//! Notifications of the system (the desktop's service on Linux, a toast on Windows, the notification centre on a Mac), and
//! the popup window for what keeps MaaCore from working.

use std::sync::Mutex;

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

/// What the popup says while it is open, and what comes after it.
#[derive(Default)]
struct Popup {
    open: Option<String>,
    next: Option<(String, String)>,
}

impl Popup {
    /// Whether to open one with this text now. While one is open, only the last thing it does not say is kept for after
    /// it: timed runs through the night would only pile up more.
    fn ask(&mut self, title: &str, text: &str) -> bool {
        if let Some(open) = &self.open {
            self.next = (open != text).then(|| (title.to_owned(), text.to_owned()));
            return false;
        }
        self.open = Some(text.to_owned());
        true
    }

    /// The open one has been answered: the one to open now.
    fn closed(&mut self) -> Option<(String, String)> {
        self.open = None;
        self.next.take()
    }
}

static POPUP: Mutex<Popup> = Mutex::new(Popup { open: None, next: None });

/// A window of its own, apart from the app's, which may be hidden. One at a time.
pub fn popup(app: &tauri::AppHandle, title: &str, text: &str) {
    if POPUP.lock().expect("popup lock").ask(title, text) {
        let after = app.clone();
        window(app, title, text, move || {
            let next = POPUP.lock().expect("popup lock").closed();
            if let Some((title, text)) = next {
                popup(&after, &title, &text);
            }
        });
    }
}

/// Above every other window: the game's client may fill the screen.
#[cfg(windows)]
fn window(_app: &tauri::AppHandle, title: &str, text: &str, closed: impl FnOnce() + Send + 'static) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (title, text) = (wide(title), wide(text));
    let name = title.clone();
    std::thread::spawn(move || {
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND) };
        closed();
    });
    std::thread::spawn(move || raise(&name));
}

/// Puts the box on top once it is there. Its own flags did not do it on a real PC (2026-12-24): it lay behind the window
/// in use. AnchoredTouch raises the game for each touch, so it is done again for a while.
#[cfg(windows)]
fn raise(title: &[u16]) {
    use windows_sys::Win32::{
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos},
    };
    let class: Vec<u16> = "#32770".encode_utf16().chain([0]).collect();
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        unsafe {
            let (window, mut process) = (FindWindowW(class.as_ptr(), title.as_ptr()), 0u32);
            GetWindowThreadProcessId(window, &mut process);
            if process == GetCurrentProcessId() {
                SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

#[cfg(not(windows))]
fn window(app: &tauri::AppHandle, title: &str, text: &str, closed: impl FnOnce() + Send + 'static) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_popup_at_a_time() {
        let mut popup = Popup::default();
        assert!(popup.ask("t", "UI 缩放"));
        assert!(!popup.ask("t", "UI 缩放") && popup.next.is_none(), "it says so already");
        assert!(!popup.ask("t", "1600x1000") && !popup.ask("t", "960x540"));
        assert_eq!(popup.closed(), Some(("t".to_owned(), "960x540".to_owned())), "the last one, after it");
        assert!(popup.ask("t", "960x540") && popup.closed().is_none());
        // Put right meanwhile and wrong again as at first: nothing left to say.
        assert!(popup.ask("t", "UI 缩放") && !popup.ask("t", "960x540") && !popup.ask("t", "UI 缩放"));
        assert!(popup.closed().is_none());
    }
}
