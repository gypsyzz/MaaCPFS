//! The HTTP side: the user selector and its API at `/`, each profile's page and maa-webui's API under `/<slug>`.

use std::{
    collections::BTreeMap,
    convert::Infallible,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as UrlPath, Query, RawQuery, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event as SseEvent, KeepAlive, Sse},
    },
    routing::{get, post},
};
use serde_json::{Value, json};
use tokio_stream::{Stream, StreamExt, wrappers::BroadcastStream};

use super::{
    auth, baseplans,
    catalog::Catalog,
    container, copilot, device, doc, emulator,
    error::{ApiError, ApiResult},
    fit,
    guards::{self, Guard},
    install::{self, InstallLock},
    local,
    log::Level,
    names, niuza, options, page, playcover, power,
    profile::Profile,
    release, render, resource,
    run::{self, Start},
    scheduler, selfupdate, stagedrops, stock,
    store::{self, TASK_TYPES},
    today, toolbox, update, versions, waydroid,
};

pub const MAX_PROFILES: usize = 32;

/// Set by the app, which knows the system's language, for the name of the one user when no language is chosen. A server
/// on its own is not told, and names it 默认.
pub static SYSTEM_ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `server.json`: settings of this machine only, never changed through the page.
#[derive(Clone, Debug)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub allowed_hosts: Vec<String>,
    /// The profile listed first (maa-webui's main instance, after `migrate`).
    pub main: Option<String>,
    /// MAA's activity list (牛杂's event entries).
    pub activity_url: String,
    /// prts.plus, where 作业 come from.
    pub copilot_url: String,
    /// The game's stage table, for the normal drops of event stages (none: off).
    pub stage_table_urls: Vec<String>,
    /// docker, for the device's container (DESIGN 9.2).
    pub docker: String,
    /// Where updates of MaaCore and the resources come from (`update_sources`).
    pub update_sources: update::Sources,
    /// waydroid and systemd-run, for the preset Waydroid (DESIGN 9.5).
    pub waydroid: String,
    pub systemd_run: String,
    /// A profile's container while its `container.name` is null (maa-webui's `MAA_WEBUI_CONTAINER`).
    pub containers: BTreeMap<String, String>,
    /// 睡眠 and 关机 of 完成后: a program in place of the system's own, and how long they can be cancelled (`power`).
    pub power_program: Option<String>,
    pub power_wait: Duration,
    /// How long a minute of 限制单次运行时长 lasts: a minute; shorter only in tests.
    pub limit_minute: Duration,
    /// The users' order as set in 设置 → 用户, by slug; empty: none was set (`App::listed`).
    pub order: Vec<String>,
    /// The argon2id hash of the page's password (SPEC 7); none: no password.
    pub password: Option<String>,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 6001,
            allowed_hosts: Vec::new(),
            main: None,
            activity_url: niuza::DEFAULT_ACTIVITY_URL.into(),
            copilot_url: copilot::DEFAULT_URL.into(),
            stage_table_urls: stagedrops::DEFAULT_URLS.iter().map(|url| (*url).to_owned()).collect(),
            docker: "docker".into(),
            update_sources: update::Sources::default(),
            waydroid: "waydroid".into(),
            systemd_run: "systemd-run".into(),
            containers: BTreeMap::new(),
            power_program: None,
            power_wait: power::WAIT,
            limit_minute: Duration::from_secs(60),
            order: Vec::new(),
            password: None,
        }
    }
}

impl ServerSettings {
    pub fn load(path: &Path) -> Self {
        let mut settings = Self::default();
        if let Ok(stored) = doc::read_json(path) {
            if let Some(host) = stored["host"].as_str() {
                settings.host = host.to_owned();
            }
            if let Some(port) = stored["port"].as_u64().and_then(|port| u16::try_from(port).ok()) {
                settings.port = port;
            }
            settings.allowed_hosts = stored["allowed_hosts"].as_array().into_iter().flatten().filter_map(|host| host.as_str().map(str::to_owned)).collect();
            settings.main = stored["main"].as_str().map(str::to_owned);
            settings.order = super::local::order_of(&stored);
            if let Some(url) = stored["activity_url"].as_str() {
                settings.activity_url = url.to_owned();
            }
            for (key, value) in [("docker", &mut settings.docker), ("waydroid", &mut settings.waydroid), ("systemd_run", &mut settings.systemd_run)] {
                if let Some(program) = stored[key].as_str().filter(|program| !program.is_empty()) {
                    *value = program.to_owned();
                }
            }
            settings.containers = stored["containers"].as_object().into_iter().flatten().filter_map(|(slug, name)| name.as_str().filter(|name| container::is_name(name)).map(|name| (slug.clone(), name.to_owned()))).collect();
            settings.update_sources = update::Sources::load(&stored["update_sources"]);
            settings.power_program = stored["power"]["program"].as_str().map(str::to_owned);
            if let Some(seconds) = stored["power"]["wait_seconds"].as_u64() {
                settings.power_wait = Duration::from_secs(seconds);
            }
            settings.password = stored["password"].as_str().filter(|hash| hash.starts_with("$argon2")).map(str::to_owned);
            if let Some(urls) = stored["stage_table_urls"].as_array() {
                settings.stage_table_urls = urls.iter().filter_map(|url| url.as_str().map(str::to_owned)).collect();
            }
            if let Some(url) = stored["copilot_url"].as_str() {
                settings.copilot_url = url.trim_end_matches('/').to_owned();
            }
        }
        settings
    }
}

/// Starts this program again with administrator rights, for the game's Windows client: the app sets it on Windows
/// (`set_elevate`), as only it knows how it was started. It returns when the user has answered Windows' question.
pub type Elevate = Arc<dyn Fn() -> std::io::Result<()> + Send + Sync>;

static ELEVATE: std::sync::OnceLock<Elevate> = std::sync::OnceLock::new();

pub fn set_elevate(elevate: Elevate) {
    let _ = ELEVATE.set(elevate);
}

pub struct App {
    pub data: PathBuf,
    pub elevate: std::sync::Mutex<Option<Elevate>>,
    pub boot: String,
    /// True once the server is shutting down: the event streams end, so that the graceful shutdown can finish.
    pub shutdown: tokio::sync::watch::Sender<bool>,
    /// The page's password as it is now (a change applies at once), and the browsers logged in.
    pub password: std::sync::RwLock<Option<String>>,
    /// The users' order, changed at once by the local settings.
    pub order: std::sync::RwLock<Vec<String>>,
    /// The address names of users removed since the server started: what `settings` holds under them (the user listed
    /// first, a default container) was the removed user's, and is not for a user who is added under that name later.
    pub forgotten: std::sync::RwLock<std::collections::BTreeSet<String>>,
    pub sessions: auth::Sessions,
    /// The token of the local settings (`local-token`).
    pub local_token: String,
    /// `/local/api/quit`: the server ends.
    pub quit: tokio::sync::Notify,
    /// After the program's own update: the server ends and the new program takes its place.
    pub restart: std::sync::atomic::AtomicBool,
    /// The program's own update is at work, from the request on (its file says so only once the work has begun).
    pub updating: std::sync::atomic::AtomicBool,
    pub settings: ServerSettings,
    pub catalog: &'static Catalog,
    pub profiles: RwLock<BTreeMap<String, Arc<Profile>>>,
    /// The page's built files (`web/dist`), when there are any.
    pub web: Option<PathBuf>,
    /// This program: a run's worker is `<program> worker <run file>`.
    pub program: PathBuf,
    /// Runs share the MaaCore installation; an update takes it alone.
    pub install: Arc<InstallLock>,
    pub activity: Arc<niuza::ActivitySource>,
    pub stage_drops: Arc<stagedrops::StageDrops>,
    /// The desktop user's one Waydroid session.
    pub waydroid: waydroid::Waydroid,
    /// The Android containers docker lists, shared for 3 s.
    pub containers: tokio::sync::Mutex<Option<(std::time::Instant, container::Listing)>>,
    /// 睡眠 or 关机 that is about to follow a list.
    pub power: std::sync::Mutex<Option<power::Pending>>,
    adding: tokio::sync::Mutex<()>,
}

fn random_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl App {
    /// Opens the data folder and every profile in `profiles/`.
    pub fn open(data: &Path, settings: ServerSettings, web: Option<PathBuf>) -> Arc<App> {
        Self::open_with(data, settings, web, std::env::current_exe().unwrap_or_else(|_| PathBuf::from("maacpfs")))
    }

    /// As `open`, with the program that runs the workers (the tests' own build of `maacpfs`).
    pub fn open_with(data: &Path, settings: ServerSettings, web: Option<PathBuf>, program: PathBuf) -> Arc<App> {
        let activity = Arc::new(niuza::ActivitySource::new(settings.activity_url.clone(), data.join("cache/StageActivityV2.json")));
        let stage_drops = Arc::new(stagedrops::StageDrops::new(settings.stage_table_urls.clone(), data.join("cache")));
        let waydroid = waydroid::Waydroid::new(settings.waydroid.clone(), settings.systemd_run.clone(), data.join(waydroid::OUTPUT_FILE));
        let catalog = Catalog::get();
        let mut profiles = BTreeMap::new();
        let folder = data.join("profiles");
        let _ = std::fs::create_dir_all(&folder);
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let slug = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() && names::is_slug(&slug) && !names::RESERVED.contains(&slug.as_str()) {
                profiles.insert(slug.clone(), Profile::open(&slug, &entry.path(), catalog, &settings.copilot_url));
            }
        }
        Arc::new(App {
            data: data.to_owned(),
            elevate: std::sync::Mutex::new(ELEVATE.get().cloned()),
            boot: random_id(),
            shutdown: tokio::sync::watch::Sender::new(false),
            password: std::sync::RwLock::new(settings.password.clone()),
            order: std::sync::RwLock::new(settings.order.clone()),
            forgotten: std::sync::RwLock::default(),
            sessions: auth::Sessions::open(data),
            local_token: local::token(data),
            quit: tokio::sync::Notify::new(),
            restart: std::sync::atomic::AtomicBool::new(false),
            updating: std::sync::atomic::AtomicBool::new(false),
            settings,
            catalog,
            profiles: RwLock::new(profiles),
            web,
            program,
            install: Arc::new(InstallLock::default()),
            activity,
            stage_drops,
            waydroid,
            power: std::sync::Mutex::new(None),
            containers: tokio::sync::Mutex::new(None),
            adding: tokio::sync::Mutex::new(()),
        })
    }

    pub fn profile(&self, slug: &str) -> ApiResult<Arc<Profile>> {
        self.profiles.read().expect("profiles lock").get(slug).cloned().ok_or_else(|| ApiError::not_found("no such profile"))
    }

    /// The user listed first (server.json's `main`), unless that user has been removed since the server started.
    pub fn main_slug(&self) -> Option<&str> {
        self.settings.main.as_deref().filter(|slug| !self.forgotten.read().expect("forgotten lock").contains(*slug))
    }

    /// A user's default container (server.json's `containers`), unless a user of that address name has been removed
    /// since the server started.
    pub fn default_container(&self, slug: &str) -> Option<&str> {
        self.settings.containers.get(slug).map(String::as_str).filter(|_| !self.forgotten.read().expect("forgotten lock").contains(slug))
    }

    /// The profiles in the selector's order: the one set in 设置 → 用户, where a profile added since comes last. Without
    /// one, the main profile first, then in the order they were added.
    pub fn listed(&self) -> Vec<Arc<Profile>> {
        let mut list: Vec<Arc<Profile>> = self.profiles.read().expect("profiles lock").values().cloned().collect();
        let order = self.order.read().expect("order lock");
        let main = self.main_slug().filter(|_| order.is_empty());
        list.sort_by_cached_key(|profile| (order.iter().position(|slug| *slug == profile.slug).unwrap_or(usize::MAX), Some(profile.slug.as_str()) != main, profile.added.clone(), profile.slug.clone()));
        list
    }

    /// Adds a profile named `name` (maa-webui's 添加用户): its slug from the name, its folder, the default list.
    pub async fn add_profile(&self, name: &str) -> ApiResult<(String, String)> {
        self.add_profile_as(name, None).await
    }

    /// Without 多用户模式 there is always one user: made here when there is none, named 默认 (Default in English),
    /// at `/default`. The one `/` opens: the first listed.
    pub async fn single_profile(&self) -> Option<String> {
        if self.listed().is_empty() {
            let english = super::page::machine_ui(&self.data).0.map_or_else(|| SYSTEM_ENGLISH.load(std::sync::atomic::Ordering::Relaxed), |lang| lang == "en");
            let name = if english { "Default" } else { "默认" };
            if let Err(error) = self.add_profile_as(name, Some("default")).await {
                eprintln!("the one user could not be made: {}", error.message);
            }
        }
        self.listed().first().map(|profile| profile.slug.clone())
    }

    async fn add_profile_as(&self, name: &str, slug: Option<&str>) -> ApiResult<(String, String)> {
        let _one_at_a_time = self.adding.lock().await;
        let listed = self.listed();
        let folded = name.to_lowercase();
        if listed.iter().any(|profile| {
            let shown = profile.name();
            (if shown.is_empty() { profile.slug.clone() } else { shown }).to_lowercase() == folded
        }) {
            return Err(ApiError::conflict("an instance has this name already").field("name").code("name_taken"));
        }
        if listed.len() >= MAX_PROFILES {
            return Err(ApiError::conflict(format!("there are {MAX_PROFILES} instances, the most there can be")).code("too_many"));
        }
        let folder = self.data.join("profiles");
        let mut taken: Vec<String> = listed.iter().map(|profile| profile.slug.clone()).collect();
        taken.extend(std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()));
        let slug = match slug {
            Some(slug) if !taken.iter().any(|other| other == slug) => slug.to_owned(),
            _ => names::choose_slug(name, &taken, listed.len()),
        };
        let path = folder.join(&slug);
        if let Err(error) = Profile::create(&path, name) {
            let _ = std::fs::remove_dir_all(&path);
            eprintln!("adding the profile {slug} failed: {error}");
            return Err(ApiError::new(500, "the user could not be added").code("add_failed"));
        }
        let profile = Profile::open(&slug, &path, self.catalog, &self.settings.copilot_url);
        self.profiles.write().expect("profiles lock").insert(slug.clone(), profile);
        Ok((slug, name.to_owned()))
    }

    pub async fn state_of(&self, profile: &Profile) -> Value {
        let next_timer = scheduler::next_of(profile).await;
        let config = profile.store.lock().await.config().clone();
        let configured = !container::name_of(self, profile, &config).is_empty();
        let container = json!({"configured": configured, "available": container::OFFERED && device::resolve(&self.settings.docker).is_some()});
        let capabilities = self.capabilities(profile, &config);
        let (next_update, update_failed) = (scheduler::next_update(profile, &config), scheduler::maa_update_failed(profile));
        let webui_latest = release::newer(&release::stored(&self.data));
        let state = profile.state.lock().expect("state lock");
        // As maa-webui answers it: where its lines begin only when it ran since this start.
        let last = state.get("last_auto_update");
        let last_auto = if last.is_object() { json!({"at": last["at"], "ok": last["ok"], "log_seq": if last["boot"] == self.boot.as_str() { last["seq"].clone() } else { Value::Null }}) } else { Value::Null };
        json!({
            "boot": self.boot,
            "version": env!("CARGO_PKG_VERSION"),
            "run": profile.run_object(),
            "next_timer": next_timer,
            "next_update": next_update,
            "last_auto_update": last_auto,
            "maa_update_failed": update_failed,
            "webui_latest": webui_latest,
            // A version of MAA that is out while our library for it is not.
            "core_waiting": install::waiting(&self.data),
            "container": container,
            // Always on (the user's choice, 2026-12-22): the screenshot panel taps, swipes and sends the back key;
            // 仅查看 on the page turns it off for that page.
            "touch": true,
            "enabled": state.timers_enabled(),
            "setup_hint": state.setup_hint(),
            // 睡眠 or 关机 is about to follow a list: which, and in how many seconds.
            "power": self.power.lock().expect("power lock").as_ref().map(power::Pending::to_json),
            "capabilities": capabilities,
        })
    }

    /// What this profile's device and installation allow (SPEC 5.5): the touch actions of its kind of device, whether
    /// the server starts and stops the device, the number of our patch in the MaaCore in use (0: MAA's own library;
    /// null: not known before a run has loaded it, or nothing installed), the system and the kind of device.
    fn capabilities(&self, profile: &Profile, config: &Value) -> Value {
        let core_patch = match install::installed(&self.data) {
            None => Value::Null,
            Some(installed) => json!(installed.patch()),
        };
        json!({
            "touch": ["tap", "swipe", "key"],
            "device_power": container::device_of(self, profile, config).is_some(),
            "core_patch": core_patch,
            "system": std::env::consts::OS,
            "kind": match config["connection"]["preset"].as_str() {
                Some("PC") => "window",
                Some("PlayCover") => "playcover",
                _ => "adb",
            },
            // Whether macOS lets this program record the screen; null elsewhere.
            "screen_recording": cfg!(target_os = "macos").then(crate::platform::may_record_screen),
            "elevation": self.elevation(),
        })
    }

    /// Administrator rights, which the game's Windows client needs: `has`, `can` (this program can ask for them),
    /// `cannot`; null where there is no such client.
    fn elevation(&self) -> Option<&'static str> {
        let can = self.elevate.lock().expect("elevate lock").is_some();
        if emulator::elevated() {
            Some("has")
        } else if can {
            Some("can")
        } else {
            cfg!(windows).then_some("cannot")
        }
    }
}

// Bodies ----------------------------------------------------------------------------------------------------------

/// The JSON object of a request body (`{}` when it is empty); 400 for anything else.
fn body(bytes: &Bytes) -> ApiResult<Value> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value @ Value::Object(_)) => Ok(value),
        Ok(_) => Err(ApiError::new(400, "the request body must be a JSON object")),
        Err(error) => Err(ApiError::new(400, format!("the request body is not valid JSON: {error}"))),
    }
}

/// Exactly these fields, no more and no fewer (400 naming the field otherwise).
fn exact(body: &Value, fields: &[&str]) -> ApiResult<()> {
    doc::object(body, "", Some(fields), fields).map(|_| ())
}

fn json_answer(status: u16, value: Value) -> Response {
    (StatusCode::from_u16(status).unwrap_or(StatusCode::OK), axum::Json(value)).into_response()
}

// Selector --------------------------------------------------------------------------------------------------------

async fn instances(State(app): State<Arc<App>>) -> Response {
    let mut list = Vec::new();
    for profile in app.listed() {
        let run = profile.run_object();
        let state = run["state"].as_str().unwrap_or("idle").to_owned();
        let label = if state == "idle" { String::new() } else { run["label"].as_str().unwrap_or_default().to_owned() };
        let next_timer = scheduler::next_of(&profile).await;
        let enabled = profile.state.lock().expect("state lock").timers_enabled();
        list.push(json!({
            "slug": profile.slug, "name": profile.name(), "main": app.main_slug() == Some(profile.slug.as_str()),
            "state": state, "label": label, "next_timer": next_timer, "enabled": enabled,
            // A timer that starts in a few minutes, for the app's notification.
            "notice": profile.notice.lock().expect("notice lock").as_ref().map(scheduler::Notice::to_json),
            // Settings of the game that MaaCore cannot work with, for the app's popup.
            "device_warning": fit::current(&profile),
        }));
    }
    axum::Json(Value::Array(list)).into_response()
}

async fn add_instance(State(app): State<Arc<App>>, bytes: Bytes) -> ApiResult<Response> {
    if !page::multi_user(&app.data) {
        return Err(ApiError::conflict("adding users needs 多用户模式 (multi-user mode) in the settings").code("single_user"));
    }
    let body = body(&bytes)?;
    exact(&body, &["name"])?;
    let text = body["name"].as_str().ok_or_else(|| ApiError::invalid("name must be a string", "name"))?;
    let name = names::display_name(text).ok_or_else(|| ApiError::invalid(format!("a name has 1 to {} characters and no control characters", names::MAX_NAME), "name").code("name_bad"))?;
    let (slug, name) = app.add_profile(&name).await?;
    Ok(json_answer(201, json!({"slug": slug, "name": name})))
}

async fn instance_enabled(State(app): State<Arc<App>>, bytes: Bytes) -> ApiResult<Response> {
    let body = body(&bytes)?;
    exact(&body, &["slug", "enabled"])?;
    let slug = doc::string(&body["slug"], "slug")?;
    let enabled = doc::boolean(&body["enabled"], "enabled")?;
    let profile = app.profile(slug).map_err(|error| error.field("slug"))?;
    scheduler::set_enabled(&profile, enabled);
    Ok(axum::Json(json!({"slug": slug, "enabled": enabled})).into_response())
}

// A profile's API -------------------------------------------------------------------------------------------------

async fn state(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(app.state_of(&profile).await).into_response())
}

async fn enabled(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    exact(&body, &["enabled"])?;
    scheduler::set_enabled(&profile, doc::boolean(&body["enabled"], "enabled")?);
    Ok(axum::Json(app.state_of(&profile).await).into_response())
}

async fn setup_hint(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    if body != json!({"show": false}) {
        return Err(ApiError::invalid("the body must be exactly {\"show\": false}", "show"));
    }
    end_setup_hint(&profile);
    Ok(axum::Json(app.state_of(&profile).await).into_response())
}

pub fn end_setup_hint(profile: &Profile) {
    let ended = {
        let mut state = profile.state.lock().expect("state lock");
        let was = state.setup_hint();
        state.set("setup_hint", json!(false));
        was
    };
    if ended {
        profile.emit("setup_hint", json!({"show": false}));
    }
}

fn effective_after(app: &App, after: Option<&str>, boot: Option<&str>) -> ApiResult<u64> {
    if boot.is_some_and(|boot| boot != app.boot) {
        return Ok(0);
    }
    match after {
        None | Some("") => Ok(0),
        Some(text) => text.trim().parse::<u64>().map_err(|_| ApiError::invalid("after must be a whole number", "after")),
    }
}

async fn log(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, Query(query): Query<BTreeMap<String, String>>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let after = effective_after(&app, query.get("after").map(String::as_str), query.get("boot").map(String::as_str))?;
    let log = profile.log.lock().expect("log lock");
    Ok(axum::Json(json!({"boot": app.boot, "lines": log.after(after), "last_seq": log.last_seq()})).into_response())
}

async fn log_stream(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, Query(query): Query<BTreeMap<String, String>>, peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>, headers: HeaderMap) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let last_event = headers.get("last-event-id").and_then(|value| value.to_str().ok()).map(str::to_owned);
    let after = effective_after(&app, last_event.as_deref().or(query.get("after").map(String::as_str)), query.get("boot").map(String::as_str))?;
    // Subscribe before reading the backlog, so that nothing falls in between.
    let live = BroadcastStream::new(profile.events.subscribe());
    let (backlog, last_seq) = {
        let log = profile.log.lock().expect("log lock");
        (log.after(after), log.last_seq())
    };
    let mut first = vec![SseEvent::default().retry(Duration::from_secs(3)).comment(""), SseEvent::default().event("hello").data(json!({"boot": app.boot, "last_seq": last_seq}).to_string()), SseEvent::default().event("state").data(profile.run_object().to_string())];
    let mut last = after;
    for line in backlog {
        let seq = line["seq"].as_u64().unwrap_or(0);
        last = seq;
        first.push(SseEvent::default().event("line").id(seq.to_string()).data(line.to_string()));
    }
    let live = live
        .take_while(Result::is_ok)
        .filter_map(move |event| {
            let event = event.ok()?;
            if let Some(seq) = event.id {
                if seq <= last {
                    return None;
                }
                last = seq;
                return Some(SseEvent::default().event(event.name).id(seq.to_string()).data(event.data.to_string()));
            }
            Some(SseEvent::default().event(event.name).data(event.data.to_string()))
        })
        .map(Some);
    // The stream ends when the server shuts down; a page's EventSource would otherwise hold the shutdown up for good.
    let down = tokio_stream::wrappers::WatchStream::new(app.shutdown.subscribe()).filter(|down| *down).map(|_| None);
    // And when the login that let it in has ended (退出登录, a new or removed password): whenever one ends, the stream
    // looks again whether its request would still be let in. The computer itself needs no login.
    let local = auth::is_local(peer.map(|peer| peer.0.0), &headers);
    let token = headers.get(header::COOKIE).and_then(|value| value.to_str().ok()).and_then(auth::cookie_token).map(str::to_owned);
    let guard = app.clone();
    let let_in = move || local || guard.password.read().expect("password lock").is_none() || token.as_deref().is_some_and(|token| guard.sessions.valid(token));
    let out = tokio_stream::wrappers::WatchStream::new(app.sessions.changes()).filter(move |_| !let_in()).map(|_| None);
    let live = live.merge(down).merge(out).take_while(Option::is_some).filter_map(|event| event).map(Ok::<_, Infallible>);
    let stream: std::pin::Pin<Box<dyn Stream<Item = Result<SseEvent, Infallible>> + Send>> = Box::pin(tokio_stream::iter(first.into_iter().map(Ok)).chain(live));
    // An event, not a comment: the page notices by it when a stream has gone silent without an error.
    let mut response = Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).event(SseEvent::default().event("ping").data(""))).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response.headers_mut().insert("x-accel-buffering", HeaderValue::from_static("no"));
    Ok(response)
}

async fn catalog(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    let mut answer = app.catalog.to_api();
    // maa-webui's `cli_types` are the types maa-cli knows. MaaCore has no list of its types, and AsstAppendTask also
    // refuses a type it knows when the params are not complete, so it cannot be asked: every type this program sends
    // is offered, and a type MaaCore does not know is refused when the run appends it (SPEC 2, "decided which task
    // types exist").
    let mut types: Vec<&str> = TASK_TYPES.to_vec();
    types.push("StockCraft");
    answer["cli_types"] = json!(types);
    Ok(axum::Json(answer).into_response())
}

/// A piece of information a task's form shows (DESIGN 6.1): the recruitment permits (9.7).
async fn info(State(app): State<Arc<App>>, UrlPath((slug, name)): UrlPath<(String, String)>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    if name != "permits" {
        return Err(ApiError::not_found(format!("unknown information '{name}'")));
    }
    let doc = profile.permits.lock().expect("permits lock").doc();
    Ok(axum::Json(doc).into_response())
}

async fn get_config(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(profile.store.lock().await.config_doc()).into_response())
}

/// `POST /api/config`: the document, or a part of it, saved (GET and POST are the API's only methods, SPEC 4.3).
async fn save_config(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>, headers: HeaderMap, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["config", "rev"]), &["config"])?;
    let rev = body.get("rev").unwrap_or(&Value::Null);
    // A change of the container is checked against docker first, and only then (DESIGN 9.2).
    let (current, current_rev) = {
        let store = profile.store.lock().await;
        (store.config().clone(), store.config_rev())
    };
    let name = if rev.as_str() == Some(current_rev.as_str()) { store::merge_config(&current, &body["config"]).ok().map(|merged| merged["container"]["name"].clone()) } else { None };
    let renamed = name.filter(|name| *name != current["container"]["name"]);
    if let Some(name) = &renamed {
        container::check_change(&app, &profile, name).await?;
    }
    let mut store = profile.store.lock().await;
    // Programs and their folders only from this machine, whoever is logged in (SPEC 4.3).
    if !auth::is_local(peer.map(|peer| peer.0.0), &headers)
        && let Ok(merged) = store::merge_config(store.config(), &body["config"])
        && let Some(path) = store::owner_change(store.config(), &merged)
    {
        return Err(ApiError::new(403, format!("{path} can only be changed on the computer MaaCPFS runs on")).code("local_only").field(path));
    }
    let change = store.update_config(&body["config"], rev, true)?;
    let answer = store.config_doc();
    drop(store);
    if let Some(change) = change {
        if change.old["container"]["name"] != change.new["container"]["name"] {
            container::changed(&profile, &change.new["container"]["name"]);
        }
        if change.old["updates"]["auto"] != change.new["updates"]["auto"] {
            scheduler::updates_switched(&profile, &change.new);
        }
    }
    Ok(axum::Json(answer).into_response())
}

async fn get_queue(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(profile.store.lock().await.queue_doc()).into_response())
}

/// `POST /api/queue`: the list saved.
async fn save_queue(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["tasks", "rev"]), &["tasks"])?;
    let mut store = profile.store.lock().await;
    store.set_tasks(&body["tasks"], body.get("rev").unwrap_or(&Value::Null), &app.catalog.shared_entries())?;
    let answer = store.queue_doc();
    drop(store);
    profile.emit("queue", json!({}));
    Ok(axum::Json(answer).into_response())
}

async fn import_queue(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["text", "mode"]), &["text"])?;
    let mode = match body.get("mode") {
        None => "append",
        Some(mode) => doc::choice(mode, "mode", &["append", "replace"])?,
    };
    let (tasks, warnings) = store::parse_task_file(&body["text"])?;
    let mut store = profile.store.lock().await;
    store.import_tasks(tasks, mode == "replace", &app.catalog.shared_entries())?;
    let mut answer = store.queue_doc();
    drop(store);
    for warning in &warnings {
        profile.say(Level::Warn, &format!("import: {warning}"));
    }
    answer["warnings"] = json!(warnings);
    profile.emit("queue", json!({}));
    Ok(axum::Json(answer).into_response())
}

// Runs -------------------------------------------------------------------------------------------------------------

async fn run_request(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    let object = match body.get("kind").and_then(Value::as_str) {
        Some("queue") => start_queue(&app, &profile).await?,
        Some("task") => start_task(&app, &profile, body.get("id")).await?,
        Some("niuza") => start_niuza(&app, &profile, body.get("value"), body.get("options")).await?,
        Some("tool") => {
            let config = profile.store.lock().await.config().clone();
            let tool = toolbox::task(body["value"].as_str().unwrap_or_default(), &config)?;
            run::start(&app, &profile, &config, Start { kind: "tool", label: tool.kind.clone(), tasks: vec![tool], after: None, lines: Vec::new() })?
        }
        _ => return Err(ApiError::invalid("kind must be 'queue', 'task', 'niuza' or 'tool'", "kind")),
    };
    Ok(axum::Json(object).into_response())
}

/// Why 库存合成 cannot run with this installation, or None.
fn stock_unavailable(installed: &install::Installed) -> Option<String> {
    (!installed.patched).then(|| format!("MaaCore {} has no MaaCPFS patch (its crafting functions)", installed.version))
}

/// The 库存合成 tasks of a run that can be used, and the lines for the others: a list run leaves them out, a single run
/// of one is refused (400, with the field or the reason).
fn prepare_stock(tasks: Vec<Value>, installed: &install::Installed, single: bool) -> ApiResult<(Vec<Value>, Vec<String>)> {
    let mut warnings = Vec::new();
    let mut usable: Vec<String> = Vec::new();
    for task in tasks.iter().filter(|task| task["type"] == stock::TASK_TYPE) {
        match stock::selection_error(&task["params"]) {
            None => usable.push(task["id"].as_str().unwrap_or_default().to_owned()),
            Some((problem, field)) if single => return Err(ApiError::invalid(format!("{} ({}): {problem}", stock::LABEL, stock::task_name(task)), field)),
            Some((problem, _)) => warnings.push(format!("{} ({}): {problem}; left out of this run", stock::LABEL, stock::task_name(task))),
        }
    }
    if !usable.is_empty()
        && let Some(reason) = stock_unavailable(installed)
    {
        if single {
            return Err(ApiError::invalid(format!("库存合成 (stock crafting) is not available: {reason}"), "type"));
        }
        let names: Vec<String> = tasks.iter().filter(|task| usable.iter().any(|id| task["id"] == id.as_str())).map(stock::task_name).collect();
        warnings.push(format!("库存合成 is not available ({reason}); left out of this run: {}", names.join(", ")));
        usable.clear();
    }
    let kept = tasks.into_iter().filter(|task| task["type"] != stock::TASK_TYPE || usable.iter().any(|id| task["id"] == id.as_str())).collect();
    Ok((kept, warnings))
}

/// A list run: the enabled tasks of the game day (DESIGN 5).
pub async fn start_queue(app: &Arc<App>, profile: &Arc<Profile>) -> ApiResult<Value> {
    start_queue_with(app, profile, false).await
}

/// A list run; `restart_game` (a timer with `timers.force`): the game is closed first.
pub async fn start_queue_with(app: &Arc<App>, profile: &Arc<Profile>, restart_game: bool) -> ApiResult<Value> {
    let (config, tasks) = {
        let store = profile.store.lock().await;
        (store.config().clone(), store.tasks().to_vec())
    };
    let client_type = config["client_type"].as_str().unwrap_or("Official").to_owned();
    let all = tasks;
    let plan = render::plan_queue(&all, &client_type, jiff::Timestamp::now(), &app.catalog.weekly_types());
    if let Some(refusal) = plan.refusal() {
        return Err(refusal);
    }
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    let adjusted = today::adjust(app, profile, plan.run.clone(), &all, &client_type).await?;
    let (tasks, mut warnings) = prepare_stock(adjusted.tasks, &installed, false)?;
    warnings.extend(adjusted.left_out.into_iter().map(|why| format!("{why}; left out of this run")));
    let device_stops = container::device_of(app, profile, &config).is_some();
    if config["post_action"] == "exit_container" && !device_stops {
        let why = if container::OFFERED { "退出容器: there is no container to stop (none is chosen under Settings → Container, and the preset is not Waydroid)" } else { "退出 模拟器: this connection has no emulator that MaaCPFS closes" };
        warnings.push(format!("完成后: {why}; the game is closed instead"));
    }
    let mut table = None;
    let mut crafting = |task: &Value, notes: &mut Vec<String>| stock::render(task, table.get_or_insert_with(|| resource::item_table(&installed.installation, &client_type)), notes);
    // Refused only when every task left would run nothing (a list of CloseDown alone runs).
    let left_out: Vec<String> = tasks.iter().filter_map(render::left_out_note).collect();
    if left_out.len() == tasks.len() {
        return Err(ApiError::new(400, format!("nothing left to run: {}", warnings.iter().chain(&left_out).cloned().collect::<Vec<_>>().join("; "))));
    }
    let mut empty = Vec::new();
    let entries = render::queue_tasks(&config, &tasks, app.catalog, restart_game, device_stops, &mut empty, &mut crafting);
    // Nor when nothing of the list itself is left for MaaCore, which for a 库存合成 whose items the resource does not name
    // is known only now: what the program puts around the list (the closing of the game) is no run by itself.
    if !entries.iter().any(|entry| tasks.iter().any(|task| task["id"] == entry.id.as_str())) {
        return Err(ApiError::new(400, format!("nothing left to run: {}", warnings.iter().chain(&empty).cloned().collect::<Vec<_>>().join("; "))));
    }
    let label = tasks.iter().filter(|task| render::nothing_to_do(task).is_none()).map(render::task_label).collect::<Vec<_>>().join(", ");
    let mut lines: Vec<(Level, String)> = warnings.into_iter().chain(empty).map(|text| (Level::Warn, text)).collect();
    lines.extend(adjusted.lines.into_iter().chain(plan.skipped_line()).map(|text| (Level::Info, text)));
    let after = render::after(&config, device_stops);
    let started = run::start(app, profile, &config, Start { kind: "queue", label, tasks: entries, after, lines })?;
    today::stone_once(profile, &tasks).await;
    Ok(started)
}

/// 单次运行: one task of the list, whatever its weekdays and its tick.
async fn start_task(app: &Arc<App>, profile: &Arc<Profile>, id: Option<&Value>) -> ApiResult<Value> {
    let id = match id {
        Some(Value::String(id)) if !id.is_empty() => id.clone(),
        _ => return Err(ApiError::invalid("id is required", "id")),
    };
    let (config, task, all) = {
        let store = profile.store.lock().await;
        (store.config().clone(), store.find_task(&id).cloned(), store.tasks().to_vec())
    };
    let task = task.ok_or_else(|| ApiError::not_found(format!("no task with id '{id}'")).field("id"))?;
    if let Some(why) = render::nothing_to_do(&task) {
        let field = if task["type"] == "OperProgress" { "params.plans" } else { "params.task_names" };
        return Err(ApiError::invalid(format!("{}: {why}, nothing to run", render::task_label(&task)), field));
    }
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    let mut task = task;
    task["enabled"] = json!(true);
    let client_type = config["client_type"].as_str().unwrap_or("Official").to_owned();
    let adjusted = today::adjust(app, profile, vec![task.clone()], &all, &client_type).await?;
    if let Some(why) = adjusted.left_out.into_iter().next() {
        return Err(ApiError::invalid(why, "params.stage").code("no_open_stage"));
    }
    let (tasks, _) = prepare_stock(adjusted.tasks, &installed, true)?;
    let mut notes = Vec::new();
    let mut crafting = |task: &Value, notes: &mut Vec<String>| stock::render(task, &resource::item_table(&installed.installation, &client_type), notes);
    let mut single = config.clone();
    single["post_action"] = json!("none");
    let entries = render::queue_tasks(&single, &tasks, app.catalog, false, false, &mut notes, &mut crafting);
    if entries.is_empty() {
        return Err(ApiError::invalid(notes.join("; "), "type"));
    }
    let lines = notes.into_iter().map(|note| (Level::Warn, note)).chain(adjusted.lines.into_iter().map(|line| (Level::Info, line))).collect();
    let started = run::start(app, profile, &config, Start { kind: "task", label: render::task_label(&task), tasks: entries, after: None, lines })?;
    today::stone_once(profile, &tasks).await;
    Ok(started)
}

/// The entries of 牛杂 and 自动战斗 for a profile's client type; `force`: fetch the activity list now.
async fn niuza_listing(app: &Arc<App>, profile: &Profile, force: bool) -> Value {
    let client_type = profile.store.lock().await.config()["client_type"].as_str().unwrap_or("Official").to_owned();
    let (activity, data) = (app.activity.clone(), app.data.clone());
    let catalog = app.catalog;
    tokio::task::spawn_blocking(move || {
        let fetched = activity.get(force);
        let (names, core, level) = install::installed(&data).map(|installed| (niuza::task_names(&installed.installation), installed.version.clone(), installed.level())).unwrap_or_default();
        niuza::listing(catalog, &fetched, &client_type, &names, &core, level)
    })
    .await
    .unwrap_or_else(|_| json!({"entries": [], "fetched_at": null, "source": "none"}))
}

async fn niuza_get(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(niuza_listing(&app, &profile, false).await).into_response())
}

async fn niuza_refresh(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(niuza_listing(&app, &profile, true).await).into_response())
}

/// A 牛杂 or 自动战斗 entry (DESIGN 7): its options are saved first, then its task runs alone.
async fn start_niuza(app: &Arc<App>, profile: &Arc<Profile>, value: Option<&Value>, options: Option<&Value>) -> ApiResult<Value> {
    let value = match value {
        Some(Value::String(value)) if !value.is_empty() => value.clone(),
        _ => return Err(ApiError::invalid("value is required", "value")),
    };
    let (config, tasks) = {
        let store = profile.store.lock().await;
        (store.config().clone(), store.tasks().to_vec())
    };
    let options = match options {
        None | Some(Value::Null) => config["niuza"]["options"].get(&value).cloned().unwrap_or_else(|| json!({})),
        Some(options) => options.clone(),
    };
    let options = options.as_object().cloned().ok_or_else(|| ApiError::invalid("options must be an object", "options"))?;
    if !profile.is_idle() {
        return Err(ApiError::conflict("a run is already active"));
    }
    let listing = niuza_listing(app, profile, false).await;
    let entry = listing["entries"].as_array().into_iter().flatten().find(|entry| entry["value"] == value.as_str()).cloned().ok_or_else(|| ApiError::not_found(format!("unknown 牛杂 entry '{value}'")).field("value"))?;
    if entry["usable"] != true {
        return Err(ApiError::invalid(format!("{value} cannot run: {}", entry["reason"].as_str().unwrap_or_default()), "value"));
    }
    if entry["build"] == "copilot" {
        return copilot::start(app, profile, &entry, &options).await;
    }
    // An entry that shares the list's task (自动肉鸽, DESIGN 7.4) runs that task as 单次运行 does.
    if entry["shared_with_list"] == true
        && let Some(shared) = store::shared_task(&tasks, entry["task_type"].as_str().unwrap_or_default())
    {
        return start_task(app, profile, Some(&shared["id"])).await;
    }
    let client_type = config["client_type"].as_str().unwrap_or("Official").to_owned();
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    let names = if entry["build"] == "yellow_tickets" { niuza::task_names(&installed.installation) } else { Default::default() };
    let (mut tasks, count) = niuza::build_tasks(&entry, &options, &client_type, app.catalog, &names)?;
    if count > 0 && !installed.patched {
        return Err(ApiError::invalid(format!("合成数量 above 0 is not available: {}", stock_unavailable(&installed).unwrap_or_default()), "options.count"));
    }
    let selected = if entry["page"] == "battle" { "selected_battle" } else { "selected" };
    // A dry run of 紫票商店 is asked for each time: saved, the next start from the page would buy nothing either.
    let mut kept = options.clone();
    if entry["build"] == "intel_shop" {
        kept.remove(niuza::DRY);
    }
    let saved = profile.store.lock().await.update_config(&json!({"niuza": {selected: value, "options": {value.as_str(): kept}}}), &Value::Null, false)?;
    let config = saved.map(|change| change.new).unwrap_or(config);
    // Only `build: task` entries carry the params of a task type; the others are fixed Custom tasks.
    if entry["build"] == "task"
        && let [task] = tasks.as_mut_slice()
        && let Some(fields) = app.catalog.tasks.get(&task.kind).and_then(|schema| schema["fields"].as_array())
    {
        task.params = render::sent_params(&task.params, fields);
    }
    let lines = if count > 0 { vec![(Level::Info, format!("number to craft: {count}, in batches read back from the page (MaaCPFS's crafting code)"))] } else { Vec::new() };
    run::start(app, profile, &config, Start { kind: "niuza", label: value, tasks, after: None, lines })
}

async fn copilot_load(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    Ok(axum::Json(copilot::load(&app, &profile, &body).await?).into_response())
}

async fn copilot_summary(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, Query(query): Query<BTreeMap<String, String>>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(copilot::summaries(&app, &profile, query.get("ids").map(String::as_str)).await?).into_response())
}

/// `GET /api/options/<source>`: `stages`, `operators` or `items`.
async fn options(State(app): State<Arc<App>>, UrlPath((slug, source)): UrlPath<(String, String)>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let installation = install::installed(&app.data).map(|installed| (installed.installation, installed.version));
    let answer = match source.as_str() {
        "operators" | "items" => {
            let wanted = source.clone();
            tokio::task::spawn_blocking(move || match installation {
                None => json!({"options": [], "available": false}),
                Some((installation, _)) if wanted == "operators" => options::operators(&installation),
                Some((installation, _)) => options::items(&installation),
            })
            .await
            .unwrap_or_else(|_| json!({"options": [], "available": false}))
        }
        "infrast_plans" => {
            let files = render::ProfileFolders::of(&profile.folder).files;
            tokio::task::spawn_blocking(move || baseplans::list(&files, installation.as_ref().map(|(installation, _)| installation))).await.unwrap_or_else(|_| json!({"options": []}))
        }
        "stages" => {
            let client_type = profile.store.lock().await.config()["client_type"].as_str().unwrap_or("Official").to_owned();
            let stock = profile.depot.lock().expect("depot lock").items.clone();
            let (worker, client) = (app.clone(), client_type.clone());
            let (result, table) = tokio::task::spawn_blocking(move || {
                let fetched = worker.activity.get(false);
                let table = if stagedrops::CLIENT_TYPES.contains(&client.as_str()) { worker.stage_drops.table() } else { Default::default() };
                let (names, version, drops) = match &installation {
                    Some((installation, version)) => (niuza::task_names(installation), version.clone(), options::DropData { names: options::item_names(installation), main: options::main_drops(installation), stock, table: table.clone() }),
                    None => (Default::default(), String::new(), options::DropData { stock, table: table.clone(), ..Default::default() }),
                };
                let mut result = options::stage_options(worker.catalog.stages.as_slice(), fetched.data.as_ref(), &client, jiff::Timestamp::now(), &names, &version, &drops);
                result["fetched_at"] = json!(fetched.fetched_at.map(|at| at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()));
                result["source"] = json!(fetched.source);
                if !fetched.error.is_empty() {
                    result["error"] = json!(fetched.error);
                }
                (result, table)
            })
            .await
            .map_err(|_| ApiError::new(500, "the stage suggestions could not be made"))?;
            if stagedrops::CLIENT_TYPES.contains(&client_type.as_str()) {
                // In the background, never holding up this answer; open pages hear of a new extract on the event stream.
                let notify = app.clone();
                app.stage_drops.want(options::table_gaps(&result, &table), move || {
                    for profile in notify.listed() {
                        profile.emit("stages", json!({}));
                    }
                });
            }
            result
        }
        _ => return Err(ApiError::not_found(format!("unknown option source '{source}'"))),
    };
    Ok(axum::Json(answer).into_response())
}

/// The results of 公招识别, 干员识别 and 仓库识别.
async fn toolbox_get(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let client_type = profile.store.lock().await.config()["client_type"].as_str().unwrap_or("Official").to_owned();
    let answer = tokio::task::spawn_blocking(move || {
        let installation = install::installed(&app.data).map(|installed| installed.installation);
        let recruit = profile.recruit.lock().expect("recruit lock").clone();
        toolbox::answer(&recruit, &profile.operbox.lock().expect("operators lock"), &profile.depot.lock().expect("depot lock"), installation.as_ref(), &client_type)
    })
    .await
    .map_err(|_| ApiError::new(500, "the results could not be read"))?;
    Ok(axum::Json(answer).into_response())
}

async fn infrast_file(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["name", "text"]), &["name", "text"])?;
    let (name, text) = (doc::string(&body["name"], "name")?, doc::string(&body["text"], "text")?);
    Ok(axum::Json(baseplans::save(&render::ProfileFolders::of(&profile.folder).files, name, text)?).into_response())
}

async fn containers(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(container::containers(&app, &profile).await).into_response())
}

async fn versions(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    let data = app.data.clone();
    let answer = tokio::task::spawn_blocking(move || versions::versions(&data)).await.map_err(|_| ApiError::new(500, "the versions could not be read"))?;
    Ok(axum::Json(answer).into_response())
}

async fn about(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    Ok(axum::Json(versions::about()).into_response())
}

/// `POST /api/update`: `{"target": "hot-update|core|all"}` starts a run of kind `update`.
async fn update_request(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["target"]), &["target"])?;
    let target = body["target"].as_str().unwrap_or_default();
    Ok(axum::Json(run::start_update(&app, &profile, target, target, None, false)?).into_response())
}

/// `GET /api/webui`: this program's newest release (maa-webui DESIGN 13).
async fn webui(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    Ok(axum::Json(release::answer(&app.data)).into_response())
}

/// `POST /api/webui/check`: asks GitHub at once; every page hears of the result.
async fn webui_check(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    check_release(&app, None).await;
    Ok(axum::Json(release::answer(&app.data)).into_response())
}

/// The release check, off the async threads; `webui` tells every page to ask again.
pub async fn check_release(app: &Arc<App>, max_age: Option<Duration>) {
    let (data, sources) = (app.data.clone(), app.settings.update_sources.clone());
    let _ = tokio::task::spawn_blocking(move || release::check(&data, &sources, max_age)).await;
    for profile in app.listed() {
        profile.emit("webui", json!({}));
    }
}

/// `POST /api/webui/update` `{"version"}` (SPEC 12): the newer release the page showed, for an install this program can
/// replace. With a run in progress it answers 409 `runs_active` and their names, for the page to warn; `"stop_runs":
/// true` goes on, and stops them once the new program is in place. 202 once it has started; the server ends and the new
/// program takes its place. A timer that falls into that moment is missed (the user's choice, 2026-12-23).
async fn webui_update(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    app.profile(&slug)?;
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["version", "stop_runs"]), &["version"])?;
    let version = doc::string(&body["version"], "version")?.to_owned();
    if release::newer(&release::stored(&app.data)).as_deref() != Some(version.as_str()) {
        return Err(ApiError::conflict("that is not the newer release this page showed; check again").field("version"));
    }
    let kind = selfupdate::kind();
    let eligible = selfupdate::eligible(&kind);
    if eligible["ok"] != true {
        return Err(ApiError::conflict(eligible["detail"].as_str().unwrap_or_default()).code("other"));
    }
    if selfupdate::progress(&app.data)["status"] == "running" {
        return Err(ApiError::conflict("an update of MaaCPFS is under way"));
    }
    let running: Vec<String> = app.listed().iter().filter(|profile| !profile.is_idle()).map(|profile| profile.name()).collect();
    if !running.is_empty() && body["stop_runs"] != true {
        return Err(ApiError::conflict(format!("a run is active ({}); the update would stop it", running.join(", "))).code("runs_active").extra("names", json!(running)));
    }
    // One at a time, from this moment: two clicks in the same instant, from two pages, would both find no update at work.
    if app.updating.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err(ApiError::conflict("an update of MaaCPFS is under way"));
    }
    let (worker, sources) = (app.clone(), app.settings.update_sources.clone());
    tokio::spawn(async move {
        let data = worker.data.clone();
        let done = tokio::task::spawn_blocking(move || selfupdate::install(&data, &sources, &version, &kind)).await;
        if !matches!(done, Ok(Ok(()))) {
            // It failed: another one may be tried. After one that went well the program restarts.
            worker.updating.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        for profile in worker.listed() {
            profile.emit("webui", json!({}));
        }
        if matches!(done, Ok(Ok(()))) {
            for profile in worker.listed().iter().filter(|profile| !profile.is_idle()) {
                profile.say(Level::Warn, "MaaCPFS restarts for its update");
                run::stop(profile, false);
                scheduler::wait_idle(profile).await;
            }
            worker.restart.store(true, std::sync::atomic::Ordering::SeqCst);
            worker.quit.notify_one();
        }
    });
    Ok((StatusCode::ACCEPTED, axum::Json(release::answer(&app.data))).into_response())
}

async fn webui_log(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    Ok(axum::Json(json!({"text": selfupdate::log_text(&app.data)})).into_response())
}

// Login (SPEC 7) --------------------------------------------------------------------------------------------------

fn peer_of<B>(request: &axum::http::Request<B>) -> Option<std::net::SocketAddr> {
    request.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|info| info.0)
}

fn logged_in(app: &App, headers: &HeaderMap) -> bool {
    headers.get(header::COOKIE).and_then(|value| value.to_str().ok()).and_then(auth::cookie_token).is_some_and(|token| app.sessions.valid(token))
}

/// With a password, every path but the login's own and the page's files needs a session, unless the request comes
/// from this machine. A page is sent to `/login`; anything else gets 401 with the code `login`.
async fn login_layer(State(app): State<Arc<App>>, request: axum::http::Request<axum::body::Body>, next: axum::middleware::Next) -> Response {
    let path = request.uri().path();
    let open = path == "/login" || path.starts_with("/static/") || path.starts_with("/local/") || matches!(path, "/api/login" | "/api/logout" | "/api/session");
    let needed = app.password.read().expect("password lock").is_some();
    if !needed || open || auth::is_local(peer_of(&request), request.headers()) || logged_in(&app, request.headers()) {
        return next.run(request).await;
    }
    if request.method() == axum::http::Method::GET && guards::is_page(path) {
        let target = request.uri().path_and_query().map(|value| value.as_str()).unwrap_or("/");
        return page::redirect(&format!("/login?next={}", page::encode_query(target)));
    }
    ApiError::new(401, "log in first: this page has a password").code("login").into_response()
}

async fn login_page(State(app): State<Arc<App>>, Query(query): Query<BTreeMap<String, String>>, headers: HeaderMap, request: axum::extract::Request) -> Response {
    let needed = app.password.read().expect("password lock").is_some();
    if !needed || auth::is_local(peer_of(&request), &headers) || logged_in(&app, &headers) {
        return page::redirect(&page::safe_next(query.get("next").map(String::as_str)));
    }
    page::login(&app, &query, &headers)
}

/// `POST /api/login` `{"password"}`: the session cookie, 401 `wrong_password`, or 429 `too_many` with `retry_in`.
async fn login(State(app): State<Arc<App>>, axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>, bytes: Bytes) -> ApiResult<Response> {
    let body = body(&bytes)?;
    doc::object(&body, "", Some(&["password"]), &["password"])?;
    let password = doc::string(&body["password"], "password")?;
    let Some(stored) = app.password.read().expect("password lock").clone() else {
        return Ok(axum::Json(auth::session_doc(false, true, false)).into_response());
    };
    let address = peer.ip().to_canonical();
    if let Some(seconds) = app.sessions.held_off(address) {
        return Err(ApiError::new(429, "too many wrong passwords; try again later").code("too_many").extra("retry_in", json!(seconds)));
    }
    let (sessions, typed) = (app.clone(), password.to_owned());
    let token = tokio::task::spawn_blocking(move || sessions.sessions.login(address, &typed, &stored)).await.map_err(|_| ApiError::new(500, "the password could not be checked"))?;
    let Some(token) = token else {
        return Err(ApiError::new(401, "wrong password").code("wrong_password").field("password"));
    };
    let mut response = axum::Json(auth::session_doc(true, true, false)).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&auth::set_cookie(&token)).map_err(|_| ApiError::new(500, "no cookie"))?);
    Ok(response)
}

async fn logout(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(token) = headers.get(header::COOKIE).and_then(|value| value.to_str().ok()).and_then(auth::cookie_token) {
        app.sessions.logout(token);
    }
    let mut response = axum::Json(json!({"ok": true})).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&auth::clear_cookie()).expect("a cookie"));
    response
}

/// `GET /api/session`: `{"password", "logged_in", "local"}`.
async fn session(State(app): State<Arc<App>>, headers: HeaderMap, request: axum::extract::Request) -> Response {
    let needed = app.password.read().expect("password lock").is_some();
    axum::Json(auth::session_doc(needed, logged_in(&app, &headers), auth::is_local(peer_of(&request), &headers))).into_response()
}

async fn power_cancel(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    Ok(axum::Json(power::cancel_request(&app)?).into_response())
}

async fn stop_request(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    Ok(axum::Json(run::stop(&profile, true)).into_response())
}

async fn pause_request(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let body = body(&bytes)?;
    if let Some(name) = body.as_object().into_iter().flat_map(|map| map.keys()).find(|name| *name != "paused") {
        return Err(ApiError::invalid(format!("unknown field {name}"), name.clone()));
    }
    let paused = body.get("paused").and_then(Value::as_bool).ok_or_else(|| ApiError::invalid("paused must be true or false", "paused"))?;
    Ok(axum::Json(run::pause(&profile, paused).await?).into_response())
}

// The device ----------------------------------------------------------------------------------------------------

/// `GET /api/emulators` (Windows, SPEC 5.2 find it for me): the running emulators with their own adb and the
/// addresses that adb lists as ready or that answer, else all of the emulator's usual ones; `adb_listed` says which.
async fn emulators(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    app.profile(&slug)?;
    let found = tokio::task::spawn_blocking(emulator::running).await.unwrap_or_default();
    let mut listed = Vec::new();
    let mut taken: Vec<u16> = Vec::new();
    for one in found {
        let ready = match &one.adb {
            // MuMu on ARM names its address itself, and has no usual ones.
            _ if one.emulator == emulator::Emulator::MuMuArm => one.address.iter().cloned().collect(),
            // adb lists every device it knows: a phone on USB is not this emulator.
            Some(adb) => emulator::adb_devices(&device::run(adb, &["devices"]).await.text()).into_iter().filter(|address| emulator::is_emulator_address(address)).collect(),
            None => Vec::new(),
        };
        let ready = one.emulator.not_of_others(ready, &taken);
        // adb knows an instance only once it was connected: else the usual addresses that something answers on.
        let ready = if ready.is_empty() { one.emulator.not_of_others(emulator::answering(one.emulator.addresses()).await, &taken) } else { ready };
        let ready = one.emulator.claim(ready, &mut taken);
        let adb_listed = !ready.is_empty();
        let addresses = if adb_listed { ready } else { one.emulator.addresses().iter().map(|address| (*address).to_owned()).collect() };
        listed.push(json!({
            "name": one.emulator.name(), "config": one.emulator.config(), "program": one.program.to_string_lossy(),
            "adb": one.adb.as_ref().map(|adb| adb.to_string_lossy().into_owned()), "install": one.install().map(|install| install.to_string_lossy().into_owned()),
            "addresses": addresses, "adb_listed": adb_listed, "instance": one.instance,
        }));
    }
    Ok(axum::Json(json!({"supported": cfg!(windows), "emulators": listed})).into_response())
}

/// `POST /api/restart-elevated`: this program again with administrator rights, for the game's Windows client, as MAA's GUI
/// offers. Only from this machine, where Windows asks the user, and not during a run. The server ends once the new
/// program has been started; that one waits for it.
async fn restart_elevated(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>, headers: HeaderMap) -> ApiResult<Response> {
    app.profile(&slug)?;
    if !auth::is_local(peer.map(|peer| peer.0.0), &headers) {
        return Err(ApiError::new(403, "only on the computer MaaCPFS runs on: Windows asks for permission there").code("local_only"));
    }
    if app.elevation() == Some("has") {
        return Err(ApiError::conflict("this program runs as administrator already").code("elevated"));
    }
    let elevate = app.elevate.lock().expect("elevate lock").clone();
    let Some(elevate) = elevate.filter(|_| app.elevation() == Some("can")) else {
        return Err(ApiError::conflict("this program cannot restart itself as administrator; start it so by hand").code("no_elevation"));
    };
    if let Some(busy) = app.listed().iter().find(|profile| !profile.is_idle()) {
        return Err(ApiError::conflict(format!("a run is active ({}); restart when it has ended", busy.name())));
    }
    match tokio::task::spawn_blocking(move || elevate()).await {
        Ok(Ok(())) => {
            app.quit.notify_one();
            Ok(axum::Json(json!({"ok": true})).into_response())
        }
        Ok(Err(error)) if error.raw_os_error() == Some(emulator::DECLINED) => Err(ApiError::conflict("the permission was not given").code("elevation_declined")),
        Ok(Err(error)) => Err(ApiError::new(500, format!("cannot restart as administrator: {error}"))),
        Err(error) => Err(ApiError::new(500, format!("cannot restart as administrator: {error}"))),
    }
}

/// `POST /api/ocr-test` (设置 → 性能设置 → 测试 OCR 兼容性): MaaCore reads its test pictures with the GPU of the saved
/// settings, in a process of its own; the answer is the report (`ocr::test`). At any time, as in MAA's GUI.
async fn ocr_test(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let config = profile.store.lock().await.config().clone();
    Ok(axum::Json(super::ocr::test(&app, &config).await?).into_response())
}

async fn connection_test(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let config = profile.store.lock().await.config().clone();
    if playcover::chosen(&config) {
        let result = playcover::test(&config).await;
        if result["ok"] == true {
            end_setup_hint(&profile);
        }
        return Ok(axum::Json(result).into_response());
    }
    if config["connection"]["preset"] == "PC" {
        let result = emulator::window_test(&config);
        if result["ok"] == true {
            end_setup_hint(&profile);
        }
        return Ok(axum::Json(result).into_response());
    }
    let waydroid = container::device_of(&app, &profile, &config) == Some("waydroid");
    let mut address = match device::address_now(&config).await {
        Ok(address) => address,
        Err(reason) => return Ok(axum::Json(json!({"ok": false, "steps": [{"name": "connect", "ok": false, "detail": reason}]})).into_response()),
    };
    let mut first = None;
    if waydroid {
        // Waydroid's own address (DESIGN 9.5); while it is off the test says so and never starts it.
        let status = app.waydroid.status(true).await;
        let failed = |detail: &str| axum::Json(json!({"ok": false, "steps": [{"name": "waydroid", "ok": false, "detail": detail}]})).into_response();
        if !status.running {
            return Ok(failed(if app.waydroid.busy() { waydroid::STARTING } else { waydroid::off_text(&status) }));
        }
        address = app.waydroid.address(&address).await;
        if address.is_empty() {
            return Ok(failed("running, but its address is not known yet; try again in a moment"));
        }
        // Its own address, also when the settings have another one: that one is tested as it is, and this says why it fails.
        first = Some(json!({"name": "waydroid", "ok": true, "detail": format!("running, its own address is {}", if status.address.is_empty() { "not known yet" } else { &status.address })}));
    }
    let mut result = device::test(&config, &address).await;
    if let Some(first) = first
        && let Some(steps) = result["steps"].as_array_mut()
    {
        steps.insert(0, first);
    }
    if result["ok"] == true {
        end_setup_hint(&profile);
    } else if waydroid {
        app.waydroid.forget();
    } else if let Some(note) = container::not_running_note(&app, &profile, &config).await
        && let Some(steps) = result["steps"].as_array_mut()
    {
        steps.push(json!({"name": "container", "ok": false, "detail": note}));
    }
    Ok(axum::Json(result).into_response())
}

/// The screenshot panel needs adb; the game's Windows client has none (SPEC 5.4: a view worker, later).
const NO_PANEL_PC: &str = "the screenshot panel is not available for the game's Windows client yet; the game is in its own window";

async fn screenshot(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let config = profile.store.lock().await.config().clone();
    if config["connection"]["preset"] == "PC" {
        return Err(ApiError::new(503, NO_PANEL_PC).code("no_panel"));
    }
    if playcover::chosen(&config) {
        // During a run MaaCore has the game for itself.
        if !profile.is_idle() && profile.run_object()["kind"] != "update" {
            return Err(ApiError::new(503, "no picture during a run").code("panel_busy"));
        }
        let png = playcover_picture(&profile, &config).await?;
        return Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], png).into_response());
    }
    if let Some(off) = waydroid_off(&app, &profile, &config).await {
        return Err(off); // never started for a screenshot (DESIGN 9.5)
    }
    let address = device_address(&app, &profile, &config).await?;
    let shot = profile.shots.lock().await.capture(&config, &address).await;
    let png = match shot {
        Ok(png) => png,
        Err(error) if error.status == 503 => match failed_note(&app, &profile, &config).await {
            // The page shows a black screen with a short text for it instead of the message.
            Some(note) => return Err(ApiError::new(503, note).code("container_off")),
            None => return Err(error),
        },
        Err(error) => return Err(error),
    };
    let mut response = png.into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn playcover_picture(profile: &Profile, config: &Value) -> ApiResult<Vec<u8>> {
    let mut shots = profile.shots.lock().await;
    let unreachable = |reason: String| ApiError::new(503, format!("the game does not answer: {reason}"));
    let mut tools = playcover::Tools::open(&playcover::address(config)).await.map_err(unreachable)?;
    let png = tools.picture().await.map_err(unreachable)?;
    shots.size = Some((i64::from(tools.size.0), i64::from(tools.size.1)));
    Ok(png)
}

/// `POST /api/screen-recording`: asks macOS to let this program record the screen, and opens the place in 系统设置 where
/// it is allowed. Only from the Mac itself, where the question shows.
async fn screen_recording(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>, headers: HeaderMap) -> ApiResult<Response> {
    app.profile(&slug)?;
    if !auth::is_local(peer.map(|peer| peer.0.0), &headers) {
        return Err(ApiError::new(403, "only on the Mac MaaCPFS runs on").code("local_only"));
    }
    let allowed = tokio::task::spawn_blocking(crate::platform::ask_to_record_screen).await.unwrap_or(false);
    if !allowed && cfg!(target_os = "macos") {
        device::run(std::path::Path::new("/usr/bin/open"), &["x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"]).await;
    }
    Ok(axum::Json(json!({"allowed": allowed})).into_response())
}

/// 9.3: a tap, a swipe or the back key, never while a task runs unless it is paused.
async fn touch(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, bytes: Bytes) -> ApiResult<Response> {
    let profile = app.profile(&slug)?;
    let run = profile.run_object();
    if run["state"] != "idle" && run["kind"] != "update" && run["paused"] != true {
        return Err(ApiError::conflict("a task is running; touch input is possible again when it has ended or is paused"));
    }
    if profile.container_lock.try_lock().is_err() {
        return Err(ApiError::conflict("the device's container is being started or stopped"));
    }
    if app.waydroid.busy() {
        return Err(ApiError::conflict(waydroid::STARTING));
    }
    let body = body(&bytes)?;
    let config = profile.store.lock().await.config().clone();
    if config["connection"]["preset"] == "PC" {
        return Err(ApiError::new(503, NO_PANEL_PC).code("no_panel"));
    }
    let mut shots = profile.shots.lock().await;
    let words = device::input_words(&body, shots.size)?;
    if playcover::chosen(&config) {
        // Also not while a run is paused: MaaCore keeps its connection to the game then.
        if !profile.is_idle() && profile.run_object()["kind"] != "update" {
            return Err(ApiError::conflict("a task is running; under PlayCover touch input is possible again when it has ended"));
        }
        let mut tools = playcover::Tools::open(&playcover::address(&config)).await.map_err(|reason| ApiError::new(503, format!("the game does not answer: {reason}")))?;
        tools.input(&words).await.map_err(|reason| ApiError::new(503, reason))?;
        return Ok(axum::Json(json!({"ok": true})).into_response());
    }
    if let Some(off) = waydroid_off(&app, &profile, &config).await {
        return Err(ApiError::new(503, off.message));
    }
    let address = device_address(&app, &profile, &config).await?;
    match shots.input(&config, &address, &words).await {
        Ok(()) => Ok(axum::Json(json!({"ok": true})).into_response()),
        Err(error) if error.status == 503 => match failed_note(&app, &profile, &config).await {
            Some(note) => Err(ApiError::new(503, note)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The address the server talks to the device on: the one in the settings as it is; with the preset Waydroid an empty
/// one means `<IP>:5555` from `waydroid status`.
async fn device_address(app: &App, profile: &Profile, config: &Value) -> ApiResult<String> {
    let address = device::address_now(config).await.map_err(|reason| ApiError::new(503, reason))?;
    Ok(if container::device_of(app, profile, config) == Some("waydroid") { app.waydroid.address(&address).await } else { address })
}

/// With the preset Waydroid, the answer of the screenshot and touch input when Waydroid does not run or there is no
/// address yet, without asking adb: while it is being started or stopped that message, while it is off the panel's
/// black screen (`container_off`).
async fn waydroid_off(app: &App, profile: &Profile, config: &Value) -> Option<ApiError> {
    if container::device_of(app, profile, config) != Some("waydroid") {
        return None;
    }
    let status = app.waydroid.status(false).await;
    if status.running && (!device::address_of(config).is_empty() || !status.address.is_empty()) {
        return None;
    }
    if status.running || app.waydroid.busy() {
        return Some(ApiError::new(503, waydroid::STARTING));
    }
    Some(ApiError::new(503, waydroid::off_text(&status)).code("container_off"))
}

/// adb did not reach the device: Waydroid's remembered address is dropped, and the reason when the device is off.
async fn failed_note(app: &App, profile: &Profile, config: &Value) -> Option<&'static str> {
    if container::device_of(app, profile, config) == Some("waydroid") {
        app.waydroid.forget();
        let status = app.waydroid.status(false).await;
        return (!status.running).then(|| waydroid::off_text(&status));
    }
    container::not_running_note(app, profile, config).await
}

async fn not_found() -> ApiError {
    ApiError::not_found("not found")
}

// Pages -----------------------------------------------------------------------------------------------------------

async fn selector_page(State(app): State<Arc<App>>, RawQuery(raw): RawQuery, Query(query): Query<BTreeMap<String, String>>, headers: HeaderMap) -> Response {
    // Without 多用户模式: the one user's 一键长草, made first when there is none.
    if !page::multi_user(&app.data) {
        let kept = raw.map(|raw| format!("?{raw}")).unwrap_or_default();
        return match app.single_profile().await {
            Some(slug) => page::redirect(&format!("/{slug}/farm{kept}")),
            None => ApiError::new(500, "the user could not be made").into_response(),
        };
    }
    let listed = app.listed();
    if listed.len() == 1 && !query.contains_key("list") {
        let kept = raw.map(|raw| format!("?{raw}")).unwrap_or_default();
        return page::redirect(&format!("/{}/farm{kept}", listed[0].slug));
    }
    page::selector(&app, &query, &headers)
}

/// `/<slug>` and `/<slug>/`: to its 一键长草, the query kept.
async fn profile_root(State(app): State<Arc<App>>, UrlPath(slug): UrlPath<String>, RawQuery(raw): RawQuery) -> Response {
    if app.profile(&slug).is_err() {
        return ApiError::not_found("no such profile").into_response();
    }
    page::redirect(&format!("/{slug}/farm{}", raw.map(|raw| format!("?{raw}")).unwrap_or_default()))
}

async fn profile_view(State(app): State<Arc<App>>, UrlPath((slug, view)): UrlPath<(String, String)>, Query(query): Query<BTreeMap<String, String>>) -> Response {
    let Ok(profile) = app.profile(&slug) else {
        return ApiError::not_found("no such profile").into_response();
    };
    if !["farm", "battle", "niuza", "settings"].contains(&view.as_str()) {
        return ApiError::not_found("not found").into_response();
    }
    let config = profile.store.lock().await.config().clone();
    page::profile(&app, &slug, &view, &query, &config, &profile.name())
}

async fn static_file(State(app): State<Arc<App>>, UrlPath(path): UrlPath<String>) -> Response {
    page::asset(&app, &path)
}

pub fn router(app: Arc<App>) -> Router {
    // Listening on every address (remote access on): this machine's LAN addresses are names of it too.
    let mut allowed = app.settings.allowed_hosts.clone();
    if app.settings.host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_unspecified()) {
        allowed.extend(local::lan_addresses().iter().map(|address| if address.contains(':') { format!("[{address}]:{}", app.settings.port) } else { format!("{address}:{}", app.settings.port) }));
    }
    let guard = Arc::new(Guard::new(guards::accepted_hosts(&app.settings.host, app.settings.port, &allowed), "allowed_hosts in server.json"));
    Router::new()
        .route("/", get(selector_page))
        .route("/login", get(login_page))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/session", get(session))
        .route("/static/{*path}", get(static_file))
        .route("/api/instances", get(instances).post(add_instance))
        .route("/api/instances/enabled", post(instance_enabled))
        .route("/{slug}/api/state", get(state))
        .route("/{slug}/api/enabled", post(enabled))
        .route("/{slug}/api/setup-hint", post(setup_hint))
        .route("/{slug}/api/log", get(log))
        .route("/{slug}/api/log/stream", get(log_stream))
        .route("/{slug}/api/catalog", get(catalog))
        .route("/{slug}/api/info/{name}", get(info))
        .route("/{slug}/api/options/{source}", get(options))
        .route("/{slug}/api/config", get(get_config).post(save_config))
        .route("/{slug}/api/queue", get(get_queue).post(save_queue))
        .route("/{slug}/api/queue/import", post(import_queue))
        .route("/{slug}/api/run", post(run_request))
        .route("/{slug}/api/stop", post(stop_request))
        .route("/{slug}/api/power/cancel", post(power_cancel))
        .route("/{slug}/api/pause", post(pause_request))
        .route("/{slug}/api/niuza", get(niuza_get))
        .route("/{slug}/api/niuza/refresh", post(niuza_refresh))
        .route("/{slug}/api/infrast/files", post(infrast_file))
        .route("/{slug}/api/toolbox", get(toolbox_get))
        .route("/{slug}/api/copilot/load", post(copilot_load))
        .route("/{slug}/api/copilot/summary", get(copilot_summary))
        .route("/{slug}/api/containers", get(containers))
        .route("/{slug}/api/versions", get(versions))
        .route("/{slug}/api/update", post(update_request))
        .route("/{slug}/api/webui", get(webui))
        .route("/{slug}/api/webui/check", post(webui_check))
        .route("/{slug}/api/webui/update", post(webui_update))
        .route("/{slug}/api/webui/log", get(webui_log))
        .route("/{slug}/api/about", get(about))
        .route("/{slug}/api/connection/test", post(connection_test))
        .route("/{slug}/api/ocr-test", post(ocr_test))
        .route("/{slug}/api/emulators", get(emulators))
        .route("/{slug}/api/restart-elevated", post(restart_elevated))
        .route("/{slug}/api/screen-recording", post(screen_recording))
        .route("/{slug}/api/screenshot.png", get(screenshot))
        .route("/{slug}/api/touch", post(touch))
        .route("/{slug}/api/{*rest}", axum::routing::any(not_found))
        .route("/{slug}", get(profile_root))
        .route("/{slug}/", get(profile_root))
        .route("/{slug}/{view}", get(profile_view))
        .merge(local::routes(&app))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(guards::MAX_BODY))
        .layer(axum::middleware::from_fn_with_state(app.clone(), login_layer))
        .layer(axum::middleware::from_fn_with_state(guard, guards::guard))
        .with_state(app)
}
