//! The program's own update (SPEC 12): from this project's GitHub releases, on a click, never by itself, digest
//! checked, the old program kept for going back, a run in progress stopped only when the user says so.
//! Done by the server for an install of the `tar.gz` package (`install.sh` leaves `.maacpfs-install` beside the
//! program), for the AppImage (whose app runs the server) and for the Windows portable zip (its `.maacpfs-install`
//! says `portable`) and the Mac's `MaaCPFS.app`, replaced as a whole; on Windows the app that the installer put in
//! place runs the new installer, silently, once it has ended. The package manager updates the `.deb`, git and cargo a build from the source.
//!
//! The steps are kept in `cache/webui_update.json` as maa-webui's page reads them (DESIGN 13), their lines in
//! `cache/webui_update.log`; the new program, once it serves, marks the update done.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use flate2::read::GzDecoder;
use jiff::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{doc, update::Sources};

pub const STEPS: [&str; 4] = ["download", "check", "replace", "restart"];
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;

/// How this program was installed.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The `tar.gz` package with `install.sh`: the program at this path, which the server replaces.
    Tarball(PathBuf),
    /// The AppImage at this path, replaced as a whole.
    AppImage(PathBuf),
    /// The Windows portable zip: the app at this path, replaced in place (a running program may be renamed there).
    Portable(PathBuf),
    /// Put in place by the Windows installer (`uninstall.exe` beside it): the new installer replaces it.
    Installer(PathBuf),
    /// The Mac's app, `MaaCPFS.app` at this path, replaced as a whole.
    App(PathBuf),
    /// A system package (`.deb`): the package manager updates it.
    Package,
    /// A build from the source.
    Development,
}

pub fn kind() -> Kind {
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|path| path.is_file()) {
        return Kind::AppImage(image);
    }
    // Not canonical on Windows, where that gives the `\\?\` form that the program would show in its lines.
    let Ok(exe) = std::env::current_exe().and_then(|exe| if cfg!(windows) { Ok(exe) } else { std::fs::canonicalize(exe) }) else { return Kind::Development };
    let marker = exe.parent().and_then(|folder| std::fs::read_to_string(folder.join(".maacpfs-install")).ok());
    match marker.as_deref().map(str::trim) {
        Some("tarball") => return Kind::Tarball(exe),
        Some("portable") => return Kind::Portable(exe),
        _ => {}
    }
    if cfg!(target_os = "macos")
        && let Some(bundle) = bundle_of(&exe)
    {
        return Kind::App(bundle);
    }
    if cfg!(windows) && exe.parent().is_some_and(|folder| folder.join("uninstall.exe").is_file()) {
        return Kind::Installer(exe);
    }
    if exe.starts_with("/usr") || exe.starts_with("/opt") {
        return Kind::Package;
    }
    Kind::Development
}

/// The program inside the Mac's app.
const APP_PROGRAM: &str = "Contents/MacOS/MaaCPFS";

/// `<folder>/MaaCPFS.app` of the program `<folder>/MaaCPFS.app/Contents/MacOS/MaaCPFS`.
pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.ancestors().nth(3)?;
    (bundle.extension()? == "app" && exe == bundle.join(APP_PROGRAM)).then(|| bundle.to_owned())
}

/// `eligible` of `GET /api/webui` for a newer release: whether the page may install it, else why not.
pub fn eligible(kind: &Kind) -> Value {
    let refused = |detail: &str| json!({"ok": false, "reason": "other", "commands": [], "detail": detail});
    match kind {
        // Opened in the .dmg, or by macOS from a read-only copy (App Translocation: opened where the browser put it).
        Kind::App(path) if path.starts_with("/Volumes") || path.components().any(|part| part.as_os_str() == "AppTranslocation") => refused("move MaaCPFS.app into the Applications folder first, and open it from there"),
        Kind::Installer(_) => json!({"ok": true, "commands": []}),
        Kind::Tarball(path) | Kind::AppImage(path) | Kind::Portable(path) | Kind::App(path) if path.parent().is_some_and(writable) => json!({"ok": true, "commands": []}),
        Kind::Tarball(path) | Kind::AppImage(path) | Kind::Portable(path) | Kind::App(path) => refused(&format!("this user cannot write {}", path.parent().unwrap_or(path).display())),
        Kind::Package => refused("installed by the package manager: install the new .deb from the release"),
        Kind::Development => refused("a build from the source: update it with git and cargo"),
    }
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(format!(".maacpfs-write-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

fn progress_path(data: &Path) -> PathBuf {
    data.join("cache/webui_update.json")
}

fn log_path(data: &Path) -> PathBuf {
    data.join("cache/webui_update.log")
}

/// The last update, as `update` of `GET /api/webui`; null when there was none.
pub fn progress(data: &Path) -> Value {
    doc::read_json(&progress_path(data)).ok().filter(|stored| stored["version"] == 1).unwrap_or(Value::Null)
}

/// `GET /api/webui/log`: the last update's lines.
pub fn log_text(data: &Path) -> String {
    let text = std::fs::read_to_string(log_path(data)).unwrap_or_default();
    let skip = text.len().saturating_sub(256 * 1024);
    text[text.char_indices().find(|(index, _)| *index >= skip).map_or(0, |(index, _)| index)..].to_owned()
}

fn now() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

struct Steps<'a> {
    data: &'a Path,
    doc: Value,
}

impl Steps<'_> {
    fn line(&self, text: &str) {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path(self.data)) {
            let _ = writeln!(file, "{} {text}", now());
        }
    }

    fn save(&self) {
        let _ = doc::write_json(&progress_path(self.data), &self.doc);
    }

    fn step(&mut self, name: &str, state: &str) {
        self.doc["step"] = json!(name);
        if let Some(step) = self.doc["steps"].as_array_mut().into_iter().flatten().find(|step| step["name"] == name) {
            step["state"] = json!(state);
        }
        self.save();
    }

    fn fail(&mut self, reason: &str) -> String {
        if let Some(name) = self.doc["step"].as_str().map(str::to_owned) {
            self.step(&name, "failed");
        }
        self.doc["status"] = json!("failed");
        self.doc["reason"] = json!(reason);
        self.doc["finished_at"] = json!(now());
        self.save();
        self.line(&format!("failed: {reason}"));
        reason.to_owned()
    }
}

/// Windows names its systems x64 and arm64, and so do the Windows packages.
fn windows_arch() -> &'static str {
    if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x64" }
}

/// The file of the release's asset for this install: the package's name, and where its program goes.
pub fn asset(kind: &Kind, version: &str) -> Option<(String, PathBuf)> {
    let arch = std::env::consts::ARCH;
    match kind {
        Kind::Tarball(exe) => Some((format!("maacpfs-{version}-linux-{arch}.tar.gz"), exe.clone())),
        Kind::AppImage(image) => Some((format!("MaaCPFS-{version}-linux-{arch}.AppImage"), image.clone())),
        Kind::Portable(exe) => Some((format!("MaaCPFS-{version}-windows-{}.zip", windows_arch()), exe.clone())),
        Kind::App(bundle) => Some((format!("MaaCPFS-{version}-macos-universal.app.tar.gz"), bundle.clone())),
        Kind::Installer(exe) => Some((format!("MaaCPFS-{version}-windows-{}-setup.exe", windows_arch()), exe.clone())),
        _ => None,
    }
}

/// `<name>.<suffix>` beside a file; `<stem>.<suffix>.exe` for a Windows program, which runs only by that extension.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let name = match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) if extension.eq_ignore_ascii_case("exe") => {
            let mut name = stem.to_os_string();
            name.push(format!(".{suffix}."));
            name.push(extension);
            name
        }
        _ => {
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".{suffix}"));
            name
        }
    };
    path.with_file_name(name)
}

/// The installer of an update that waits for this program to end (`Kind::Installer`).
pub fn installer_waiting(data: &Path) -> Option<PathBuf> {
    let stored = progress(data);
    if stored["status"] != "running" || stored["step"] != "restart" {
        return None;
    }
    stored["installer"].as_str().map(PathBuf::from).filter(|setup| setup.is_file())
}

/// Starts the installer of an update, without questions: it waits for nothing, ends this program if it is still
/// there, replaces it and starts it again (Tauri's NSIS installer: `/S` silent, `/UPDATE`, `/R` start the app after).
/// The caller ends at once.
pub fn run_installer(setup: &Path, hidden: bool) -> std::io::Result<()> {
    let mut command = std::process::Command::new(setup);
    command.args(["/S", "/UPDATE", "/R"]);
    if hidden {
        command.args(["/ARGS", "--hidden"]);
    }
    command.spawn().map(drop)
}

/// The program of the release `v<version>` for this machine in place of this install's, the old one kept as
/// `<name>.old`. Blocks; the restart is the caller's.
pub fn install(data: &Path, sources: &Sources, version: &str, kind: &Kind) -> Result<(), String> {
    let _ = std::fs::create_dir_all(data.join("cache"));
    let _ = std::fs::write(log_path(data), b"");
    let mut steps = Steps {
        data,
        doc: json!({
            "version": 1, "status": "running", "from": env!("CARGO_PKG_VERSION"), "to": version, "tag": format!("v{version}"),
            "started_at": now(), "finished_at": null, "pid": std::process::id(), "step": "download",
            "steps": STEPS.iter().map(|name| json!({"name": name, "state": "pending"})).collect::<Vec<_>>(), "reason": "", "rolled_back": false, "rollback_problems": [],
        }),
    };
    steps.step("download", "running");
    let Some((name, exe)) = asset(kind, version) else {
        return Err(steps.fail("this install is not updated by MaaCPFS itself"));
    };
    let exe = exe.as_path();
    steps.line(&format!("from {} to {version}: {name}", env!("CARGO_PKG_VERSION")));
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(30))).timeout_recv_body(Some(Duration::from_secs(1800))).http_status_as_error(false).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).build().into();
    let release_url = format!("{}/repos/{}/releases/tags/v{version}", sources.github_api, sources.own_repo);
    let release: Value = agent.get(&release_url).call().map_err(|error| steps.fail(&format!("the release: {error}")))?.body_mut().read_json_text().map_err(|error| steps.fail(&format!("the release: {error}")))?;
    let asset = release["assets"].as_array().into_iter().flatten().find(|asset| asset["name"] == name.as_str()).ok_or_else(|| steps.fail(&format!("the release v{version} has no {name}")))?;
    let digest = asset["digest"].as_str().and_then(|digest| digest.strip_prefix("sha256:")).map(str::to_lowercase).ok_or_else(|| steps.fail(&format!("GitHub reports no SHA-256 for {name}")))?;
    let address = asset["browser_download_url"].as_str().unwrap_or_default().to_owned();
    let mut response = agent.get(&address).call().map_err(|error| steps.fail(&format!("{name}: {error}")))?;
    if response.status() != 200 {
        return Err(steps.fail(&format!("{name}: HTTP {}", response.status())));
    }
    let mut bytes = Vec::new();
    response.body_mut().with_config().limit(MAX_PACKAGE).reader().read_to_end(&mut bytes).map_err(|error| steps.fail(&format!("{name}: {error}")))?;
    steps.step("download", "done");

    steps.step("check", "running");
    let found: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    if found != digest {
        return Err(steps.fail(&format!("{name}: the SHA-256 does not match the one GitHub reports")));
    }
    if matches!(kind, Kind::Installer(_)) {
        // The installer replaces the program once this one has ended; it is kept with the downloads until then.
        if !bytes.starts_with(b"MZ") {
            return Err(steps.fail(&format!("{name} is not a program")));
        }
        let setup = data.join("cache/download").join(&name);
        let _ = std::fs::create_dir_all(data.join("cache/download"));
        std::fs::write(&setup, &bytes).map_err(|error| steps.fail(&format!("cannot write {}: {error}", setup.display())))?;
        steps.line("checked: SHA-256 as GitHub reports it");
        steps.step("check", "done");
        steps.step("replace", "running");
        steps.doc["installer"] = json!(setup.to_string_lossy());
        steps.line(&format!("{} replaces the program once MaaCPFS has ended, and starts it again", setup.display()));
        steps.step("restart", "running");
        return Ok(());
    }
    let new = beside(exe, "new");
    if matches!(kind, Kind::App(_)) {
        unpack_app(&bytes, &name, &new).map_err(|reason| steps.fail(&reason))?;
    } else if matches!(kind, Kind::AppImage(_)) {
        // The AppImage as it is; it is not started here (that needs FUSE), the digest vouches for it.
        if !bytes.starts_with(b"\x7fELF") {
            return Err(steps.fail(&format!("{name} is not a program")));
        }
        std::fs::write(&new, &bytes).map_err(|error| steps.fail(&format!("cannot write {}: {error}", new.display())))?;
    } else {
        unpack(&bytes, &name, version, &new).map_err(|reason| steps.fail(&reason))?;
    }
    #[cfg(unix)]
    if !matches!(kind, Kind::App(_)) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    if matches!(kind, Kind::Tarball(_) | Kind::Portable(_) | Kind::App(_)) {
        // On a Mac this also shows that the new program's signature holds: without it, it would not start.
        let program = if matches!(kind, Kind::App(_)) { new.join(APP_PROGRAM) } else { new.clone() };
        let said = std::process::Command::new(&program).arg("--version").output().map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned()).unwrap_or_default();
        if said != format!("maacpfs {version}") {
            remove(&new);
            return Err(steps.fail(&format!("the new program says {said:?}, not maacpfs {version}")));
        }
        steps.line(&format!("checked: SHA-256 as GitHub reports it, and it says {said}"));
    } else {
        steps.line("checked: SHA-256 as GitHub reports it");
    }
    steps.step("check", "done");

    steps.step("replace", "running");
    let old = beside(exe, "old");
    remove(&old);
    std::fs::rename(exe, &old).map_err(|error| steps.fail(&format!("cannot keep the old program as {}: {error}", old.display())))?;
    if let Err(error) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe);
        steps.doc["rolled_back"] = json!(true);
        return Err(steps.fail(&format!("cannot put the new program in place: {error}")));
    }
    steps.line(&format!("{} replaced; the old program is {}", exe.display(), old.display()));
    steps.step("replace", "done");
    steps.step("restart", "running");
    steps.line("restarting");
    Ok(())
}

/// A file, or an app's folder.
fn remove(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// The package of the Mac's app, one folder `MaaCPFS.app`, as the folder `new`. What a program downloads itself is not
/// in quarantine, so macOS does not ask again.
fn unpack_app(bytes: &[u8], name: &str, new: &Path) -> Result<(), String> {
    remove(new);
    std::fs::create_dir(new).map_err(|error| format!("cannot make {}: {error}", new.display()))?;
    let unpacked = (|| {
        let mut archive = tar::Archive::new(GzDecoder::new(bytes));
        for entry in archive.entries().map_err(|error| format!("{name}: {error}"))? {
            let mut entry = entry.map_err(|error| format!("{name}: {error}"))?;
            let path = entry.path().map_err(|error| format!("{name}: {error}"))?.into_owned();
            let Ok(inside) = path.strip_prefix("MaaCPFS.app") else { return Err(format!("{name} holds {} beside the app", path.display())) };
            if inside.as_os_str().is_empty() {
                continue;
            }
            let kind = entry.header().entry_type();
            if !(kind.is_dir() || kind.is_file()) || inside.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
                return Err(format!("{name} holds {}, which is not used", path.display()));
            }
            let target = new.join(inside);
            std::fs::create_dir_all(target.parent().unwrap_or(new)).map_err(|error| format!("cannot make a folder of {}: {error}", new.display()))?;
            entry.unpack(&target).map_err(|error| format!("{name}: {error}"))?;
        }
        if new.join(APP_PROGRAM).is_file() { Ok(()) } else { Err(format!("{name} holds no MaaCPFS.app/{APP_PROGRAM}")) }
    })();
    if unpacked.is_err() {
        remove(new);
    }
    unpacked
}

/// The program of a `tar.gz` package, or of the Windows portable zip, into `new`.
fn unpack(bytes: &[u8], name: &str, version: &str, new: &Path) -> Result<(), String> {
    if name.ends_with(".zip") {
        let wanted = format!("MaaCPFS-{version}-windows-{}/MaaCPFS.exe", windows_arch());
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|error| format!("{name}: {error}"))?;
        let mut entry = archive.by_name(&wanted).map_err(|_| format!("{name} holds no {wanted}"))?;
        let mut output = std::fs::File::create(new).map_err(|error| format!("cannot write {}: {error}", new.display()))?;
        std::io::copy(&mut entry, &mut output).map_err(|error| format!("{name}: {error}"))?;
        return Ok(());
    }
    let arch = std::env::consts::ARCH;
    let wanted = PathBuf::from(format!("maacpfs-{version}-linux-{arch}")).join("maacpfs");
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries().map_err(|error| format!("{name}: {error}"))? {
        let mut entry = entry.map_err(|error| format!("{name}: {error}"))?;
        let path = entry.path().map_err(|error| format!("{name}: {error}"))?.into_owned();
        if path.components().filter(|part| !matches!(part, std::path::Component::CurDir)).collect::<PathBuf>() == wanted && entry.header().entry_type().is_file() {
            let mut output = std::fs::File::create(new).map_err(|error| format!("cannot write {}: {error}", new.display()))?;
            std::io::copy(&mut entry, &mut output).map_err(|error| format!("{name}: {error}"))?;
            return Ok(());
        }
    }
    Err(format!("{name} holds no {}", wanted.display()))
}

/// At the start of the new program: an update that was restarting is done when this is its version.
pub fn after_start(data: &Path) {
    let mut stored = progress(data);
    if stored["status"] != "running" {
        return;
    }
    // Ended before it came to the restart (switched off during the download, say): without this it would count as
    // running for good, and no update could be started any more.
    let interrupted = stored["step"] != "restart";
    let done = !interrupted && stored["to"] == env!("CARGO_PKG_VERSION");
    stored["status"] = json!(if done { "done" } else { "failed" });
    stored["finished_at"] = json!(now());
    // With the installer, its replace step ends here as well.
    for step in stored["steps"].as_array_mut().into_iter().flatten() {
        if (step["name"] == "restart" && !interrupted) || ((done || interrupted) && step["state"] == "running") {
            step["state"] = json!(if done { "done" } else { "failed" });
        }
    }
    if interrupted {
        stored["reason"] = json!("MaaCPFS ended during the update");
    } else if !done {
        stored["reason"] = json!(format!("{} started instead of {}", env!("CARGO_PKG_VERSION"), stored["to"].as_str().unwrap_or_default()));
    }
    // The installer has done its work: one of every update would pile up in the downloads.
    if done && let Some(setup) = stored.as_object_mut().and_then(|stored| stored.remove("installer")) {
        let _ = std::fs::remove_file(setup.as_str().unwrap_or_default());
    }
    let _ = doc::write_json(&progress_path(data), &stored);
}

trait ReadJsonText {
    fn read_json_text(&mut self) -> Result<Value, String>;
}

impl ReadJsonText for ureq::Body {
    fn read_json_text(&mut self) -> Result<Value, String> {
        let text = self.with_config().limit(8 * 1024 * 1024).read_to_string().map_err(|error| error.to_string())?;
        serde_json::from_str(&text).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_next_start_makes_of_an_update() {
        let folder = tempfile::tempdir().unwrap();
        let after = |step: &str, to: &str| {
            let steps = json!([{"name": "download", "state": if step == "download" { "running" } else { "done" }}, {"name": "restart", "state": if step == "restart" { "running" } else { "pending" }}]);
            std::fs::create_dir_all(folder.path().join("cache")).unwrap();
            doc::write_json(&progress_path(folder.path()), &json!({"version": 1, "status": "running", "step": step, "to": to, "steps": steps, "reason": ""})).unwrap();
            after_start(folder.path());
            let stored = progress(folder.path());
            (stored["status"].clone(), stored["steps"][0]["state"].clone(), stored["steps"][1]["state"].clone())
        };
        assert_eq!(after("restart", env!("CARGO_PKG_VERSION")), (json!("done"), json!("done"), json!("done")));
        assert_eq!(after("restart", "99.0.0"), (json!("failed"), json!("done"), json!("failed")));
        assert_eq!(after("download", "99.0.0"), (json!("failed"), json!("failed"), json!("pending")), "switched off during the download: a new one can be started");
    }

    #[test]
    fn eligibility_by_kind() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(eligible(&Kind::Tarball(folder.path().join("maacpfs")))["ok"], true);
        assert_eq!(eligible(&Kind::Package)["ok"], false);
        assert_eq!(eligible(&Kind::AppImage(folder.path().join("MaaCPFS.AppImage")))["ok"], true);
        assert_eq!(asset(&Kind::AppImage(PathBuf::from("/a/MaaCPFS.AppImage")), "1.2.3").unwrap().0, format!("MaaCPFS-1.2.3-linux-{}.AppImage", std::env::consts::ARCH));
        assert_eq!(beside(Path::new("/a/MaaCPFS.AppImage"), "old"), Path::new("/a/MaaCPFS.AppImage.old"));
        assert_eq!(beside(Path::new("/a/maacpfs"), "new"), Path::new("/a/maacpfs.new"));
        assert_eq!(beside(Path::new("/a/MaaCPFS.exe"), "old"), Path::new("/a/MaaCPFS.old.exe"));
        let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x64" };
        assert_eq!(asset(&Kind::Portable(PathBuf::from("/a/MaaCPFS.exe")), "1.2.3").unwrap().0, format!("MaaCPFS-1.2.3-windows-{arch}.zip"));
        assert_eq!(asset(&Kind::Installer(PathBuf::from("/a/MaaCPFS.exe")), "1.2.3").unwrap().0, format!("MaaCPFS-1.2.3-windows-{arch}-setup.exe"));
        assert_eq!(eligible(&Kind::Installer(PathBuf::from("/a/MaaCPFS.exe")))["ok"], true);
        // The Mac's app: found by its program, replaced as a whole, not where macOS lets nobody write.
        assert_eq!(bundle_of(Path::new("/Applications/MaaCPFS.app/Contents/MacOS/MaaCPFS")), Some(PathBuf::from("/Applications/MaaCPFS.app")));
        assert_eq!(bundle_of(Path::new("/src/target/debug/maacpfs-app")), None);
        assert_eq!(asset(&Kind::App(PathBuf::from("/Applications/MaaCPFS.app")), "1.2.3").unwrap(), ("MaaCPFS-1.2.3-macos-universal.app.tar.gz".to_owned(), PathBuf::from("/Applications/MaaCPFS.app")));
        assert_eq!(beside(Path::new("/Applications/MaaCPFS.app"), "old"), Path::new("/Applications/MaaCPFS.app.old"), "not an app for macOS any more");
        assert_eq!(eligible(&Kind::App(folder.path().join("MaaCPFS.app")))["ok"], true);
        for place in ["/Volumes/MaaCPFS/MaaCPFS.app", "/private/var/folders/xy/T/AppTranslocation/0-1/d/MaaCPFS.app"] {
            assert!(eligible(&Kind::App(place.into()))["detail"].as_str().unwrap().contains("Applications folder"), "{place}");
        }
        assert_eq!(installer_waiting(folder.path()), None);
        assert_eq!(progress(folder.path()), Value::Null);
    }
}
