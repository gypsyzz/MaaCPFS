//! The server over HTTP, as the page and maa-webui's tests use it: profiles added by name, the guards, settings and
//! the task list with their revisions, the timer switch, the log and its event stream. No device, no MaaCore.

use std::{
    io::{BufRead, BufReader},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use maacpfs::server::{
    app::{App, ServerSettings, router},
    log::Level,
};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Server {
    base: String,
    app: Arc<App>,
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
    let data = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let settings = ServerSettings { host: "127.0.0.1".into(), port, ..ServerSettings::default() };
    let app = App::open(data.path(), settings, None);
    let (ready, started) = mpsc::channel();
    let served = app.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            ready.send(()).unwrap();
            axum::serve(listener, router(served)).await.unwrap();
        });
    });
    started.recv().unwrap();
    let agent = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).timeout_global(Some(Duration::from_secs(10))).build().into();
    Server { base: format!("http://127.0.0.1:{port}"), app, agent, data }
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
    assert_eq!(list[0], json!({"slug": "lisi", "name": "李四", "main": false, "state": "idle", "label": "", "next_timer": null, "enabled": true}));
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
    let page = server.get("/lisi/farm");
    assert_eq!(page.status, 200);
    assert!(page.header("content-security-policy").unwrap().starts_with("default-src 'self'"));
    assert_eq!(server.get("/lisi/other").status, 404);
    let selector = server.get("/");
    assert_eq!((selector.status, selector.header("location")), (302, Some("/lisi/farm")), "one profile: straight to it");
    assert_eq!(server.get("/?list").status, 200);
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
    let saved = server.send("PUT", "/lisi/api/queue", json!({"tasks": changed, "rev": rev}));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_ne!(saved.body["rev"], rev);
    let stale = server.send("PUT", "/lisi/api/queue", json!({"tasks": [], "rev": rev}));
    assert_eq!(stale.status, 409);
    let no_rev = server.send("PUT", "/lisi/api/queue", json!({"tasks": []}));
    assert_eq!((no_rev.status, no_rev.body["field"].clone()), (400, json!("rev")));
    let bad = server.send("PUT", "/lisi/api/queue", json!({"tasks": [{"type": "Nope"}], "rev": saved.body["rev"]}));
    assert_eq!((bad.status, bad.body["field"].clone()), (400, json!("tasks.0.type")));
    let file: Value = serde_json::from_str(&std::fs::read_to_string(server.data.path().join("profiles/lisi/queue.json")).unwrap()).unwrap();
    assert_eq!(file["version"], 1);
    assert_eq!(file["tasks"][1]["params"]["stage"], "1-7");

    let imported = server.send("POST", "/lisi/api/queue/import", json!({"text": r#"{"tasks": [{"type": "Mall", "variants": []}]}"#, "mode": "append"}));
    assert_eq!(imported.status, 200, "{}", imported.body);
    assert_eq!(imported.body["tasks"].as_array().unwrap().len(), 3);
    assert_eq!(imported.body["warnings"], json!(["task 1 (Mall): variants ignored; only the base params were imported"]));

    let config = server.get("/lisi/api/config").body;
    assert_eq!(config["config"]["connection"]["address"], "127.0.0.1:5555");
    let partial = server.send("PUT", "/lisi/api/config", json!({"config": {"connection": {"address": "127.0.0.1:16384"}}, "rev": config["rev"]}));
    assert_eq!(partial.status, 200, "{}", partial.body);
    assert_eq!(partial.body["config"]["connection"]["address"], "127.0.0.1:16384");
    assert_eq!(partial.body["config"]["connection"]["preset"], "ADB");
    let invalid = server.send("PUT", "/lisi/api/config", json!({"config": {"timers": {"force": "yes"}}, "rev": partial.body["rev"]}));
    assert_eq!((invalid.status, invalid.body["field"].clone()), (400, json!("timers.force")));
    let stale = server.send("PUT", "/lisi/api/config", json!({"config": {}, "rev": config["rev"]}));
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
