//! The server over HTTP, as the page and maa-webui's tests use it: profiles added by name, the guards, settings and
//! the task list with their revisions, the timer switch, the log and its event stream. No device, no MaaCore.

use std::{
    io::{BufRead, BufReader},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

mod common;

use maacpfs::server::{
    app::{App, ServerSettings, router},
    log::Level,
    render, scheduler,
};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Server {
    base: String,
    app: Arc<App>,
    /// The server's runtime, for steps the tests take themselves (a timer's tick).
    handle: tokio::runtime::Handle,
    agent: ureq::Agent,
    data: TempDir,
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Value,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

fn start() -> Server {
    start_full("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9")
}

/// With the addresses of MAA's activity list and of prts.plus (by default nothing answers there).
fn start_full(activity_url: &str, copilot_url: &str) -> Server {
    start_custom(activity_url, copilot_url, |_| {})
}

/// With the settings changed by `change` too.
fn start_custom(activity_url: &str, copilot_url: &str, change: impl FnOnce(&mut ServerSettings)) -> Server {
    let data = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    // 多用户模式, so that the tests add users (`without_multi_user_mode` switches it off).
    std::fs::write(data.path().join("server.json"), r#"{"multi_user": true}"#).unwrap();
    let mut settings = ServerSettings { host: "127.0.0.1".into(), port, activity_url: activity_url.into(), copilot_url: copilot_url.into(), stage_table_urls: vec![format!("{copilot_url}/stage_table.json")], ..ServerSettings::default() };
    // Never the real servers: a test that updates gives its stand-in.
    settings.update_sources = maacpfs::server::update::Sources { maa_api: "http://127.0.0.1:9/maa-api".into(), github_api: "http://127.0.0.1:9/github".into(), resource_zip: "http://127.0.0.1:9/main.zip".into(), resource_version: "http://127.0.0.1:9/version.json".into(), ..Default::default() };
    // Nor this computer: 睡眠 and 关机 only with a stand-in of the test's own.
    settings.power_program = Some("/nonexistent/power".into());
    change(&mut settings);
    // Small shells of the page, so the tests do not depend on a build of web/.
    let web = data.path().join("web");
    std::fs::create_dir_all(web.join("static")).unwrap();
    std::fs::write(
        web.join("index.html"),
        r#"<html lang="__MAACPFS_HTML_LANG__" data-theme="__MAACPFS_THEME__"><title>__MAACPFS_TITLE__</title><body data-view="__MAACPFS_VIEW__" data-name="__MAACPFS_NAME__" data-prefix="__MAACPFS_PREFIX__" data-version="__MAACPFS_VERSION__" data-multi="__MAACPFS_MULTI__">"#,
    )
    .unwrap();
    std::fs::write(web.join("selector.html"), r#"<html lang="__MAACPFS_HTML_LANG__" data-theme="__MAACPFS_THEME__"><title>__MAACPFS_TITLE__</title><body data-instances="__MAACPFS_INSTANCES__" data-can-add="__MAACPFS_CAN_ADD__">"#).unwrap();
    std::fs::write(web.join("static/index-abc123.js"), "export {};").unwrap();
    let app = App::open_with(data.path(), settings, Some(web), env!("CARGO_BIN_EXE_maacpfs").into());
    let (ready, started) = mpsc::channel::<tokio::runtime::Handle>();
    let served = app.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            ready.send(tokio::runtime::Handle::current()).unwrap();
            axum::serve(listener, router(served).into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
        });
    });
    let handle = started.recv().unwrap();
    // No connection is used twice: the server closes one whose request body it did not need (停止), and ureq, unlike a
    // browser, does not try again on a new one.
    let agent = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).max_idle_connections(0).timeout_global(Some(Duration::from_secs(10))).build().into();
    Server { base: format!("http://127.0.0.1:{port}"), app, handle, agent, data }
}

impl Server {
    fn answer(mut response: ureq::http::Response<ureq::Body>) -> Answer {
        let status = response.status().as_u16();
        let headers = response.headers().iter().map(|(name, value)| (name.to_string(), value.to_str().unwrap_or_default().to_owned())).collect();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
        Answer { status, headers, body }
    }

    fn get(&self, path: &str) -> Answer {
        Self::answer(self.agent.get(format!("{}{path}", self.base)).call().unwrap())
    }

    fn send(&self, method: &str, path: &str, body: Value) -> Answer {
        let url = format!("{}{path}", self.base);
        // What the API no longer takes can still be asked for, to see it refused.
        let request = match method {
            "PUT" => self.agent.put(url),
            _ => self.agent.post(url),
        };
        Self::answer(request.header("X-MAA-WebUI", "1").header("Content-Type", "application/json").send(body.to_string()).unwrap())
    }

    fn add(&self, name: &str) -> String {
        let answer = self.send("POST", "/api/instances", json!({"name": name}));
        assert_eq!(answer.status, 201, "{}", answer.body);
        answer.body["slug"].as_str().unwrap().to_owned()
    }
}

#[test]
fn users_are_added_by_name() {
    let server = start();
    assert_eq!(server.get("/api/instances").body, json!([]));
    assert_eq!(server.add("李四"), "lisi");
    assert_eq!(server.add("吕布"), "lvbu");
    assert_eq!(server.add("Lü Bu"), "l-bu", "as maa-webui: only Chinese characters become pinyin");
    let taken = server.send("POST", "/api/instances", json!({"name": " 李四 "}));
    assert_eq!((taken.status, taken.body["code"].clone()), (409, json!("name_taken")));
    let bad = server.send("POST", "/api/instances", json!({"name": "a\u{7}"}));
    assert_eq!((bad.status, bad.body["code"].clone()), (400, json!("name_bad")));
    let list = server.get("/api/instances").body;
    let slugs: Vec<&str> = list.as_array().unwrap().iter().map(|item| item["slug"].as_str().unwrap()).collect();
    assert_eq!(slugs, ["lisi", "lvbu", "l-bu"], "in the order they were added");
    assert_eq!(list[0], json!({"slug": "lisi", "name": "李四", "main": false, "state": "idle", "label": "", "next_timer": null, "enabled": true, "notice": null, "device_warning": null}));
    let about: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join("profiles/lisi/profile.json")).unwrap()).unwrap();
    assert_eq!(about["name"], "李四");

    // A second server on the same folder sees them.
    let again = App::open(server.data.path(), ServerSettings::default(), None);
    assert_eq!(again.listed().iter().map(|profile| profile.slug.clone()).collect::<Vec<_>>(), ["lisi", "lvbu", "l-bu"]);
}

#[test]
fn guards_and_headers() {
    let server = start();
    server.add("李四");
    let no_header = Server::answer(server.agent.post(format!("{}/lisi/api/enabled", server.base)).header("Content-Type", "application/json").send("{\"enabled\": false}").unwrap());
    assert_eq!((no_header.status, no_header.body.clone()), (403, json!({"error": "missing X-MAA-WebUI: 1 header"})));
    let text = Server::answer(server.agent.post(format!("{}/lisi/api/enabled", server.base)).header("X-MAA-WebUI", "1").header("Content-Type", "text/plain").send("x").unwrap());
    assert_eq!(text.status, 415);
    let foreign = Server::answer(server.agent.get(format!("{}/lisi/api/state", server.base)).header("Origin", "http://evil.example").call().unwrap());
    assert_eq!(foreign.status, 403);
    let state = server.get("/lisi/api/state");
    assert_eq!(state.status, 200);
    for (name, value) in [("x-content-type-options", "nosniff"), ("referrer-policy", "no-referrer"), ("cross-origin-resource-policy", "same-origin")] {
        assert_eq!(state.header(name), Some(value));
        assert_eq!(no_header.header(name), Some(value), "also on refusals");
    }
    assert_eq!(server.get("/nobody/api/state").status, 404);
    assert_eq!(server.get("/lisi/api/nothing").status, 404);
    let page = server.get("/lisi/settings?lang=en");
    assert_eq!(page.status, 200);
    assert!(page.header("content-security-policy").unwrap().starts_with("default-src 'self'"));
    assert_eq!(page.header("cache-control"), Some("no-cache"));
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(page.body, json!(format!(r#"<html lang="en" data-theme="system"><title>李四 · MaaCPFS</title><body data-view="settings" data-name="李四" data-prefix="/lisi" data-version="{version}" data-multi="true">"#)));
    assert_eq!(server.get("/lisi/other").status, 404);
    let root = server.get("/lisi/?lang=en");
    assert_eq!((root.status, root.header("location")), (302, Some("/lisi/farm?lang=en")));
    let selector = server.get("/");
    assert_eq!((selector.status, selector.header("location")), (302, Some("/lisi/farm")), "one profile: straight to it");
    let listed = server.get("/?list");
    assert_eq!(listed.status, 200);
    assert_eq!(listed.body, json!(r#"<html lang="zh-CN" data-theme="system"><title>选择实例 · MaaCPFS</title><body data-instances="[{&quot;slug&quot;:&quot;lisi&quot;,&quot;name&quot;:&quot;李四&quot;,&quot;main&quot;:false}]" data-can-add="true">"#));
    // 设置 → 界面: the machine's language and theme, at once, under a ?lang= of the address.
    std::fs::write(server.data.path().join("server.json"), r#"{"lang": "en", "theme": "dark", "multi_user": true}"#).unwrap();
    let english = server.get("/?list").body;
    assert!(english.as_str().unwrap().starts_with(r#"<html lang="en" data-theme="dark"><title>Choose an instance · MaaCPFS</title>"#), "{english}");
    assert!(server.get("/?list&lang=zh").body.as_str().unwrap().starts_with(r#"<html lang="zh-CN" data-theme="dark">"#));
    let script = server.get("/static/index-abc123.js");
    assert_eq!((script.status, script.header("cache-control")), (200, Some("public, max-age=31536000, immutable")));
    assert_eq!(script.header("content-type"), Some("text/javascript; charset=utf-8"));
    assert_eq!(server.get("/static/../index.html").status, 404);
}

#[test]
fn settings_and_the_task_list_with_revisions() {
    let server = start();
    server.add("李四");
    let queue = server.get("/lisi/api/queue").body;
    let tasks = queue["tasks"].as_array().unwrap();
    let kinds: Vec<&str> = tasks.iter().map(|task| task["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["StartUp", "Fight", "Recruit", "Infrast", "Mall", "Award", "Roguelike", "Reclamation"]);
    assert_eq!(tasks[6]["enabled"], false);
    let rev = queue["rev"].clone();

    let mut changed = tasks.clone();
    changed.truncate(2);
    changed[1]["params"]["stage"] = json!("1-7");
    let saved = server.send("POST", "/lisi/api/queue", json!({"tasks": changed, "rev": rev}));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_ne!(saved.body["rev"], rev);
    let stale = server.send("POST", "/lisi/api/queue", json!({"tasks": [], "rev": rev}));
    assert_eq!(stale.status, 409);
    // GET and POST are the API's only methods (SPEC 4.3): the PUT of before 0.1.15 is refused, and nothing is saved.
    for path in ["/lisi/api/queue", "/lisi/api/config"] {
        let refused = server.send("PUT", path, json!({"tasks": [], "config": {}, "rev": saved.body["rev"]}));
        assert_eq!((refused.status, refused.headers.iter().find(|(name, _)| name == "allow").map(|(_, value)| value.replace(' ', ""))), (405, Some("GET,HEAD,POST".into())), "{path}");
    }
    assert_eq!(server.get("/lisi/api/queue").body["rev"], saved.body["rev"]);
    let no_rev = server.send("POST", "/lisi/api/queue", json!({"tasks": []}));
    assert_eq!((no_rev.status, no_rev.body["field"].clone()), (400, json!("rev")));
    let bad = server.send("POST", "/lisi/api/queue", json!({"tasks": [{"type": "Nope"}], "rev": saved.body["rev"]}));
    assert_eq!((bad.status, bad.body["field"].clone()), (400, json!("tasks.0.type")));
    let file: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join("profiles/lisi/queue.json")).unwrap()).unwrap();
    assert_eq!(file["version"], 2, "the version of the kinds of resource stages");
    assert_eq!(file["tasks"][1]["params"]["stage"], "1-7");

    let imported = server.send("POST", "/lisi/api/queue/import", json!({"text": r#"{"tasks": [{"type": "Mall", "variants": []}]}"#, "mode": "append"}));
    assert_eq!(imported.status, 200, "{}", imported.body);
    assert_eq!(imported.body["tasks"].as_array().unwrap().len(), 3);
    assert_eq!(imported.body["warnings"], json!(["task 1 (Mall): variants ignored; only the base params were imported"]));

    let config = server.get("/lisi/api/config").body;
    assert_eq!(config["config"]["connection"]["address"], "127.0.0.1:5555");
    let partial = server.send("POST", "/lisi/api/config", json!({"config": {"connection": {"address": "127.0.0.1:16384"}}, "rev": config["rev"]}));
    assert_eq!(partial.status, 200, "{}", partial.body);
    assert_eq!(partial.body["config"]["connection"]["address"], "127.0.0.1:16384");
    assert_eq!(partial.body["config"]["connection"]["preset"], "ADB");
    let invalid = server.send("POST", "/lisi/api/config", json!({"config": {"timers": {"force": "yes"}}, "rev": partial.body["rev"]}));
    assert_eq!((invalid.status, invalid.body["field"].clone()), (400, json!("timers.force")));
    let stale = server.send("POST", "/lisi/api/config", json!({"config": {}, "rev": config["rev"]}));
    assert_eq!(stale.status, 409);

    let catalog = server.get("/lisi/api/catalog").body;
    assert_eq!(catalog["problems"], json!([]));
    assert!(catalog["cli_types"].as_array().unwrap().contains(&json!("StockCraft")));
    assert!(catalog["tasks"]["StrongholdProtocol"].is_object());
}

#[test]
fn the_timer_switch_and_the_first_visit_hint() {
    let server = start();
    server.add("李四");
    let state = server.get("/lisi/api/state").body;
    assert_eq!((state["enabled"].clone(), state["setup_hint"].clone(), state["run"]["state"].clone()), (json!(true), json!(true), json!("idle")));
    assert_eq!(state["boot"].as_str().unwrap().len(), 16);
    let off = server.send("POST", "/lisi/api/enabled", json!({"enabled": false}));
    assert_eq!(off.body["enabled"], false);
    assert_eq!(server.get("/api/instances").body[0]["enabled"], false);
    let on = server.send("POST", "/api/instances/enabled", json!({"slug": "lisi", "enabled": true}));
    assert_eq!(on.body, json!({"slug": "lisi", "enabled": true}));
    assert_eq!(server.send("POST", "/api/instances/enabled", json!({"slug": "nobody", "enabled": true})).body["field"], "slug");
    assert_eq!(server.send("POST", "/lisi/api/setup-hint", json!({"show": true})).status, 400);
    assert_eq!(server.send("POST", "/lisi/api/setup-hint", json!({"show": false})).body["setup_hint"], false);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join("profiles/lisi/state.json")).unwrap()).unwrap();
    assert_eq!((stored["timers_enabled"].clone(), stored["setup_hint"].clone()), (json!(true), json!(false)));
}

#[test]
fn the_log_and_its_stream() {
    let server = start();
    server.add("李四");
    let profile = server.app.profile("lisi").unwrap();
    profile.say(Level::Info, "first");
    profile.say(Level::Warn, "second");
    let log = server.get("/lisi/api/log?after=1").body;
    assert_eq!(log["last_seq"], 2);
    assert_eq!(log["lines"].as_array().unwrap().len(), 1);
    assert_eq!((log["lines"][0]["level"].clone(), log["lines"][0]["text"].clone()), (json!("warn"), json!("second")));
    assert_eq!(server.get("/lisi/api/log?after=2&boot=another").body["lines"].as_array().unwrap().len(), 2, "another process: from the beginning");
    assert_eq!(server.get("/lisi/api/log?after=x").status, 400);

    let response = server.agent.get(format!("{}/lisi/api/log/stream?after=1", server.base)).call().unwrap();
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let mut reader = BufReader::new(response.into_body().into_reader());
    let mut events: Vec<(String, String, String)> = Vec::new();
    let (mut event, mut id, mut said) = (String::new(), String::new(), false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let line = line.trim_end();
        if let Some(name) = line.strip_prefix("event: ") {
            event = name.to_owned();
        } else if let Some(value) = line.strip_prefix("id: ") {
            id = value.to_owned();
        } else if let Some(data) = line.strip_prefix("data: ") {
            events.push((std::mem::take(&mut event), std::mem::take(&mut id), data.to_owned()));
            if events.len() == 3 && !said {
                profile.say(Level::Error, "third");
                said = true;
            }
            if events.len() == 4 {
                break;
            }
        }
    }
    let names: Vec<&str> = events.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["hello", "state", "line", "line"]);
    let hello: Value = serde_json::from_str(&events[0].2).unwrap();
    assert_eq!(hello["last_seq"], 2);
    assert_eq!(events[2].1, "2");
    let third: Value = serde_json::from_str(&events[3].2).unwrap();
    assert_eq!((events[3].1.as_str(), third["text"].as_str(), third["level"].as_str()), ("3", Some("third"), Some("error")));

    let today = std::fs::read_dir(server.data.path().join("profiles/lisi/logs")).unwrap().count();
    assert_eq!(today, 1);
}

impl Server {
    /// A POST to the local settings, with the program's token, as the app sends it.
    fn local_post(&self, path: &str, body: Option<Value>) -> Answer {
        let request = ureq::http::Request::builder().method("POST").uri(format!("{}{path}", self.base)).header("Authorization", format!("Bearer {}", self.app.local_token)).header("X-MAA-WebUI", "1").header("Content-Type", "application/json");
        Server::answer(self.agent.run(request.body(body.map(|body| body.to_string()).unwrap_or_default()).unwrap()).unwrap())
    }

    /// The stand-in MaaCore as the installed version.
    fn install_fake(&self) {
        let core = self.data.path().join("core/v0");
        std::fs::create_dir_all(core.join("resource")).unwrap();
        std::fs::copy(common::fake_core(), core.join(maacpfs_core::LIBRARY_FILE)).unwrap();
        std::fs::write(self.data.path().join("core/current"), "v0").unwrap();
    }

    /// These settings changed.
    fn set_config(&self, slug: &str, config: Value) -> Answer {
        let rev = self.get(&format!("/{slug}/api/config")).body["rev"].clone();
        self.send("POST", &format!("/{slug}/api/config"), json!({"config": config, "rev": rev}))
    }

    /// The list replaced by these tasks.
    fn set_list(&self, slug: &str, tasks: Value) -> Value {
        let rev = self.get(&format!("/{slug}/api/queue")).body["rev"].clone();
        let saved = self.send("POST", &format!("/{slug}/api/queue"), json!({"tasks": tasks, "rev": rev}));
        assert_eq!(saved.status, 200, "{}", saved.body);
        saved.body
    }

    /// Waits until the run's state is `state`, at most 20 s.
    fn wait_for(&self, slug: &str, state: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let run = self.get(&format!("/{slug}/api/state")).body["run"].clone();
            if run["state"] == state || Instant::now() > deadline {
                assert_eq!(run["state"], state, "{run}");
                return run;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn log_texts(&self, slug: &str) -> Vec<String> {
        self.get(&format!("/{slug}/api/log")).body["lines"].as_array().unwrap().iter().map(|line| format!("{} {}", line["level"].as_str().unwrap(), line["text"].as_str().unwrap())).collect()
    }
}

#[test]
fn a_list_runs_pauses_and_ends() {
    let server = start();
    let slug = server.add("张三");
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 1500}}, {"type": "Award", "enabled": false}]));
    let missing = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!((missing.status, missing.body["code"].clone()), (409, json!("core_missing")));
    server.install_fake();

    let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!(started.status, 200, "{}", started.body);
    assert_eq!((started.body["state"].clone(), started.body["kind"].clone(), started.body["label"].clone()), (json!("starting"), json!("queue"), json!("等一下")));
    let busy = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!((busy.status, busy.body["error"].clone()), (409, json!("a run is already active")));
    server.wait_for(&slug, "running");
    std::thread::sleep(Duration::from_millis(300));
    let paused = server.send("POST", &format!("/{slug}/api/pause"), json!({"paused": true}));
    assert_eq!(paused.status, 200, "{}", paused.body);
    assert_eq!(paused.body["paused"], true);
    assert!(paused.body["resume_in"].as_f64().unwrap() > 200.0, "{}", paused.body);
    let resumed = server.send("POST", &format!("/{slug}/api/pause"), json!({"paused": false}));
    assert_eq!((resumed.body["paused"].clone(), resumed.body["resume_in"].clone()), (json!(false), Value::Null));
    let run = server.wait_for(&slug, "idle");
    assert_eq!(run["exit_code"], 0, "{:?}", server.log_texts(&slug));
    assert!(run["ended_at"].is_string());
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"info run (queue): 等一下".to_owned()), "{texts:?}");
    assert!(texts.iter().any(|text| text.starts_with("info paused; the task continues by itself at")), "{texts:?}");
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["setup_hint"], false, "a run that ended well ends the hint");
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    assert!(calls.contains("Custom"), "{calls}");

    let idle = server.send("POST", &format!("/{slug}/api/pause"), json!({"paused": true}));
    assert_eq!((idle.status, idle.body["error"].clone()), (409, json!("cannot pause: no task is running")));
    assert_eq!(server.send("POST", &format!("/{slug}/api/pause"), json!({"paused": false})).status, 200);
    assert_eq!(server.send("POST", &format!("/{slug}/api/pause"), json!({"paused": 1})).body["field"], "paused");
}

/// The list as today makes of it: a stage that is open, what is done once a day, and 完成后 as far as MaaCore does it.
#[test]
fn the_list_of_the_day() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap_or_default();
    let run = |post: Value| {
        assert_eq!(server.set_config(&slug, post).status, 200);
        let _ = std::fs::remove_file(server.data.path().join(format!("profiles/{slug}/state/calls.log")));
        let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
        assert_eq!(started.status, 200, "{}", started.body);
        server.wait_for(&slug, "idle")
    };
    // MaaCore's numbers: in a run of the list the look for a popup goes before each of these tasks (1, 3, 5), so
    // 信用收支 is its fourth task.
    let visited = json!([[20002, {"taskchain": "Mall", "taskid": 4, "subtask": "ProcessTask", "details": {"task": "VisitNextBlack"}}], [20002, {"taskchain": "Mall", "taskid": 4, "subtask": "ProcessTask", "details": {"task": "Mall@StageDrops-Stars-3"}}]]);
    server.set_list(
        &slug,
        json!([
            {"type": "Fight", "name": "作战", "params": {"stage": "1-7", "candidate_stages": ["CE-6"], "event_end_medicine": true}},
            {"type": "Mall", "params": {"visit_friends": true, "visit_friends_once_a_day": true, "credit_fight": true, "messages": visited}},
            {"type": "Recruit", "params": {"refresh": true, "force_refresh": false}},
        ]),
    );
    run(json!({"post_action": "back_home", "post_skip_on_error": true}));
    let first = calls();
    assert!(first.contains(r#""stage":"1-7""#) && !first.contains("candidate_stages") && !first.contains("event_end_medicine") && !first.contains("once_a_day"), "MaaCore gets none of our own settings: {first}");
    assert!(first.contains(r#""blacklist":["讯使","嘉维尔","坚雷"]"#), "operators are never bought: {first}");
    assert!(first.contains(r#""visit_friends":true"#) && first.contains(r#""credit_fight":true"#) && first.contains(r#""force_refresh":false"#), "{first}");
    assert_eq!(first.matches("back_to_home").count(), 1, "{first}");
    assert_eq!(first.matches(r#"task Custom {"task_names":["MiniGame@MaterialSynthesis@Begin"],"maacpfs":{"clear":true}}"#).count(), 3, "the look for a popup, before each task of the list: {first}");
    let state: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state.json"))).unwrap()).unwrap();
    assert_eq!(state["mall_done"].as_object().unwrap().values().next().unwrap().as_object().unwrap().len(), 2, "{state}");
    run(json!({}));
    let second = calls();
    assert!(second.contains(r#""visit_friends":false"#) && second.contains(r#""credit_fight":false"#), "once a day: {second}");
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"info 完成后: back to the home screen".to_owned()) && texts.contains(&"info Mall: friends have been visited already today; left out".to_owned()), "{texts:?}");

    // A task with an error: nothing of 完成后, whether the home screen or the end of the game.
    let close = |error: bool| {
        server.set_list(&slug, json!([{"type": "Award", "params": {"error": error}}]));
        run(json!({"post_action": "exit_game"}));
        calls().matches("CloseDown").count()
    };
    assert_eq!((close(true), close(false)), (0, 1));
    run(json!({"post_action": "back_home"}));
    assert_eq!(calls().matches("back_to_home").count(), 1);
    server.set_list(&slug, json!([{"type": "Award", "params": {"error": true}}]));
    run(json!({}));
    assert_eq!(calls().matches("back_to_home").count(), 0);
    assert!(server.log_texts(&slug).contains(&"warn 完成后: skipped, the run had an error".to_owned()));
    run(json!({"post_skip_on_error": false}));
    assert_eq!(calls().matches("back_to_home").count(), 1, "not ticked: whatever happened");
}

/// 完成后: 睡眠 and 关机, with a program of the test's own in the place of the system's.
#[cfg(unix)]
#[test]
fn the_computer_after_the_list() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let (program, said) = (folder.path().join("power"), folder.path().join("said"));
    std::fs::write(&program, format!("#!/bin/sh\necho \"$*\" >> '{}'\n", said.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        settings.power_program = Some(program.display().to_string());
        settings.power_wait = Duration::from_secs(2);
    });
    let (slug, other) = (server.add("张三"), server.add("李四"));
    server.install_fake();
    let heard = || std::fs::read_to_string(&said).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let power = |slug: &str| server.get(&format!("/{slug}/api/state")).body["power"].clone();
    let queue = |slug: &str, tasks: Value| {
        server.set_list(slug, tasks);
        let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
        assert_eq!(started.status, 200, "{}", started.body);
    };
    let quick = json!([{"type": "Award", "params": {}}]);
    let pending = |slug: &str| {
        let until = Instant::now() + Duration::from_secs(10);
        while power(slug).is_null() {
            assert!(Instant::now() < until, "{:?}", server.log_texts(slug));
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    assert_eq!(server.set_config(&slug, json!({"post_power": "nap"})).body["field"], "post_power");
    assert_eq!(server.set_config(&slug, json!({"post_power": "sleep"})).status, 200);

    // It shows on every account's page, and 取消 works from there.
    queue(&slug, quick.clone());
    pending(&slug);
    assert_eq!(power(&other)["action"], "sleep");
    assert_eq!(server.send("POST", &format!("/{other}/api/power/cancel"), json!({})).status, 200);
    std::thread::sleep(Duration::from_millis(2300));
    assert!(heard().is_empty() && power(&slug).is_null());
    assert_eq!(server.send("POST", &format!("/{slug}/api/power/cancel"), json!({})).status, 409);

    // A run that starts cancels it as well; one that goes on elsewhere keeps the computer on.
    queue(&slug, quick.clone());
    pending(&slug);
    queue(&other, json!([{"type": "Award", "params": {"sleep_ms": 30000}}]));
    std::thread::sleep(Duration::from_millis(2300));
    assert!(heard().is_empty() && power(&slug).is_null());
    queue(&slug, quick.clone());
    server.wait_for(&slug, "idle");
    std::thread::sleep(Duration::from_millis(400));
    assert!(power(&slug).is_null());
    assert!(server.log_texts(&slug).contains(&"info the computer stays on, others are running: 李四".to_owned()), "{:?}", server.log_texts(&slug));
    server.send("POST", &format!("/{other}/api/stop"), json!({}));
    server.wait_for(&other, "idle");

    // Not after a task's error when that is ticked, nor after 单次运行; else it happens, once.
    server.set_config(&slug, json!({"post_skip_on_error": true, "post_power": "shutdown"}));
    queue(&slug, json!([{"type": "Award", "params": {"error": true}}]));
    server.wait_for(&slug, "idle");
    let list = server.set_list(&slug, quick);
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][0]["id"]}));
    server.wait_for(&slug, "idle");
    std::thread::sleep(Duration::from_millis(400));
    assert!(power(&slug).is_null());
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    pending(&slug);
    std::thread::sleep(Duration::from_millis(2600));
    assert_eq!(heard(), ["shutdown"]);
}

/// 设置 → 运行: the scripts around a run and what is tried when the device does not answer, with an adb of the test's own.
#[cfg(unix)]
#[test]
fn scripts_and_a_device_that_answers_late() {
    use std::os::unix::fs::PermissionsExt;
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let said = server.data.path().join("said");
    let adb = server.data.path().join("test-adb");
    std::fs::write(&adb, format!("#!/bin/sh\necho \"adb $*\" >> '{}'\n", said.display())).unwrap();
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
    let heard = || std::fs::read_to_string(&said).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let say = |what: &str| format!("cat '{}/state/calls.log' 2>/dev/null | grep -c back_to_home > '{}'; echo {what} >> '{}'", server.data.path().join("profiles").join(&slug).display(), server.data.path().join(format!("homes-{what}")).display(), said.display());
    let run = |kind: Value| {
        let _ = std::fs::remove_file(&said);
        let started = server.send("POST", &format!("/{slug}/api/run"), kind);
        assert_eq!(started.status, 200, "{}", started.body);
    };
    server.set_list(&slug, json!([{"type": "Award", "params": {}}]));
    let saved = server.set_config(
        &slug,
        json!({"connection": {"adb_path": adb, "address": "late", "adb_hard_restart": false}, "post_action": "back_home", "run": {"script_before": say("before"), "script_before_on": true, "script_after": format!("{}; echo it says why; exit 4", say("after")), "script_after_on": true}}),
    );
    assert_eq!(saved.status, 200, "{}", saved.body);
    let queue = || run(json!({"kind": "queue"}));
    queue();
    server.wait_for(&slug, "idle");
    assert_eq!(heard(), ["before", "adb kill-server", "adb start-server"], "one step allowed, one try too few: no script after a run that never began");
    assert_eq!(server.set_config(&slug, json!({"connection": {"adb_hard_restart": true}})).status, 200);
    queue();
    server.wait_for(&slug, "idle");
    assert_eq!(heard(), ["before", "adb kill-server", "adb start-server", "adb start-server", "after"]);
    let homes = |what: &str| std::fs::read_to_string(server.data.path().join(format!("homes-{what}"))).unwrap().trim().to_owned();
    assert_eq!((homes("before").as_str(), homes("after").as_str()), ("0", "0"), "the script comes before 完成后");
    let texts = server.log_texts(&slug);
    for line in
        ["info script before the run: started", "info script before the run: ended", "warn no connection; restarting the adb server", "warn no connection; ending adb by force and starting it again", "warn script after the run: ended with code 4: it says why", "info 完成后: back to the home screen"]
    {
        assert!(texts.contains(&line.to_owned()), "{line}: {texts:?}");
    }

    // 单次运行 has none of them; 停止 by hand only when that is ticked.
    let id = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["id"].clone();
    assert_eq!(server.set_config(&slug, json!({"connection": {"address": "127.0.0.1:5555"}})).status, 200);
    run(json!({"kind": "task", "id": id}));
    server.wait_for(&slug, "idle");
    assert!(heard().is_empty());
    server.set_list(&slug, json!([{"type": "Award", "params": {"sleep_ms": 30000}}]));
    let stopped = |ticked: bool| {
        assert_eq!(server.set_config(&slug, json!({"run": {"script_on_stop": ticked}})).status, 200);
        queue();
        server.wait_for(&slug, "running");
        server.send("POST", &format!("/{slug}/api/stop"), json!({}));
        server.wait_for(&slug, "idle");
        std::thread::sleep(Duration::from_millis(700));
        heard()
    };
    assert_eq!(stopped(false), ["before"]);
    assert_eq!(stopped(true), ["before", "after"]);

    // Programs are named only on this computer; the limit has its range.
    let bad = server.set_config(&slug, json!({"run": {"limit_minutes": 0}}));
    assert_eq!((bad.status, bad.body["field"].clone()), (400, json!("run.limit_minutes")));
}

/// 限制单次运行时长 is for the list's tasks. Once they have ended there is nothing left for it to stop: the script after the
/// run and 完成后 follow as after any list that ended by itself, however long they take.
#[cfg(unix)]
#[test]
fn the_time_limit_is_for_the_tasks() {
    // A minute of the limit lasts 1.5 s here.
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.limit_minute = Duration::from_millis(1500));
    let slug = server.add("张三");
    server.install_fake();
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap_or_default();
    let queue = |config: Value, list: Value| {
        let _ = std::fs::remove_file(server.data.path().join(format!("profiles/{slug}/state/calls.log")));
        server.set_list(&slug, list);
        let saved = server.set_config(&slug, config);
        assert_eq!(saved.status, 200, "{}", saved.body);
        // The lines of this run alone.
        let before = server.get(&format!("/{slug}/api/log")).body["last_seq"].as_u64().unwrap_or(0);
        let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
        assert_eq!(started.status, 200, "{}", started.body);
        let run = server.wait_for(&slug, "idle");
        let lines = server.get(&format!("/{slug}/api/log?after={before}")).body["lines"].clone();
        let texts: Vec<String> = lines.as_array().unwrap().iter().map(|line| format!("{} {}", line["level"].as_str().unwrap(), line["text"].as_str().unwrap())).collect();
        (run, texts)
    };
    let limit_line = "warn the run has reached its time limit (1 min), stopping".to_owned();
    let home_line = "info 完成后: back to the home screen".to_owned();

    // The list ends at once and its script takes twice the limit; 停止后执行「完成后」中的动作 is not ticked.
    let (run, texts) = queue(json!({"post_action": "back_home", "run": {"limit": true, "limit_minutes": 1, "limit_post_action": false, "script_after": "sleep 3", "script_after_on": true}}), json!([{"type": "Award", "params": {}}]));
    assert!(!texts.contains(&limit_line), "the limit is over with the tasks: {texts:?}");
    assert_eq!(run["exit_code"], 0, "{texts:?}");
    assert!(texts.contains(&home_line) && calls().contains("back_to_home"), "完成后 as after any list: {texts:?} {}", calls());

    // A list that is still going at its limit is ended by it: without 完成后 while that is not ticked, with it when it is.
    let long = json!([{"type": "Award", "params": {"sleep_ms": 30000}}]);
    let (_, texts) = queue(json!({"run": {"script_after": ""}}), long.clone());
    assert!(texts.contains(&limit_line), "{texts:?}");
    assert!(!texts.contains(&home_line) && !calls().contains("back_to_home"), "{texts:?} {}", calls());
    let (_, texts) = queue(json!({"run": {"limit_post_action": true}}), long);
    assert!(texts.contains(&limit_line), "{texts:?}");
    assert!(texts.contains(&home_line) && calls().contains("back_to_home"), "{texts:?} {}", calls());
}

/// 使用源石 counts for one run, unless 允许使用源石保存状态 is ticked.
#[test]
fn originite_for_one_run() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap_or_default();
    let stones = || server.get(&format!("/{slug}/api/queue")).body["tasks"].as_array().unwrap().iter().map(|task| task["params"]["stone"].as_i64().unwrap()).collect::<Vec<_>>();
    let list = json!([
        {"type": "Fight", "name": "一", "params": {"stage": "1-7", "stone": 3}},
        {"type": "Fight", "name": "二", "params": {"stage": "1-7", "stone": 5, "stone_keep": true}},
        {"type": "Fight", "name": "三", "enabled": false, "params": {"stage": "1-7", "stone": 7}},
    ]);
    let saved = server.set_list(&slug, list);
    let run = |body: Value| {
        let _ = std::fs::remove_file(server.data.path().join(format!("profiles/{slug}/state/calls.log")));
        let started = server.send("POST", &format!("/{slug}/api/run"), body);
        assert_eq!(started.status, 200, "{}", started.body);
        server.wait_for(&slug, "idle");
    };
    run(json!({"kind": "queue"}));
    let first = calls();
    assert!(first.contains(r#""stone":3"#) && first.contains(r#""stone":5"#) && !first.contains("stone_keep") && !first.contains(r#""stone":7"#), "{first}");
    assert_eq!(stones(), [0, 5, 7], "one that did not run keeps its number");
    assert!(server.log_texts(&slug).contains(&"info 一: up to 3 源石 for this run only; the list is back at 0".to_owned()), "{:?}", server.log_texts(&slug));
    run(json!({"kind": "queue"}));
    assert!(calls().contains(r#""stone":0"#) && calls().contains(r#""stone":5"#));
    run(json!({"kind": "task", "id": saved["tasks"][2]["id"]}));
    assert!(calls().contains(r#""stone":7"#));
    assert_eq!(stones(), [0, 5, 0], "单次运行 counts as one");
}

/// 小工具: a run of its own, its result kept; and the files of 自定义基建配置.
#[test]
fn the_toolbox_and_the_base_plans() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    assert_eq!(server.get(&format!("/{slug}/api/toolbox")).body, json!({"recruit": null, "operbox": null, "depot": null}));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "tool", "value": "gacha"})).body["field"], "value");
    let bad = server.set_config(&slug, json!({"recruit_calc": {"time_3": 65}}));
    assert_eq!((bad.status, bad.body["field"].clone()), (400, json!("recruit_calc.time_3")));
    assert_eq!(server.set_config(&slug, json!({"recruit_calc": {"select": [4, 5], "time_4": 460}})).status, 200);
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "tool", "value": "recruit"})).body["kind"], "tool");
    server.wait_for(&slug, "idle");
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    assert!(calls.contains(r#""confirm":[-1]"#) && calls.contains(r#""select":[4,5]"#) && calls.contains(r#""times":0"#) && calls.contains(r#""4":460"#) && calls.contains(r#""server":"CN""#), "{calls}");
    // The same result from a task of the list.
    let found = json!([[20003, {"taskchain": "OperBox", "what": "OperBoxInfo", "details": {"done": true, "own_opers": [{"id": "a", "name": "煌", "rarity": 6, "elite": 2, "level": 90, "potential": 6, "own": true}], "all_opers": [{"id": "a", "name": "煌", "name_en": "Blaze", "rarity": 6}, {"id": "b", "name": "年", "rarity": 6}]}}]]);
    server.set_list(&slug, json!([{"type": "OperBox", "params": {"messages": found}}]));
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    server.wait_for(&slug, "idle");
    let results = server.get(&format!("/{slug}/api/toolbox")).body;
    assert_eq!((results["operbox"]["own"][0]["name_en"].clone(), results["operbox"]["missing"].clone()), (json!("Blaze"), json!([{"id": "b", "name": "年", "rarity": 6}])), "{results}");

    // 基建换班: MaaCore's own plans and the user's, by names that outlive an update.
    let plans = server.data.path().join("core/v0/resource/custom_infrast");
    std::fs::create_dir_all(&plans).unwrap();
    std::fs::write(plans.join("243_layout_3_times_a_day.json"), r#"{"plans": [{"name": "早班"}, {"name": "晚班"}]}"#).unwrap();
    assert_eq!(server.send("POST", &format!("/{slug}/api/infrast/files"), json!({"name": "a.json", "text": "{}"})).body["code"], "not_a_plan");
    assert_eq!(server.send("POST", &format!("/{slug}/api/infrast/files"), json!({"name": "a.json", "text": "{\"plans\": [{}]}"})).body, json!({"value": "a.json", "plans": [""]}));
    let listed = server.get(&format!("/{slug}/api/options/infrast_plans")).body;
    assert_eq!(listed["options"].as_array().unwrap().iter().map(|file| file["value"].clone()).collect::<Vec<_>>(), [json!("builtin:243_layout_3_times_a_day.json"), json!("a.json")]);
    let shift = json!([[10002, {"taskchain": "Infrast", "taskid": 1}]]);
    let list = server.set_list(&slug, json!([{"type": "Infrast", "params": {"mode": 10000, "filename": "builtin:243_layout_3_times_a_day.json", "messages": shift}}]));
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][0]["id"]}));
    server.wait_for(&slug, "idle");
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    // Windows: backslashes, escaped in JSON, and both kinds in the test's own path.
    let file = plans.join("243_layout_3_times_a_day.json").to_string_lossy().replace('\\', "/");
    assert!(calls.replace("\\\\", "/").contains(&file), "{file}: {calls}");
    let stored = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["params"].clone();
    assert_eq!((stored["filename"].clone(), stored["plan_index"].clone()), (json!("builtin:243_layout_3_times_a_day.json"), json!(1)), "the next plan, the name kept");
}

#[test]
fn a_run_is_stopped() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let list = server.set_list(&slug, json!([{"type": "Custom", "params": {"task_names": ["Wait"], "sleep_ms": 30000}}]));
    let id = list["tasks"][0]["id"].as_str().unwrap().to_owned();
    let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id}));
    assert_eq!((started.status, started.body["kind"].clone()), (200, json!("task")));
    server.wait_for(&slug, "running");
    std::thread::sleep(Duration::from_millis(300));
    let stopping = server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    assert_eq!(stopping.body["state"], "stopping");
    let run = server.wait_for(&slug, "idle");
    assert_ne!(run["exit_code"], 0);
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"warn the run was stopped".to_owned()), "{texts:?}");
    assert_eq!(server.send("POST", &format!("/{slug}/api/stop"), json!({})).body["state"], "idle", "stopping nothing changes nothing");
}

#[test]
fn what_cannot_start() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let today = render::game_day(jiff::Timestamp::now(), "Official").weekday().to_monday_one_offset();
    let other = if today == 7 { 1 } else { today + 1 };
    server.set_list(&slug, json!([{"type": "Fight", "weekdays": [other]}, {"type": "StockCraft", "weekdays": [other], "params": {"gold": true}}, {"type": "Custom", "name": "空", "params": {"task_names": []}, "enabled": false}]));
    let nothing = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!((nothing.status, nothing.body["field"].clone(), nothing.body["weekday"].clone()), (400, json!("weekdays"), json!(today)));
    let list = server.set_list(&slug, json!([{"type": "Custom", "name": "空", "params": {"task_names": []}}]));
    let empty = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!((empty.status, empty.body["error"].clone()), (400, json!("nothing left to run: 空: no task name, nothing to run; left out of this run")));
    let single = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][0]["id"]}));
    assert_eq!((single.status, single.body["field"].clone()), (400, json!("params.task_names")));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": "nope"})).status, 404);
    // A list of 关闭游戏 alone runs, as in maa-webui.
    server.set_list(&slug, json!([{"type": "CloseDown"}]));
    let closing = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!(closing.status, 200, "{}", closing.body);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task"})).body["field"], "id");
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "all"})).body["field"], "kind");
    server.set_list(&slug, json!([]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).body["error"], "no task is enabled");
}

/// 单次运行 is asked for by hand, so it takes its task on any day: the task's 周计划 and its tick are for list runs only.
#[test]
fn a_single_run_takes_its_task_on_any_day() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let today = render::game_day(jiff::Timestamp::now(), "Official").weekday().to_monday_one_offset();
    let other = if today == 7 { 1 } else { today + 1 };
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap_or_default();
    // The types with a 周计划 that need the stand-in alone (库存合成 takes the same way: stock_crafting_needs_the_patch),
    // each planned for another day, then for no day at all, and not ticked.
    for kind in ["Fight", "Infrast", "Depot", "OperBox"] {
        for days in [json!([other]), json!([])] {
            let list = server.set_list(&slug, json!([{"type": kind, "enabled": false, "weekdays": days}]));
            assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 400, "{kind} {days}: nothing in the list for today");
            let _ = std::fs::remove_file(server.data.path().join(format!("profiles/{slug}/state/calls.log")));
            let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][0]["id"]}));
            assert_eq!((started.status, started.body["kind"].clone()), (200, json!("task")), "{kind} {days}: {}", started.body);
            assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{kind} {days}: {:?}", server.log_texts(&slug));
            assert!(calls().lines().any(|line| line.starts_with(&format!("task {kind}"))), "{kind} {days}: {}", calls());
        }
    }
}

#[test]
fn stock_crafting_needs_the_patch() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let items = json!({
        "3303": {"name": "技巧概要·卷3", "rarity": 3, "sortId": 80001, "formula": {"3302": 3}},
        "3302": {"name": "技巧概要·卷2", "rarity": 2, "sortId": 80002, "formula": {"3301": 3}},
        "3301": {"name": "技巧概要·卷1", "rarity": 1, "sortId": 80003},
    });
    std::fs::write(server.data.path().join("core/v0/resource/item_index.json"), items.to_string()).unwrap();
    let list = server.set_list(&slug, json!([{"type": "StockCraft", "params": {"skill3": true, "skill3_target": 7}}, {"type": "Award"}]));
    let stock_id = list["tasks"][0]["id"].clone();
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap_or_default();

    // MAA's own library: a list run leaves 库存合成 out, a single run of it is refused.
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let run = server.wait_for(&slug, "idle");
    assert_eq!(run["label"], "Award");
    assert_eq!(run["exit_code"], 0);
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"warn 库存合成 is not available (MaaCore v0 has no MaaCPFS patch (its crafting functions)); left out of this run: 库存合成".to_owned()), "{texts:?}");
    assert!(!calls().contains(r#""stock""#), "库存合成 never reaches MaaCore: {}", calls());
    let refused = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": stock_id}));
    assert_eq!((refused.status, refused.body["field"].clone()), (400, json!("type")), "{}", refused.body);

    // The patched library beside it: the crafting task reaches MaaCore with its plan.
    std::fs::copy(common::fake_core(), server.data.path().join("core/v0").join(maacpfs::server::install::patched_file())).unwrap();
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["capabilities"]["core_patch"], Value::Null, "not known before a run loads it");
    let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": stock_id}));
    assert_eq!((started.status, started.body["label"].clone()), (200, json!("StockCraft")), "as maa-webui, the name, else the type: {}", started.body);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let calls = calls();
    let appended = calls.lines().rev().find(|line| line.contains("MiniGame@MaterialSynthesis@Begin")).expect("the crafting task was appended");
    assert!(appended.contains(r#""wants":[{"id":"3303","target":7}]"#), "{appended}");
    assert!(appended.contains(r#""3301":{"kind":"other"}"#), "{appended}");
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["capabilities"]["core_patch"], 7, "the stand-in's number");
    // 仅在有对应加成干员时加工: asked for by a task stored without it, as this one from before the box, and not when it is
    // stored as off. The stand-in's number is one that knows the key, so nothing is said about it.
    assert!(appended.contains(r#""bonus_only":true"#), "{appended}");
    assert!(!server.log_texts(&slug).iter().any(|text| text.contains("byproduct bonus")), "{:?}", server.log_texts(&slug));
    let off = server.set_list(&slug, json!([{"type": "StockCraft", "params": {"skill3": true, "skill3_target": 7, "bonus_only": false}}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": off["tasks"][0]["id"]})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    let appended = calls.lines().rev().find(|line| line.contains("MiniGame@MaterialSynthesis@Begin")).unwrap();
    assert!(appended.contains(r#""bonus_only":false"#), "{appended}");
    let unticked = server.set_list(&slug, json!([{"type": "StockCraft", "params": {}}]));
    let none = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": unticked["tasks"][0]["id"]}));
    assert_eq!((none.status, none.body["field"].clone()), (400, json!("params.gold")));
}

/// 自定义材料 of 库存合成: the typed items (`item@number`, `;` between them) reach MaaCore last, in the order typed,
/// each with its target; a 精英材料 below purple goes as the kind `elite`; what the line cannot name is said in the log.
#[test]
fn custom_items_of_stock_crafting_reach_maacore_last() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let items = json!({
        "3303": {"name": "技巧概要·卷3", "rarity": 3, "formula": {"3302": 3}},
        "3302": {"name": "技巧概要·卷2", "rarity": 2, "formula": {"3301": 3}},
        "3301": {"name": "技巧概要·卷1", "rarity": 1},
        "30013": {"name": "固源岩组", "rarity": 2, "formula": {"30012": 5}},
        "30012": {"name": "固源岩", "rarity": 1, "formula": {"30011": 3}},
        "30011": {"name": "源岩", "rarity": 0},
    });
    std::fs::write(server.data.path().join("core/v0/resource/item_index.json"), items.to_string()).unwrap();
    std::fs::copy(common::fake_core(), server.data.path().join("core/v0").join(maacpfs::server::install::patched_file())).unwrap();
    let line = "固源岩组@30；固源岩@50; 技巧概要卷2 @ 4;D33钢@5;源岩@9;固源岩组;固源岩-7";
    let params = json!({"skill3": true, "skill3_target": 7, "skill2": true, "skill2_target": 9, "custom": true, "custom_items": line});
    let list = server.set_list(&slug, json!([{"type": "StockCraft", "params": params}, {"type": "StockCraft", "name": "错字", "params": {"custom": true, "custom_items": "D33钢@5"}}, {"type": "StockCraft", "name": "空", "params": {"custom": true}}]));
    assert_eq!(list["tasks"][0]["params"]["custom_items"], line, "kept as typed");

    let started = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][0]["id"]}));
    assert_eq!(started.status, 200, "{}", started.body);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    let appended = calls.lines().rev().find(|line| line.contains("MiniGame@MaterialSynthesis@Begin")).expect("the crafting task was appended");
    // 卷2 is typed too: it leaves its box's turn and takes the typed target.
    assert!(appended.contains(r#""wants":[{"id":"3303","target":7},{"id":"30013","target":30},{"id":"30012","target":50},{"id":"3302","target":4}]"#), "{appended}");
    assert!(appended.contains(r#""30013":{"kind":"elite","recipe":{"30012":5}}"#) && appended.contains(r#""30011":{"kind":"other"}"#), "{appended}");
    let texts = server.log_texts(&slug);
    let said = |line: &str| assert!(texts.contains(&format!("warn 库存合成 (库存合成): 自定义材料: {line}; left out")), "{line}: {texts:?}");
    said("\"D33钢\" is not an item the resource names (a name in the client's language, or the item's number)");
    said("源岩 [30011] is not made in the workshop or as a dual chip");
    said("固源岩组 [30013] has no target after it (as in 固源岩组@10)");
    said("\"固源岩-7\" is not written as item@number (as in D32钢@20, with a target from 1 to 9999)");

    // A line of which nothing can be crafted, alone: a single run is refused with the reason.
    let typo = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][1]["id"]}));
    assert_eq!(typo.status, 400, "{}", typo.body);
    assert!(typo.body["error"].as_str().unwrap().starts_with("库存合成 (错字): 自定义材料: \"D33钢\" is not an item the resource names"), "{}", typo.body);
    // The box ticked and nothing typed: refused at the line.
    let empty = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": list["tasks"][2]["id"]}));
    assert_eq!((empty.status, empty.body["field"].clone(), empty.body["error"].clone()), (400, json!("params.custom_items"), json!("库存合成 (空): 自定义材料: no item is typed; left out")), "{}", empty.body);
}

#[test]
fn callbacks_feed_the_depot_and_the_base_plan() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let items = json!({"3303": {"name": "技巧概要·卷3", "rarity": 3, "formula": {"3302": 3}}, "3302": {"name": "技巧概要·卷2", "rarity": 2}});
    std::fs::write(server.data.path().join("core/v0/resource/item_index.json"), items.to_string()).unwrap();
    let plans = server.data.path().join(format!("profiles/{slug}/files/infrast"));
    std::fs::create_dir_all(&plans).unwrap();
    std::fs::write(plans.join("plan.json"), r#"{"plans": [{"name": "早班"}, {"name": "午班"}, {"name": "夜班"}]} // three"#).unwrap();
    let messages = json!([
        [20003, {"what": "DepotInfo", "taskchain": "Depot", "details": {"done": true, "data": "{\"3303\": 1, \"3302\": 10, \"30012\": 4}"}}],
        [20003, {"what": "StageDrops", "taskchain": "Fight", "details": {"drops": [{"itemId": "30012", "quantity": 3}, {"itemId": "furni", "quantity": 1}]}}],
        [20003, {"what": "MaaCPFSLine", "taskchain": "Custom", "details": {"level": "INFO", "text": "stock crafting: crafted 2 [3303] (2/2)", "crafted": {"item": "3303", "units": 2, "depth": 0}}}],
    ]);
    server.set_list(
        &slug,
        json!([
            {"type": "Custom", "name": "回调", "params": {"task_names": ["Messages"], "messages": messages}},
            {"id": "base1", "type": "Infrast", "params": {"mode": 10000, "filename": "plan.json", "plan_index": 1}},
        ]),
    );
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));

    let depot: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/depot.json"))).unwrap()).unwrap();
    assert_eq!(depot["items"], json!({"30012": 7, "3302": 4, "3303": 3}));
    assert!(depot["synced_at"].is_string());
    let queue = server.get(&format!("/{slug}/api/queue")).body;
    assert_eq!(queue["tasks"][1]["params"]["plan_index"], 2);
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"info base plan: 午班 is in place; the next base shift uses 夜班 (plan 2)".to_owned()), "{texts:?}");
    assert!(texts.contains(&"info stock crafting: crafted 2 [3303] (2/2)".to_owned()), "{texts:?}");
}

#[test]
fn a_resolution_maacore_refuses() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    server.set_list(&slug, json!([{"type": "Award", "params": {}}]));
    let run = |address: &str| {
        assert_eq!(server.set_config(&slug, json!({"connection": {"address": address}})).status, 200);
        assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
        let code = server.wait_for(&slug, "idle")["exit_code"].clone();
        (code, server.get("/api/instances").body[0]["device_warning"].clone())
    };
    // Every size it takes is fine.
    assert_eq!(run("size-2560x1440"), (json!(0), Value::Null), "{:?}", server.log_texts(&slug));
    let (code, warning) = run("size-1600x1000");
    let texts = server.log_texts(&slug);
    assert_eq!(code, 2, "no connection: {texts:?}");
    assert!(texts.last().unwrap().contains("no connection to the device"), "{texts:?}");
    assert!(warning["text"]["zh"].as_str().unwrap().contains("1600x1000") && warning["title"]["en"].is_string(), "{warning}");
    assert_eq!(texts.iter().filter(|line| *line == "error UnsupportedResolution 1600x1000").count(), 1, "no other try: {texts:?}");
}

/// 设置 → 性能设置 → 测试 OCR 兼容性: the stand-in reads in each picture what the file beside it says, with the GPU and
/// the client type of the saved settings; one test at a time, ended after its time.
#[test]
fn the_ocr_compatibility_test() {
    let server = start();
    let slug = server.add("张三");
    let test = || server.send("POST", &format!("/{slug}/api/ocr-test"), json!({}));
    let missing = test();
    assert_eq!((missing.status, missing.body["code"].clone()), (409, json!("core_missing")));
    server.install_fake();
    let old = test();
    assert_eq!((old.status, old.body["verdict"].clone(), old.body["total"].clone(), old.body["cases"].clone()), (200, json!("not_available"), json!(0), json!([])), "a MaaCore without the pictures: {}", old.body);

    let resource = server.data.path().join("core/v0/resource");
    std::fs::create_dir_all(resource.join("PaddleOCR")).unwrap();
    // The pictures of a later update without the models are passed over: MaaCore could not read with that folder.
    let later = server.data.path().join("hot/resource/ocr_compat");
    std::fs::create_dir_all(&later).unwrap();
    std::fs::write(later.join("cases.json"), json!({"cases": []}).to_string()).unwrap();
    let write = |path: &str, value: Value| {
        let file = resource.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, value.to_string()).unwrap();
    };
    write(
        "ocr_compat/cases.json",
        json!({"version": 2, "cases": [
            {"id": "word", "clients": ["all"], "image": "ocr_compat/word.png", "use_char_model": false, "without_det": false, "min_score": 0.8, "expected_texts": ["START-MISSION", "AUTO-DEPLOY"]},
            {"id": "strip", "clients": ["all"], "image": "ocr_compat/strip.png", "roi": [80, 312, 800, 56], "use_char_model": true, "without_det": true, "min_score": 0.8, "expected_texts": ["OK"]},
            {"id": "jp", "clients": ["YoStarJP"], "image": "ocr_compat/jp.png", "expected_texts": ["作戦開始"]},
            {"id": "empty", "clients": ["all"], "image": "ocr_compat/noise.png", "expected_texts": []},
        ]}),
    );
    write("ocr_compat/word.png.json", json!([{"text": "START - MISSION", "score": 0.99}, {"text": "AUTO-DEPLOY", "score": 0.93}]));
    write("ocr_compat/strip.png.json", json!([{"text": "OK", "score": 0.97}]));
    let left = || std::fs::read_dir(server.data.path().join("cache")).into_iter().flatten().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("ocr-test-")).count();
    let passed = test();
    assert_eq!(passed.status, 200, "{}", passed.body);
    let body = &passed.body;
    assert_eq!((body["verdict"].clone(), body["passed"].clone(), body["total"].clone(), body["requested"].clone(), body["backend"].clone(), body["exit_code"].clone()), (json!("passed"), json!(3), json!(3), json!("cpu"), json!("cpu"), json!(0)), "{body}");
    assert_eq!(body["cases"][1], json!({"id": "strip", "model": "char", "without_det": true, "passed": true, "reason": "", "backend": "cpu", "elapsed_ms": 3, "expected": ["OK"], "actual": [{"text": "OK", "score": 0.97}]}));
    assert_eq!(left(), 0, "its folder is removed");

    // A line read wrongly.
    write("ocr_compat/strip.png.json", json!([{"text": "0K", "score": 0.97}]));
    let failed = test().body;
    assert_eq!((failed["verdict"].clone(), failed["passed"].clone(), failed["cases"][1]["reason"].clone()), (json!("recognition_failed"), json!(2), json!("line 1: 'OK' expected, '0K' read")), "{failed}");
    write("ocr_compat/strip.png.json", json!([{"text": "OK", "score": 0.97}]));

    // The saved settings: the GPU reaches MaaCore (the stand-in computes on the backend it is given), the client type
    // brings its own picture, which the stand-in reads nothing in.
    assert_eq!(server.set_config(&slug, json!({"static_options": {"gpu_ocr": 0, "gpu_backend": "webgpu"}})).status, 200);
    let gpu = test().body;
    assert_eq!((gpu["verdict"].clone(), gpu["requested"].clone(), gpu["backend"].clone()), (json!("passed"), json!("webgpu"), json!("webgpu")), "{gpu}");
    assert_eq!(server.set_config(&slug, json!({"static_options": {"gpu_ocr": null}, "client_type": "YoStarJP"})).status, 200);
    let japanese = test().body;
    assert_eq!((japanese["verdict"].clone(), japanese["total"].clone(), japanese["cases"][2]["reason"].clone()), (json!("recognition_failed"), json!(4), json!("1 line(s) expected, 0 read")), "{japanese}");

    // A MaaCore that hangs is ended after the time limit (a short one here); meanwhile another test has to wait.
    write("ocr_compat/hang", json!(true));
    let config = server.get(&format!("/{slug}/api/config")).body["config"].clone();
    let (app, handle) = (server.app.clone(), server.handle.clone());
    let hanging = std::thread::spawn(move || handle.block_on(maacpfs::server::ocr::test_within(&app, &config, Duration::from_secs(2))));
    let deadline = Instant::now() + Duration::from_secs(10);
    while left() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let busy = test();
    assert_eq!((busy.status, busy.body.clone()), (409, json!({"error": maacpfs::server::ocr::BUSY})));
    let hung = hanging.join().unwrap().unwrap();
    assert_eq!((hung["verdict"].clone(), hung["message"].clone()), (json!("timed_out"), json!("no answer within 2 s")), "{hung}");
    assert_eq!(left(), 0);
    std::fs::remove_file(resource.join("ocr_compat/hang")).unwrap();

    // One that crashes.
    write("ocr_compat/crash", json!(true));
    let crashed = test().body;
    assert_eq!((crashed["verdict"].clone(), crashed["passed"].clone()), (json!("crashed"), json!(0)), "{crashed}");
}

#[test]
fn reached_goals_leave_the_list() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let goal = |details: Value| json!([20003, {"what": "OperProgressDetail", "taskchain": "OperProgress", "taskid": 1, "details": details}]);
    let messages = json!([
        goal(json!({"role": "Warrior", "name": "陈", "result": "Success", "result_detail": "Completed", "elite": 2})),
        goal(json!({"role": "Warrior", "name": "陈", "result": "Failed", "result_detail": "ResourceInsufficient"})),
        goal(json!({"role": "Caster", "name": "艾雅法拉", "result": "Success", "result_detail": "Completed", "skill_mastery": [0, 0, 3]})),
        [20003, {"what": "OperProgressSummary", "taskchain": "OperProgress", "taskid": 1, "details": {"success": 2, "failed": 1, "skipped": 0}}],
    ]);
    let plans = json!([{"role": "Warrior", "name": "陈", "elite": 2, "skill_level": 7}, {"role": "Caster", "name": "艾雅法拉", "skill_mastery": [0, 0, 3]}]);
    let list = server.set_list(&slug, json!([{"type": "OperProgress", "params": {"plans": plans, "messages": messages}}]));
    let id = list["tasks"][0]["id"].clone();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    // A single run is started by hand: no look for a popup before its task, which is MaaCore's first.
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    assert!(calls.contains("task OperProgress ") && !calls.contains("clear"), "{calls}");
    let queue = server.get(&format!("/{slug}/api/queue")).body;
    assert_eq!(queue["tasks"][0]["params"]["plans"], json!([{"role": "Warrior", "name": "陈", "skill_level": 7}]));
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"info Operator progression: 艾雅法拉: Success, skill 3 mastery 3".to_owned()) && texts.contains(&"warn Operator progression finished: 2 completed, 1 failed, 0 skipped".to_owned()), "{texts:?}");
    // Nothing left to train: the task has nothing to run.
    let empty = server.set_list(&slug, json!([{"type": "OperProgress", "params": {"plans": []}}]));
    let refused = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": empty["tasks"][0]["id"]}));
    assert_eq!((refused.status, refused.body["field"].clone()), (400, json!("params.plans")), "{}", refused.body);
}

#[test]
fn our_task_files_and_the_permits() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let tasks = json!({
        "RecruitBegin": {"next": ["RecruitFlag"]},
        "RecruitFlag": {"algorithm": "OcrDetect", "action": "Stop", "text": ["公开招募"]},
        "NumberOcrReplace": {"algorithm": "OcrDetect"},
        "VisitNext": {"action": "ClickSelf", "next": ["VisitNextBlack"]},
        "VisitNextBlack": {},
    });
    std::fs::create_dir_all(server.data.path().join("core/v0/resource/tasks")).unwrap();
    std::fs::write(server.data.path().join("core/v0/resource/tasks/tasks.json"), tasks.to_string()).unwrap();
    assert_eq!(server.get(&format!("/{slug}/api/info/permits")).body, json!({"count": null, "at": null}));
    assert_eq!(server.get(&format!("/{slug}/api/info/other")).status, 404);
    let messages = json!([
        [20001, {"taskchain": "Recruit", "taskid": 2, "subtask": "ProcessTask", "details": {"task": "MaaCPFSPermitsCount", "result": {"text": "1630", "score": 0.95}}}],
        [20001, {"taskchain": "Recruit", "taskid": 2, "subtask": "ProcessTask", "details": {"task": "RecruitConfirm"}}],
    ]);
    server.set_list(&slug, json!([{"type": "Recruit", "params": {"messages": messages}}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));

    let permits = server.get(&format!("/{slug}/api/info/permits")).body;
    assert_eq!(permits["count"], 1629, "{permits}");
    assert!(permits["at"].is_string());
    let layer = server.data.path().join(format!("profiles/{slug}/generated/resource/tasks"));
    let waits: Value = serde_json::from_str(&std::fs::read_to_string(layer.join("waits.json")).unwrap()).unwrap();
    assert_eq!(waits["VisitNext"]["next"], json!(["VisitNextBlack", "MaaCPFSWait-VisitNext"]));
    let reading: Value = serde_json::from_str(&std::fs::read_to_string(layer.join("permits.json")).unwrap()).unwrap();
    assert_eq!(reading["RecruitBegin"]["next"], json!(["MaaCPFSPermitsPage"]));
    let calls = std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    let layers: Vec<&str> = calls.lines().filter(|line| line.starts_with("resource ")).collect();
    assert!(layers.last().unwrap().replace('\\', "/").ends_with("generated/resource"), "ours load last: {layers:?}");

    // A run without a Recruit task gets the waits but no reading.
    server.set_list(&slug, json!([{"type": "Award"}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    server.wait_for(&slug, "idle");
    assert!(layer.join("waits.json").is_file());
    assert!(!layer.join("permits.json").exists());
}

impl Server {
    /// The timers: these times enabled, the others not, `force` as given.
    fn set_timers(&self, slug: &str, times: &[String], force: bool) {
        let config = self.get(&format!("/{slug}/api/config")).body;
        let items: Vec<Value> = (0..8)
            .map(|index| match times.get(index) {
                Some(time) => json!({"enabled": true, "time": time}),
                None => json!({"enabled": false, "time": format!("{:02}:00", index * 3)}),
            })
            .collect();
        let saved = self.send("POST", &format!("/{slug}/api/config"), json!({"config": {"timers": {"force": force, "items": items}}, "rev": config["rev"]}));
        assert_eq!(saved.status, 200, "{}", saved.body);
    }

    fn tick(&self, at: &jiff::ZonedDateTime) {
        self.handle.block_on(scheduler::tick(&self.app, at));
    }
}

#[test]
fn a_notice_before_a_timer() {
    let server = start();
    let slug = server.add("张三");
    let now = jiff::ZonedDateTime::now();
    let later = |minutes: i64| now.checked_add(jiff::SignedDuration::from_mins(minutes)).unwrap();
    let hhmm = |at: &jiff::ZonedDateTime| at.strftime("%H:%M").to_string();
    let notice = || server.get("/api/instances").body[0]["notice"].clone();
    let save = |timers: Value| {
        let rev = server.get(&format!("/{slug}/api/config")).body["rev"].clone();
        server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"timers": timers}, "rev": rev}))
    };
    let start = later(5);
    let line = format!("info timer {}: starts in 5 min", hhmm(&start));
    let said = || server.log_texts(&slug).iter().filter(|text| text.contains(&line)).count();
    server.set_timers(&slug, &[hhmm(&later(300)), hhmm(&start)], false);
    server.tick(&now);
    assert_eq!((notice(), said()), (Value::Null, 0), "off unless asked for");
    assert_eq!(save(json!({"notify": true, "notify_minutes": 0})).body["field"], "timers.notify_minutes");
    assert_eq!(save(json!({"notify": true})).status, 200);

    // The timers switched off: no notice either.
    server.send("POST", &format!("/{slug}/api/enabled"), json!({"enabled": false}));
    server.tick(&now);
    assert_eq!((notice(), said()), (Value::Null, 0));
    server.send("POST", &format!("/{slug}/api/enabled"), json!({"enabled": true}));

    // Once, until the timer's time.
    server.tick(&now);
    server.tick(&now);
    server.tick(&later(1));
    assert_eq!(notice(), json!({"id": start.strftime("%Y-%m-%dT%H:%M").to_string(), "timer": 2, "time": hhmm(&start), "minutes": 5}));
    assert_eq!(said(), 1);
    server.tick(&start);
    assert_eq!(notice(), Value::Null);
}

#[test]
fn timers_start_the_list() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    server.set_list(&slug, json!([{"type": "Custom", "name": "定时", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
    let minute = |offset: i64| jiff::ZonedDateTime::now().checked_add(jiff::SignedDuration::from_mins(offset)).unwrap();
    let hhmm = |at: &jiff::ZonedDateTime| at.strftime("%H:%M").to_string();
    let lines = |text: &str| server.log_texts(&slug).iter().filter(|line| line.contains(text)).count();

    // Due: the list starts, once.
    let first = minute(0);
    server.set_timers(&slug, &[hhmm(&first)], false);
    server.tick(&first);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0);
    assert_eq!(lines(&format!("info timer {}: starting the task queue", hhmm(&first))), 1, "{:?}", server.log_texts(&slug));
    server.tick(&first);
    assert_eq!(lines("info run (queue): 定时"), 1, "a slot starts once");
    let state = server.get(&format!("/{slug}/api/state")).body;
    assert!(state["next_timer"].as_str().unwrap().contains('T'), "{state}");

    // Switched off: nothing.
    let second = minute(1);
    server.set_timers(&slug, &[hhmm(&second)], false);
    server.send("POST", &format!("/{slug}/api/enabled"), json!({"enabled": false}));
    server.tick(&second);
    assert_eq!(lines(&format!("info timer {}: skipped, timers are switched off", hhmm(&second))), 1);
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["next_timer"], Value::Null);
    server.send("POST", &format!("/{slug}/api/enabled"), json!({"enabled": true}));

    // A run is active: skipped, or with timers.force stopped and the game closed first.
    server.set_list(&slug, json!([{"type": "Custom", "name": "长", "params": {"task_names": ["Wait"], "sleep_ms": 30000}}]));
    let third = minute(2);
    server.set_timers(&slug, &[hhmm(&third)], false);
    let id = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["id"].clone();
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id}));
    server.wait_for(&slug, "running");
    server.tick(&third);
    assert_eq!(lines(&format!("warn timer {}: skipped, a run is active", hhmm(&third))), 1);
    let fourth = minute(3);
    server.set_timers(&slug, &[hhmm(&fourth)], true);
    server.tick(&fourth);
    assert_eq!(lines(&format!("warn timer {}: stopping the current run to start the task queue", hhmm(&fourth))), 1);
    assert_eq!(lines(&format!("info timer {}: closing the game, then starting the task queue", hhmm(&fourth))), 1, "{:?}", server.log_texts(&slug));
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["run"]["kind"], "queue");
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    server.wait_for(&slug, "idle");
    assert!(lines("info run (queue): CloseDown, 长") == 1, "{:?}", server.log_texts(&slug));

    // Nothing enabled: one line.
    server.set_list(&slug, json!([]));
    let fifth = minute(4);
    server.set_timers(&slug, &[hhmm(&fifth)], false);
    server.tick(&fifth);
    assert_eq!(lines(&format!("error timer {}: no task is enabled", hhmm(&fifth))), 1);

    // An update holds the installation: the timer waits, then starts.
    server.set_list(&slug, json!([{"type": "Custom", "name": "等更新", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
    let sixth = minute(5);
    server.set_timers(&slug, &[hhmm(&sixth)], false);
    let update = server.app.install.exclusive().unwrap();
    server.tick(&sixth);
    assert_eq!(lines(&format!("warn timer {}: the MaaCore installation is being updated; the task queue starts when it ends (waiting at most 30 min)", hhmm(&sixth))), 1);
    drop(update);
    server.tick(&minute(6));
    assert_eq!(lines(&format!("info timer {}: the update has ended; starting the task queue", hhmm(&sixth))), 1, "{:?}", server.log_texts(&slug));
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0);
}

impl Server {
    /// Two users with the same timer, due at the time that is returned with their slugs: a short list each.
    fn two_with_a_timer(&self) -> (String, String, jiff::ZonedDateTime) {
        let (first, second) = (self.add("张三"), self.add("李四"));
        self.install_fake();
        let now = jiff::ZonedDateTime::now();
        for slug in [&first, &second] {
            self.set_list(slug, json!([{"type": "Custom", "name": "定时", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
            self.set_timers(slug, &[now.strftime("%H:%M").to_string()], false);
        }
        (first, second, now)
    }

    /// How often a timer has started this user's list.
    fn timed_starts(&self, slug: &str) -> usize {
        self.log_texts(slug).iter().filter(|line| line.starts_with("info timer ") && line.ends_with(": starting the task queue")).count()
    }
}

/// Every user's timers on their own (the user's choice, 2026-12-27): a user whose look takes long holds up nobody.
#[test]
fn a_slow_look_at_one_user_holds_up_no_other() {
    let server = start();
    let (slow, quick, now) = server.two_with_a_timer();
    // 张三, who comes first, takes long: the settings stay held, as anything in a look may take its time (a forced timer
    // waits up to a minute for its run to end).
    let first = server.app.profile(&slow).unwrap();
    let held = server.handle.block_on(first.store.lock());
    let look = {
        let (app, handle, now) = (server.app.clone(), server.handle.clone(), now.clone());
        std::thread::spawn(move || handle.block_on(scheduler::tick(&app, &now)))
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.timed_starts(&quick) == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!((server.timed_starts(&quick), server.timed_starts(&slow)), (1, 0), "李四's timer does not wait for 张三's look");
    // A look that comes meanwhile leaves 张三 out and ends without them.
    server.tick(&now);
    drop(held);
    look.join().unwrap();
    assert_eq!((server.timed_starts(&quick), server.timed_starts(&slow)), (1, 1), "and 张三's own timer starts late, once");
    for slug in [&slow, &quick] {
        assert_eq!(server.wait_for(slug, "idle")["exit_code"], 0);
    }
}

/// And a look that fails takes nobody else's timer with it, nor the looks that follow.
#[test]
fn a_failed_look_at_one_user_takes_no_other_with_it() {
    let server = start();
    let (broken, sound, now) = server.two_with_a_timer();
    let first = server.app.profile(&broken).unwrap();
    let failed = std::thread::spawn(move || {
        let _state = first.state.lock().unwrap();
        panic!("on purpose: 张三's state is left unusable");
    });
    assert!(failed.join().is_err());
    server.tick(&now);
    assert_eq!(server.timed_starts(&sound), 1, "{:?}", server.log_texts(&sound));
    assert_eq!(server.wait_for(&sound, "idle")["exit_code"], 0);
    let next = now.checked_add(jiff::SignedDuration::from_mins(1)).unwrap();
    server.set_timers(&sound, &[next.strftime("%H:%M").to_string()], false);
    server.tick(&next);
    assert_eq!(server.timed_starts(&sound), 2, "the scheduler goes on");
    assert_eq!(server.wait_for(&sound, "idle")["exit_code"], 0);
}

/// A stand-in for adb: a device at any address, a 1280x720 picture, input written to `input.log` beside it.
#[cfg(unix)]
fn fake_adb(folder: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(1280u32.to_be_bytes());
    png.extend(720u32.to_be_bytes());
    std::fs::write(folder.join("shot.png"), png).unwrap();
    let script =
        format!("#!/bin/sh\ncd '{}'\n[ \"$1\" = -s ] && shift 2\ncase \"$1\" in\n  connect) echo \"connected to $2\";;\n  get-state) echo device;;\n  exec-out) cat shot.png;;\n  shell) shift; if [ \"$1\" = getprop ]; then echo 1; else echo \"$@\" >> input.log; fi;;\nesac\n", folder.display());
    let adb = folder.join("adb");
    std::fs::write(&adb, script).unwrap();
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
    adb
}

#[cfg(unix)]
#[test]
fn the_device_through_adb() {
    {
        let server = start();
        let slug = server.add("张三");
        let folder = tempfile::tempdir().unwrap();
        let adb = fake_adb(folder.path());
        let config = server.get(&format!("/{slug}/api/config")).body;
        server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"connection": {"adb_path": adb, "address": "127.0.0.1:16384"}}, "rev": config["rev"]}));
        let tap = json!({"action": "tap", "x": 100, "y": 200});
        assert_eq!(server.get(&format!("/{slug}/api/state")).body["touch"], true, "touch input is always on");
        let tested = server.send("POST", &format!("/{slug}/api/connection/test"), json!({}));
        assert_eq!(tested.body["ok"], true, "{}", tested.body);
        let names: Vec<&str> = tested.body["steps"].as_array().unwrap().iter().map(|step| step["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["adb", "connect", "device", "boot_completed"]);
        assert_eq!(server.get(&format!("/{slug}/api/state")).body["setup_hint"], false, "a test that succeeds ends the hint");
        assert_eq!(server.send("POST", &format!("/{slug}/api/touch"), tap.clone()).status, 409, "no picture yet");
        let shot = server.get(&format!("/{slug}/api/screenshot.png"));
        assert_eq!((shot.status, shot.header("content-type"), shot.header("cache-control")), (200, Some("image/png"), Some("no-store")));
        assert_eq!(server.send("POST", &format!("/{slug}/api/touch"), tap).body, json!({"ok": true}));
        assert_eq!(server.send("POST", &format!("/{slug}/api/touch"), json!({"action": "tap", "x": 1280, "y": 0})).body["field"], "x");
        assert_eq!(server.send("POST", &format!("/{slug}/api/touch"), json!({"action": "key", "key": "back"})).status, 200);
        assert_eq!(std::fs::read_to_string(folder.path().join("input.log")).unwrap(), "input tap 100 200\ninput keyevent 4\n");
        let config = server.get(&format!("/{slug}/api/config")).body;
        server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"connection": {"adb_path": "/nowhere/adb"}}, "rev": config["rev"]}));
        let missing = server.send("POST", &format!("/{slug}/api/connection/test"), json!({}));
        assert_eq!(missing.body, json!({"ok": false, "steps": [{"name": "adb", "ok": false, "detail": "/nowhere/adb not found"}]}));
    }
}

/// Stand-ins for MAA's activity list and prts.plus: an event shop open now, a set of two 作业 of which one is gone.
fn fake_web() -> String {
    use axum::{extract::Query, routing::get};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let day = |offset: i64| jiff::Timestamp::now().checked_add(jiff::SignedDuration::from_hours(offset * 24)).unwrap().to_zoned_datetime(jiff::tz::Offset::constant(8).to_time_zone()).strftime("%Y/%m/%d %H:%M:%S").to_string();
    let activity = json!({"Official": {
        "miniGame": [{"Display": "活动商店", "Value": "SS@Store@Begin", "UtcStartTime": day(-1), "UtcExpireTime": day(1), "TimeZone": 8}],
        "sideStoryStage": {"活动": {"Activity": {"UtcStartTime": day(-1), "UtcExpireTime": day(1), "TimeZone": 8, "StageName": "某活动"}, "MinimumRequired": "v6.0.0", "Stages": [{"Display": "XX-1", "Value": "XX-1", "Drop": ""}]}},
    }});
    let job = json!({"status_code": 200, "data": {"content": json!({"stage_name": "1-7", "actions": [], "difficulty": 3, "doc": {"title": "一个作业"}, "opers": [{"name": "能天使", "skill": 3}]}).to_string()}});
    let router = axum::Router::new()
        .route("/activity.json", get(move || async move { axum::Json(activity.clone()) }))
        .route("/copilot/get/{id}", get(move |axum::extract::Path(id): axum::extract::Path<i64>| async move { if id == 101 { axum::Json(job.clone()).into_response() } else { axum::http::StatusCode::NOT_FOUND.into_response() } }))
        .route("/stage_table.json", get(|| async { axum::Json(json!({"stages": {"act_xx_01": {"code": "XX-1", "stageDropInfo": {"displayDetailRewards": [{"type": "MATERIAL", "id": "30012", "dropType": 2}]}}}})) }))
        .route("/set/get", get(|Query(query): Query<std::collections::BTreeMap<String, String>>| async move { axum::Json(json!({"status_code": 200, "data": {"name": format!("集 {}", query["id"]), "description": "", "copilot_ids": [101, 102]}})) }));
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async move { axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router).await.unwrap() });
    });
    base
}

use axum::response::IntoResponse;

#[test]
fn niuza_entries_and_copilot() {
    let web = fake_web();
    let server = start_full(&format!("{web}/activity.json"), &web);
    let slug = server.add("张三");
    server.install_fake();
    std::fs::create_dir_all(server.data.path().join("core/v0/resource/tasks")).unwrap();
    std::fs::write(server.data.path().join("core/v0/resource/tasks/tasks.json"), json!({"SS@Store@Begin": {}, "MiniGame@MaterialSynthesis@Begin": {}}).to_string()).unwrap();

    let listing = server.get(&format!("/{slug}/api/niuza")).body;
    assert_eq!(listing["source"], "remote", "{listing}");
    let entries = listing["entries"].as_array().unwrap();
    assert_eq!((entries[0]["value"].clone(), entries[0]["category"].clone(), entries[0]["usable"].clone()), (json!("SS@Store@Begin"), json!("current_event"), json!(true)));
    let green = entries.iter().find(|entry| entry["value"] == "GreenTicket@Store@Begin").unwrap();
    assert_eq!(green["reason"], "task 'GreenTicket@Store@Begin' is not in the installed resource");
    assert_eq!(server.get(&format!("/{slug}/api/niuza")).body["source"], "cache", "fetched once for six hours");

    // 合成数量: refused without the patch, the count of our crafting code with it.
    let craft = json!({"kind": "niuza", "value": "MiniGame@MaterialSynthesis@Begin", "options": {"count": 2}});
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), craft.clone()).body["field"], "options.count");
    std::fs::copy(common::fake_core(), server.data.path().join("core/v0").join(maacpfs::server::install::patched_file())).unwrap();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), craft).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0);
    let calls = || std::fs::read_to_string(server.data.path().join(format!("profiles/{slug}/state/calls.log"))).unwrap();
    assert!(calls().contains(r#""maacpfs":{"count":2}"#), "{}", calls());
    let config = server.get(&format!("/{slug}/api/config")).body["config"].clone();
    assert_eq!((config["niuza"]["selected"].clone(), config["niuza"]["options"]["MiniGame@MaterialSynthesis@Begin"].clone()), (json!("MiniGame@MaterialSynthesis@Begin"), json!({"count": 2})));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "niuza", "value": "Nope"})).status, 404);
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "niuza", "value": "GreenTicket@Store@Begin"})).body["field"], "value");

    // 作业: a set with one 作业 gone, of both difficulties; the wrong entry; summaries; a run.
    let loaded = server.send("POST", &format!("/{slug}/api/copilot/load"), json!({"entry": "Copilot", "code": "prts://s5"}));
    assert_eq!(loaded.status, 200, "{}", loaded.body);
    assert_eq!(loaded.body["jobs"], json!([{"id": 101, "raid": false}, {"id": 101, "raid": true}]));
    assert_eq!((loaded.body["skipped"].clone(), loaded.body["set"]["name"].clone()), (json!([102]), json!("集 5")));
    assert_eq!(loaded.body["items"]["101"]["title"], "一个作业");
    let wrong = server.send("POST", &format!("/{slug}/api/copilot/load"), json!({"entry": "SSSCopilot", "code": "prts://101"}));
    assert_eq!((wrong.status, wrong.body["code"].clone(), wrong.body["vars"]["entry"].clone()), (400, json!("wrong_kind"), json!("Copilot")));
    assert_eq!(server.send("POST", &format!("/{slug}/api/copilot/load"), json!({"entry": "Copilot", "code": "prts://102"})).body["code"], "not_found");
    assert_eq!(server.send("POST", &format!("/{slug}/api/copilot/load"), json!({"entry": "Copilot", "code": "nope"})).body["code"], "bad_code");
    let summary = server.get(&format!("/{slug}/api/copilot/summary?ids=101,999")).body;
    assert_eq!((summary["items"]["101"]["opers"][0]["name"].clone(), summary["items"]["999"].clone()), (json!("能天使"), Value::Null));
    assert_eq!(server.get(&format!("/{slug}/api/copilot/summary?ids=x")).body["field"], "ids");
    let battle = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "niuza", "value": "Copilot", "options": {"jobs": [{"id": 101}]}}));
    assert_eq!(battle.status, 200, "{}", battle.body);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0);
    // The run reads the copy with the requirements completed (skill 3 needs 精英 2); the 作业 itself stays as loaded.
    let appended = calls().lines().rev().find(|line| line.starts_with("task Copilot")).unwrap().to_owned();
    assert!(appended.replace("\\\\", "/").contains("copilot/ready/101.json"), "{appended}");
    let folder = server.data.path().join(format!("profiles/{slug}/copilot"));
    let file = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(folder.join(name)).unwrap()).unwrap();
    assert_eq!((file("ready/101.json")["opers"][0]["requirements"].clone(), file("101.json")["opers"][0].get("requirements").cloned()), (json!({"elite": 2}), None));
    assert_eq!(server.get(&format!("/{slug}/api/config")).body["config"]["niuza"]["selected_battle"], "Copilot");
}

#[test]
fn option_sources() {
    let web = fake_web();
    let server = start_full(&format!("{web}/activity.json"), &web);
    let slug = server.add("张三");
    assert_eq!(server.get(&format!("/{slug}/api/options/operators")).body, json!({"options": [], "available": false}), "nothing installed");
    server.install_fake();
    let resource = server.data.path().join("core/v0/resource");
    std::fs::create_dir_all(resource.join("tasks")).unwrap();
    std::fs::write(resource.join("tasks/tasks.json"), json!({"XX-1": {}, "1-7": {}}).to_string()).unwrap();
    std::fs::write(resource.join("item_index.json"), json!({"30012": {"name": "固源岩"}, "32001": {"name": "芯片助剂"}, "act_token": {"name": "代币"}}).to_string()).unwrap();
    std::fs::write(resource.join("stages.json"), json!([{"code": "1-7", "dropInfos": [{"dropType": "NORMAL_DROP", "itemId": "30012"}]}]).to_string()).unwrap();
    std::fs::write(
        resource.join("battle_data.json"),
        json!({"chars": {
            "char_103_angel": {"name": "能天使", "name_en": "Exusiai", "profession": "SNIPER", "rarity": 6},
            "char_002_amiya": {"name": "阿米娅", "profession": "CASTER", "rarity": 5},
            "char_285_medic2": {"name": "Lancet-2", "profession": "MEDIC", "rarity": 1},
            "token_x": {"name": "装置", "profession": "TOKEN", "rarity": 1},
        }})
        .to_string(),
    )
    .unwrap();

    let operators = server.get(&format!("/{slug}/api/options/operators")).body;
    assert_eq!(operators["options"], json!([{"name": "能天使", "name_en": "Exusiai", "role": "Sniper", "rarity": 6}, {"name": "Lancet-2", "name_en": "Lancet-2", "role": "Medic", "rarity": 1}]));
    let items = server.get(&format!("/{slug}/api/options/items")).body;
    assert_eq!(items["options"], json!([{"value": "30012", "label": {"zh": "固源岩", "en": "固源岩"}}]), "no dropped catalyst, no token");
    assert_eq!(server.get(&format!("/{slug}/api/options/other")).status, 404);

    let stages = server.get(&format!("/{slug}/api/options/stages")).body;
    let event = &stages["options"][0];
    assert_eq!((event["value"].clone(), event["kind"].clone(), event["usable"].clone(), event["event"].clone()), (json!("XX-1"), json!("event"), json!(true), json!("某活动")));
    assert_eq!(event["drops"], json!([]));
    let main = stages["options"].as_array().unwrap().iter().find(|entry| entry["value"] == "1-7").unwrap();
    assert_eq!(main["drops"], json!([["30012"]]));
    assert_eq!(stages["source"], "remote");
    // The event stage has no drop in MAA's data: the stage table is fetched in the background.
    let deadline = Instant::now() + Duration::from_secs(10);
    let filled = loop {
        let again = server.get(&format!("/{slug}/api/options/stages")).body;
        if again["options"][0].get("table_drops").is_some() || Instant::now() > deadline {
            break again;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(filled["options"][0]["table_drops"], json!(["30012"]), "{filled}");
    assert!(server.data.path().join("cache/stage_drops.json").is_file());
}

/// A stand-in docker with one Android container (`android-1`, stopped until `start`) and one that is not one.
#[cfg(target_os = "linux")]
fn fake_docker(folder: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = format!(
        r#"#!/bin/sh
cd '{}'
echo "$@" >> docker.log
case "$1" in
  ps) echo 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef;;
  inspect)
    r=false; [ -f running ] && r=true
    if [ "$2" = --format ]; then
      if [ "$4" = android-1 ]; then echo $r; else echo "Error: No such object: $4" >&2; exit 1; fi
    else
      echo "[{{\"Name\": \"/android-1\", \"Config\": {{\"Image\": \"redroid/redroid:13.0.0\"}}, \"State\": {{\"Running\": $r}}, \"HostConfig\": {{\"PortBindings\": {{\"5555/tcp\": [{{\"HostIp\": \"\", \"HostPort\": \"5556\"}}]}}}}}}, {{\"Name\": \"/web\", \"Config\": {{\"Image\": \"nginx\"}}, \"State\": {{\"Running\": true}}, \"HostConfig\": {{}}}}]"
    fi;;
  start) touch running; echo "$2";;
  stop) rm -f running; echo "$2";;
esac
"#,
        folder.display()
    );
    let docker = folder.join("docker");
    std::fs::write(&docker, script).unwrap();
    std::fs::set_permissions(&docker, std::fs::Permissions::from_mode(0o755)).unwrap();
    docker
}

#[cfg(target_os = "linux")]
#[test]
fn the_device_container() {
    let folder = tempfile::tempdir().unwrap();
    let (docker, adb) = (fake_docker(folder.path()), fake_adb(folder.path()));
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.docker = docker.display().to_string());
    let slug = server.add("张三");
    server.install_fake();
    let listed = server.get(&format!("/{slug}/api/containers")).body;
    assert_eq!(listed, json!({"current": "", "containers": [{"name": "android-1", "running": false, "address": "127.0.0.1:5556"}], "problem": null}));
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["container"], json!({"configured": false, "available": true}));

    // Only a container docker lists as an Android device can be chosen.
    let config = server.get(&format!("/{slug}/api/config")).body;
    let refused = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"container": {"name": "web"}}, "rev": config["rev"]}));
    assert_eq!((refused.status, refused.body["field"].clone()), (400, json!("container.name")), "{}", refused.body);
    let shape = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"container": {"name": "-x"}}, "rev": config["rev"]}));
    assert_eq!((shape.status, shape.body["field"].clone()), (400, json!("container.name")));
    let saved = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"post_action": "exit_container", "container": {"name": "android-1", "start": true}, "connection": {"adb_path": adb, "address": "127.0.0.1:5556"}}, "rev": config["rev"]}));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert!(server.log_texts(&slug).contains(&"info container: the container setting was changed; now a container from the list".to_owned()));
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["container"]["configured"], true);

    // While it is off: a single task that needs the game open, and 牛杂, go straight to MaaCore and leave it off; 开始唤醒 starts it.
    std::fs::create_dir_all(server.data.path().join("core/v0/resource/tasks")).unwrap();
    std::fs::write(server.data.path().join("core/v0/resource/tasks/tasks.json"), json!({"GreenTicket@Store@Begin": {}}).to_string()).unwrap();
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 200}}, {"type": "StartUp", "name": "", "params": {"start_game_enabled": true}}]));
    let ids: Vec<Value> = server.get(&format!("/{slug}/api/queue")).body["tasks"].as_array().unwrap().iter().map(|task| task["id"].clone()).collect();
    for body in [json!({"kind": "task", "id": ids[0]}), json!({"kind": "niuza", "value": "GreenTicket@Store@Begin"})] {
        let started = server.send("POST", &format!("/{slug}/api/run"), body);
        assert_eq!(started.status, 200, "{}", started.body);
        assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    }
    assert!(!server.log_texts(&slug).iter().any(|line| line.contains("starting it") || line.contains("booted")), "{:?}", server.log_texts(&slug));
    assert!(!folder.path().join("running").exists());
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": ids[1]})).status, 200);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.log_texts(&slug).contains(&"info container: not running; starting it".to_owned()) {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    server.wait_for(&slug, "idle");
    let _ = std::fs::remove_file(folder.path().join("running"));

    // The list starts the container and waits for Android; 停止 during that wait ends the run before MaaCore starts.
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 200}}]));
    // The run before may have come as far: only what is new counts.
    let before = server.log_texts(&slug).len();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.log_texts(&slug).iter().skip(before).any(|line| line.contains("booted; waiting another 10 s")) {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["run"]["state"], "starting");
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    let ended = server.wait_for(&slug, "idle");
    assert_eq!(ended["exit_code"], Value::Null);
    let lines = server.log_texts(&slug);
    for expected in ["info container: not running; starting it", "info container: waiting for Android to boot (at most 180 s)", "warn run stopped while waiting for the device's container; MaaCore was not started"] {
        assert!(lines.contains(&expected.to_owned()), "{expected}: {lines:?}");
    }
    let docker = || std::fs::read_to_string(folder.path().join("docker.log")).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!docker().lines().any(|line| line == "stop android-1"), "after 停止 the device stays on");

    // 单次运行 never stops it, also when it ends by itself.
    let id = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["id"].clone();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!docker().lines().any(|line| line == "stop android-1") && !server.log_texts(&slug).iter().any(|line| line.contains("stopping it now")), "{:?}", server.log_texts(&slug));

    // The list: running and booted, MaaCore starts at once; the run ends by itself, and the container is stopped right
    // away: adb disconnect, docker stop.
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let ended = server.wait_for(&slug, "idle");
    assert_eq!(ended["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.log_texts(&slug).contains(&"info container: stopped (adb disconnect, docker stop)".to_owned()) {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
    let lines = server.log_texts(&slug);
    for expected in ["info container: running and booted", "info container: stopping it now (完成后: 退出 容器)"] {
        assert!(lines.contains(&expected.to_owned()), "{expected}: {lines:?}");
    }
    assert!(docker().lines().any(|line| line == "stop android-1"));
    assert!(!server.log_texts(&slug).iter().any(|line| line.contains("android-1")), "the log never names the container");

    // Off: the screenshot says why instead of adb's message.
    let config = server.get(&format!("/{slug}/api/config")).body;
    server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"connection": {"adb_path": folder.path().join("missing-adb")}}, "rev": config["rev"]}));
    let shot = server.get(&format!("/{slug}/api/screenshot.png"));
    assert_eq!((shot.status, shot.body["code"].clone()), (503, json!("container_off")), "{}", shot.body);
}

/// On Windows and a Mac no container is offered, and none is used, also with one in server.json.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn no_container_as_the_device() {
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        settings.docker = std::env::current_exe().unwrap().display().to_string();
        settings.containers.insert("main".into(), "android-1".into());
    });
    let slug = server.add("张三");
    let state = server.get(&format!("/{slug}/api/state")).body;
    assert_eq!((state["container"].clone(), state["capabilities"]["device_power"].clone()), (json!({"configured": false, "available": false}), json!(false)));
    let rev = server.get(&format!("/{slug}/api/config")).body["rev"].clone();
    let refused = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"container": {"name": "android-1"}}, "rev": rev}));
    assert_eq!((refused.status, refused.body["field"].clone()), (400, json!("container.name")), "{}", refused.body);
}

/// Stand-ins for waydroid (its session at 192.0.2.10 while the file `running` exists), systemd-run and systemctl.
#[cfg(unix)]
fn fake_waydroid(folder: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let at = folder.display();
    let scripts = [
        (
            "waydroid",
            format!(
                "#!/bin/sh\ncd '{at}'\necho \"$@\" >> waydroid.log\ncase \"$1 $2\" in\n  'status ') if [ -f running ]; then printf 'Session:\\tRUNNING\\nIP address:\\t192.0.2.10\\n'; else printf 'Session:\\tSTOPPED\\n'; fi;;\n  'session start') touch running;;\n  'session stop') rm -f running;;\nesac\n"
            ),
        ),
        ("systemd-run", format!("#!/bin/sh\ncd '{at}'\necho \"$@\" >> systemd-run.log\nshift 3\nexec \"$@\"\n")),
        ("systemctl", format!("#!/bin/sh\ncd '{at}'\nif [ -f running ]; then echo active; else echo inactive; exit 3; fi\n")),
    ];
    for (name, script) in scripts {
        std::fs::write(folder.join(name), script).unwrap();
        std::fs::set_permissions(folder.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (folder.join("waydroid"), folder.join("systemd-run"))
}

#[cfg(unix)]
#[test]
fn waydroid_as_the_device() {
    let folder = tempfile::tempdir().unwrap();
    let ((waydroid, systemd_run), adb) = (fake_waydroid(folder.path()), fake_adb(folder.path()));
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        settings.waydroid = waydroid.display().to_string();
        settings.systemd_run = systemd_run.display().to_string();
    });
    let slug = server.add("张三");
    server.install_fake();
    let config = server.get(&format!("/{slug}/api/config")).body;
    let saved = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"connection": {"preset": "Waydroid", "adb_path": adb, "address": ""}, "post_action": "exit_container"}, "rev": config["rev"]}));
    assert_eq!(saved.status, 200, "{}", saved.body);

    // Off: said without asking adb, and never started for it.
    let shot = server.get(&format!("/{slug}/api/screenshot.png"));
    assert_eq!((shot.status, shot.body["code"].clone(), shot.body["error"].clone()), (503, json!("container_off"), json!("Waydroid is not running; Link Start! starts it")), "{}", shot.body);
    let tested = server.send("POST", &format!("/{slug}/api/connection/test"), json!({}));
    assert_eq!(tested.body["steps"], json!([{"name": "waydroid", "ok": false, "detail": "Waydroid is not running; Link Start! starts it"}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/touch"), json!({"action": "key", "key": "back"})).status, 503);
    assert!(!folder.path().join("running").exists());

    // A run starts its session as a user unit and waits for Android at Waydroid's own address; 停止 ends the wait.
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 200}}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.log_texts(&slug).iter().any(|line| line.contains("waydroid: booted; waiting another 10 s")) {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], Value::Null);
    let lines = server.log_texts(&slug);
    for expected in ["info waydroid: not running; starting it", "info waydroid: waiting for Android to boot (at most 180 s)", "warn run stopped while waiting for Waydroid; MaaCore was not started"] {
        assert!(lines.contains(&expected.to_owned()), "{expected}: {lines:?}");
    }
    assert!(!lines.iter().any(|line| line.contains("stopping it now")), "MaaCore did not run: no 退出容器");
    let unit = std::fs::read_to_string(folder.path().join("systemd-run.log")).unwrap();
    assert!(unit.starts_with("--user --collect --unit=maacpfs-waydroid ") && unit.trim_end().ends_with(" session start"), "{unit}");

    // Running: the connection test names its address, a run starts at once and 退出容器 stops the session after it.
    let tested = server.send("POST", &format!("/{slug}/api/connection/test"), json!({}));
    assert_eq!((tested.body["ok"].clone(), tested.body["steps"][0].clone()), (json!(true), json!({"name": "waydroid", "ok": true, "detail": "running, its own address is 192.0.2.10:5555"})), "{}", tested.body);
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let lines = server.log_texts(&slug);
    assert!(lines.contains(&"info waydroid: running and booted (192.0.2.10:5555)".to_owned()) && lines.contains(&"info waydroid: stopping it now (完成后: 退出 容器)".to_owned()), "{lines:?}");
    server.tick(&jiff::ZonedDateTime::now().checked_add(jiff::SignedDuration::from_secs(1)).unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.log_texts(&slug).contains(&"info waydroid: stopped (adb disconnect, waydroid session stop)".to_owned()) {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!folder.path().join("running").exists());
}

#[test]
fn versions_and_links() {
    let server = start();
    let slug = server.add("张三");
    let before = server.get(&format!("/{slug}/api/versions")).body;
    assert_eq!((before["maa_core"].clone(), before["maa_cli"].clone(), before["webui"].clone()), (json!(""), json!(""), json!(env!("CARGO_PKG_VERSION"))));
    assert_eq!(before["notes"].as_array().unwrap().len(), 1, "{before}");
    server.install_fake();
    std::fs::write(server.data.path().join("core/v0/resource/version.json"), json!({"last_updated": "2026-12-20 10:00:00.000", "activity": {"name": "某活动"}}).to_string()).unwrap();
    let state = server.get(&format!("/{slug}/api/state")).body;
    // Administrator rights only matter on Windows, whose test machines have them.
    let elevation = &state["capabilities"]["elevation"];
    assert_eq!(elevation.is_null(), !cfg!(windows), "{elevation}");
    // And the permission to record the screen on a Mac.
    let recording = &state["capabilities"]["screen_recording"];
    assert_eq!(recording.is_null(), !cfg!(target_os = "macos"), "{recording}");
    assert_eq!(state["capabilities"], json!({"touch": ["tap", "swipe", "key"], "device_power": false, "core_patch": 0, "system": std::env::consts::OS, "kind": "adb", "screen_recording": recording, "elevation": elevation}), "MAA's own library");
    let after = server.get(&format!("/{slug}/api/versions")).body;
    assert_eq!((after["maa_core"].clone(), after["resource"].clone()), (json!("v0"), json!({"last_updated": "2026-12-20 10:00:00.000", "activity": "某活动"})));
    let about = server.get(&format!("/{slug}/api/about")).body;
    assert_eq!(about["changelog"]["webui"], format!("{}/releases", env!("CARGO_PKG_REPOSITORY")));
    let keys: Vec<&str> = about["project"].as_array().unwrap().iter().chain(about["maa"].as_array().unwrap()).map(|link| link["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["source", "changelog", "issues", "maa_site", "maa_docs", "maa_github"]);
}

/// What the stand-in of the update servers publishes.
#[derive(Clone, Copy)]
struct Published {
    /// The number of our patched library of v9.9.9, the newest version of MAA; None: there is none.
    patch: Option<u32>,
    /// The same for v9.9.8, the version before.
    before: Option<u32>,
    /// A wrong SHA-256 for MAA's package.
    bad_digest: bool,
    /// The same for our library.
    bad_patch: bool,
}

/// A stand-in for api.maa.plus, GitHub's API and downloads, and MaaResource, with MAA v9.9.9 (the stand-in MaaCore);
/// its sources for the settings.
fn fake_updates(published: Arc<std::sync::Mutex<Published>>) -> maacpfs::server::update::Sources {
    use axum::{extract::Path as UrlPath, http::HeaderMap, response::IntoResponse, routing::get};
    use maacpfs::server::update::{Sources, sha256_hex, system};
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let core = std::fs::read(common::fake_core()).unwrap();
    let (suffix, system) = system().unwrap();
    let package_name = format!("MAA-v9.9.9-{suffix}");
    let files: Vec<(String, Vec<u8>)> =
        vec![(maacpfs_core::LIBRARY_FILE.to_owned(), core.clone()), ("resource/version.json".into(), json!({"last_updated": "2026-12-01 00:00:00.000", "activity": {"name": "包里的活动"}}).to_string().into_bytes()), ("resource/tasks/tasks.json".into(), b"{}".to_vec())];
    let package: Vec<u8> = if suffix.ends_with(".zip") {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in &files {
            zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    } else {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (name, bytes) in &files {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, format!("./{name}"), bytes.as_slice()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    };
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&core).unwrap();
    let patched = gz.finish().unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("MaaResource-main/README.md", "x".to_owned()), ("MaaResource-main/resource/version.json", json!({"last_updated": "2026-12-22 10:00:00.000", "activity": {"name": "某活动"}}).to_string()), ("MaaResource-main/resource/tasks/tasks.json", "{}".into())] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes.as_bytes()).unwrap();
    }
    let resource = zip.finish().unwrap().into_inner();
    let (package_digest, patched_digest) = (sha256_hex(&package), sha256_hex(&patched));
    let (package_size, patched_size) = (package.len(), patched.len());
    let release_state = published.clone();
    let release_base = base.clone();
    let router = axum::Router::new()
        .route("/maa-api/version/stable.json", get(|| async { axum::Json(json!({"version": "v9.9.9", "details": {"tag_name": "v9.9.9"}})) }))
        .route(
            "/maa-api/resource/{*path}",
            get(|headers: HeaderMap| async move {
                if headers.get("if-none-match").is_some_and(|tag| tag == "\"t1\"") {
                    return axum::http::StatusCode::NOT_MODIFIED.into_response();
                }
                ([("etag", "\"t1\"")], axum::Json(json!({"SomeTask": {}}))).into_response()
            }),
        )
        .route(
            "/github/repos/{owner}/{repo}/releases/tags/{tag}",
            get(move |UrlPath((owner, repo, tag)): UrlPath<(String, String, String)>| {
                let (state, base, package_name, system) = (*release_state.lock().unwrap(), release_base.clone(), package_name.clone(), system.to_owned());
                let (package_digest, patched_digest) = (package_digest.clone(), patched_digest.clone());
                async move {
                    match (owner.as_str(), repo.as_str(), tag.as_str()) {
                        ("MaaAssistantArknights", "MaaAssistantArknights", "v9.9.9") => {
                            let digest = if state.bad_digest { "0".repeat(64) } else { package_digest };
                            axum::Json(json!({"assets": [{"name": package_name, "size": package_size, "digest": format!("sha256:{digest}"), "browser_download_url": format!("{base}/files/package")}]})).into_response()
                        }
                        ("own", "repo", "maacore-v9.9.9" | "maacore-v9.9.8") => {
                            let version = tag.trim_start_matches("maacore-");
                            let patched_digest = if state.bad_patch { "0".repeat(64) } else { patched_digest };
                            let Some(newest) = (if version == "v9.9.9" { state.patch } else { state.before }) else { return axum::http::StatusCode::NOT_FOUND.into_response() };
                            // As the release has them: the file for older programs, every number, another system's.
                            let names = [String::new(), format!("patch{newest}-"), format!("patch{}-", newest - 1)].map(|middle| format!("MaaCore-{version}-{middle}maacpfs-{system}.gz"));
                            let assets: Vec<Value> =
                                names.iter().map(|name| json!({"name": name, "size": patched_size, "digest": format!("sha256:{patched_digest}"), "browser_download_url": format!("{base}/files/patched")})).chain([json!({"name": format!("MaaCore-{version}-patch99-maacpfs-other.gz")})]).collect();
                            axum::Json(json!({"assets": assets})).into_response()
                        }
                        _ => axum::http::StatusCode::NOT_FOUND.into_response(),
                    }
                }
            }),
        )
        .route(
            "/github/repos/own/repo/releases",
            get(|| async {
                axum::Json(json!([
                    {"tag_name": "maacore-v9.9.9", "draft": false, "prerelease": false, "body": "", "html_url": "x", "published_at": "2026-12-22T00:00:00Z"},
                    {"tag_name": "v100.0.0", "draft": false, "prerelease": true, "body": "", "html_url": "x", "published_at": "2026-12-22T00:00:00Z"},
                    {"tag_name": "v99.0.0", "draft": false, "prerelease": false, "body": "什么变了", "html_url": "https://example.com/r", "published_at": "2026-12-21T00:00:00Z"},
                ]))
            }),
        )
        .route(
            "/files/package",
            get({
                let package = package.clone();
                move || async move { package.clone() }
            }),
        )
        .route(
            "/files/patched",
            get({
                let patched = patched.clone();
                move || async move { patched.clone() }
            }),
        )
        .route("/resource/main.zip", get(move || async move { resource.clone() }))
        .route("/resource/version.json", get(|| async { axum::Json(json!({"last_updated": "2026-12-22 10:00:00.000"})) }));
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            axum::serve(listener, router).await.unwrap();
        });
    });
    Sources {
        maa_api: format!("{base}/maa-api"),
        github_api: format!("{base}/github"),
        maa_repo: "MaaAssistantArknights/MaaAssistantArknights".into(),
        own_repo: "own/repo".into(),
        resource_zip: format!("{base}/resource/main.zip"),
        resource_version: format!("{base}/resource/version.json"),
        platform_tools: format!("{base}/platform-tools"),
    }
}

impl Server {
    /// Starts an update and waits for its end.
    fn update(&self, slug: &str, target: &str) -> Value {
        let started = self.send("POST", &format!("/{slug}/api/update"), json!({"target": target}));
        assert_eq!(started.status, 200, "{}", started.body);
        assert_eq!((started.body["kind"].clone(), started.body["label"].clone()), (json!("update"), json!(target)));
        self.wait_for(slug, "idle")
    }

    fn has_line(&self, slug: &str, line: &str) -> bool {
        self.log_texts(slug).iter().any(|text| text == line)
    }
}

#[test]
fn updates_of_maacore_and_the_resources() {
    let published = Arc::new(std::sync::Mutex::new(Published { patch: Some(7), before: None, bad_digest: true, bad_patch: false }));
    let sources = fake_updates(published.clone());
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.update_sources = sources);
    let slug = server.add("张三");
    let core = server.data.path().join("core");
    assert_eq!(server.send("POST", &format!("/{slug}/api/update"), json!({"target": "cli"})).body["field"], "target", "maa-cli is gone");

    // A package whose digest does not match is not installed.
    let ended = server.update(&slug, "core");
    assert_eq!(ended["exit_code"], 1, "{:?}", server.log_texts(&slug));
    assert!(server.log_texts(&slug).iter().any(|line| line.starts_with("error update failed: MAA-v9.9.9-") && line.contains("the SHA-256 does not match")), "{:?}", server.log_texts(&slug));
    assert!(!core.join("current").exists() && !core.join("v9.9.9").exists());
    assert_eq!(std::fs::read_dir(server.data.path().join("cache/download")).unwrap().count(), 0, "the download is removed");

    // All: MaaCore with its patched library, the changed tasks and MaaResource.
    published.lock().unwrap().bad_digest = false;
    let ended = server.update(&slug, "all");
    assert_eq!(ended["exit_code"], 0, "{:?}", server.log_texts(&slug));
    for line in ["info MaaCPFS's library v9.9.9-patch7 is in place (SHA-256 checked)", "info MaaCore v9.9.9-patch7 is installed", "info changed tasks: 6 of 6 files updated", "info MaaResource updated (2026-12-22 10:00:00.000)", "info update (all): done"] {
        assert!(server.has_line(&slug, line), "{line}: {:?}", server.log_texts(&slug));
    }
    assert_eq!(std::fs::read_to_string(core.join("current")).unwrap(), "v9.9.9");
    assert!(core.join("v9.9.9").join(maacpfs::server::install::patched_file()).is_file() && core.join("v9.9.9/resource/version.json").is_file());
    let changed = server.data.path().join("cache/changed/resource");
    assert!(changed.join("tasks/tasks.json").is_file() && changed.join("global/YoStarEN/resource/tasks/tasks.json").is_file());
    let versions = server.get(&format!("/{slug}/api/versions")).body;
    assert_eq!((versions["maa_core"].clone(), versions["resource"].clone(), versions["notes"].clone()), (json!("v9.9.9-patch7"), json!({"last_updated": "2026-12-22 10:00:00.000", "activity": "某活动"}), json!([])));

    // Again: nothing new, the changed tasks by ETag.
    assert_eq!(server.update(&slug, "all")["exit_code"], 0);
    for line in ["info MaaCore v9.9.9-patch7 is the newest", "info changed tasks: up to date", "info MaaResource is up to date (2026-12-22 10:00:00.000)"] {
        assert!(server.has_line(&slug, line), "{line}: {:?}", server.log_texts(&slug));
    }
    // The installed stand-in runs a list.
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
}

#[test]
fn a_newer_patch_replaces_the_library() {
    let published = Arc::new(std::sync::Mutex::new(Published { patch: Some(7), before: None, bad_digest: false, bad_patch: false }));
    let sources = fake_updates(published.clone());
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.update_sources = sources);
    let slug = server.add("张三");
    assert_eq!(server.update(&slug, "core")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let folder = server.data.path().join("core/v9.9.9");
    let library = folder.join(maacpfs::server::install::patched_file());
    let shown = || server.get(&format!("/{slug}/api/versions")).body["maa_core"].clone();
    let added = |number: u32| server.log_texts(&slug).iter().filter(|line| **line == format!("info MaaCPFS's library v9.9.9-patch{number} is in place (SHA-256 checked)")).count();
    assert_eq!((shown(), added(7)), (json!("v9.9.9-patch7"), 1));
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["capabilities"]["core_patch"], 7, "before a run has loaded it");

    // The same number again: nothing is downloaded.
    std::fs::write(&library, "kept").unwrap();
    assert_eq!(server.update(&slug, "core")["exit_code"], 0);
    assert_eq!((std::fs::read(&library).unwrap(), added(7)), (b"kept".to_vec(), 1));
    // A newer one.
    published.lock().unwrap().patch = Some(8);
    assert_eq!(server.update(&slug, "core")["exit_code"], 0);
    assert_eq!((shown(), added(8)), (json!("v9.9.9-patch8"), 1));
    assert_ne!(std::fs::read(&library).unwrap(), b"kept");
    // One that does not arrive whole: a warning, and the one that is there stays.
    std::fs::write(&library, "kept").unwrap();
    *published.lock().unwrap() = Published { patch: Some(9), before: None, bad_digest: false, bad_patch: true };
    assert_eq!(server.update(&slug, "core")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let warned = |start: &str| server.log_texts(&slug).iter().any(|line| line.starts_with(start) && line.contains("the SHA-256 does not match"));
    assert!(warned("warn the newer patch could not be installed; v9.9.9-patch8 stays in use: MaaCore-v9.9.9-patch9-maacpfs-"), "{:?}", server.log_texts(&slug));
    assert!(server.has_line(&slug, "info MaaCore v9.9.9-patch8 is the newest"));
    assert_eq!((std::fs::read(&library).unwrap(), shown()), (b"kept".to_vec(), json!("v9.9.9-patch8")));
    *published.lock().unwrap() = Published { patch: Some(8), before: None, bad_digest: false, bad_patch: false };
    // Installed by a program that did not keep the number: taken once more.
    std::fs::remove_file(folder.join("maacpfs-patch")).unwrap();
    assert_eq!(shown(), "v9.9.9-patch");
    assert_eq!(server.update(&slug, "core")["exit_code"], 0);
    assert_eq!((shown(), added(8)), (json!("v9.9.9-patch8"), 2));
    // A run tells the library's own number (the stand-in says 7), whatever was noted.
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    server.wait_for(&slug, "idle");
    let told = || server.get(&format!("/{slug}/api/state")).body["capabilities"]["core_patch"].clone();
    assert_eq!((shown(), told()), (json!("v9.9.9-patch7"), json!(7)));
    // The next one after a run counts at once, not only when a run has loaded it.
    assert_eq!(server.update(&slug, "core")["exit_code"], 0);
    assert_eq!((shown(), told()), (json!("v9.9.9-patch8"), json!(8)));
    // GitHub does not answer for our release: MaaCore is there and works, so that is only a warning.
    published.lock().unwrap().patch = None;
    assert_eq!(server.update(&slug, "core")["exit_code"], 0);
    assert_eq!(shown(), "v9.9.9-patch8", "ours stays when the release is gone");
}

#[test]
fn a_version_without_our_patch_waits() {
    let published = Arc::new(std::sync::Mutex::new(Published { patch: None, before: Some(2), bad_digest: false, bad_patch: false }));
    let sources = fake_updates(published.clone());
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.update_sources = sources);
    let slug = server.add("张三");
    server.install_fake();
    let core = server.data.path().join("core");
    std::fs::rename(core.join("v0"), core.join("v9.9.8")).unwrap();
    std::fs::write(core.join("current"), "v9.9.8").unwrap();
    std::fs::copy(common::fake_core(), core.join("v9.9.8").join(maacpfs::server::install::patched_file())).unwrap();
    std::fs::write(core.join("v9.9.8/maacpfs-patch"), "1").unwrap();
    let waiting = || (server.get(&format!("/{slug}/api/state")).body["core_waiting"].clone(), server.get(&format!("/{slug}/api/versions")).body["core_waiting"].clone());
    assert_eq!(waiting(), (Value::Null, Value::Null));

    // Its own newer patch does not arrive whole: a warning, and the page is told of the new version all the same.
    published.lock().unwrap().bad_patch = true;
    assert_eq!(server.update(&slug, "core")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    assert!(server.has_line(&slug, "warn MaaCore v9.9.9 is out, but MaaCPFS's patch is not ready for it; v9.9.8-patch1 stays in use"), "{:?}", server.log_texts(&slug));
    assert_eq!(waiting(), (json!("v9.9.9"), json!("v9.9.9")));
    published.lock().unwrap().bad_patch = false;

    // However old the version is: ours stays, with its own newer patch, and nothing of MAA's is downloaded.
    assert_eq!(server.update(&slug, "core")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    for line in ["info MaaCPFS's library v9.9.8-patch2 is in place (SHA-256 checked)", "warn MaaCore v9.9.9 is out, but MaaCPFS's patch is not ready for it; v9.9.8-patch2 stays in use"] {
        assert!(server.has_line(&slug, line), "{line}: {:?}", server.log_texts(&slug));
    }
    assert_eq!(std::fs::read_to_string(core.join("current")).unwrap(), "v9.9.8");
    assert!(!core.join("v9.9.9").exists());
    assert_eq!(waiting(), (json!("v9.9.9"), json!("v9.9.9")));
    // No resources installed yet: 更新 MaaCore brings them too, once.
    let first = "info the resources are not installed yet: installing them as well";
    assert!(server.has_line(&slug, first) && server.has_line(&slug, "info MaaResource updated (2026-12-22 10:00:00.000)"), "{:?}", server.log_texts(&slug));
    // The automatic update keeps to it as well.
    assert_eq!(server.update(&slug, "all")["exit_code"], 0);
    assert_eq!(waiting().0, "v9.9.9");

    // The user takes MAA's own.
    assert_eq!(server.update(&slug, "core-vanilla")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    assert!(server.has_line(&slug, "info MaaCore v9.9.9 is installed as MAA publishes it: 库存合成 and the crafting of 牛杂 are not available until MaaCPFS's patch is ready for it"), "{:?}", server.log_texts(&slug));
    assert_eq!((server.get(&format!("/{slug}/api/versions")).body["maa_core"].clone(), waiting()), (json!("v9.9.9"), (Value::Null, Value::Null)));
    assert!(core.join("v9.9.8").is_dir(), "the version before stays for going back");
    // Our patch is ready: it comes by itself.
    published.lock().unwrap().patch = Some(3);
    assert_eq!(server.update(&slug, "all")["exit_code"], 0);
    assert_eq!(server.get(&format!("/{slug}/api/versions")).body["maa_core"], "v9.9.9-patch3");
    assert_eq!(server.log_texts(&slug).iter().filter(|line| *line == first).count(), 1, "the resources were there the other times");
}

#[test]
fn the_automatic_update() {
    let published = Arc::new(std::sync::Mutex::new(Published { patch: Some(7), before: None, bad_digest: false, bad_patch: false }));
    let sources = fake_updates(published);
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.update_sources = sources);
    let slug = server.add("张三");
    let state = server.get(&format!("/{slug}/api/state")).body;
    assert_eq!((state["next_update"].clone(), state["maa_update_failed"].clone()), (Value::Null, json!(false)));
    let config = server.get(&format!("/{slug}/api/config")).body;
    server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"updates": {"auto": true, "interval_hours": 24}}, "rev": config["rev"]}));
    let next = server.get(&format!("/{slug}/api/state")).body["next_update"].clone();
    let due: jiff::Timestamp = next.as_str().expect("an anchor").parse().unwrap();
    assert!((due.duration_since(jiff::Timestamp::now()).as_hours() - 24).abs() <= 1, "{next}");

    // The anchor is kept to the second: one later, the moved anchor shows.
    std::thread::sleep(Duration::from_millis(1100));
    server.tick(&jiff::ZonedDateTime::now().checked_add(jiff::SignedDuration::from_hours(25)).unwrap());
    let ended = server.wait_for(&slug, "idle");
    assert_eq!((ended["kind"].clone(), ended["label"].clone(), ended["exit_code"].clone()), (json!("update"), json!("auto"), json!(0)), "{:?}", server.log_texts(&slug));
    assert!(server.has_line(&slug, "info automatic update: every 24 h, MaaCore and the resources"));
    let state = server.get(&format!("/{slug}/api/state")).body;
    assert_eq!((state["last_auto_update"]["ok"].clone(), state["maa_update_failed"].clone()), (json!(true), json!(false)));
    assert!(state["last_auto_update"]["log_seq"].is_u64(), "where its lines begin: {}", state["last_auto_update"]);
    assert_ne!(state["next_update"], next, "the anchor moved");
}

#[test]
fn the_programs_own_releases() {
    let published = Arc::new(std::sync::Mutex::new(Published { patch: Some(7), before: None, bad_digest: false, bad_patch: false }));
    let sources = fake_updates(published);
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.update_sources = sources);
    let slug = server.add("张三");
    let before = server.get(&format!("/{slug}/api/webui")).body;
    assert_eq!((before["version"].clone(), before["release"].clone(), before["newer"].clone()), (json!(env!("CARGO_PKG_VERSION")), Value::Null, Value::Null));
    let checked = server.send("POST", &format!("/{slug}/api/webui/check"), json!({})).body;
    assert_eq!(checked["release"], json!({"version": "99.0.0", "tag": "v99.0.0", "published_at": "2026-12-21T00:00:00Z", "notes": "什么变了", "url": "https://example.com/r"}), "not maacore-*, not a prerelease");
    assert_eq!((checked["newer"].clone(), checked["eligible"]["ok"].clone(), checked["error"].clone()), (json!("99.0.0"), json!(false), Value::Null));
    assert_eq!(server.get(&format!("/{slug}/api/state")).body["webui_latest"], "99.0.0");
    let refused = server.send("POST", &format!("/{slug}/api/webui/update"), json!({"version": "99.0.0"}));
    assert_eq!((refused.status, refused.body["code"].clone()), (409, json!("other")));
    assert_eq!(server.get(&format!("/{slug}/api/webui/log")).body, json!({"text": ""}));
}

#[test]
fn a_maa_webui_checkout_becomes_profiles() {
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path();
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    std::fs::create_dir_all(root.join("maa_webui")).unwrap();
    write("local.env", "# settings\nMAA_WEBUI_HOST=127.0.0.1\nMAA_WEBUI_PORT=6002\nMAA_WEBUI_NAME=张三\nMAA_WEBUI_CONTAINER=android-1\nMAA_WEBUI_TOUCH=1\nMAA_WEBUI_ACTIVITY_URL=http://127.0.0.1:9/a.json\n");
    write("gateway.env", "MAA_WEBUI_GATEWAY_HOST=0.0.0.0\nMAA_WEBUI_GATEWAY_PORT=6001\nMAA_WEBUI_GATEWAY_ALLOWED_HOSTS=example.lan:6001, 192.0.2.4:6001\n");
    let timers = json!({"timers": {"force": false, "items": [{"enabled": true, "time": "04:02"}]}});
    write("data/config.json", &timers.to_string());
    write("data/queue.json", &json!({"tasks": [{"id": "t1", "type": "Award", "name": "", "enabled": true, "params": {}}]}).to_string());
    write("data/state.json", &json!({"fired": ["2026-12-22T04:02"], "timers_enabled": true, "container_stop_at": "2026-12-22T05:00:00+08:00", "setup_hint": false}).to_string());
    write("data/depot.json", &json!({"items": {"30012": 7}}).to_string());
    write("data/maa/infrast/243.json", "{}");
    write("data/copilot/123.json", "{}");
    for day in ["2026-12-19", "2026-12-20", "2026-12-21", "2026-12-22"] {
        write(&format!("data/logs/{day}.log"), "a line\n");
    }
    write("instances/Lisi/local.env", "MAA_WEBUI_PORT=6003\nMAA_WEBUI_NAME=李四\n");
    write("instances/Lisi/data/config.json", "{}");
    write("instances/Broken/local.env", "MAA_WEBUI_PORT=6004\n");

    let data = tempfile::tempdir().unwrap();
    let report = maacpfs::server::migrate::migrate(root, data.path(), None).unwrap();
    assert!(report.iter().any(|line| *line == format!("left out: /broken has no config.json in {}", root.join("instances").join("Broken").join("data").display())), "{report:?}");
    assert!(report.iter().any(|line| line.starts_with("/main (张三): config.json, queue.json, depot.json, state.json (timers off), 1 plan files, 1 作业, 3 days of log")), "{report:?}");
    let profile = data.path().join("profiles/main");
    assert_eq!(std::fs::read_dir(profile.join("logs")).unwrap().count(), 3, "the last three days");
    assert!(profile.join("files/infrast/243.json").is_file() && profile.join("copilot/123.json").is_file());
    let server = doc_json(&data.path().join("server.json"));
    assert_eq!(server, json!({"host": "0.0.0.0", "port": 6001, "allowed_hosts": ["example.lan:6001", "192.0.2.4:6001"], "main": "main", "multi_user": true, "activity_url": "http://127.0.0.1:9/a.json", "containers": {"main": "android-1"}}));
    assert!(maacpfs::server::migrate::migrate(root, data.path(), None).is_err(), "a data folder in use is refused");
    assert!(root.join("data/state.json").is_file() && doc_json(&root.join("data/state.json"))["timers_enabled"] == true, "the checkout is not changed");

    // The server opens them: names, order, list, depot, timers off.
    let settings = ServerSettings::load(&data.path().join("server.json"));
    let app = App::open_with(data.path(), settings, None, env!("CARGO_BIN_EXE_maacpfs").into());
    let listed: Vec<(String, String)> = app.listed().iter().map(|profile| (profile.slug.clone(), profile.name.lock().unwrap().clone())).collect();
    assert_eq!(listed, [("main".to_owned(), "张三".to_owned()), ("lisi".to_owned(), "李四".to_owned())]);
    let main = &app.listed()[0];
    assert!(!main.state.lock().unwrap().timers_enabled());
    assert_eq!(main.state.lock().unwrap().get("fired"), &json!(["2026-12-22T04:02"]));
    assert_eq!(main.state.lock().unwrap().get("container_stop_at"), &Value::Null, "no such plan any more");
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        assert_eq!(main.store.lock().await.queue_doc()["tasks"][0]["type"], "Award");
        assert_eq!(main.store.lock().await.config()["timers"]["items"][0]["time"], "04:02");
    });
}

fn doc_json(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `maacpfs serve` ends on SIGTERM (as systemd stops it) also while a page keeps its event stream open.
#[cfg(unix)]
#[test]
fn the_server_stops_with_an_open_event_stream() {
    let data = tempfile::tempdir().unwrap();
    // Never GitHub: the server looks for its releases at its start.
    std::fs::write(data.path().join("server.json"), r#"{"multi_user": true, "update_sources": {"github_api": "http://127.0.0.1:9", "maa_api": "http://127.0.0.1:9"}}"#).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = std::process::Command::new(env!("CARGO_BIN_EXE_maacpfs")).args(["serve", "--data"]).arg(data.path()).args(["--port", &port.to_string()]).stderr(std::process::Stdio::null()).spawn().unwrap();
    let base = format!("http://127.0.0.1:{port}");
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let deadline = Instant::now() + Duration::from_secs(10);
    while agent.get(format!("{base}/api/instances")).call().is_err() {
        assert!(Instant::now() < deadline, "the server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut added = agent.post(format!("{base}/api/instances")).header("X-MAA-WebUI", "1").header("Content-Type", "application/json").send(r#"{"name": "张三"}"#).unwrap();
    assert_eq!(added.status(), 201);
    let slug = serde_json::from_str::<Value>(&added.body_mut().read_to_string().unwrap()).unwrap()["slug"].as_str().unwrap().to_owned();
    let mut stream = agent.get(format!("{base}/{slug}/api/log/stream")).call().unwrap();
    let mut reader = BufReader::new(stream.body_mut().as_reader());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    std::process::Command::new("kill").args(["-TERM", &server.id().to_string()]).status().unwrap();
    let ended = wait_exit(&mut server);
    assert!(ended.is_some_and(|status| status.success()), "still running with a stream open: {ended:?}");

    // `/local/api/quit` ends it as well.
    let mut server = std::process::Command::new(env!("CARGO_BIN_EXE_maacpfs")).args(["serve", "--data"]).arg(data.path()).args(["--port", &port.to_string()]).stderr(std::process::Stdio::null()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while agent.get(format!("{base}/api/instances")).call().is_err() {
        assert!(Instant::now() < deadline, "the server did not start again");
        std::thread::sleep(Duration::from_millis(50));
    }
    let token = std::fs::read_to_string(data.path().join("local-token")).unwrap();
    // `/local/api/restart`: it ends and starts again, in the same process (systemd sees no stop).
    let restart = agent.post(format!("{base}/local/api/restart")).header("Authorization", format!("Bearer {}", token.trim())).header("X-MAA-WebUI", "1").send_empty().unwrap();
    assert_eq!(restart.status(), 200);
    std::thread::sleep(Duration::from_millis(300));
    let deadline = Instant::now() + Duration::from_secs(10);
    while agent.get(format!("{base}/api/instances")).call().is_err() {
        assert!(Instant::now() < deadline, "the server did not come back");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(server.try_wait().unwrap().is_none(), "the same process serves again");
    let quit = agent.post(format!("{base}/local/api/quit")).header("Authorization", format!("Bearer {}", token.trim())).header("X-MAA-WebUI", "1").send_empty().unwrap();
    assert_eq!(quit.status(), 200);
    let ended = wait_exit(&mut server);
    assert!(ended.is_some_and(|status| status.success()), "{ended:?}");
}

#[cfg(unix)]
fn wait_exit(server: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = server.try_wait().unwrap() {
            return Some(status);
        }
        if Instant::now() > deadline {
            let _ = server.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One HTTP request as another device sends it: another Host (one the server accepts), the cookies given.
fn from_another_device(port: u16, method: &str, path: &str, cookie: Option<&str>, body: Option<&str>) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: maa.example:{port}\r\nConnection: close\r\n");
    if let Some(cookie) = cookie {
        request.push_str(&format!("Cookie: {cookie}\r\n"));
    }
    if let Some(body) = body {
        request.push_str(&format!("X-MAA-WebUI: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    request.push_str(body.unwrap_or_default());
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, rest) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head.split(' ').nth(1).and_then(|code| code.parse().ok()).unwrap_or(0);
    (status, head.to_owned(), rest.to_owned())
}

#[test]
fn the_password_and_the_local_settings() {
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        let port = settings.port;
        settings.allowed_hosts.push(format!("maa.example:{port}"));
    });
    let port: u16 = server.base.rsplit(':').next().unwrap().parse().unwrap();
    let slug = server.add("张三");
    let token = server.app.local_token.clone();
    let local = |method: &str, path: &str, body: Option<Value>| {
        let mut request = ureq::http::Request::builder().method(method).uri(format!("{}{path}", server.base)).header("Authorization", format!("Bearer {token}")).header("X-MAA-WebUI", "1");
        if body.is_some() {
            request = request.header("Content-Type", "application/json");
        }
        let response = match body {
            Some(body) => server.agent.run(request.body(body.to_string()).unwrap()),
            // A POST without a body as a browser sends it, with the length 0: ureq would send one of unknown length.
            None if method == "POST" => server.agent.run(request.body(Vec::<u8>::new()).unwrap()),
            None => server.agent.run(request.body(()).unwrap()),
        };
        Server::answer(response.unwrap())
    };

    // GET and POST only, here too.
    assert_eq!(local("PUT", "/local/api/settings", Some(json!({"lang": "en"}))).status, 405);
    assert_eq!(local("DELETE", &format!("/local/api/profiles/{slug}"), None).status, 404, "the address of before 0.1.15 is gone");
    assert_eq!(local("DELETE", &format!("/local/api/profiles/{slug}/remove"), None).status, 405);
    assert!(server.get("/api/instances").body.as_array().unwrap().iter().any(|profile| profile["slug"] == slug.as_str()), "nothing was removed");
    // The local settings: this machine with the token only.
    assert_eq!(server.get("/local/api/settings").body["code"], "token");
    let settings = local("GET", "/local/api/settings", None).body;
    assert_eq!((settings["password"].clone(), settings["remote"].clone()), (json!(false), json!(false)));
    assert!(settings["addresses"].is_array());
    assert_eq!(from_another_device(port, "GET", "/local/api/settings", None, None).0, 403);
    assert_eq!(local("POST", "/local/api/settings", Some(json!({"port": 80}))).body["field"], "port");
    assert_eq!(local("POST", "/local/api/settings", Some(json!({"touch": true}))).body["field"], "touch", "no such setting any more");
    let ui = local("POST", "/local/api/settings", Some(json!({"lang": "en", "theme": "dark"}))).body;
    assert_eq!((ui["restart"].clone(), ui["settings"]["lang"].clone(), ui["settings"]["theme"].clone()), (json!(false), json!("en"), json!("dark")), "applies at once");
    assert_eq!(local("POST", "/local/api/settings", Some(json!({"theme": "pink"}))).body["field"], "theme");
    assert_eq!(local("POST", "/local/api/settings", Some(json!({"lang": null}))).body["settings"]["lang"], Value::Null, "the browser's again");
    // The users' order: at once, a user it does not name last, and each only once.
    let slugs = |server: &Server| -> Vec<String> { server.get("/api/instances").body.as_array().unwrap().iter().map(|item| item["slug"].as_str().unwrap().to_owned()).collect() };
    assert_eq!((server.add("甲"), server.add("乙")), ("jia".to_owned(), "yi".to_owned()));
    assert_eq!(slugs(&server), [slug.as_str(), "jia", "yi"], "as they were added");
    let moved = local("POST", "/local/api/settings", Some(json!({"order": ["yi", slug]}))).body;
    assert_eq!((moved["restart"].clone(), moved["settings"]["order"].clone()), (json!(false), json!(["yi", slug])));
    assert_eq!(slugs(&server), ["yi", slug.as_str(), "jia"]);
    let again = App::open(server.data.path(), ServerSettings::load(&server.data.path().join("server.json")), None);
    assert_eq!(again.listed().iter().map(|profile| profile.slug.clone()).collect::<Vec<_>>(), ["yi", slug.as_str(), "jia"], "after a restart too");
    for bad in [json!(["yi", "yi"]), json!(["nobody"]), json!("yi"), json!([1])] {
        assert_eq!(local("POST", "/local/api/settings", Some(json!({"order": bad}))).body["field"], "order");
    }
    assert_eq!(local("POST", "/local/api/profiles/yi/remove", None).status, 200);
    assert_eq!(slugs(&server), [slug.as_str(), "jia"], "one that is gone leaves the others' order");
    assert_eq!(local("POST", "/local/api/profiles/jia/remove", None).status, 200);
    local("POST", "/local/api/settings", Some(json!({"order": null})));
    let changed = local("POST", "/local/api/settings", Some(json!({"allowed_hosts": ["maa.example:1"]}))).body;
    assert_eq!((changed["restart"].clone(), changed["settings"]["allowed_hosts"].clone()), (json!(true), json!(["maa.example:1"])));

    // Without a password the page is open, as maa-webui's.
    assert_eq!(from_another_device(port, "GET", &format!("/{slug}/api/state"), None, None).0, 200);
    assert_eq!(local("POST", "/local/api/password", Some(json!({"password": "secret"}))).body, json!({"password": true}));
    assert!(server.data.path().join("server.json").is_file());

    // With one, another device logs in once; this machine never needs to.
    let (status, head, _) = from_another_device(port, "GET", &format!("/{slug}/farm"), None, None);
    assert_eq!(status, 302);
    assert!(head.contains(&format!("location: /login?next=%2F{slug}%2Ffarm")), "{head}");
    let (status, _, body) = from_another_device(port, "GET", &format!("/{slug}/api/state"), None, None);
    assert_eq!((status, serde_json::from_str::<Value>(&body).unwrap()["code"].clone()), (401, json!("login")));
    assert_eq!(server.get(&format!("/{slug}/api/state")).status, 200, "this machine");
    for path in [format!("/{slug}/api/state"), "/local/api/settings".to_owned()] {
        let passed_on = server.agent.get(format!("{}{path}", server.base)).header("X-Forwarded-For", "203.0.113.5").call().unwrap().status().as_u16();
        assert!([401, 403].contains(&passed_on), "a proxy on this machine is asked like any other device: {path} {passed_on}");
    }
    let session: Value = serde_json::from_str(&from_another_device(port, "GET", "/api/session", None, None).2).unwrap();
    assert_eq!(session, json!({"password": true, "logged_in": false, "local": false}));
    let (status, _, body) = from_another_device(port, "POST", "/api/login", None, Some(r#"{"password": "wrong"}"#));
    assert_eq!((status, serde_json::from_str::<Value>(&body).unwrap()["code"].clone()), (401, json!("wrong_password")));
    let (status, head, _) = from_another_device(port, "POST", "/api/login", None, Some(r#"{"password": "secret"}"#));
    assert_eq!(status, 200);
    let cookie_line = head.lines().find(|line| line.to_lowercase().starts_with("set-cookie:")).unwrap().to_owned();
    assert!(cookie_line.contains("HttpOnly") && cookie_line.contains("SameSite=Strict"), "{cookie_line}");
    let cookie = cookie_line.split_once(':').unwrap().1.trim().split(';').next().unwrap().to_owned();
    assert_eq!(from_another_device(port, "GET", &format!("/{slug}/api/state"), Some(&cookie), None).0, 200);
    // Five wrong ones (a login that succeeds forgets the ones before), then even the right one waits.
    for _ in 0..5 {
        from_another_device(port, "POST", "/api/login", None, Some(r#"{"password": "wrong"}"#));
    }
    let (status, _, body) = from_another_device(port, "POST", "/api/login", None, Some(r#"{"password": "secret"}"#));
    let held: Value = serde_json::from_str(&body).unwrap();
    assert_eq!((status, held["code"].clone()), (429, json!("too_many")));
    assert!(held["retry_in"].as_u64().is_some_and(|seconds| seconds > 60));

    // Removing the password ends every session and opens the page again.
    local("POST", "/local/api/password", Some(json!({"password": null})));
    assert_eq!(from_another_device(port, "GET", &format!("/{slug}/api/state"), None, None).0, 200);

    // The page of the local settings: this machine only.
    assert_eq!(from_another_device(port, "GET", "/local/", None, None).0, 403);
    assert_ne!(server.get("/local/").status, 403);
    assert_eq!(server.get("/login?next=%2F").status, 302, "no password: straight to next");

    // Profiles: a new name, then moved aside (never deleted).
    assert_eq!(local("POST", &format!("/local/api/profiles/{slug}/rename"), Some(json!({"name": "李四"}))).body["name"], "李四");
    assert_eq!(server.get("/api/instances").body[0]["name"], "李四");
    let removed = local("POST", &format!("/local/api/profiles/{slug}/remove"), None).body;
    assert!(std::path::Path::new(removed["kept_in"].as_str().unwrap()).join("profile.json").is_file(), "{removed}");
    assert_eq!(server.get("/api/instances").body, json!([]));
}

/// A list of which nothing is left for MaaCore starts no run: also when the last of it is a 库存合成 whose items the
/// installed resource does not name. 完成后 would otherwise close the game, or stop the device, after a run of nothing.
#[test]
fn a_list_with_nothing_left_starts_no_run() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    // Our library, and a resource without an item table.
    std::fs::copy(common::fake_core(), server.data.path().join("core/v0").join(maacpfs::server::install::patched_file())).unwrap();
    server.set_list(&slug, json!([{"type": "StockCraft", "params": {"skill3": true}}]));
    for post_action in ["none", "exit_game"] {
        assert_eq!(server.set_config(&slug, json!({"post_action": post_action})).status, 200);
        let refused = server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
        assert_eq!(refused.status, 400, "{post_action}: {}", refused.body);
        assert_eq!(refused.body["error"], "nothing left to run: 库存合成 (库存合成): the resource names none of the ticked items; left out of this run", "{post_action}");
        assert_eq!(server.get(&format!("/{slug}/api/state")).body["run"]["state"], "idle");
    }
    assert!(!server.data.path().join(format!("profiles/{slug}/state/calls.log")).exists(), "MaaCore was never started");
    // With another task beside it the list runs, and says what it left out.
    server.set_list(&slug, json!([{"type": "StockCraft", "params": {"skill3": true}}, {"type": "Award"}]));
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0);
    let texts = server.log_texts(&slug);
    assert!(texts.contains(&"warn 库存合成 (库存合成): the resource names none of the ticked items; left out of this run".to_owned()), "{texts:?}");
}

/// A `server.json` that cannot be read is never written over: it is set aside first, and the change is made to a new
/// file. What it held (the port, the password, the users' order) can be taken from the copy.
#[test]
fn local_settings_that_cannot_be_read_are_set_aside() {
    let server = start();
    let path = server.data.path().join("server.json");
    let aside = || -> Vec<String> { std::fs::read_dir(server.data.path()).unwrap().flatten().map(|entry| entry.path()).filter(|file| file.file_name().unwrap().to_string_lossy().starts_with("server.json.invalid-")).map(|file| std::fs::read_to_string(file).unwrap()).collect() };
    for (broken, path_of, body) in [("{\"port\": 6001, \"order\": [", "/local/api/settings", json!({"lang": "en"})), ("[\"no settings\"]", "/local/api/password", json!({"password": null}))] {
        std::fs::write(&path, broken).unwrap();
        let answer = server.local_post(path_of, Some(body));
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert!(aside().contains(&broken.to_owned()), "{broken}: kept aside as it was");
        assert!(maacpfs::server::doc::read_json(&path).unwrap().is_object(), "and a new file in its place");
    }
    assert_eq!(maacpfs::server::doc::read_json(&path).unwrap(), json!({}), "a removed password leaves nothing");
}

/// The log's stream of a browser that was let in by its login ends when that login does: at 退出登录, and when the
/// password is changed or removed (which ends every login). The computer itself needs no login, and its streams go on.
#[test]
fn a_log_stream_ends_with_its_login() {
    use std::io::{Read, Write};
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        let port = settings.port;
        settings.allowed_hosts.push(format!("maa.example:{port}"));
    });
    let port: u16 = server.base.rsplit(':').next().unwrap().parse().unwrap();
    let slug = server.add("张三");
    assert_eq!(server.local_post("/local/api/password", Some(json!({"password": "secret"}))).status, 200);
    let login = || {
        let (status, head, _) = from_another_device(port, "POST", "/api/login", None, Some(r#"{"password": "secret"}"#));
        assert_eq!(status, 200);
        head.lines().find(|line| line.to_lowercase().starts_with("set-cookie:")).unwrap().split_once(':').unwrap().1.trim().split(';').next().unwrap().to_owned()
    };
    // The stream as another device opens it, read until its first lines have come.
    let open = |host: &str, cookie: Option<&str>| {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let cookie = cookie.map(|cookie| format!("Cookie: {cookie}\r\n")).unwrap_or_default();
        stream.write_all(format!("GET /{slug}/api/log/stream HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n{cookie}\r\n").as_bytes()).unwrap();
        let mut seen = String::new();
        let mut buffer = [0u8; 4096];
        while !seen.contains("event: hello") {
            let count = stream.read(&mut buffer).unwrap();
            assert!(count > 0, "{seen}");
            seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
        }
        assert!(seen.starts_with("HTTP/1.1 200"), "{seen}");
        stream
    };
    // Whether the server has ended the stream: its end comes, where an open one only runs into the read's time limit.
    let ended = |stream: &mut std::net::TcpStream| {
        let mut buffer = [0u8; 4096];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    };

    let (first, second) = (login(), login());
    let (mut one, mut two, mut own) = (open("maa.example", Some(&first)), open("maa.example", Some(&second)), open("127.0.0.1", None));
    assert_eq!(from_another_device(port, "POST", "/api/logout", Some(&first), Some("{}")).0, 200);
    assert!(ended(&mut one), "退出登录 ends that browser's stream");
    assert!(!ended(&mut two), "another browser's login goes on");
    assert_eq!(server.local_post("/local/api/password", Some(json!({"password": "another"}))).status, 200);
    assert!(ended(&mut two), "a new password ends every login");
    assert!(!ended(&mut own), "the computer itself needs none");
}

/// A user who is removed takes along what server.json holds under their address name: the place in the order, the
/// place of the user listed first, and the default container. A user added later who gets the same address name starts
/// with none of it, also before the server is started again.
#[test]
fn a_removed_user_leaves_nothing_to_the_next_of_that_name() {
    // As a server that was started with 甲 listed first and with default containers.
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        settings.main = Some("jia".into());
        settings.containers.insert("jia".into(), "android-1".into());
        settings.containers.insert("yi".into(), "android-2".into());
    });
    let local = |path: &str, body: Option<Value>| server.local_post(path, body);
    let stored = || maacpfs::server::doc::read_json(&server.data.path().join("server.json")).unwrap();
    let instance = |slug: &str| server.get("/api/instances").body.as_array().unwrap().iter().find(|item| item["slug"] == slug).cloned().unwrap();
    let has_device = |slug: &str| server.get(&format!("/{slug}/api/state")).body["capabilities"]["device_power"].clone();
    assert_eq!((server.add("甲"), server.add("乙")), ("jia".to_owned(), "yi".to_owned()));
    let saved = local("/local/api/settings", Some(json!({"order": ["yi", "jia"], "main": "jia", "containers": {"jia": "android-1", "yi": "android-2"}})));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(instance("jia")["main"], true);
    if cfg!(target_os = "linux") {
        assert_eq!(has_device("jia"), true, "the default container");
    }

    assert_eq!(local("/local/api/profiles/jia/remove", None).status, 200);
    let left = stored();
    assert_eq!((left["order"].clone(), left.get("main").cloned().unwrap_or(Value::Null), left["containers"].clone()), (json!(["yi"]), Value::Null, json!({"yi": "android-2"})), "{left}");

    assert_eq!(server.add("甲"), "jia", "the same address name again");
    assert_eq!(instance("jia")["main"], false);
    assert_eq!(has_device("jia"), false, "no container of the user before");
    assert_eq!(has_device("yi"), cfg!(target_os = "linux"), "the others keep theirs");
    assert_eq!(server.get("/api/instances").body.as_array().unwrap().iter().map(|item| item["slug"].clone()).collect::<Vec<_>>(), [json!("yi"), json!("jia")], "new: last in the order");
    // And after a restart.
    let again = ServerSettings::load(&server.data.path().join("server.json"));
    assert_eq!((again.main, again.containers.get("jia").cloned(), again.order), (None, None, vec!["yi".to_owned()]));
}

/// The program's own update of a `tar.gz` install: the new program from the release, the old one kept, and the new one
/// started in its place with the same arguments.
#[cfg(unix)]
#[test]
fn the_program_updates_itself() {
    use axum::routing::get;
    use std::{io::Write, os::unix::fs::PermissionsExt};
    let folder = tempfile::tempdir().unwrap();
    let (bin, data) = (folder.path().join("bin"), folder.path().join("data"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_maacpfs"), bin.join("maacpfs")).unwrap();
    std::fs::write(bin.join(".maacpfs-install"), "tarball\n").unwrap();
    // The release's "program": answers --version and leaves a mark with its arguments when started.
    let mark = folder.path().join("started");
    let script = format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'maacpfs 99.0.0'; exit 0; fi\necho \"$@\" > '{}'\n", mark.display());
    let folder_name = format!("maacpfs-99.0.0-linux-{}", std::env::consts::ARCH);
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, format!("{folder_name}/maacpfs"), script.as_bytes()).unwrap();
    let package = tar.into_inner().unwrap().finish().unwrap();
    let digest = maacpfs::server::update::sha256_hex(&package);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let release = json!({"tag_name": "v99.0.0", "draft": false, "prerelease": false, "body": "", "html_url": "x", "published_at": "2026-12-22T00:00:00Z",
        "assets": [{"name": format!("{folder_name}.tar.gz"), "size": package.len(), "digest": format!("sha256:{digest}"), "browser_download_url": format!("{base}/package")}]});
    let (listed, tagged) = (release.clone(), release);
    let router = axum::Router::new().route("/github/repos/own/repo/releases", get(move || async move { axum::Json(json!([listed])) })).route("/github/repos/own/repo/releases/tags/v99.0.0", get(move || async move { axum::Json(tagged) })).route("/package", get(move || async move { package }));
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router).await.unwrap();
        });
    });
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::create_dir_all(&data).unwrap();
    let settings = json!({"port": port, "multi_user": true, "update_sources": {"github_api": format!("{base}/github"), "own_repo": "own/repo", "maa_api": "http://127.0.0.1:9"}, "activity_url": "http://127.0.0.1:9/a.json"});
    std::fs::File::create(data.join("server.json")).unwrap().write_all(settings.to_string().as_bytes()).unwrap();
    // The stand-in MaaCore, for a run that is in progress when the update comes.
    std::fs::create_dir_all(data.join("core/v0/resource")).unwrap();
    std::fs::copy(common::fake_core(), data.join("core/v0").join(maacpfs_core::LIBRARY_FILE)).unwrap();
    std::fs::write(data.join("core/current"), "v0").unwrap();
    let mut server = std::process::Command::new(bin.join("maacpfs")).args(["serve", "--data"]).arg(&data).stderr(std::process::Stdio::null()).spawn().unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let local = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while agent.get(format!("{local}/api/instances")).call().is_err() {
        assert!(Instant::now() < deadline, "the server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let post = |path: &str, body: Value| {
        let mut response = agent.post(format!("{local}{path}")).header("X-MAA-WebUI", "1").header("Content-Type", "application/json").send(body.to_string()).unwrap();
        (response.status().as_u16(), serde_json::from_str::<Value>(&response.body_mut().read_to_string().unwrap()).unwrap_or(Value::Null))
    };
    let (_, added) = post("/api/instances", json!({"name": "张三"}));
    let slug = added["slug"].as_str().unwrap().to_owned();
    let (_, checked) = post(&format!("/{slug}/api/webui/check"), json!({}));
    assert_eq!((checked["newer"].clone(), checked["eligible"]["ok"].clone()), (json!("99.0.0"), json!(true)), "{checked}");
    assert_eq!(post(&format!("/{slug}/api/webui/update"), json!({"version": "98.0.0"})).0, 409, "only the newer one shown");
    // A timer that is due soon does not hold it up; a run in progress is asked about, and stopped when the answer is yes.
    let get = |path: &str| serde_json::from_str::<Value>(&agent.get(format!("{local}{path}")).call().unwrap().body_mut().read_to_string().unwrap()).unwrap();
    let save = |path: &str, body: Value| agent.post(format!("{local}{path}")).header("X-MAA-WebUI", "1").header("Content-Type", "application/json").send(body.to_string()).unwrap().status().as_u16();
    let config = get(&format!("/{slug}/api/config"));
    let mut timers = config["config"]["timers"].clone();
    let soon = jiff::ZonedDateTime::now().checked_add(jiff::SignedDuration::from_mins(3)).unwrap().strftime("%H:%M").to_string();
    timers["items"][0] = json!({"enabled": true, "time": soon});
    assert_eq!(save(&format!("/{slug}/api/config"), json!({"rev": config["rev"], "config": {"timers": timers}})), 200);
    let queue = get(&format!("/{slug}/api/queue"));
    assert_eq!(save(&format!("/{slug}/api/queue"), json!({"rev": queue["rev"], "tasks": [{"type": "Custom", "params": {"task_names": ["Wait"], "sleep_ms": 30000}}]})), 200);
    let id = get(&format!("/{slug}/api/queue"))["tasks"][0]["id"].clone();
    assert_eq!(post(&format!("/{slug}/api/run"), json!({"kind": "task", "id": id})).0, 200);
    let deadline = Instant::now() + Duration::from_secs(20);
    while get(&format!("/{slug}/api/state"))["run"]["state"] != "running" {
        assert!(Instant::now() < deadline, "the run did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (status, asked) = post(&format!("/{slug}/api/webui/update"), json!({"version": "99.0.0"}));
    assert_eq!((status, asked["code"].clone(), asked["names"].clone()), (409, json!("runs_active"), json!(["张三"])), "{asked}");
    let (status, started) = post(&format!("/{slug}/api/webui/update"), json!({"version": "99.0.0", "stop_runs": true}));
    assert_eq!(status, 202, "{started}");
    // A second click in the same moment, from this page or another: one update at a time, also before the first has
    // written down that it is at work.
    let (status, second) = post(&format!("/{slug}/api/webui/update"), json!({"version": "99.0.0", "stop_runs": true}));
    assert_eq!((status, second["error"].clone()), (409, json!("an update of MaaCPFS is under way")), "{second}");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !mark.is_file() {
        assert!(Instant::now() < deadline, "the new program was not started: {}", std::fs::read_to_string(data.join("cache/webui_update.log")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(100));
    }
    let status = server.wait().unwrap();
    assert!(status.success(), "{status:?}");
    assert_eq!(std::fs::read_to_string(&mark).unwrap().trim(), format!("serve --data {}", data.display()), "the same arguments");
    assert_eq!(std::fs::read_to_string(bin.join("maacpfs")).unwrap(), script, "the new program in place");
    assert!(std::fs::metadata(bin.join("maacpfs.old")).unwrap().len() > 1_000_000, "the old one kept");
    assert!(std::fs::metadata(bin.join("maacpfs")).unwrap().permissions().mode() & 0o111 != 0);
    let progress: Value = serde_json::from_str(&std::fs::read_to_string(data.join("cache/webui_update.json")).unwrap()).unwrap();
    assert_eq!((progress["status"].clone(), progress["step"].clone(), progress["to"].clone()), (json!("running"), json!("restart"), json!("99.0.0")), "the new program marks it done when it serves");
    let log: String = std::fs::read_dir(data.join(format!("profiles/{slug}/logs"))).unwrap().map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap()).collect();
    assert!(log.contains("MaaCPFS restarts for its update") && log.contains("the run was stopped"), "{log}");
}

/// Listening on every address, this machine's LAN addresses are names of it.
#[test]
fn every_address_accepts_the_lan_names() {
    let Some(address) = maacpfs::server::local::lan_addresses().into_iter().find(|address| !address.contains(':')) else {
        eprintln!("no LAN address on this machine: nothing to check");
        return;
    };
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| settings.host = "0.0.0.0".into());
    let port: u16 = server.base.rsplit(':').next().unwrap().parse().unwrap();
    let with_host = |host: &str| {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET /api/instances HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer.split(' ').nth(1).and_then(|code| code.parse::<u16>().ok()).unwrap_or(0)
    };
    assert_eq!(with_host(&format!("{address}:{port}")), 200);
    assert_eq!(with_host(&format!("attacker.example:{port}")), 421);
}

/// Without 多用户模式 (the default): one user, made when there is none; `/` opens its 一键长草; no adding.
#[test]
fn without_multi_user_mode() {
    let server = start();
    std::fs::write(server.data.path().join("server.json"), "{}").unwrap();
    let root = server.get("/");
    assert_eq!((root.status, root.header("location")), (302, Some("/default/farm")));
    assert_eq!(server.get("/api/instances").body.as_array().unwrap().len(), 1);
    assert_eq!(server.get("/api/instances").body[0]["name"], "默认");
    assert_eq!(server.get("/?list&lang=en").header("location"), Some("/default/farm?list&lang=en"), "no selector");
    assert_eq!(server.send("POST", "/api/instances", json!({"name": "李四"})).body["code"], "single_user");
    let page = server.get("/default/farm").body;
    assert!(page.as_str().unwrap().contains(r#"data-multi="false""#), "{page}");
    // Switched on: the selector, and users are added.
    std::fs::write(server.data.path().join("server.json"), r#"{"multi_user": true}"#).unwrap();
    assert_eq!(server.get("/?list").status, 200);
    assert_eq!(server.send("POST", "/api/instances", json!({"name": "李四"})).status, 201);
    assert_eq!(server.get("/").status, 200, "two users: the selector");
}

/// The Windows packages' own update, by its two kinds, against a stand-in GitHub: the portable zip's program replaced
/// in place, the installer kept for the app to start once it has ended.
#[cfg(unix)]
#[test]
fn the_windows_packages_update_themselves() {
    use axum::routing::get;
    use maacpfs::server::selfupdate::{self, Kind};
    use std::io::Write;
    let folder = tempfile::tempdir().unwrap();
    let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x64" };
    let name = format!("MaaCPFS-99.0.0-windows-{arch}");
    // The zip's "program" answers --version as the real one does.
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.add_directory(format!("{name}/data/"), options).unwrap();
    zip.start_file(format!("{name}/MaaCPFS.exe"), options).unwrap();
    zip.write_all(b"#!/bin/sh\necho 'maacpfs 99.0.0'\n").unwrap();
    let zipped = zip.finish().unwrap().into_inner();
    let setup = b"MZ the installer".to_vec();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let asset = |file: String, bytes: &[u8], path: &str| json!({"name": file, "size": bytes.len(), "digest": format!("sha256:{}", maacpfs::server::update::sha256_hex(bytes)), "browser_download_url": format!("{base}{path}")});
    let release = json!({"tag_name": "v99.0.0", "assets": [asset(format!("{name}.zip"), &zipped, "/zip"), asset(format!("{name}-setup.exe"), &setup, "/setup")]});
    let router = axum::Router::new().route("/github/repos/own/repo/releases/tags/v99.0.0", get(move || async move { axum::Json(release) })).route("/zip", get(move || async move { zipped })).route("/setup", get(move || async move { setup }));
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router).await.unwrap();
        });
    });
    let sources = maacpfs::server::update::Sources { github_api: format!("{base}/github"), own_repo: "own/repo".into(), ..Default::default() };

    // Portable: MaaCPFS.exe replaced, the old one kept as MaaCPFS.old.exe.
    let (program, data) = (folder.path().join("MaaCPFS/MaaCPFS.exe"), folder.path().join("MaaCPFS/data"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(&program, "the old program").unwrap();
    selfupdate::install(&data, &sources, "99.0.0", &Kind::Portable(program.clone())).unwrap();
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "#!/bin/sh\necho 'maacpfs 99.0.0'\n");
    assert_eq!(std::fs::read_to_string(folder.path().join("MaaCPFS/MaaCPFS.old.exe")).unwrap(), "the old program");
    assert_eq!(selfupdate::installer_waiting(&data), None, "no installer for the zip");

    // Installed: the installer waits in the downloads; the program stays until it runs.
    let (program, data) = (folder.path().join("Programs/MaaCPFS.exe"), folder.path().join("Programs/data"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(&program, "the installed program").unwrap();
    selfupdate::install(&data, &sources, "99.0.0", &Kind::Installer(program.clone())).unwrap();
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "the installed program");
    let waiting = selfupdate::installer_waiting(&data).expect("the installer waits");
    assert_eq!(waiting, data.join(format!("cache/download/{name}-setup.exe")));
    assert_eq!(std::fs::read(&waiting).unwrap(), b"MZ the installer");
    let progress = selfupdate::progress(&data);
    assert_eq!((progress["status"].clone(), progress["step"].clone()), (json!("running"), json!("restart")), "{progress}");

    // Another version starts instead: the installer stays, for a look at what went wrong. The new one removes it.
    selfupdate::after_start(&data);
    assert_eq!(selfupdate::progress(&data)["status"], "failed");
    assert!(waiting.is_file());
    selfupdate::install(&data, &sources, "99.0.0", &Kind::Installer(program)).unwrap();
    let file = data.join("cache/webui_update.json");
    let restarting = std::fs::read_to_string(&file).unwrap().replace("\"to\": \"99.0.0\"", &format!("\"to\": \"{}\"", env!("CARGO_PKG_VERSION")));
    std::fs::write(&file, restarting).unwrap();
    selfupdate::after_start(&data);
    assert_eq!(selfupdate::progress(&data)["status"], "done");
    assert!(!waiting.exists(), "no installer is left behind");
}

/// The Mac app's own update against a stand-in GitHub: the whole `MaaCPFS.app` replaced, the old one kept beside it; a
/// package with anything else in it, or whose program does not start as the new version, changes nothing.
#[cfg(unix)]
#[test]
fn the_mac_app_updates_itself() {
    use axum::routing::get;
    use maacpfs::server::selfupdate::{self, Kind};
    let folder = tempfile::tempdir().unwrap();
    let package = |files: &[(&str, &str, u32)]| {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, text, mode) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(*mode);
            header.set_cksum();
            tar.append_data(&mut header, path, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    };
    let program = "#!/bin/sh\necho 'maacpfs 99.0.0'\n";
    let good = package(&[("MaaCPFS.app/Contents/Info.plist", "new", 0o644), ("MaaCPFS.app/Contents/MacOS/MaaCPFS", program, 0o755)]);
    let beside = package(&[("MaaCPFS.app/Contents/MacOS/MaaCPFS", program, 0o755), ("Other.app/Contents/Info.plist", "x", 0o644)]);
    let other = package(&[("MaaCPFS.app/Contents/MacOS/MaaCPFS", "#!/bin/sh\necho 'maacpfs 98.0.0'\n", 0o755)]);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let mut router = axum::Router::new();
    for (version, bytes) in [("99.0.0", good), ("99.0.1", beside), ("99.0.2", other)] {
        let release = json!({"tag_name": format!("v{version}"), "assets": [{"name": format!("MaaCPFS-{version}-macos-universal.app.tar.gz"), "size": bytes.len(), "digest": format!("sha256:{}", maacpfs::server::update::sha256_hex(&bytes)), "browser_download_url": format!("{base}/{version}")}]});
        router = router.route(&format!("/github/repos/own/repo/releases/tags/v{version}"), get(move || async move { axum::Json(release) })).route(&format!("/{version}"), get(move || async move { bytes }));
    }
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router).await.unwrap();
        });
    });
    let sources = maacpfs::server::update::Sources { github_api: format!("{base}/github"), own_repo: "own/repo".into(), ..Default::default() };
    let (app, data) = (folder.path().join("Applications/MaaCPFS.app"), folder.path().join("data"));
    std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    std::fs::write(app.join("Contents/Info.plist"), "old").unwrap();
    let listed = || {
        let mut names: Vec<_> = std::fs::read_dir(folder.path().join("Applications")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    for (version, why) in [("99.0.1", "beside the app"), ("99.0.2", "not maacpfs 99.0.2")] {
        let refused = selfupdate::install(&data, &sources, version, &Kind::App(app.clone())).unwrap_err();
        assert!(refused.contains(why), "{refused}");
        assert_eq!((listed(), std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap()), (vec!["MaaCPFS.app".to_owned()], "old".to_owned()), "{version}");
    }
    // Twice: the old one of the first update makes room for that of the second.
    for old in ["old", "new"] {
        selfupdate::install(&data, &sources, "99.0.0", &Kind::App(app.clone())).unwrap();
        assert_eq!(listed(), ["MaaCPFS.app", "MaaCPFS.app.old"]);
        assert_eq!(std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(folder.path().join("Applications/MaaCPFS.app.old/Contents/Info.plist")).unwrap(), old);
    }
    assert_eq!(selfupdate::progress(&data)["step"], "restart");
}

/// SPEC 4.3: programs, their arguments and folders are set on the computer itself, never from another device.
#[test]
fn programs_are_set_on_this_machine_only() {
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        let port = settings.port;
        settings.allowed_hosts.push(format!("maa.example:{port}"));
    });
    let port: u16 = server.base.rsplit(':').next().unwrap().parse().unwrap();
    let slug = server.add("张三");
    let path = format!("/{slug}/api/config");
    let remote = |config: Value| {
        let rev = server.get(&path).body["rev"].clone();
        let (status, _, body) = from_another_device(port, "POST", &path, None, Some(&json!({"config": config, "rev": rev}).to_string()));
        (status, serde_json::from_str::<Value>(&body).unwrap_or(Value::Null))
    };
    for key in ["program", "args", "mumu_path", "ld_path"] {
        let (status, body) = remote(json!({"emulator": {key: "\\\\elsewhere\\share\\x.exe"}}));
        assert_eq!((status, body["code"].clone(), body["field"].clone()), (403, json!("local_only"), json!(format!("emulator.{key}"))), "{body}");
    }
    let (status, body) = remote(json!({"connection": {"adb_path": "/elsewhere/adb"}}));
    assert_eq!((status, body["field"].clone()), (403, json!("connection.adb_path")), "on every system: {body}");
    // A proxy on this machine passes somebody else's request on, with this machine's address as the Host.
    let rev = server.get(&path).body["rev"].clone();
    let passed_on = server.agent.post(format!("{}{path}", server.base)).header("X-MAA-WebUI", "1").header("X-Forwarded-For", "203.0.113.5").header("Content-Type", "application/json");
    assert_eq!(passed_on.send(json!({"config": {"run": {"script_before": "x"}}, "rev": rev}).to_string()).unwrap().status(), 403);
    // Together with an allowed change nothing is saved.
    assert_eq!(remote(json!({"emulator": {"program": "x.exe"}, "ui": {"theme": "dark"}})).0, 403);
    let stored = server.get(&path).body["config"].clone();
    assert_eq!((stored["emulator"]["program"].clone(), stored["ui"]["theme"].clone()), (json!(""), json!("system")));

    // On this machine; afterwards another device changes the rest, with the program sent back as it is.
    assert_eq!(server.send("POST", &path, json!({"config": {"emulator": {"program": "C:\\MuMu\\MuMuNxMain.exe"}}, "rev": server.get(&path).body["rev"]})).status, 200);
    let (status, body) = remote(json!({"emulator": {"program": "C:\\MuMu\\MuMuNxMain.exe", "wait_seconds": 90}, "ui": {"theme": "dark"}}));
    assert_eq!((status, body["config"]["emulator"]["wait_seconds"].clone()), (200, json!(90)), "{body}");
}

/// 完成后: 退出 模拟器: a Windows emulator is closed as soon as a run has ended by itself (it never was, seen on a real
/// PC on 2026-12-22), and stays open after 停止 and
/// after 单次运行. A device elsewhere is no emulator of this machine: nothing here is closed for it.
#[cfg(windows)]
#[test]
fn the_emulator_is_closed_after_a_run() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let list = |sleep_ms: u64| server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": sleep_ms}}]));
    let configure = |config: Value| {
        let rev = server.get(&format!("/{slug}/api/config")).body["rev"].clone();
        assert_eq!(server.send("POST", &format!("/{slug}/api/config"), json!({"config": config, "rev": rev})).status, 200);
    };
    let start_run = || assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let closings = || server.log_texts(&slug).iter().filter(|line| *line == "info emulator: stopping it now (完成后: 退出 模拟器)").count();
    list(100);
    // adb over the network, with MuMu's config still set.
    configure(json!({"post_action": "exit_container", "connection": {"address": "192.0.2.10:5555", "config": "MuMuEmulator12"}}));
    start_run();
    server.wait_for(&slug, "idle");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(closings(), 0, "not an emulator of this machine");

    // An emulator of this machine, known by its config alone; nothing listens on that port, so nothing is ended.
    configure(json!({"connection": {"address": "127.0.0.1:1"}}));
    list(100);
    let id = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["id"].clone();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(closings(), 0, "it stays open after 单次运行");
    list(20000);
    start_run();
    server.wait_for(&slug, "running");
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    server.wait_for(&slug, "idle");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(closings(), 0, "it stays open after 停止");

    list(100);
    start_run();
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    let deadline = Instant::now() + Duration::from_secs(20);
    while closings() == 0 {
        assert!(Instant::now() < deadline, "{:?}", server.log_texts(&slug));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// On a Mac the emulator is an app: with its path set, and only then, 退出 模拟器 ends it after the whole list.
#[cfg(target_os = "macos")]
#[test]
fn the_emulators_app_is_closed_after_a_run() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    // A program of ours stands in for the emulator, in a bundle of its own.
    let folder = tempfile::tempdir().unwrap();
    let app = folder.path().join("Stand In.app");
    let program = app.join("Contents/MacOS/standin");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_maacpfs"), &program).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut emulator = std::process::Command::new(&program).args(["serve", "--port", &port.to_string(), "--data"]).arg(folder.path().join("data")).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();

    let configure = |config: Value| {
        let rev = server.get(&format!("/{slug}/api/config")).body["rev"].clone();
        assert_eq!(server.send("POST", &format!("/{slug}/api/config"), json!({"config": config, "rev": rev})).status, 200);
    };
    let closes = || server.get(&format!("/{slug}/api/state")).body["capabilities"]["device_power"].clone();
    configure(json!({"post_action": "exit_container", "connection": {"address": "127.0.0.1:1"}}));
    assert_eq!(closes(), false, "adb alone closes nothing");
    configure(json!({"emulator": {"program": app}, "connection": {"address": "192.0.2.10:5555"}}));
    assert_eq!(closes(), false, "an emulator on another device");
    configure(json!({"connection": {"address": "127.0.0.1:1"}}));
    assert_eq!(closes(), true);

    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 100}}]));
    let id = server.get(&format!("/{slug}/api/queue")).body["tasks"][0]["id"].clone();
    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "task", "id": id})).status, 200);
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], 0, "{:?}", server.log_texts(&slug));
    std::thread::sleep(Duration::from_millis(500));
    assert!(emulator.try_wait().unwrap().is_none(), "it stays open after 单次运行");

    assert_eq!(server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"})).status, 200);
    let deadline = Instant::now() + Duration::from_secs(30);
    let closed = |line: &String| line.starts_with("info emulator: ") && line.ends_with("Stand In.app was closed");
    while emulator.try_wait().unwrap().is_none() || !server.log_texts(&slug).iter().any(closed) {
        if Instant::now() > deadline {
            let _ = emulator.kill();
            panic!("{:?}", server.log_texts(&slug));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// 以管理员身份重启 (the PC client): only where the app can ask, only from this machine, not during a run; the server ends
/// only when the permission was given.
#[test]
fn restarting_as_administrator() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let server = start_custom("http://127.0.0.1:9/activity.json", "http://127.0.0.1:9", |settings| {
        let port = settings.port;
        settings.allowed_hosts.push(format!("maa.example:{port}"));
    });
    let port: u16 = server.base.rsplit(':').next().unwrap().parse().unwrap();
    let slug = server.add("张三");
    let path = format!("/{slug}/api/restart-elevated");
    let elevation = || server.get(&format!("/{slug}/api/state")).body["capabilities"]["elevation"].clone();
    assert_ne!(elevation(), "can");
    if elevation() == "has" {
        // GitHub's Windows runners are administrators: there is nothing to restart for.
        let answer = server.send("POST", &path, json!({}));
        assert_eq!((answer.status, answer.body["code"].clone()), (409, json!("elevated")));
        return;
    }
    assert_eq!(server.send("POST", &path, json!({})).body["code"], "no_elevation");

    let (asked, answer) = (Arc::new(AtomicUsize::new(0)), Arc::new(std::sync::Mutex::new(Err(maacpfs::server::emulator::DECLINED))));
    let (count, answers) = (asked.clone(), answer.clone());
    *server.app.elevate.lock().unwrap() = Some(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        answers.lock().unwrap().map_err(std::io::Error::from_raw_os_error)
    }));
    assert_eq!(elevation(), "can");
    assert_eq!(from_another_device(port, "POST", &path, None, Some("{}")).0, 403);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "never asked for another device");
    let declined = server.send("POST", &path, json!({}));
    assert_eq!((declined.status, declined.body["code"].clone()), (409, json!("elevation_declined")));
    assert_eq!(server.get("/api/instances").status, 200, "it goes on");

    server.install_fake();
    server.set_list(&slug, json!([{"type": "Custom", "name": "等一下", "params": {"task_names": ["Wait"], "sleep_ms": 20000}}]));
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    server.wait_for(&slug, "running");
    assert_eq!(server.send("POST", &path, json!({})).status, 409);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "not during a run");
    server.send("POST", &format!("/{slug}/api/stop"), json!({}));
    server.wait_for(&slug, "idle");

    *answer.lock().unwrap() = Ok(());
    assert_eq!(server.send("POST", &path, json!({})).body, json!({"ok": true}));
    let app = server.app.clone();
    let ended = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move { tokio::time::timeout(Duration::from_secs(2), app.quit.notified()).await });
    assert!(ended.is_ok(), "the server is told to end");
}

/// The game under PlayCover without a Mac or a game: each way to it says so, and nothing goes to adb.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_game_under_playcover() {
    let server = start();
    let slug = server.add("张三");
    server.install_fake();
    let rev = server.get(&format!("/{slug}/api/config")).body["rev"].clone();
    let saved = server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"connection": {"preset": "PlayCover", "address": "localhost:1", "adb_path": "/nowhere/adb"}, "playcover": {"screencap": "MacSCK"}}, "rev": rev}));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(server.send("POST", &format!("/{slug}/api/config"), json!({"config": {"playcover": {"screencap": "PrintWindow"}}, "rev": saved.body["rev"]})).body["field"], "playcover.screencap");
    let state = server.get(&format!("/{slug}/api/state")).body;
    assert_eq!((state["capabilities"]["kind"].clone(), state["capabilities"]["screen_recording"].clone()), (json!("playcover"), Value::Null));
    let test = server.send("POST", &format!("/{slug}/api/connection/test"), json!({})).body;
    assert_eq!((test["ok"].clone(), test["steps"][0]["name"].clone()), (json!(false), json!("maatools")), "{test}");
    let shot = server.get(&format!("/{slug}/api/screenshot.png"));
    assert_eq!(shot.status, 503);
    assert!(shot.body["error"].as_str().unwrap().starts_with("the game does not answer: "), "{}", shot.body);
    server.set_list(&slug, json!([{"type": "StartUp", "params": {"start_game_enabled": true}}]));
    server.send("POST", &format!("/{slug}/api/run"), json!({"kind": "queue"}));
    assert_eq!(server.wait_for(&slug, "idle")["exit_code"], Value::Null);
    assert!(server.log_texts(&slug).contains(&"error PlayCover: the game under PlayCover works only on a Mac; MaaCore was not started".to_owned()), "{:?}", server.log_texts(&slug));
}
