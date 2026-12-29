//! The MaaCore installation in the data folder (SPEC 4.2 and 4.4) and the lock its users share.
//!
//! `core/current` names the version folder in use; `core/<version>/` is MAA's package as unpacked, with our patched
//! library beside MAA's own under another name (`libMaaCore.maacpfs.so`), because MAA's libraries find each other in
//! their own folder. `hot/` is MaaResource, `cache/changed/` the tasks MAA's server changes between releases.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use super::{
    error::{ApiError, ApiResult},
    options::parse_version,
};
use crate::prepare::Installation;

/// The patched library's file name: MAA's with `.maacpfs` before the extension.
pub fn patched_file() -> String {
    let file = maacpfs_core::LIBRARY_FILE;
    match file.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.maacpfs.{extension}"),
        None => format!("{file}.maacpfs"),
    }
}

/// Beside the patched library: the number of its patch, for the time before a run has loaded it.
const PATCH_FILE: &str = "maacpfs-patch";
/// Beside it: what that library can do (its level), once a run has loaded it.
const LEVEL_FILE: &str = "maacpfs-level";
/// `core/waiting`: a version of MAA that is out while our library for it is not.
const WAITING_FILE: &str = "waiting";

/// MaaCore's version as this program names it: `v6.23.5-patch3` with our library, `v6.23.5` for MAA's own. MaaCore
/// itself always says `v6.23.5`: its version goes into the drop reports, and by the rules of versions a `-patch3` would
/// be older than the plain one.
pub fn full_version(version: &str, patch: Option<u32>) -> String {
    match patch {
        Some(0) => version.to_owned(),
        Some(patch) => format!("{version}-patch{patch}"),
        // Ours, installed before the number was kept, and not run yet.
        None => format!("{version}-patch"),
    }
}

/// The number noted for the patched library in this version's folder.
pub fn noted_patch(folder: &Path) -> Option<u32> {
    std::fs::read_to_string(folder.join(PATCH_FILE)).ok()?.trim().parse().ok().filter(|patch| *patch > 0)
}

/// Notes the number a library gave when it was loaded or downloaded.
pub fn note_patch(folder: &Path, patch: u32) {
    if patch > 0 && noted_patch(folder) != Some(patch) {
        let _ = super::doc::write_atomic(&folder.join(PATCH_FILE), patch.to_string().as_bytes());
    }
}

/// Before another library takes the place of the one the number was noted for.
pub fn forget_patch(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(PATCH_FILE));
    let _ = std::fs::remove_file(folder.join(LEVEL_FILE));
}

/// What the patched library in this version's folder can do, as it said when a run loaded it (`Library::level`).
pub fn noted_level(folder: &Path) -> Option<u32> {
    std::fs::read_to_string(folder.join(LEVEL_FILE)).ok()?.trim().parse().ok().filter(|level| *level > 0)
}

/// Notes the level a library gave when it was loaded.
pub fn note_level(folder: &Path, level: u32) {
    if level > 0 && noted_level(folder) != Some(level) {
        let _ = super::doc::write_atomic(&folder.join(LEVEL_FILE), level.to_string().as_bytes());
    }
}

/// The version of MAA that waits for our library, while an older one with our library is in use.
pub fn waiting(data: &Path) -> Option<String> {
    let version = std::fs::read_to_string(data.join("core").join(WAITING_FILE)).ok()?.trim().to_owned();
    let installed = installed(data)?;
    (installed.patched && parse_version(&version)? > parse_version(&installed.version)?).then_some(version)
}

pub fn set_waiting(data: &Path, version: Option<&str>) {
    let file = data.join("core").join(WAITING_FILE);
    match version {
        Some(version) => {
            let _ = super::doc::write_atomic(&file, version.as_bytes());
        }
        None => {
            let _ = std::fs::remove_file(file);
        }
    }
}

pub struct Installed {
    pub version: String,
    /// The library a run loads: the patched one when it is there, else MAA's own.
    pub library: PathBuf,
    pub patched: bool,
    pub installation: Installation,
}

impl Installed {
    /// The number of our patch: 0 for MAA's own library, None when it is not known yet.
    pub fn patch(&self) -> Option<u32> {
        if self.patched { noted_patch(&self.installation.core) } else { Some(0) }
    }

    /// What our patch in the installed library can do: 0 for MAA's own library, None when no run has loaded it yet.
    /// The libraries for MAA v6.23.5 have no level of their own: it is their patch number.
    pub fn level(&self) -> Option<u32> {
        if !self.patched {
            return Some(0);
        }
        noted_level(&self.installation.core).or_else(|| if self.version == "v6.23.5" { self.patch() } else { None })
    }

    pub fn full_version(&self) -> String {
        full_version(&self.version, self.patch())
    }
}

/// The installation in use, or None when MaaCore is not installed yet.
pub fn installed(data: &Path) -> Option<Installed> {
    let version = std::fs::read_to_string(data.join("core/current")).ok()?.trim().to_owned();
    if version.is_empty() || version.contains(['/', '\\']) || version.starts_with('.') {
        return None;
    }
    let core = data.join("core").join(&version);
    let own = core.join(maacpfs_core::LIBRARY_FILE);
    let patched = core.join(patched_file());
    let (library, is_patched) = if patched.is_file() {
        (patched, true)
    } else if own.is_file() {
        (own, false)
    } else {
        return None;
    };
    Some(Installed { version, library, patched: is_patched, installation: Installation { library: core.clone(), core, hot: data.join("hot"), changed: data.join("cache/changed") } })
}

pub fn not_installed() -> ApiError {
    ApiError::new(409, "MaaCore is not installed yet; install it under 设置 → 更新设置").code("core_missing")
}

/// Runs share the installation; an update takes it alone (maa-webui's installation lock, now inside one process).
#[derive(Default)]
pub struct InstallLock {
    state: Mutex<(usize, bool)>,
}

pub const RUNNING: &str = "a run is using the MaaCore installation; the update can start when it has ended";
pub const UPDATING: &str = "the MaaCore installation is being updated; start again when it has finished";

/// Held while a run uses the installation, or while an update changes it.
pub struct Held {
    lock: Arc<InstallLock>,
    exclusive: bool,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut state = self.lock.state.lock().expect("install lock");
        if self.exclusive {
            state.1 = false;
        } else {
            state.0 -= 1;
        }
    }
}

impl InstallLock {
    pub fn share(self: &Arc<Self>) -> ApiResult<Held> {
        let mut state = self.state.lock().expect("install lock");
        if state.1 {
            return Err(ApiError::conflict(UPDATING));
        }
        state.0 += 1;
        Ok(Held { lock: self.clone(), exclusive: false })
    }

    /// Whether an update holds the installation now.
    pub fn updating(&self) -> bool {
        self.state.lock().expect("install lock").1
    }

    pub fn exclusive(self: &Arc<Self>) -> ApiResult<Held> {
        let mut state = self.state.lock().expect("install lock");
        if state.1 {
            return Err(ApiError::conflict(UPDATING));
        }
        if state.0 > 0 {
            return Err(ApiError::conflict(RUNNING));
        }
        state.1 = true;
        Ok(Held { lock: self.clone(), exclusive: true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_patched_library_wins_when_it_is_there() {
        let folder = tempfile::tempdir().unwrap();
        assert!(installed(folder.path()).is_none());
        std::fs::create_dir_all(folder.path().join("core/v6.23.5")).unwrap();
        std::fs::write(folder.path().join("core/current"), "v6.23.5\n").unwrap();
        assert!(installed(folder.path()).is_none(), "no library yet");
        std::fs::write(folder.path().join("core/v6.23.5").join(maacpfs_core::LIBRARY_FILE), "").unwrap();
        let own = installed(folder.path()).unwrap();
        assert!(!own.patched);
        assert_eq!(own.installation.hot, folder.path().join("hot"));
        std::fs::write(folder.path().join("core/v6.23.5").join(patched_file()), "").unwrap();
        let patched = installed(folder.path()).unwrap();
        assert!(patched.patched && patched.library.ends_with(patched_file()));
        assert_eq!((own.full_version(), patched.patch(), patched.full_version()), ("v6.23.5".into(), None, "v6.23.5-patch".into()), "its number is not known yet");
        note_patch(&patched.installation.core, 3);
        assert_eq!(patched.full_version(), "v6.23.5-patch3");
        // A newer version of MAA waits only while ours is in use and older.
        assert_eq!(waiting(folder.path()), None);
        for (version, waits) in [("v6.24.0", true), ("v6.23.5", false), ("v6.9.0", false), ("x", false)] {
            set_waiting(folder.path(), Some(version));
            assert_eq!(waiting(folder.path()), waits.then(|| version.to_owned()));
        }
        set_waiting(folder.path(), Some("v6.24.0"));
        std::fs::remove_file(&patched.library).unwrap();
        assert_eq!(waiting(folder.path()), None, "MAA's own library is in use");
        set_waiting(folder.path(), None);
        assert!(!folder.path().join("core/waiting").exists());
        std::fs::write(folder.path().join("core/current"), "../elsewhere").unwrap();
        assert!(installed(folder.path()).is_none());
    }

    #[test]
    fn runs_share_and_an_update_waits() {
        let lock = Arc::new(InstallLock::default());
        let first = lock.share().unwrap();
        let second = lock.share().unwrap();
        assert_eq!(lock.exclusive().err().unwrap().message, RUNNING);
        drop((first, second));
        let update = lock.exclusive().unwrap();
        assert_eq!(lock.share().err().unwrap().message, UPDATING);
        drop(update);
        assert!(lock.share().is_ok());
    }
}
