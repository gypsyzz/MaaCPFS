//! 开始前脚本 and 结束后脚本 of 设置 → 运行, as MAA's GUI has them (`GameSettingsUserControlModel.cs`): a program with its arguments
//! that is run and waited for before the list starts, and once it has ended. How it went never stops the run.

use std::path::Path;

use serde_json::Value;
use tokio::sync::oneshot;

use super::{
    container::{Failure, until},
    log::Level,
    profile::Profile,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Before,
    After,
}

impl When {
    fn key(self) -> &'static str {
        if self == Self::Before { "script_before" } else { "script_after" }
    }

    fn name(self) -> &'static str {
        if self == Self::Before { "script before the run" } else { "script after the run" }
    }
}

/// The line of the settings; none when it is empty or its script is switched off.
pub fn line(config: &Value, when: When) -> Option<String> {
    if config["run"][format!("{}_on", when.key())] != true {
        return None;
    }
    let text: String = config["run"][when.key()].as_str()?.chars().filter(|char| !char.is_control()).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Runs the script and says how it went. 停止 ends the wait before a run, not the script.
pub async fn run(profile: &Profile, config: &Value, when: When) -> Result<(), Failure> {
    let Some(line) = line(config, when) else { return Ok(()) };
    let name = when.name();
    let log = profile.folder.join("state").join(format!("{}.log", when.key().replace('_', "-")));
    profile.say(Level::Info, &format!("{name}: started"));
    let (sender, ended) = oneshot::channel();
    // A thread of its own: a script that never ends holds nothing else, not even the end of this program.
    std::thread::spawn({
        let log = log.clone();
        move || sender.send(system::run(&line, &log))
    });
    let ended = if when == When::Before { until(profile, ended).await.inspect_err(|_| profile.say(Level::Warn, &format!("{name}: still going on; the run was stopped without waiting for it")))? } else { ended.await };
    match ended.unwrap_or_else(|_| Err(std::io::Error::other("its thread ended"))) {
        Ok(None | Some(0)) => profile.say(Level::Info, &format!("{name}: ended")),
        Ok(Some(code)) => {
            let said = last_line(&log);
            profile.say(Level::Warn, &format!("{name}: ended with code {code}{}", if said.is_empty() { said } else { format!(": {said}") }));
        }
        Err(error) => profile.say(Level::Warn, &format!("{name}: cannot be started: {error}")),
    }
    Ok(())
}

/// The last thing the script printed.
fn last_line(log: &Path) -> String {
    let text = std::fs::read(log).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let line = text.lines().rev().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    line.chars().filter(|char| !char.is_control()).take(300).collect()
}

/// The program and its arguments as MAA's GUI reads them: a path in quotes with the arguments after it, or the whole
/// text as the path; `-noWindow` and `-minimized` are for the window.
#[cfg(any(windows, test))]
fn parts(line: &str) -> (String, String, bool, bool) {
    let (file, words) = match line.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
        Some((file, words)) => (file, words),
        None => (line.trim_matches('"'), ""),
    };
    let (hidden, minimized) = (words.contains("-noWindow"), words.contains("-minimized"));
    (file.to_owned(), words.replace("-noWindow", "").replace("-minimized", "").trim().to_owned(), hidden, minimized)
}

#[cfg(not(windows))]
mod system {
    use std::{fs::File, io, path::Path, process::Command};

    /// The file named by the whole line, else the line as the shell reads it, in the user's home folder.
    pub fn run(line: &str, log: &Path) -> io::Result<Option<i32>> {
        let mut command = if Path::new(line).is_file() {
            Command::new(line)
        } else {
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", line]);
            shell
        };
        if let Some(home) = std::env::var_os("HOME").filter(|home| Path::new(home).is_dir()) {
            command.current_dir(home);
        }
        if let Some(folder) = log.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let output = File::create(log)?;
        command.stdin(std::process::Stdio::null()).stderr(output.try_clone()?).stdout(output);
        crate::platform::leave_appimage(&mut command);
        Ok(command.status()?.code())
    }
}

#[cfg(windows)]
mod system {
    use std::{
        io,
        os::windows::process::CommandExt,
        path::Path,
        process::{Command, Stdio},
    };

    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{CREATE_NO_WINDOW, GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNORMAL},
        },
    };

    /// Opened as Explorer opens it, so a file of any kind that has a program; with `-noWindow` started directly.
    pub fn run(line: &str, log: &Path) -> io::Result<Option<i32>> {
        let (file, words, hidden, minimized) = super::parts(line);
        let _ = std::fs::remove_file(log);
        if hidden {
            if let Some(folder) = log.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let output = std::fs::File::create(log)?;
            return Ok(Command::new(&file).raw_arg(&words).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stderr(output.try_clone()?).stdout(output).status()?.code());
        }
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let folder = Path::new(&file).parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        let (file, words, folder) = (wide(&file), wide(&words), wide(&folder));
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS;
            info.lpFile = file.as_ptr();
            info.lpParameters = words.as_ptr();
            info.lpDirectory = if folder.len() > 1 { folder.as_ptr() } else { std::ptr::null() };
            info.nShow = if minimized { SW_SHOWMINNOACTIVE } else { SW_SHOWNORMAL };
            if ShellExecuteExW(&mut info) == 0 {
                return Err(io::Error::last_os_error());
            }
            // A program that was open already takes the file without a new process: nothing to wait for.
            if info.hProcess.is_null() {
                return Ok(None);
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0u32;
            let known = GetExitCodeProcess(info.hProcess, &mut code) != 0;
            CloseHandle(info.hProcess);
            Ok(known.then_some(code as i32))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_line_is_read_as_maas_gui_reads_it() {
        let read = |text: &str| parts(text);
        assert_eq!(read(r#""C:\1.cmd" -minimized"#), (r"C:\1.cmd".into(), String::new(), false, true));
        assert_eq!(read(r#""C:\a b\1.cmd" one -noWindow "two""#), (r"C:\a b\1.cmd".into(), r#"one  "two""#.into(), true, false));
        assert_eq!(read(r"C:\a b\1.cmd one"), (r"C:\a b\1.cmd one".into(), String::new(), false, false), "without quotes all of it is the path");
        let mut config = json!({"run": {"script_before": "  \n", "script_before_on": true, "script_after": " a\u{7}b ", "script_after_on": true}});
        assert_eq!(line(&config, When::Before), None);
        assert_eq!(line(&config, When::After).as_deref(), Some("ab"));
        // Switched off: the line stays in the settings and is not run.
        config["run"]["script_after_on"] = json!(false);
        assert_eq!(line(&config, When::After), None);
        assert_eq!(line(&json!({"run": {"script_after": "ab"}}), When::After), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_script_and_its_code() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let (file, log) = (folder.path().join("a b.sh"), folder.path().join("state/script.log"));
        std::fs::write(&file, "#!/bin/sh\necho first\necho \"last $1\"\nexit 3\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(system::run(file.to_str().unwrap(), &log).unwrap(), Some(3), "a path with a space, without quotes");
        assert_eq!(last_line(&log), "last");
        assert_eq!(system::run(&format!("\"{}\" one", file.display()), &log).unwrap(), Some(3));
        assert_eq!(last_line(&log), "last one");
        assert_eq!(system::run("true", &log).unwrap(), Some(0));
        assert_eq!(last_line(&log), "");
    }
}
