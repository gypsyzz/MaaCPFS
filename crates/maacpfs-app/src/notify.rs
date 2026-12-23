//! Notifications of the system (the desktop's service on Linux, a toast on Windows, the notification centre on a Mac).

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
