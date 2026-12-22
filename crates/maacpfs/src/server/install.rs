//! The MaaCore installation in the data folder (SPEC 4.2 and 4.4) and the lock its users share.
//!
//! `core/current` names the version folder in use; `core/<version>/` is MAA's package as unpacked, with our patched
//! library beside MAA's own under another name (`libMaaCore.maacpfs.so`), because MAA's libraries find each other in
//! their own folder. `hot/` is MaaResource, `cache/changed/` the tasks MAA's server changes between releases.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use super::error::{ApiError, ApiResult};
use crate::prepare::Installation;

/// The patched library's file name: MAA's with `.maacpfs` before the extension.
pub fn patched_file() -> String {
    let file = maacpfs_core::LIBRARY_FILE;
    match file.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.maacpfs.{extension}"),
        None => format!("{file}.maacpfs"),
    }
}

pub struct Installed {
    pub version: String,
    /// The library a run loads: the patched one when it is there, else MAA's own.
    pub library: PathBuf,
    pub patched: bool,
    pub installation: Installation,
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
    ApiError::new(409, "MaaCore is not installed yet; install it under 设置 → 软件更新").code("core_missing")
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
