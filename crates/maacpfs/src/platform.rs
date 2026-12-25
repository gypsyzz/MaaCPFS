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

/// Makes this program known to Windows by `id`, for its notifications: a program without a shortcut in the start menu
/// has no name there otherwise, and Windows shows nothing. For this user alone, in the registry.
#[cfg(windows)]
pub fn register_app_id(id: &str, name: &str) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let name = wide(name);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(&format!(r"Software\Classes\AppUserModelId\{id}")).as_ptr(), wide("DisplayName").as_ptr(), REG_SZ, name.as_ptr().cast(), size_of_val(&name[..]) as u32) };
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
    // Its folder too: ours is in the image, where the start script goes, and the image is gone once this program has ended.
    if command.get_current_dir().is_none() && !std::env::current_dir().is_ok_and(|folder| !folder.starts_with(&mount)) {
        command.current_dir(folder_outside(&mount, std::env::var_os("HOME").map(std::path::PathBuf::from)));
    }
}

/// The user's home folder, else the root: a folder that is not in the image mounted at `mount`.
fn folder_outside(mount: &str, home: Option<std::path::PathBuf>) -> std::path::PathBuf {
    home.filter(|folder| folder.is_absolute() && !folder.starts_with(mount) && folder.is_dir()).unwrap_or_else(|| "/".into())
}

/// Inside our AppImage, at the start of the program: what it was handed at its start goes to nothing it starts. The
/// image's runtime keeps the image mounted for as long as anything holds the pipe it gave this program, and every
/// program started from here took that pipe along: the worker, the window's own processes, an adb server, a browser
/// opened for a link, and the new program after an update. That one then kept the old image mounted, its runtime
/// running and its replaced file on the disk, one more of each with every update (seen 2026-12-25: five mounts for one
/// app). This program keeps the pipe, so its image stays for exactly as long as it runs. Nothing to do outside an AppImage.
pub fn keep_image_to_ourselves() {
    #[cfg(unix)]
    if std::env::var_os("APPDIR").is_some() {
        close_on_exec_from(3);
    }
}

/// Marks every open descriptor from `first` on as not inherited by a program started from here.
#[cfg(unix)]
fn close_on_exec_from(first: libc::c_int) {
    if !all_at_once(first) {
        one_by_one(first);
    }
}

/// With one call, which Linux has since 5.11.
#[cfg(unix)]
fn all_at_once(first: libc::c_int) -> bool {
    #[cfg(target_os = "linux")]
    return unsafe { libc::syscall(libc::SYS_close_range, first as libc::c_uint, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC) } == 0;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = first;
        false
    }
}

#[cfg(unix)]
fn one_by_one(first: libc::c_int) {
    let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }.clamp(256, 65536) as libc::c_int;
    for descriptor in first..limit {
        let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFD) };
        if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
            unsafe { libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        }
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

    #[test]
    fn a_folder_outside_the_image() {
        let home = tempfile::tempdir().unwrap();
        let outside = |home: Option<&std::path::Path>| super::folder_outside("/tmp/.mount_x", home.map(std::path::Path::to_path_buf));
        assert_eq!(outside(Some(home.path())), home.path());
        assert_eq!(outside(Some(std::path::Path::new("/tmp/.mount_x/usr"))), std::path::Path::new("/"), "never one in the image");
        assert_eq!(outside(Some(&home.path().join("gone"))), std::path::Path::new("/"));
        assert_eq!(outside(None), std::path::Path::new("/"));
    }

    /// As the pipe of the image's runtime: open in this program, and before the call in every program it starts.
    #[cfg(unix)]
    #[test]
    fn what_the_program_was_handed_goes_no_further() {
        let pipe = || {
            let mut ends = [0; 2];
            assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
            ends
        };
        let inherited = |descriptor: libc::c_int| unsafe { libc::fcntl(descriptor, libc::F_GETFD) } & libc::FD_CLOEXEC == 0;
        let seen_by_a_program = |descriptor: libc::c_int| std::process::Command::new("/bin/sh").args(["-c", &format!("test -e /dev/fd/{descriptor}")]).status().unwrap().success();
        for mark in [super::close_on_exec_from as fn(libc::c_int), super::one_by_one] {
            let ends = pipe();
            assert!(inherited(ends[0]) && inherited(ends[1]) && seen_by_a_program(ends[0]));
            mark(3);
            assert!(!inherited(ends[0]) && !inherited(ends[1]) && !seen_by_a_program(ends[0]));
            // Still ours.
            assert_eq!(unsafe { libc::write(ends[1], b"x".as_ptr().cast(), 1) }, 1);
            unsafe { (libc::close(ends[0]), libc::close(ends[1])) };
        }
    }
}

/// Keeps the computer awake while this is there, and its screen on when asked to (设置 → 运行任务时阻止休眠): `caffeinate` on
/// a Mac, the inhibitors of systemd and of GNOME on Linux, the thread's execution state on Windows.
pub struct KeepAwake {
    /// What holds it. The programs end by themselves when this program does.
    #[cfg(not(windows))]
    holders: Vec<std::process::Child>,
    #[cfg(windows)]
    holder: Option<(std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>)>,
}

#[cfg(not(windows))]
impl KeepAwake {
    pub fn start(screen: bool) -> Self {
        let mut holders = Vec::new();
        for (program, arguments) in keepers(cfg!(target_os = "macos"), screen) {
            let mut command = std::process::Command::new(program);
            // Linux: `cat` waits for the end of its input, which is the end of this program too, however it ends.
            command.args(arguments).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            leave_appimage(&mut command);
            holders.extend(command.spawn());
        }
        Self { holders }
    }

    /// Whether nothing holds the computer awake: no such program here, or all of them have given up.
    pub fn failed(&mut self) -> bool {
        self.holders.iter_mut().all(|holder| !matches!(holder.try_wait(), Ok(None)))
    }
}

/// The programs that keep the computer awake, with their arguments.
#[cfg(not(windows))]
fn keepers(mac: bool, screen: bool) -> Vec<(&'static str, Vec<String>)> {
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    if mac {
        let pid = std::process::id().to_string();
        let mut arguments = words(&["-i", "-w", &pid]);
        if screen {
            arguments.insert(0, "-d".into());
        }
        return vec![("/usr/bin/caffeinate", arguments)];
    }
    let why = "a run is in progress";
    vec![
        ("systemd-inhibit", words(&[if screen { "--what=sleep:idle" } else { "--what=sleep" }, "--who=MaaCPFS", &format!("--why={why}"), "--mode=block", "cat"])),
        ("gnome-session-inhibit", words(&["--app-id", "MaaCPFS", "--reason", why, "--inhibit", if screen { "suspend:idle" } else { "suspend" }, "cat"])),
    ]
}

#[cfg(not(windows))]
impl Drop for KeepAwake {
    fn drop(&mut self) {
        for holder in &mut self.holders {
            // `cat` ends with its input; caffeinate has to be told.
            drop(holder.stdin.take());
            if cfg!(target_os = "macos") {
                let _ = holder.kill();
            }
            let _ = holder.wait();
        }
    }
}

#[cfg(windows)]
impl KeepAwake {
    pub fn start(screen: bool) -> Self {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        // The state belongs to the thread that sets it.
        let (sender, end) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | if screen { ES_DISPLAY_REQUIRED } else { 0 }) };
            let _ = end.recv();
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        });
        Self { holder: Some((sender, thread)) }
    }

    pub fn failed(&mut self) -> bool {
        false
    }
}

#[cfg(windows)]
impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some((sender, thread)) = self.holder.take() {
            drop(sender);
            let _ = thread.join();
        }
    }
}

#[cfg(all(test, not(windows)))]
mod keep_awake_tests {
    #[test]
    fn the_screen_is_kept_on_only_when_asked() {
        let line = |mac, screen| super::keepers(mac, screen).into_iter().map(|(program, words)| format!("{program} {}", words.join(" "))).collect::<Vec<_>>();
        assert!(line(true, true)[0].starts_with("/usr/bin/caffeinate -d -i -w "));
        assert!(line(true, false)[0].starts_with("/usr/bin/caffeinate -i -w "));
        assert_eq!(line(false, true)[0], "systemd-inhibit --what=sleep:idle --who=MaaCPFS --why=a run is in progress --mode=block cat");
        assert!(line(false, false)[1].contains("--inhibit suspend cat"));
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
