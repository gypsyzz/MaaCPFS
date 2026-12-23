//! A worker and everything it starts, as one thing that can be frozen, woken and ended.

pub use imp::{ProcessTree, end_own_tree, wait_for_exit};

/// MaaCore loads a library of its own by name alone: `MaaWin32ControlUnit.dll`, for the game's Windows client. Windows
/// looks for such a name beside the program, which is MAA's folder with MAA's GUI and not with this program (seen
/// 2026-12-22: error 126). For the worker, before MaaCore is loaded. Nothing to do elsewhere.
pub fn find_libraries_in(folder: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let folder: Vec<u16> = std::path::absolute(folder)?.as_os_str().encode_wide().chain([0]).collect();
        if unsafe { windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW(folder.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(not(windows))]
    let _ = folder;
    Ok(())
}

/// For a program that is not part of our AppImage: its start script points the libraries, Python and GTK at the image,
/// and what we start inherits that. On a system whose `env` needs a newer libsystemd than the image's, every script with
/// `#!/usr/bin/env` then ends at once, the start script of a new AppImage among them (seen 2026-12-23 on Ubuntu 26.04:
/// the app did not come back after its update). Nothing to do outside an AppImage.
pub fn leave_appimage(command: &mut std::process::Command) {
    let Some(mount) = std::env::var("APPDIR").ok().filter(|mount| mount.starts_with('/') && mount.len() > 1) else { return };
    for (name, value) in outside(std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))), &mount) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// The variables to change so that nothing names the image mounted at `mount` any more: a list keeps its other entries.
fn outside(variables: impl Iterator<Item = (String, String)>, mount: &str) -> Vec<(String, Option<String>)> {
    const OF_THE_IMAGE: [&str; 5] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "PYTHONDONTWRITEBYTECODE"];
    variables
        .filter(|(name, value)| OF_THE_IMAGE.contains(&name.as_str()) || value.contains(mount))
        .map(|(name, value)| {
            let kept: Vec<&str> = value.split(':').filter(|entry| !entry.is_empty() && !entry.starts_with(mount)).collect();
            let value = (!OF_THE_IMAGE.contains(&name.as_str()) && !kept.is_empty()).then(|| kept.join(":"));
            (name, value)
        })
        .collect()
}

#[cfg(test)]
mod appimage_tests {
    #[test]
    fn a_program_of_the_system_sees_nothing_of_the_image() {
        let given = [
            ("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib/:/tmp/.mount_x/usr/lib/x86_64-linux-gnu/"),
            ("PATH", "/tmp/.mount_x/usr/bin/:/usr/local/bin:/usr/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_x/usr/share:/usr/share:"),
            ("PYTHONHOME", "/tmp/.mount_x/usr/"),
            ("APPDIR", "/tmp/.mount_x"),
            ("APPIMAGE", "/home/a/MaaCPFS.AppImage"),
            ("HOME", "/home/a"),
            ("DISPLAY", ":0"),
        ];
        let changed = super::outside(given.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())), "/tmp/.mount_x");
        let expected = [("LD_LIBRARY_PATH", None), ("PATH", Some("/usr/local/bin:/usr/bin")), ("XDG_DATA_DIRS", Some("/usr/share")), ("PYTHONHOME", None), ("APPDIR", None), ("APPIMAGE", None)];
        assert_eq!(changed, expected.map(|(name, value)| (name.to_owned(), value.map(str::to_owned))));
    }
}

/// Keeps a Mac awake, its screen too, while this is there: for a run. Nothing elsewhere, where it is the user's setting.
pub struct KeepAwake(Option<std::process::Child>);

impl KeepAwake {
    pub fn start() -> Self {
        if !cfg!(target_os = "macos") {
            return Self(None);
        }
        // `-w`: it ends with this program, whatever happens to it.
        Self(std::process::Command::new("/usr/bin/caffeinate").args(["-d", "-i", "-w", &std::process::id().to_string()]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok())
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether macOS lets this program record the screen (PlayCover's 系统屏幕捕捉); true where nobody asks.
pub fn may_record_screen() -> bool {
    #[cfg(target_os = "macos")]
    return unsafe { CGPreflightScreenCaptureAccess() };
    #[cfg(not(target_os = "macos"))]
    true
}

/// Asks for it: macOS shows its question the first time, and lists the program in 系统设置 from then on.
pub fn ask_to_record_screen() -> bool {
    #[cfg(target_os = "macos")]
    return unsafe { CGRequestScreenCaptureAccess() };
    #[cfg(not(target_os = "macos"))]
    true
}

/// A program built for the window system (the app) started from a console with arguments: its output goes to that
/// console, unless it already goes somewhere (a pipe, a file). Does nothing elsewhere.
pub fn attach_parent_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::io;

    use tokio::process::{Child, Command};

    /// End this worker and everything it started; for a worker whose server is gone. Does nothing in a process that does
    /// not lead its group, such as a worker started by hand.
    pub fn end_own_tree() {
        unsafe {
            if libc::getpgrp() == libc::getpid() {
                libc::killpg(libc::getpgrp(), libc::SIGKILL);
            }
        }
    }

    /// Waits until the process `pid` has ended, at most `within`.
    pub fn wait_for_exit(pid: u32, within: std::time::Duration) {
        let deadline = std::time::Instant::now() + within;
        // Signal 0 only asks whether the process is there.
        while std::time::Instant::now() < deadline && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// A process group. The adb server leaves it by itself (it makes a session of its own), so it is never frozen or ended.
    pub struct ProcessTree(libc::pid_t);

    impl ProcessTree {
        pub fn prepare(command: &mut Command) {
            command.process_group(0);
        }

        pub fn of(child: &Child) -> io::Result<Self> {
            let id = child.id().ok_or_else(|| io::Error::other("the worker has already ended"))?;
            Ok(Self(id as libc::pid_t))
        }

        fn signal(&self, signal: libc::c_int) {
            // Fails only when nothing of the group is left.
            unsafe { libc::killpg(self.0, signal) };
        }

        pub fn freeze(&self) {
            self.signal(libc::SIGSTOP);
        }

        pub fn thaw(&self) {
            self.signal(libc::SIGCONT);
        }

        pub fn kill(&self) {
            self.signal(libc::SIGKILL);
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::{io, mem, ptr};

    use tokio::process::{Child, Command};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject, TerminateJobObject},
            Threading::{CREATE_NO_WINDOW, OpenProcess, PROCESS_SUSPEND_RESUME},
        },
    };

    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    /// Nothing to do: the job object ends with the server and takes the worker with it.
    pub fn end_own_tree() {}

    /// Waits until the process `pid` has ended, at most `within`.
    pub fn wait_for_exit(pid: u32, within: std::time::Duration) {
        use windows_sys::Win32::System::Threading::{PROCESS_SYNCHRONIZE, WaitForSingleObject};
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                WaitForSingleObject(process, within.as_millis().min(u32::MAX as u128) as u32);
                CloseHandle(process);
            }
        }
    }

    /// `JOBOBJECT_BASIC_PROCESS_ID_LIST` with room for many processes.
    #[repr(C)]
    struct ProcessIds {
        assigned: u32,
        listed: u32,
        ids: [usize; 1024],
    }

    /// A job object. It ends with this process, and takes the worker and what the worker started with it.
    pub struct ProcessTree(HANDLE);

    unsafe impl Send for ProcessTree {}
    unsafe impl Sync for ProcessTree {}

    impl ProcessTree {
        pub fn prepare(command: &mut Command) {
            command.creation_flags(CREATE_NO_WINDOW);
        }

        pub fn of(child: &Child) -> io::Result<Self> {
            let process = child.raw_handle().ok_or_else(|| io::Error::other("the worker has already ended"))?;
            unsafe {
                let job = CreateJobObjectW(ptr::null(), ptr::null());
                if job.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let tree = Self(job);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) == 0 || AssignProcessToJobObject(job, process.cast()) == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(tree)
            }
        }

        fn each(&self, action: unsafe extern "system" fn(HANDLE) -> i32) {
            let mut list: Box<ProcessIds> = Box::new(unsafe { mem::zeroed() });
            if unsafe { QueryInformationJobObject(self.0, JobObjectBasicProcessIdList, (&raw mut *list).cast(), size_of::<ProcessIds>() as u32, ptr::null_mut()) } == 0 {
                return;
            }
            for id in &list.ids[..(list.listed as usize).min(list.ids.len())] {
                unsafe {
                    let process = OpenProcess(PROCESS_SUSPEND_RESUME, 0, *id as u32);
                    if !process.is_null() {
                        action(process);
                        CloseHandle(process);
                    }
                }
            }
        }

        pub fn freeze(&self) {
            self.each(NtSuspendProcess);
        }

        pub fn thaw(&self) {
            self.each(NtResumeProcess);
        }

        pub fn kill(&self) {
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use windows_sys::Win32::{Foundation::FreeLibrary, System::LibraryLoader::LoadLibraryW};

    /// As MaaCore loads its control unit: by name alone, from a folder that is not the program's.
    #[test]
    fn a_library_is_found_by_its_name_in_the_folder_named() {
        let folder = tempfile::tempdir().unwrap();
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("version.dll");
        std::fs::copy(system, folder.path().join("maacpfs-by-name.dll")).unwrap();
        let name: Vec<u16> = "maacpfs-by-name.dll\0".encode_utf16().collect();
        let load = || unsafe { LoadLibraryW(name.as_ptr()) };
        assert!(load().is_null(), "not found before");
        super::find_libraries_in(folder.path()).unwrap();
        let library = load();
        assert!(!library.is_null(), "{}", std::io::Error::last_os_error());
        unsafe { FreeLibrary(library) };
    }
}
