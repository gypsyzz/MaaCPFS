//! One profile (one game account on one device): its folder `profiles/<slug>/` with maa-webui's files (`config.json`,
//! `queue.json`, `state.json`, `logs/`), its display name (`profile.json`), its log, its event stream and its run.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex},
};

use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast};

use super::{
    catalog::Catalog,
    doc,
    log::{Level, RunLog},
    store::Store,
};

pub const STATE_VERSION: i64 = 1;

/// Something the page's event stream tells (maa-webui DESIGN section 8): `line` (with its `seq` as the event id),
/// `state`, `enabled`, `depot`, `stages`, `queue`, `permits`, `setup_hint`, `webui`, `versions`, `timer_soon`, `device_warning`.
#[derive(Clone, Debug)]
pub struct Event {
    pub name: &'static str,
    pub data: Value,
    pub id: Option<u64>,
}

/// The run of a profile as `/api/state` shows it.
#[derive(Clone, Debug)]
pub struct RunInfo {
    pub state: &'static str,
    pub kind: Option<&'static str>,
    pub label: String,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub exit_code: Option<i32>,
    pub paused: bool,
    pub resume_at: Option<String>,
    pub resume_in: Option<f64>,
}

impl Default for RunInfo {
    fn default() -> Self {
        Self { state: "idle", kind: None, label: String::new(), started_at: None, ended_at: None, exit_code: None, paused: false, resume_at: None, resume_in: None }
    }
}

impl RunInfo {
    pub fn to_json(&self) -> Value {
        json!({
            "state": self.state, "kind": self.kind, "label": self.label, "started_at": self.started_at, "ended_at": self.ended_at,
            "exit_code": self.exit_code, "paused": self.paused, "resume_at": self.resume_at, "resume_in": self.resume_in,
        })
    }
}

/// `state.json`, as maa-webui's scheduler keeps it: fired timer slots, the automatic update's anchor and last result, a
/// planned stop of the device, the timer switch and the first-visit hint.
pub struct ProfileState {
    path: PathBuf,
    doc: Value,
}

impl ProfileState {
    /// Reads `state.json`. `ran_before`: the profile has run (maa-webui decides a missing `setup_hint` this way once).
    pub fn load(folder: &Path, ran_before: bool) -> Self {
        let path = folder.join("state.json");
        let stored = doc::read_json(&path).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
        let fired: Vec<Value> = stored["fired"].as_array().into_iter().flatten().filter(|slot| slot.is_string()).cloned().collect();
        let setup_hint = match stored.get("setup_hint") {
            Some(Value::Bool(hint)) => *hint,
            _ => !ran_before,
        };
        let doc = json!({
            "version": STATE_VERSION,
            "fired": fired,
            "update_anchor": stored.get("update_anchor").cloned().unwrap_or(Value::Null),
            // An older state.json has no switch: timers on.
            "timers_enabled": stored.get("timers_enabled") != Some(&Value::Bool(false)),
            "setup_hint": setup_hint,
            "last_auto_update": stored.get("last_auto_update").cloned().unwrap_or(Value::Null),
            "last_update_ok_at": stored.get("last_update_ok_at").cloned().unwrap_or(Value::Null),
            "mall_done": stored.get("mall_done").filter(|done| done.is_object()).cloned().unwrap_or_else(|| json!({})),
        });
        let state = Self { path, doc };
        if stored != state.doc {
            state.save();
        }
        state
    }

    pub fn save(&self) {
        if let Err(error) = doc::write_json(&self.path, &self.doc) {
            eprintln!("cannot write {}: {error}", self.path.display());
        }
    }

    pub fn get(&self, key: &str) -> &Value {
        &self.doc[key]
    }

    pub fn set(&mut self, key: &str, value: Value) {
        if self.doc[key] != value {
            self.doc[key] = value;
            self.save();
        }
    }

    pub fn timers_enabled(&self) -> bool {
        self.doc["timers_enabled"] == true
    }

    pub fn setup_hint(&self) -> bool {
        self.doc["setup_hint"] == true
    }
}

pub struct Profile {
    pub slug: String,
    pub folder: PathBuf,
    pub name: StdMutex<String>,
    /// When it was added (`profile.json`): the selector lists the profiles in this order, as maa-webui by port.
    pub added: String,
    pub store: Mutex<Store>,
    pub log: StdMutex<RunLog>,
    pub state: StdMutex<ProfileState>,
    pub run: StdMutex<RunInfo>,
    /// The depot stock (`depot.json`).
    pub depot: StdMutex<super::facts::Depot>,
    /// The operators of the last 干员识别 (`operbox.json`).
    pub operbox: StdMutex<super::toolbox::OperBox>,
    /// The last result of 公招识别.
    pub recruit: StdMutex<Value>,
    /// The recruitment permits (`permits.json`).
    pub permits: StdMutex<super::facts::Permits>,
    /// The 作业 files (`copilot/`) and prts.plus.
    pub copilots: Arc<super::copilot::Copilots>,
    /// A due automatic update has said once that it waits for another profile's run.
    pub update_waiting: std::sync::atomic::AtomicBool,
    /// The device container's start and stop never overlap.
    pub container_lock: Mutex<()>,
    /// The screenshot panel's pictures and input.
    pub shots: Mutex<super::device::Shots>,
    /// A timer waiting for an update: its time and until when it waits.
    pub deferred: StdMutex<Option<(String, jiff::ZonedDateTime)>>,
    /// The notice before a timer (`timers.notify`), until its time.
    pub notice: StdMutex<Option<super::scheduler::Notice>>,
    /// The last popup about the game's settings, and when (`fit.rs`).
    pub device_warning: StdMutex<Option<(std::time::Instant, Value)>>,
    /// The run while one is active (`run.rs`).
    pub active: StdMutex<Option<super::run::Active>>,
    pub events: broadcast::Sender<Event>,
}

impl Profile {
    /// Opens (or creates) the profile in `folder`. Problems with its files are written to its log.
    pub fn open(slug: &str, folder: &Path, catalog: &Catalog, copilot_url: &str) -> Arc<Profile> {
        let _ = std::fs::create_dir_all(folder);
        let about = doc::read_json(&folder.join("profile.json")).unwrap_or(Value::Null);
        let name = about["name"].as_str().unwrap_or_default().to_owned();
        let added = about["added"].as_str().unwrap_or_default().to_owned();
        let ran_before = folder.join("maa/profiles/default.json").exists() || folder.join("logs").is_dir();
        let (store, mut warnings) = Store::load(folder, &|kind| catalog.task_defaults(kind));
        let (depot, depot_warning) = super::facts::Depot::load(folder.join("depot.json"));
        warnings.extend(depot_warning);
        let (permits, permits_warning) = super::facts::Permits::load(folder.join("permits.json"));
        warnings.extend(permits_warning);
        let (operbox, operbox_warning) = super::toolbox::OperBox::load(folder.join("operbox.json"));
        warnings.extend(operbox_warning);
        let (events, _) = broadcast::channel(1024);
        let profile = Arc::new(Profile {
            slug: slug.to_owned(),
            folder: folder.to_owned(),
            name: StdMutex::new(name),
            added,
            store: Mutex::new(store),
            log: StdMutex::new(RunLog::new(folder.join("logs"))),
            state: StdMutex::new(ProfileState::load(folder, ran_before)),
            run: StdMutex::new(RunInfo::default()),
            depot: StdMutex::new(depot),
            operbox: StdMutex::new(operbox),
            recruit: StdMutex::new(Value::Null),
            permits: StdMutex::new(permits),
            deferred: StdMutex::new(None),
            notice: StdMutex::new(None),
            device_warning: StdMutex::new(None),
            shots: Mutex::new(super::device::Shots::default()),
            container_lock: Mutex::new(()),
            update_waiting: std::sync::atomic::AtomicBool::new(false),
            copilots: Arc::new(super::copilot::Copilots::new(folder.join("copilot"), copilot_url.to_owned())),
            active: StdMutex::new(None),
            events,
        });
        for warning in warnings {
            profile.say(Level::Warn, &warning);
        }
        profile
    }

    /// Creates the folder of a new profile with its display name and the time it was added.
    pub fn create(folder: &Path, name: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let added = jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%.f%:z").to_string();
        doc::write_json(&folder.join("profile.json"), &json!({"name": name, "added": added}))
    }

    pub fn name(&self) -> String {
        self.name.lock().expect("name lock").clone()
    }

    /// A new display name, in `profile.json` (the time it was added stays).
    pub fn rename(&self, name: &str) -> std::io::Result<()> {
        let path = self.folder.join("profile.json");
        let mut about = doc::read_json(&path).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
        about["name"] = json!(name);
        doc::write_json(&path, &about)?;
        *self.name.lock().expect("name lock") = name.to_owned();
        Ok(())
    }

    /// A line in the log, sent to the event stream.
    pub fn say(&self, level: Level, text: &str) {
        let line = self.log.lock().expect("log lock").push(level, text);
        let id = line["seq"].as_u64();
        let _ = self.events.send(Event { name: "line", data: line, id });
    }

    pub fn emit(&self, name: &'static str, data: Value) {
        let _ = self.events.send(Event { name, data, id: None });
    }

    pub fn run_info(&self) -> RunInfo {
        self.run.lock().expect("run lock").clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_json_as_maa_webui_keeps_it() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("state.json"), r#"{"version": 1, "fired": ["2026-12-22 04:02", 3], "timers_enabled": false}"#).unwrap();
        let mut state = ProfileState::load(folder.path(), true);
        assert!(!state.timers_enabled());
        assert!(!state.setup_hint(), "a profile that ran before gets no hint");
        assert_eq!(state.get("fired"), &json!(["2026-12-22 04:02"]));
        state.set("setup_hint", json!(false));
        let written = doc::read_json(&folder.path().join("state.json")).unwrap();
        assert_eq!(written["timers_enabled"], false);
        assert_eq!(written["version"], 1);
        let fresh = ProfileState::load(tempfile::tempdir().unwrap().path(), false);
        assert!(fresh.timers_enabled() && fresh.setup_hint());
    }

    #[test]
    fn a_new_profile_has_its_name_and_the_default_list() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lisi");
        Profile::create(&path, "李四").unwrap();
        let profile = Profile::open("lisi", &path, Catalog::get(), "");
        assert_eq!(profile.name(), "李四");
        let store = profile.store.try_lock().unwrap();
        assert_eq!(store.tasks()[1]["type"], "Fight");
        assert_eq!(store.tasks()[1]["params"], Catalog::get().task_defaults("Fight"));
    }
}
