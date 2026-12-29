//! Updates of MaaCore and the resources (SPEC 4.4), in place of `maa install`, `maa update` and `maa hot-update`:
//!
//! - `core`: the version of `stable.json` (api.maa.plus); MAA's package for this system from its GitHub release,
//!   checked against the SHA-256 digest GitHub reports, unpacked into `core/<version>/`; our patched library from
//!   this project's release `maacore-<version>` beside it; then `core/current` switched. The number of the patch is in
//!   the name of our file, and a newer one replaces the library of the version in use. While our library is in use, a
//!   version of MAA without one is not installed by itself (SPEC 9.4): it waits, and the page says so; `core-vanilla`
//!   takes it as MAA publishes it. The version before stays for going back.
//! - `hot-update`: the tasks MAA's server changes between releases (`cache/changed/`, six files by ETag, as maa-cli
//!   fetches them), and MaaResource (`hot/`, GitHub's archive of its main branch when its `version.json` is newer,
//!   as MAA's GUI takes it), swapped in whole.
//!
//! Everything blocks: an update runs on a thread of its own, saying what it does through `say` and giving up when
//! `stopped` says so.

use std::{
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use flate2::read::GzDecoder;
use jiff::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{device, doc, install, log::Level, options::parse_version};

/// The largest download accepted: MAA's packages are 190 to 300 MiB.
const MAX_DOWNLOAD: u64 = 1024 * 1024 * 1024;
/// Downloads from this size on say how far they are.
const PROGRESS_FROM: u64 = 32 * 1024 * 1024;
/// The changed tasks are fetched before a run at most this often (maa-cli's check interval).
pub const CHANGED_INTERVAL: Duration = Duration::from_secs(600);
/// How long a run waits for each of their files, twice at most: then it starts with the ones from before.
pub const CHANGED_LIMIT: Duration = Duration::from_secs(10);
const RETRY_PAUSE: Duration = Duration::from_secs(1);
/// The six files of the changed tasks: where they are fetched from below `<maa_api>/resource/` and kept below
/// `cache/changed/resource/` (maa-cli's RESOURCE_TARGETS).
const CHANGED_TARGETS: [&str; 6] = ["", "platform_diff/iOS/resource", "global/YoStarEN/resource", "global/YoStarJP/resource", "global/YoStarKR/resource", "global/txwy/resource"];
/// The last one is the user's own word that MAA's version may come without our library.
pub const TARGETS: [&str; 4] = ["hot-update", "core", "all", "core-vanilla"];

/// Where updates come from; `update_sources` in server.json may change any of them.
#[derive(Clone, Debug)]
pub struct Sources {
    pub maa_api: String,
    pub github_api: String,
    pub maa_repo: String,
    pub own_repo: String,
    pub resource_zip: String,
    pub resource_version: String,
    /// Google's platform-tools (adb), for Windows and macOS: `<this>/platform-tools-latest-<system>.zip`.
    pub platform_tools: String,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            maa_api: "https://api.maa.plus/MaaAssistantArknights/api".into(),
            github_api: "https://api.github.com".into(),
            maa_repo: "MaaAssistantArknights/MaaAssistantArknights".into(),
            own_repo: env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/").into(),
            resource_zip: "https://github.com/MaaAssistantArknights/MaaResource/archive/refs/heads/main.zip".into(),
            resource_version: "https://raw.githubusercontent.com/MaaAssistantArknights/MaaResource/main/resource/version.json".into(),
            platform_tools: "https://dl.google.com/android/repository".into(),
        }
    }
}

impl Sources {
    pub fn load(stored: &Value) -> Self {
        let mut sources = Self::default();
        for (key, value) in [
            ("maa_api", &mut sources.maa_api),
            ("github_api", &mut sources.github_api),
            ("maa_repo", &mut sources.maa_repo),
            ("own_repo", &mut sources.own_repo),
            ("resource_zip", &mut sources.resource_zip),
            ("resource_version", &mut sources.resource_version),
            ("platform_tools", &mut sources.platform_tools),
        ] {
            if let Some(text) = stored[key].as_str().filter(|text| !text.is_empty()) {
                *value = text.trim_end_matches('/').to_owned();
            }
        }
        sources
    }
}

/// MAA's package for this system, and the name of the system in our patched library's file.
pub fn system() -> Option<(&'static str, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => ("linux-x86_64.tar.gz", "linux-x86_64"),
        ("linux", "aarch64") => ("linux-aarch64.tar.gz", "linux-aarch64"),
        ("windows", "x86_64") => ("win-x64.zip", "win-x64"),
        ("windows", "aarch64") => ("win-arm64.zip", "win-arm64"),
        ("macos", _) => ("macos-runtime-universal.zip", "macos-universal"),
        _ => return None,
    })
}

/// Our library as this project's release has it.
struct Published {
    /// The number of its patch, None for a file without one in its name.
    patch: Option<u32>,
    name: String,
    address: String,
    digest: String,
    size: u64,
}

/// The SHA-256 GitHub reports for a release's file.
fn asset_digest(asset: &Value) -> Option<String> {
    asset["digest"].as_str().and_then(|digest| digest.strip_prefix("sha256:")).filter(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())).map(str::to_ascii_lowercase)
}

/// Why an update ended early.
#[derive(Debug, PartialEq)]
pub enum Stop {
    Stopped,
    Failed(String),
}

type Step<T> = Result<T, Stop>;

fn failed(text: impl Into<String>) -> Stop {
    Stop::Failed(text.into())
}

/// The MAA release this program is made for (`core-patch/base`): its page, its task settings and its patch to MaaCore
/// were written against it.
pub fn base() -> &'static str {
    include_str!("../../../../core-patch/base").trim()
}

/// The MaaCore to install: MAA's stable release, or the release this program is made for while that one is newer,
/// which it is when it is one of MAA's pre-releases. Later pre-releases of MAA are not followed: the program stays on
/// its own until a stable release reaches it.
pub fn wanted(stable: &str) -> &str {
    if parse_version(stable) >= parse_version(base()) { stable } else { base() }
}

/// Whether an installed MaaCore is older than the release this program is made for: its page then offers what that
/// MaaCore does not know yet.
pub fn older_than_base(version: &str) -> bool {
    parse_version(version).is_some_and(|version| Some(version) < parse_version(base()))
}

/// A version tag as MAA writes it (`v6.23.5`, `v6.24.0-beta.1`), safe as a folder name.
pub fn is_version(text: &str) -> bool {
    text.starts_with('v') && text.len() <= 64 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-".contains(&byte)) && parse_version(text).is_some()
}

pub struct Updater<'a> {
    pub data: &'a Path,
    pub sources: &'a Sources,
    pub say: &'a (dyn Fn(Level, &str) + Sync),
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

fn agent() -> ureq::Agent {
    agent_with(|config| config)
}

type AgentConfig = ureq::config::ConfigBuilder<ureq::typestate::AgentScope>;

fn agent_with(change: impl FnOnce(AgentConfig) -> AgentConfig) -> ureq::Agent {
    change(ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(30))).timeout_recv_response(Some(Duration::from_secs(60))).timeout_recv_body(Some(Duration::from_secs(3600))).http_status_as_error(false).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION")))).build().into()
}

/// Why one of the changed tasks' files was not fetched.
enum Missed {
    /// Nothing came, or not all of it: worth another try.
    NoAnswer(String),
    /// The server answered with something else, or the file could not be kept.
    Refused(String),
}

fn mib(bytes: u64) -> String {
    format!("{:.0} MiB", bytes as f64 / 1024.0 / 1024.0)
}

/// A relative path inside an archive, without `..` or a root; None for anything else.
fn safe_path(path: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => clean.push(name),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}

impl Updater<'_> {
    fn check(&self) -> Step<()> {
        if (self.stopped)() { Err(Stop::Stopped) } else { Ok(()) }
    }

    fn info(&self, text: &str) {
        (self.say)(Level::Info, text);
    }

    fn get_json(&self, url: &str, what: &str) -> Step<Option<Value>> {
        self.check()?;
        let mut response = agent().get(url).header("Accept", "application/json").call().map_err(|error| failed(format!("{what}: {error}")))?;
        match response.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(failed(format!("{what}: HTTP {status}"))),
        }
        let text = response.body_mut().with_config().limit(16 * 1024 * 1024).read_to_string().map_err(|error| failed(format!("{what}: {error}")))?;
        serde_json::from_str(&text).map(Some).map_err(|_| failed(format!("{what}: not JSON")))
    }

    /// The SHA-256 GitHub reports for an asset of a release, with the asset's address; None when the release or the
    /// asset is not there.
    fn github_asset(&self, repo: &str, tag: &str, name: &str) -> Step<Option<(String, Option<String>, u64)>> {
        let url = format!("{}/repos/{repo}/releases/tags/{tag}", self.sources.github_api);
        let Some(release) = self.get_json(&url, &format!("the release {tag} of {repo}"))? else { return Ok(None) };
        let Some(asset) = release["assets"].as_array().into_iter().flatten().find(|asset| asset["name"] == name) else { return Ok(None) };
        let digest = asset_digest(asset);
        let address = asset["browser_download_url"].as_str().unwrap_or_default().to_owned();
        Ok(Some((address, digest, asset["size"].as_u64().unwrap_or(0))))
    }

    /// Downloads to `to`, checking the SHA-256 on the way; progress lines at each quarter of a large file.
    fn download(&self, url: &str, to: &Path, sha256: &str, size: u64, label: &str) -> Step<()> {
        self.check()?;
        if size > PROGRESS_FROM {
            self.info(&format!("downloading {label} ({})", mib(size)));
        }
        let mut response = agent().get(url).call().map_err(|error| failed(format!("{label}: {error}")))?;
        if response.status() != 200 {
            return Err(failed(format!("{label}: HTTP {}", response.status())));
        }
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(|error| failed(format!("cannot make {}: {error}", folder.display())))?;
        }
        let mut file = File::create(to).map_err(|error| failed(format!("cannot write {}: {error}", to.display())))?;
        let mut reader = response.body_mut().with_config().limit(MAX_DOWNLOAD).reader();
        let mut hasher = Sha256::new();
        let (mut done, mut quarter) = (0u64, 0u64);
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            self.check()?;
            let read = reader.read(&mut buffer).map_err(|error| failed(format!("{label}: {error}")))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read]).map_err(|error| failed(format!("cannot write {}: {error}", to.display())))?;
            done += read as u64;
            if size > PROGRESS_FROM && done * 4 / size > quarter && done < size {
                quarter = done * 4 / size;
                self.info(&format!("downloading {label}: {}% ({} of {})", quarter * 25, mib(done), mib(size)));
            }
        }
        file.sync_all().map_err(|error| failed(format!("cannot write {}: {error}", to.display())))?;
        let found = hex(&hasher.finalize());
        if found != sha256 {
            return Err(failed(format!("{label}: the SHA-256 does not match the one GitHub reports ({found} instead of {sha256})")));
        }
        Ok(())
    }

    // MaaCore ---------------------------------------------------------------------------------------------------

    /// MaaCore, for the targets `core`, `all` and `core-vanilla` (`vanilla`: also without our library).
    pub fn core(&self, vanilla: bool) -> Step<()> {
        let (package_suffix, system) = system().ok_or_else(|| failed(format!("MAA publishes no package for {} on {}", std::env::consts::OS, std::env::consts::ARCH)))?;
        let stable = self.get_json(&format!("{}/version/stable.json", self.sources.maa_api), "MAA's version")?.ok_or_else(|| failed("MAA's version: not found"))?;
        let stable = stable["version"].as_str().filter(|version| is_version(version)).ok_or_else(|| failed("MAA's version: no version in stable.json"))?.to_owned();
        let version = wanted(&stable).to_owned();
        let installed = install::installed(self.data);
        let current = installed.as_ref().map(|installed| installed.version.clone());
        let folder = self.data.join("core").join(&version);
        if current.as_deref() == Some(version.as_str()) {
            self.newer_patch(&version, system)?;
            install::set_waiting(self.data, None);
            self.info(&format!("MaaCore {} is the newest", self.installed_version()));
            self.prune(Some(&version), None);
            return Ok(());
        }
        if version != stable {
            self.info(&format!("MAA's stable release is {stable}; this MaaCPFS is made for {version} and looks for that one"));
        }
        let published = self.published(&version, system)?;
        if let (Some(installed), None, false) = (installed.as_ref().filter(|installed| installed.patched), &published, vanilla) {
            // Nothing is downloaded for a version that would not be used; the one in use may still get a newer patch.
            self.newer_patch(&installed.version, system)?;
            install::set_waiting(self.data, Some(&version));
            (self.say)(Level::Warn, &format!("MaaCore {version} is out, but MaaCPFS's patch is not ready for it; {} stays in use", self.installed_version()));
            self.prune(Some(&installed.version), None);
            return Ok(());
        }
        if folder.join(maacpfs_core::LIBRARY_FILE).is_file() {
            self.info(&format!("MaaCore {version} is unpacked already"));
        } else {
            let name = format!("MAA-{version}-{package_suffix}");
            let (address, digest, size) = self.github_asset(&self.sources.maa_repo, &version, &name)?.ok_or_else(|| failed(format!("{name} is not in MAA's release {version}")))?;
            let digest = digest.ok_or_else(|| failed(format!("GitHub reports no SHA-256 for {name}; not installed")))?;
            let download = self.data.join("cache/download").join(&name);
            let result = self.download(&address, &download, &digest, size, &name).and_then(|()| {
                self.info(&format!("{name}: SHA-256 checked; unpacking"));
                self.unpack_package(&download, &folder)
            });
            let _ = std::fs::remove_file(&download);
            result?;
        }
        if let Some(published) = &published {
            self.patched_library(&version, published)?;
        }
        doc::write_atomic(&self.data.join("core/current"), version.as_bytes()).map_err(|error| failed(format!("cannot switch core/current: {error}")))?;
        install::set_waiting(self.data, None);
        self.info(&format!("MaaCore {} is installed{}", self.installed_version(), if published.is_some() { "" } else { " as MAA publishes it: 库存合成 and the crafting of 牛杂 are not available until MaaCPFS's patch is ready for it" }));
        self.prune(Some(&version), current.as_deref());
        Ok(())
    }

    fn installed_version(&self) -> String {
        install::installed(self.data).map(|installed| installed.full_version()).unwrap_or_default()
    }

    /// The newest of our libraries for this version and system: `MaaCore-v6.23.5-patch3-maacpfs-linux-x86_64.gz`. The
    /// same file without a number in its name is there for the programs up to 0.1.12, and counts when it is alone.
    fn published(&self, version: &str, system: &str) -> Step<Option<Published>> {
        let tag = format!("maacore-{version}");
        let Some(release) = self.get_json(&format!("{}/repos/{}/releases/tags/{tag}", self.sources.github_api, self.sources.own_repo), &format!("the release {tag}"))? else { return Ok(None) };
        let (start, end) = (format!("MaaCore-{version}-"), format!("maacpfs-{system}.gz"));
        let newest = release["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|asset| {
                let middle = asset["name"].as_str()?.strip_prefix(&start)?.strip_suffix(&end)?;
                let patch = if middle.is_empty() { None } else { Some(middle.strip_prefix("patch")?.strip_suffix('-')?.parse::<u32>().ok()?) };
                Some((patch, asset))
            })
            .max_by_key(|(patch, _)| *patch);
        let Some((patch, asset)) = newest else { return Ok(None) };
        let name = asset["name"].as_str().unwrap_or_default().to_owned();
        let digest = asset_digest(asset).ok_or_else(|| failed(format!("GitHub reports no SHA-256 for {name}; not installed")))?;
        Ok(Some(Published { patch, name, address: asset["browser_download_url"].as_str().unwrap_or_default().to_owned(), digest, size: asset["size"].as_u64().unwrap_or(0) }))
    }

    /// The newest of our libraries for the version in use. A newer patch is a bonus: MaaCore is there and works, so what
    /// goes wrong is a warning, and the next update tries again.
    fn newer_patch(&self, version: &str, system: &str) -> Step<()> {
        let published = match self.published(version, system) {
            Ok(Some(published)) => published,
            Ok(None) => return Ok(()),
            Err(Stop::Failed(reason)) => {
                (self.say)(Level::Warn, &format!("whether there is a newer patch could not be checked: {reason}"));
                return Ok(());
            }
            Err(stopped) => return Err(stopped),
        };
        match self.patched_library(version, &published) {
            Err(Stop::Failed(reason)) => {
                (self.say)(Level::Warn, &format!("the newer patch could not be installed; {} stays in use: {reason}", self.installed_version()));
                Ok(())
            }
            done => done,
        }
    }

    /// Our library beside MAA's, when it is missing or older than the published one.
    fn patched_library(&self, version: &str, published: &Published) -> Step<()> {
        let folder = self.data.join("core").join(version);
        let target = folder.join(install::patched_file());
        if target.is_file() && !published.patch.is_some_and(|newest| install::noted_patch(&folder).is_none_or(|here| here < newest)) {
            return Ok(());
        }
        let name = &published.name;
        let download = self.data.join("cache/download").join(name);
        let result = self.download(&published.address, &download, &published.digest, published.size, name).and_then(|()| {
            let partial = folder.join(format!("{}.partial", install::patched_file()));
            let mut input = GzDecoder::new(File::open(&download).map_err(|error| failed(format!("{name}: {error}")))?);
            let mut output = File::create(&partial).map_err(|error| failed(format!("cannot write {}: {error}", partial.display())))?;
            std::io::copy(&mut (&mut input).take(MAX_DOWNLOAD), &mut output).map_err(|error| failed(format!("{name}: {error}")))?;
            output.sync_all().map_err(|error| failed(format!("cannot write {}: {error}", partial.display())))?;
            drop(output);
            std::fs::rename(&partial, &target).map_err(|error| failed(format!("cannot write {}: {error}", target.display())))
        });
        let _ = std::fs::remove_file(&download);
        result?;
        install::forget_patch(&folder);
        if let Some(patch) = published.patch {
            install::note_patch(&folder, patch);
        }
        self.info(&format!("MaaCPFS's library {} is in place (SHA-256 checked)", install::full_version(version, published.patch)));
        Ok(())
    }

    /// MAA's package into `folder`, through `<folder>.partial` so that a folder that exists is complete.
    fn unpack_package(&self, archive: &Path, folder: &Path) -> Step<()> {
        let partial = folder.with_extension("partial");
        let _ = std::fs::remove_dir_all(&partial);
        std::fs::create_dir_all(&partial).map_err(|error| failed(format!("cannot make {}: {error}", partial.display())))?;
        let name = archive.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let result = if name.ends_with(".zip") { self.unpack_zip(archive, &partial, self.top_folder(archive).as_deref()) } else { self.unpack_tar_gz(archive, &partial) };
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(error);
        }
        if !partial.join(maacpfs_core::LIBRARY_FILE).is_file() {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(failed(format!("{name} holds no {}", maacpfs_core::LIBRARY_FILE)));
        }
        let _ = std::fs::remove_dir_all(folder);
        std::fs::rename(&partial, folder).map_err(|error| failed(format!("cannot make {}: {error}", folder.display())))
    }

    fn unpack_tar_gz(&self, archive: &Path, into: &Path) -> Step<()> {
        let file = File::open(archive).map_err(|error| failed(format!("{}: {error}", archive.display())))?;
        let mut tar = tar::Archive::new(GzDecoder::new(file));
        for entry in tar.entries().map_err(|error| failed(format!("the package cannot be read: {error}")))? {
            self.check()?;
            let mut entry = entry.map_err(|error| failed(format!("the package cannot be read: {error}")))?;
            let path = entry.path().map_err(|error| failed(format!("the package cannot be read: {error}")))?.into_owned();
            let kind = entry.header().entry_type();
            if kind.is_dir() && safe_path(&path).is_none() {
                continue; // `./`
            }
            let Some(relative) = safe_path(&path) else {
                return Err(failed(format!("the package holds a path outside its folder ({}); not installed", path.display())));
            };
            let target = into.join(&relative);
            if kind.is_dir() {
                std::fs::create_dir_all(&target).map_err(|error| failed(format!("cannot make {}: {error}", target.display())))?;
            } else if kind.is_file() {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| failed(format!("cannot make {}: {error}", parent.display())))?;
                }
                let mut output = File::create(&target).map_err(|error| failed(format!("cannot write {}: {error}", target.display())))?;
                std::io::copy(&mut entry, &mut output).map_err(|error| failed(format!("the package cannot be read: {error}")))?;
                #[cfg(unix)]
                if entry.header().mode().is_ok_and(|mode| mode & 0o111 != 0) {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
                }
            } else {
                return Err(failed(format!("the package holds a link or a special file ({}); not installed", path.display())));
            }
        }
        Ok(())
    }

    /// A zip archive into `into`; with `only`, the entries below that folder of the archive, without it.
    /// The folder a package keeps everything in, when it is named as the package: MAA's for macOS is.
    fn top_folder(&self, archive: &Path) -> Option<PathBuf> {
        let zip = zip::ZipArchive::new(File::open(archive).ok()?).ok()?;
        let folder = archive.file_stem()?.to_str()?.to_owned();
        let inside = format!("{folder}/");
        zip.file_names().all(|name| name.is_ok_and(|name| name.starts_with(&inside))).then(|| PathBuf::from(folder))
    }

    fn unpack_zip(&self, archive: &Path, into: &Path, only: Option<&Path>) -> Step<()> {
        let file = File::open(archive).map_err(|error| failed(format!("{}: {error}", archive.display())))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|error| failed(format!("the archive cannot be read: {error}")))?;
        for index in 0..zip.len() {
            self.check()?;
            let mut entry = zip.by_index(index).map_err(|error| failed(format!("the archive cannot be read: {error}")))?;
            let Some(path) = entry.enclosed_name() else {
                return Err(failed(format!("the archive holds a path outside its folder ({}); not used", entry.name_raw().escape_ascii())));
            };
            let relative = match only {
                Some(prefix) => match path.strip_prefix(prefix) {
                    Ok(rest) if !rest.as_os_str().is_empty() => rest.to_owned(),
                    _ => continue,
                },
                None => path,
            };
            if relative.file_name().is_some_and(|name| name == ".gitignore") {
                continue;
            }
            let target = into.join(&relative);
            if entry.is_dir() {
                std::fs::create_dir_all(&target).map_err(|error| failed(format!("cannot make {}: {error}", target.display())))?;
            } else if entry.is_symlink() {
                // MAA's package for macOS links libraries to their names without a version: to a plain name beside the
                // link, and nothing else is followed.
                let mut name = String::new();
                let _ = entry.read_to_string(&mut name);
                let plain = Path::new(&name).components().count() == 1 && matches!(Path::new(&name).components().next(), Some(Component::Normal(_)));
                #[cfg(unix)]
                if plain {
                    std::os::unix::fs::symlink(&name, &target).map_err(|error| failed(format!("cannot write {}: {error}", target.display())))?;
                    continue;
                }
                let _ = plain;
                return Err(failed(format!("the archive holds a link ({}); not used", relative.display())));
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| failed(format!("cannot make {}: {error}", parent.display())))?;
                }
                let mut output = File::create(&target).map_err(|error| failed(format!("cannot write {}: {error}", target.display())))?;
                std::io::copy(&mut entry, &mut output).map_err(|error| failed(format!("the archive cannot be read: {error}")))?;
                #[cfg(unix)]
                if entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
        Ok(())
    }

    /// Keeps the version in use and the one before it; removes the others and what an update cut short left.
    fn prune(&self, current: Option<&str>, before: Option<&str>) {
        let core = self.data.join("core");
        let Ok(entries) = std::fs::read_dir(&core) else { return };
        // The one before: given, else the newest other complete version.
        let mut others: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.path().is_dir() {
                continue;
            }
            if name.ends_with(".partial") {
                let _ = std::fs::remove_dir_all(entry.path());
            } else if Some(name.as_str()) != current && is_version(&name) {
                others.push(name);
            }
        }
        others.sort_by_key(|name| std::cmp::Reverse(parse_version(name)));
        let before = before.map(str::to_owned).or_else(|| others.first().cloned());
        for name in others {
            if Some(&name) != before.as_ref() {
                let _ = std::fs::remove_dir_all(core.join(&name));
                self.info(&format!("removed MaaCore {name}"));
            }
        }
    }

    // Resources -------------------------------------------------------------------------------------------------

    /// The `hot-update` target: the changed tasks, then MaaResource.
    /// 更新 MaaCore: the first one also installs the resources (MaaResource and the changed tasks), as MAA's own
    /// installer comes with them. Without them every task added since MaaCore's release is missing, an event's
    /// mini-game for one (seen 2026-12-22: BlackFlowTemporary@Begin refused by 牛杂).
    pub fn core_target(&self, vanilla: bool) -> Step<()> {
        self.core(vanilla)?;
        self.adb_tools()?;
        if !self.data.join("hot/resource/version.json").is_file() {
            self.info("the resources are not installed yet: installing them as well");
            return self.hot_update();
        }
        Ok(())
    }

    /// Google's adb (platform-tools) into `tools/platform-tools/` on Windows and macOS, once, when there is no adb
    /// on the PATH: MAA's GUI fetches the same. A connection's own adb (an emulator's) is still used first
    /// (`device::adb_of`). Linux has adb from its packages. A failure is a warning: a device may need no adb of ours.
    fn adb_tools(&self) -> Step<()> {
        let system = match std::env::consts::OS {
            "windows" => "windows",
            "macos" => "darwin",
            _ => return Ok(()),
        };
        if device::resolve("adb").is_some() || self.data.join("tools/platform-tools").join(device::ADB_FILE).is_file() {
            return Ok(());
        }
        let download = self.data.join("cache/download/platform-tools.zip");
        let partial = self.data.join("tools/platform-tools.partial");
        self.info("no adb found: downloading Google's platform-tools");
        let result = self.fetch(&format!("{}/platform-tools-latest-{system}.zip", self.sources.platform_tools), &download, "platform-tools").and_then(|()| {
            let _ = std::fs::remove_dir_all(&partial);
            self.unpack_zip(&download, &partial, Some(Path::new("platform-tools")))
        });
        let _ = std::fs::remove_file(&download);
        let placed = result.and_then(|()| {
            if !partial.join(device::ADB_FILE).is_file() {
                return Err(failed(format!("platform-tools: the archive holds no {}", device::ADB_FILE)));
            }
            let folder = self.data.join("tools/platform-tools");
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::rename(&partial, &folder).map_err(|error| failed(format!("cannot put platform-tools in place: {error}")))
        });
        match placed {
            Ok(()) => self.info(&format!("adb installed: {}", self.data.join("tools").join("platform-tools").join(device::ADB_FILE).display())),
            Err(Stop::Stopped) => return Err(Stop::Stopped),
            Err(Stop::Failed(reason)) => {
                let _ = std::fs::remove_dir_all(&partial);
                (self.say)(Level::Warn, &format!("adb: {reason}"));
            }
        }
        Ok(())
    }

    /// A file of no known digest from an HTTPS address, stopping when asked.
    fn fetch(&self, url: &str, to: &Path, what: &str) -> Step<()> {
        self.check()?;
        let mut response = agent().get(url).call().map_err(|error| failed(format!("{what}: {error}")))?;
        if response.status() != 200 {
            return Err(failed(format!("{what}: HTTP {}", response.status())));
        }
        std::fs::create_dir_all(to.parent().expect("a folder")).map_err(|error| failed(format!("cannot make the download folder: {error}")))?;
        let mut file = File::create(to).map_err(|error| failed(format!("cannot write {}: {error}", to.display())))?;
        let mut reader = response.body_mut().with_config().limit(MAX_DOWNLOAD).reader();
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            self.check()?;
            let read = reader.read(&mut buffer).map_err(|error| failed(format!("{what}: {error}")))?;
            if read == 0 {
                return Ok(());
            }
            file.write_all(&buffer[..read]).map_err(|error| failed(format!("cannot write {}: {error}", to.display())))?;
        }
    }

    pub fn hot_update(&self) -> Step<()> {
        let (updated, problems) = self.changed_tasks();
        for problem in &problems {
            (self.say)(Level::Warn, &format!("changed tasks: {problem}"));
        }
        self.check()?;
        if problems.len() < CHANGED_TARGETS.len() {
            self.info(&if updated == 0 { "changed tasks: up to date".to_owned() } else { format!("changed tasks: {updated} of {} files updated", CHANGED_TARGETS.len()) });
        }
        self.maa_resource()
    }

    /// The six files of the changed tasks by ETag; how many changed, and the problems.
    pub fn changed_tasks(&self) -> (usize, Vec<String>) {
        self.fetch_changed(&agent(), 1)
    }

    /// The same before a run, which must not wait for a server that does not answer: each file gets `limit` for all of
    /// it (they are some KB) and one more try, and the first one without an answer ends it.
    pub fn changed_tasks_quick(&self, limit: Duration) -> (usize, Vec<String>) {
        self.fetch_changed(&agent_with(|config| config.timeout_global(Some(limit))), 2)
    }

    /// With more than one try, a file that gets no answer in all of them ends it: the server is not there.
    fn fetch_changed(&self, agent: &ureq::Agent, tries: usize) -> (usize, Vec<String>) {
        let (mut updated, mut problems) = (0, Vec::new());
        'files: for target in CHANGED_TARGETS {
            for left in (0..tries).rev() {
                if (self.stopped)() {
                    break 'files;
                }
                match self.changed_file(agent, target) {
                    Ok(changed) => updated += usize::from(changed),
                    Err(Missed::NoAnswer(_)) if left > 0 => {
                        std::thread::sleep(RETRY_PAUSE);
                        continue;
                    }
                    Err(missed) => {
                        let gone = tries > 1 && matches!(missed, Missed::NoAnswer(_));
                        let (Missed::NoAnswer(why) | Missed::Refused(why)) = missed;
                        problems.push(why);
                        if gone {
                            break 'files;
                        }
                    }
                }
                break;
            }
        }
        let _ = doc::write_json(&self.data.join("cache/changed/checked.json"), &json!({"at": Timestamp::now().to_string()}));
        (updated, problems)
    }

    /// One of the six files: whether it has changed.
    fn changed_file(&self, agent: &ureq::Agent, target: &str) -> Result<bool, Missed> {
        let name = if target.is_empty() { "tasks.json" } else { target };
        let url = if target.is_empty() { format!("{}/resource/tasks.json", self.sources.maa_api) } else { format!("{}/resource/{target}/tasks.json", self.sources.maa_api) };
        let file = self.data.join("cache/changed/resource").join(target).join("tasks/tasks.json");
        let tag_file = file.with_extension("json.etag");
        let mut request = agent.get(&url);
        if file.is_file()
            && let Ok(tag) = std::fs::read_to_string(&tag_file)
        {
            request = request.header("If-None-Match", tag.trim());
        }
        let mut response = request.call().map_err(|error| Missed::NoAnswer(format!("{name}: {error}")))?;
        match response.status().as_u16() {
            304 => return Ok(false),
            200 => {}
            status => return Err(Missed::Refused(format!("{name}: HTTP {status}"))),
        }
        let tag = response.headers().get("etag").and_then(|value| value.to_str().ok()).map(str::to_owned);
        let text = response.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().map_err(|_| Missed::NoAnswer(format!("{name}: the answer could not be read")))?;
        if !serde_json::from_str::<Value>(&text).is_ok_and(|parsed| parsed.is_object()) {
            return Err(Missed::Refused(format!("{name}: not a task file")));
        }
        doc::write_atomic(&file, text.as_bytes()).map_err(|_| Missed::Refused(format!("cannot write {}", file.display())))?;
        match tag {
            Some(tag) => {
                let _ = doc::write_atomic(&tag_file, tag.as_bytes());
            }
            None => {
                let _ = std::fs::remove_file(&tag_file);
            }
        }
        Ok(true)
    }

    fn maa_resource(&self) -> Step<()> {
        let remote = self.get_json(&self.sources.resource_version, "MaaResource's version")?.ok_or_else(|| failed("MaaResource's version: not found"))?;
        let remote = remote["last_updated"].as_str().filter(|text| !text.is_empty()).ok_or_else(|| failed("MaaResource's version: no last_updated"))?.to_owned();
        let hot = self.data.join("hot");
        let local = doc::read_json(&hot.join("resource/version.json")).ok().and_then(|found| found["last_updated"].as_str().map(str::to_owned)).unwrap_or_default();
        if !local.is_empty() && remote <= local {
            self.info(&format!("MaaResource is up to date ({local})"));
            return Ok(());
        }
        let download = self.data.join("cache/download/MaaResource-main.zip");
        self.check()?;
        self.info("downloading MaaResource");
        let fetched = self.fetch(&self.sources.resource_zip, &download, "MaaResource");
        let partial = self.data.join("hot.partial");
        let result = fetched.and_then(|()| {
            let _ = std::fs::remove_dir_all(&partial);
            self.unpack_zip(&download, &partial.join("resource"), Some(Path::new("MaaResource-main/resource")))
        });
        let _ = std::fs::remove_file(&download);
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(error);
        }
        if !partial.join("resource/version.json").is_file() {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(failed("MaaResource: the archive holds no resource/version.json"));
        }
        let old = self.data.join("hot.old");
        let _ = std::fs::remove_dir_all(&old);
        if hot.exists() {
            std::fs::rename(&hot, &old).map_err(|error| failed(format!("cannot replace {}: {error}", hot.display())))?;
        }
        if let Err(error) = std::fs::rename(&partial, &hot) {
            let _ = std::fs::rename(&old, &hot);
            return Err(failed(format!("cannot replace {}: {error}", hot.display())));
        }
        let _ = std::fs::remove_dir_all(&old);
        self.info(&format!("MaaResource updated ({remote})"));
        Ok(())
    }

    /// The `all` target: MaaCore, then the resources; the second runs also when the first failed.
    pub fn all(&self) -> Step<()> {
        let core = self.core(false);
        if core == Err(Stop::Stopped) {
            return core;
        }
        if let Err(Stop::Failed(reason)) = &core {
            (self.say)(Level::Error, &format!("MaaCore: {reason}"));
        }
        if self.adb_tools() == Err(Stop::Stopped) {
            return Err(Stop::Stopped);
        }
        let hot = self.hot_update();
        match (core, hot) {
            (_, Err(Stop::Stopped)) => Err(Stop::Stopped),
            (Err(Stop::Failed(_)), Ok(())) => Err(failed("the MaaCore part failed")),
            (_, hot) => hot,
        }
    }
}

/// Whether the changed tasks were fetched less than `CHANGED_INTERVAL` ago.
pub fn changed_fresh(data: &Path) -> bool {
    doc::read_json(&data.join("cache/changed/checked.json")).ok().and_then(|checked| checked["at"].as_str()?.parse::<Timestamp>().ok()).is_some_and(|at| Timestamp::now().duration_since(at).as_secs() < CHANGED_INTERVAL.as_secs() as i64 && at <= Timestamp::now())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 of bytes as lowercase hex (for the tests' releases).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MAA's package for macOS: everything in a folder named as the package, and links to the libraries' plain names.
    #[cfg(unix)]
    #[test]
    fn a_package_in_a_folder_with_links() {
        let folder = tempfile::tempdir().unwrap();
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let package = |name: &str, link: &str| {
            let mut zip = zip::ZipWriter::new(File::create(folder.path().join(format!("{name}.zip"))).unwrap());
            zip.add_directory(format!("{name}/"), options).unwrap();
            for file in [maacpfs_core::LIBRARY_FILE, "libopencv.4.dylib", "resource/version.json"] {
                zip.start_file(format!("{name}/{file}"), options).unwrap();
                zip.write_all(file.as_bytes()).unwrap();
            }
            zip.add_symlink(format!("{name}/libopencv.dylib"), link, options).unwrap();
            zip.finish().unwrap();
        };
        let sources = Sources::default();
        let updater = Updater { data: folder.path(), sources: &sources, say: &|_, _| {}, stopped: &|| false };
        package("MAA-v1-macos", "libopencv.4.dylib");
        let core = folder.path().join("core");
        updater.unpack_package(&folder.path().join("MAA-v1-macos.zip"), &core).unwrap();
        assert_eq!(std::fs::read_to_string(core.join("libopencv.dylib")).unwrap(), "libopencv.4.dylib", "through the link");
        assert!(core.join("resource/version.json").is_file() && core.join(maacpfs_core::LIBRARY_FILE).is_file());
        for link in ["../outside", "/etc/passwd", "resource/version.json", ".."] {
            package("MAA-v2-macos", link);
            assert!(updater.unpack_package(&folder.path().join("MAA-v2-macos.zip"), &folder.path().join("bad")).is_err(), "{link}");
            assert!(!folder.path().join("bad").exists());
        }
        if let Some(real) = std::env::var_os("MAACPFS_TEST_PACKAGE") {
            // The real one, by hand; its library is a Mac's, so only the unpacking is looked at.
            updater.unpack_zip(Path::new(&real), &folder.path().join("real"), Some(Path::new("MAA-v6.23.5-macos-runtime-universal"))).unwrap();
            assert!(folder.path().join("real/libMaaCore.dylib").is_file() && folder.path().join("real/libonnxruntime.dylib").metadata().unwrap().len() > 1_000_000);
        }
    }

    /// A server on this machine: `answer` gets the number of the connection and writes to it, or drops or keeps it.
    fn server(answer: impl Fn(usize, &mut std::net::TcpStream) + Send + 'static) -> (Sources, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let sources = Sources { maa_api: format!("http://{}", listener.local_addr().unwrap()), ..Sources::default() };
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = count.clone();
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                answer(seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst), &mut stream);
                kept.push(stream);
            }
        });
        (sources, count)
    }

    fn reply(stream: &mut std::net::TcpStream, status: &str, body: &str) {
        let _ = stream.read(&mut [0; 4096]);
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    }

    #[test]
    fn a_run_does_not_wait_for_a_silent_server() {
        let fetch = |sources: &Sources, limit| {
            let folder = tempfile::tempdir().unwrap();
            let found = Updater { data: folder.path(), sources, say: &|_, _| {}, stopped: &|| false }.changed_tasks_quick(limit);
            assert!(changed_fresh(folder.path()), "not asked again for the next ten minutes");
            found
        };
        // Taken, never answered: two tries for the first file, none for the rest.
        let (sources, count) = server(|_, _| {});
        let began = std::time::Instant::now();
        let (updated, problems) = fetch(&sources, Duration::from_millis(300));
        assert!(updated == 0 && problems.len() == 1 && problems[0].starts_with("tasks.json: "), "{problems:?}");
        assert!(count.load(std::sync::atomic::Ordering::SeqCst) == 2 && began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
        // One connection breaks, then all is well.
        let limit = Duration::from_secs(5);
        let (sources, count) = server(|number, stream| match number {
            0 => {
                reply(stream, "200 OK", "{}");
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            1 => drop(stream.shutdown(std::net::Shutdown::Both)),
            _ => reply(stream, "200 OK", "{}"),
        });
        assert_eq!((fetch(&sources, limit), count.load(std::sync::atomic::Ordering::SeqCst)), ((6, vec![]), 7), "one more try for the second file");
        // An answer that is no file is an answer: the others are asked for, once each.
        let (sources, count) = server(|_, stream| reply(stream, "404 Not Found", ""));
        let (updated, problems) = fetch(&sources, limit);
        assert_eq!((updated, problems.len(), count.load(std::sync::atomic::Ordering::SeqCst)), (0, 6, 6), "{problems:?}");
    }

    #[test]
    fn versions_and_paths() {
        assert!(is_version("v6.23.5") && is_version("v6.24.0-beta.1"));
        assert!(is_version(base()), "core-patch/base holds one of MAA's tags");
        assert_eq!(wanted("v6.0.0"), base(), "an older stable release: the one the program is made for");
        assert_eq!(wanted("v99.0.0"), "v99.0.0");
        assert_eq!(wanted(base()), base());
        assert!(older_than_base("v6.0.0") && !older_than_base(base()) && !older_than_base("v99.0.0") && !older_than_base("not a version"));
        assert!(!is_version("6.23.5") && !is_version("v6.23") && !is_version("v6.23.5/..") && !is_version("v1.2.3-a/b"));
        assert_eq!(safe_path(Path::new("./resource/x.json")), Some(PathBuf::from("resource/x.json")));
        assert_eq!(safe_path(Path::new("../x")), None);
        assert_eq!(safe_path(Path::new("/etc/x")), None);
        assert_eq!(safe_path(Path::new("./")), None);
        assert!(system().is_some());
    }
}
