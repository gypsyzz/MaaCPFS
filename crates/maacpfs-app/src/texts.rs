//! The tray's texts, in the language chosen in 设置 → 界面 (`lang` in server.json), else the system's: English when it
//! says so, else Chinese (as the page). A program opened from a Mac's Finder has no LANG, and Windows has none at all: there the system is asked.

use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

/// 0: the system's, 1: Chinese, 2: English.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

/// The language of 设置 → 界面; None: the system's.
pub fn choose(lang: Option<&str>) {
    CHOSEN.store(
        match lang {
            Some("zh") => 1,
            Some("en") => 2,
            _ => 0,
        },
        Ordering::Relaxed,
    );
}

/// The language as the server names it.
pub fn lang() -> &'static str {
    if english() { "en" } else { "zh" }
}

fn english() -> bool {
    static SYSTEM: OnceLock<bool> = OnceLock::new();
    match CHOSEN.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => *SYSTEM.get_or_init(system_english),
    }
}

/// Whether the system's language is English: a Mac's first preferred language.
#[cfg(target_os = "macos")]
pub fn system_english() -> bool {
    objc2_foundation::NSLocale::preferredLanguages().firstObject().is_some_and(|first| first.to_string().to_lowercase().starts_with("en"))
}

/// Whether the system's language is English: Windows' display language, as it has no variables for it (seen on a real
/// PC, 2026-12-25: an English Windows had the tray in Chinese).
#[cfg(windows)]
pub fn system_english() -> bool {
    // SAFETY: the function takes nothing and returns a number.
    english_id(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
}

/// Whether the system's language is English: the locale's variables.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn system_english() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|name| std::env::var(name).ok()).find(|value| !value.is_empty()).is_some_and(|value| value.to_lowercase().starts_with("en"))
}

/// A language id of Windows: its low ten bits name the language, 9 is English whatever the country.
#[cfg(any(windows, test))]
fn english_id(id: u16) -> bool {
    id & 0x3ff == 9
}

/// The notice before a timer, in the words of MAA's GUI.
pub fn timer_soon(timer: u64, time: &str, minutes: u64) -> String {
    if english() { format!("Timer {timer} is scheduled to start at {time} (in {minutes} minutes). Please be aware that this may affect your game login.") } else { format!("定时 {timer} 计划于 {time}（{minutes} 分钟后）开始执行，请留意游戏登录状态。") }
}

pub fn get(key: &str) -> &'static str {
    let (zh, en) = match key {
        "open" => ("打开 MaaCPFS", "Open MaaCPFS"),
        "browser" => ("在浏览器中打开", "Open in the browser"),
        "settings" => ("设置…", "Settings…"),
        "settings_title" => ("设置 · MaaCPFS", "Settings · MaaCPFS"),
        // In the main window's title with administrator rights, in the words of MAA's GUI.
        "admin" => ("管理员", "Admin"),
        "timers_off" => ("关闭所有定时", "Switch off all timers"),
        "timer_soon" => ("定时任务即将执行", "Scheduled task starting soon"),
        "autostart" => ("开机时启动", "Start with the system"),
        "quit" => ("退出", "Quit"),
        "quit_running" => ("退出（停止运行中的任务）", "Quit (stops the run)"),
        "quit_service" => ("退出（服务继续运行）", "Quit (the service keeps running)"),
        // The menu bar of a Mac, in Apple's own words.
        "about" => ("关于 MaaCPFS", "About MaaCPFS"),
        "hide" => ("隐藏 MaaCPFS", "Hide MaaCPFS"),
        "hide_others" => ("隐藏其他", "Hide Others"),
        "show_all" => ("全部显示", "Show All"),
        "quit_app" => ("退出 MaaCPFS", "Quit MaaCPFS"),
        "edit" => ("编辑", "Edit"),
        "undo" => ("撤销", "Undo"),
        "redo" => ("重做", "Redo"),
        "cut" => ("剪切", "Cut"),
        "copy" => ("拷贝", "Copy"),
        "paste" => ("粘贴", "Paste"),
        "select_all" => ("全选", "Select All"),
        "window" => ("窗口", "Window"),
        "minimize" => ("最小化", "Minimise"),
        "close" => ("关闭", "Close"),
        "no_profiles" => ("还没有用户", "No profiles yet"),
        "idle" => ("空闲", "idle"),
        "running" => ("运行中", "running"),
        "next" => ("下次", "next"),
        "timers_are_off" => ("定时已关闭", "timers off"),
        "no_server" => ("服务没有响应", "the server does not answer"),
        _ => ("", ""),
    };
    if english() { en } else { zh }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_a_windows_id() {
        for (id, english) in [(0x0409, true), (0x0809, true), (0x4809, true), (0x0804, false), (0x0404, false), (0x0411, false)] {
            assert_eq!(english_id(id), english, "{id:#06x}");
        }
    }
}
