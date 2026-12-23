//! The mouse pointer during a run on the game's Windows client with AnchoredTouch.
//!
//! MaaFramework's AnchoredTouch presses a tiny window of its own in a corner of a screen first, so that the touches after
//! it are pure ones, and Windows moves the pointer there. When the game fills the screen, that is on the game, which draws
//! a pointer of its own over its 返回 button: MaaCore does not find the button any more (seen on a PC, 2026-12-23), as it
//! expects the pointer not to move in this mode. While a run goes on, the pointer is sent back from such a spot at once.

/// How far the middle of that window is from the edges of the screen (`kAnchorMargin` and half of `kAnchorSize`).
#[cfg(any(windows, test))]
const FROM_EDGE: i32 = 10;

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(any(windows, test))]
impl Area {
    fn holds(self, (x, y): (i32, i32)) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// Whether the pointer is where AnchoredTouch puts it, in one of the screen's corners.
#[cfg(any(windows, test))]
fn on_anchor((x, y): (i32, i32), screen: Area) -> bool {
    let near = |value: i32, spot: i32| (value - spot).abs() <= 1;
    (near(x, screen.left + FROM_EDGE) || near(x, screen.right - FROM_EDGE)) && (near(y, screen.top + FROM_EDGE) || near(y, screen.bottom - FROM_EDGE))
}

/// Where the pointer goes from there: back to its last place when that is not on the game; else, when the spot is on the
/// game, to the screen's last pixel, where nothing of a pointer is drawn; else it stays, beside the game.
#[cfg(any(windows, test))]
fn sent_to(at: (i32, i32), last: Option<(i32, i32)>, game: Area, screen: Area) -> Option<(i32, i32)> {
    match last {
        Some(last) if !game.holds(last) => Some(last),
        _ => game.holds(at).then_some((screen.right - 1, screen.bottom - 1)),
    }
}

/// The pointer is looked after while this is there. Nothing on other systems, which have no such client.
pub struct Pointer {
    #[cfg(windows)]
    thread: Option<(std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>)>,
}

impl Pointer {
    /// `window`: the game's window, by its handle.
    #[cfg_attr(not(windows), expect(unused_variables, reason = "Windows only"))]
    pub fn start(window: u64) -> Self {
        #[cfg(windows)]
        {
            let (sender, end) = std::sync::mpsc::channel();
            Self { thread: Some((sender, std::thread::spawn(move || system::watch(window, &end)))) }
        }
        #[cfg(not(windows))]
        Self {}
    }
}

#[cfg(windows)]
impl Drop for Pointer {
    fn drop(&mut self) {
        if let Some((sender, thread)) = self.thread.take() {
            drop(sender);
            let _ = thread.join();
        }
    }
}

#[cfg(windows)]
mod system {
    use std::{
        sync::mpsc::{Receiver, RecvTimeoutError},
        time::Duration,
    };

    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, SetCursorPos},
    };

    use super::{Area, on_anchor, sent_to};

    /// MaaCore looks at the game some hundred milliseconds after a touch.
    const EVERY: Duration = Duration::from_millis(30);

    fn area(rect: RECT) -> Area {
        Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
    }

    fn screen_of(point: POINT) -> Option<Area> {
        unsafe {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            (GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info) != 0).then(|| area(info.rcMonitor))
        }
    }

    pub fn watch(window: u64, end: &Receiver<()>) {
        let mut last = None;
        loop {
            unsafe {
                let mut point: POINT = std::mem::zeroed();
                let mut game: RECT = std::mem::zeroed();
                if GetCursorPos(&mut point) != 0
                    && let Some(screen) = screen_of(point)
                {
                    let at = (point.x, point.y);
                    if !on_anchor(at, screen) {
                        last = Some(at);
                    } else if GetWindowRect(window as usize as *mut _, &mut game) != 0
                        && let Some((x, y)) = sent_to(at, last, area(game), screen)
                    {
                        // Refused without administrator rights, which a run on this client has.
                        SetCursorPos(x, y);
                    }
                }
            }
            if end.recv_timeout(EVERY) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_leaves_the_anchor() {
        let screen = Area { left: 0, top: 0, right: 1920, bottom: 1080 };
        let second = Area { left: -1280, top: 200, right: 0, bottom: 920 };
        for spot in [(10, 10), (1910, 10), (10, 1070), (1910, 1070), (11, 9)] {
            assert!(on_anchor(spot, screen), "{spot:?}");
        }
        for spot in [(0, 0), (10, 540), (960, 10), (12, 10), (1919, 1079)] {
            assert!(!on_anchor(spot, screen), "{spot:?}");
        }
        assert!(on_anchor((-1270, 210), second));

        // The game over the whole screen: out of its sight, or back to the other screen.
        assert_eq!(sent_to((10, 10), Some((400, 300)), screen, screen), Some((1919, 1079)));
        assert_eq!(sent_to((10, 10), None, screen, screen), Some((1919, 1079)));
        assert_eq!(sent_to((10, 10), Some((-500, 500)), screen, screen), Some((-500, 500)));
        // The game in a window, the anchor beside it.
        let game = Area { left: 100, top: 100, right: 1380, bottom: 820 };
        assert_eq!(sent_to((10, 10), Some((1500, 900)), game, screen), Some((1500, 900)), "where the user left it");
        assert_eq!(sent_to((10, 10), Some((400, 300)), game, screen), None, "better there than on the game");
    }
}
