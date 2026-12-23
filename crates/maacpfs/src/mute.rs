//! 任务运行时游戏静音: the game's Windows client is muted in the volume mixer while a run goes on, and gets its sound back
//! afterwards, as MAA's GUI does it (`GameAudioMuteManager.cs`).

/// The game is muted while this is there. Nothing on other systems, which have no such client.
pub struct Mute {
    #[cfg(windows)]
    thread: Option<(std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>)>,
}

impl Mute {
    /// `window`: the game's window, by its handle.
    #[cfg_attr(not(windows), expect(unused_variables, reason = "Windows only"))]
    pub fn start(window: u64) -> Self {
        #[cfg(windows)]
        {
            let (sender, end) = std::sync::mpsc::channel();
            Self { thread: Some((sender, std::thread::spawn(move || system::mute_until(window, &end)))) }
        }
        #[cfg(not(windows))]
        Self {}
    }
}

#[cfg(windows)]
impl Drop for Mute {
    fn drop(&mut self) {
        if let Some((sender, thread)) = self.thread.take() {
            drop(sender);
            // The sound is back before anything closes the game: Windows remembers the state for its next start.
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

    use windows::{
        Win32::{
            Media::Audio::{DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender},
            System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        },
        core::Interface,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    /// How often the game is looked at for sounds that began later.
    const EVERY: Duration = Duration::from_secs(5);

    struct Session {
        id: String,
        volume: ISimpleAudioVolume,
        was_muted: bool,
    }

    pub fn mute_until(window: u64, end: &Receiver<()>) {
        let mut process = 0u32;
        unsafe { GetWindowThreadProcessId(window as usize as *mut _, &mut process) };
        if process == 0 || unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut muted: Vec<Session> = Vec::new();
        loop {
            // A device that goes away in between: the next look finds what is there then.
            let _ = mute_new(process, &mut muted);
            if end.recv_timeout(EVERY) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
        for session in muted.drain(..) {
            let _ = unsafe { session.volume.SetMute(session.was_muted, std::ptr::null()) };
        }
        unsafe { CoUninitialize() };
    }

    fn mute_new(process: u32, muted: &mut Vec<Session>) -> windows::core::Result<()> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for index in 0..devices.GetCount()? {
                let _ = devices.Item(index).and_then(|device| mute_on(&device, process, muted));
            }
        }
        Ok(())
    }

    unsafe fn mute_on(device: &IMMDevice, process: u32, muted: &mut Vec<Session>) -> windows::core::Result<()> {
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let control: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                if control.GetProcessId().unwrap_or(0) != process {
                    continue;
                }
                let text = control.GetSessionInstanceIdentifier()?;
                let id = text.to_string().unwrap_or_default();
                CoTaskMemFree(Some(text.0.cast()));
                if id.is_empty() || muted.iter().any(|session| session.id == id) {
                    continue;
                }
                let volume: ISimpleAudioVolume = control.cast()?;
                let was_muted = volume.GetMute()?.as_bool();
                volume.SetMute(true, std::ptr::null())?;
                muted.push(Session { id, volume, was_muted });
            }
        }
        Ok(())
    }
}
