//! The engine and a real worker process with a stand-in MaaCore (`crates/fake-maacore`): no game, no device.

use std::time::{Duration, Instant};

mod common;

use common::fake_core;
use maacpfs::{
    engine::{self, Ended, Event, Options, Phase, Run},
    lines::Level,
    protocol::{After, Connection, Extras, InstanceOptions, Mode, Plan, Task, exit},
};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    sync::mpsc::UnboundedReceiver,
    time::{sleep, timeout},
};

struct Fixture {
    folder: TempDir,
    plan: Plan,
    options: Options,
}

impl Fixture {
    fn new(tasks: Vec<(&str, Value)>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for layer in ["core", "own"] {
            std::fs::create_dir_all(folder.path().join(layer).join("resource")).unwrap();
        }
        let tasks = tasks.into_iter().enumerate().map(|(index, (kind, params))| Task { id: format!("id{index}"), kind: kind.into(), name: String::new(), params: params.as_object().unwrap().clone() }).collect();
        let plan = Plan {
            mode: Mode::Run,
            library: fake_core().into(),
            user_dir: folder.path().join("state"),
            gpu_ocr: None,
            resources: vec![folder.path().join("core"), folder.path().join("own")],
            options: InstanceOptions { touch_mode: Some("maatouch".into()), adb_lite_enabled: Some(true), kill_adb_on_exit: Some(false), client_type: Some("Official".into()), ..Default::default() },
            connection: Connection::Adb { adb_path: "adb".into(), address: "127.0.0.1:5555".into(), config: "General".into(), extras: None },
            tasks,
            after: None,
            hold: false,
            reconnects: 0,
            looks: false,
        };
        let mut options = Options::new(env!("CARGO_BIN_EXE_maacpfs").into(), folder.path().join("run"));
        options.stop_limit = Duration::from_secs(10);
        Self { folder, plan, options }
    }

    async fn start(&self) -> (Run, UnboundedReceiver<Event>) {
        engine::start(self.plan.clone(), self.options.clone()).await.unwrap()
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.folder.path().join("state/calls.log")).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

#[derive(Default)]
struct Seen {
    lines: Vec<(Level, String)>,
    messages: Vec<i32>,
    appended: Vec<(String, i32)>,
    ready: Option<(String, u32)>,
    /// What the worker asked the server for.
    asked: Vec<&'static str>,
    ended: Option<Ended>,
}

impl Seen {
    /// Follow the events until `enough` says so, or to the end.
    async fn follow(&mut self, events: &mut UnboundedReceiver<Event>, enough: impl Fn(&Self) -> bool) {
        let until = async {
            while let Some(event) = events.recv().await {
                match event {
                    Event::Line(line) => self.lines.push((line.level, line.text)),
                    Event::Message { code, .. } => self.messages.push(code),
                    Event::Appended { id, task_id } => self.appended.push((id, task_id)),
                    Event::Ready { core, patch, .. } => self.ready = Some((core, patch)),
                    Event::Connected { uuid } => assert_eq!(uuid, "fake"),
                    Event::NoConnection => self.asked.push("connection"),
                    Event::TasksEnded => self.asked.push("ended"),
                    Event::Ended(ended) => self.ended = Some(ended),
                }
                if enough(self) {
                    break;
                }
            }
        };
        timeout(Duration::from_secs(40), until).await.expect("the run takes too long");
    }

    async fn to_the_end(events: &mut UnboundedReceiver<Event>) -> Self {
        let mut seen = Self::default();
        seen.follow(events, |_| false).await;
        seen
    }

    fn has(&self, level: Level, text: &str) -> bool {
        self.lines.iter().any(|line| line.0 == level && line.1.contains(text))
    }

    fn ticks(&self) -> usize {
        self.messages.iter().filter(|code| **code == 20001).count()
    }
}

#[tokio::test]
async fn a_list_runs_to_its_end() {
    let mut fixture = Fixture::new(vec![("StartUp", json!({"messages": [[2, {"what": "Reconnected"}]]})), ("Award", json!({"print": "\u{1b}[32mprinted\u{1b}[0m"}))]);
    fixture.plan.looks = true;
    let (run, mut events) = fixture.start().await;
    let seen = Seen::to_the_end(&mut events).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::DONE), stopped: false }));
    assert_eq!(seen.ready, Some(("v0.0.0-fake".into(), 7)));
    // A run of the list: 领取奖励 finds its own way in, so the look for a popup left open goes before it as a task of
    // its own for MaaCore (number 2); 开始唤醒 closes popups itself. The look is no task of the list: no line, no place
    // in the summary.
    assert_eq!(seen.appended, [("id0".into(), 1), ("id1".into(), 3)]);
    for text in ["MaaCore v0.0.0-fake-patch7", "Connected", "StartUp Start", "ReconnectSuccess", "StartUp Completed", "Award Completed", "printed", "AllTasksCompleted", "Summary", "the run has ended"] {
        assert!(seen.has(Level::Info, text), "{text}: {:?}", seen.lines);
    }
    assert!(!seen.lines.iter().any(|line| line.1.contains("Custom")), "{:?}", seen.lines);
    assert_eq!(seen.messages.iter().filter(|code| **code == 10001).count(), 2, "a start for each task of the list only");
    assert_eq!(run.status().phase, Phase::Ended);
    assert_eq!(run.pause().await, Err("no task is running"));
    let layer = |name: &str| format!("resource {}", fixture.folder.path().join(name).join("resource").display());
    let expected = ["user_dir", "static 1=1", &layer("core"), &layer("own"), "option 2=maatouch", "option 4=1", "option 5=0", "option 6=Official"];
    assert_eq!(fixture.calls()[..8], expected);
    assert!(fixture.calls()[8].starts_with("task StartUp "), "{:?}", fixture.calls());
    assert_eq!(fixture.calls()[9], r#"task Custom {"task_names":["MiniGame@MaterialSynthesis@Begin"],"maacpfs":{"clear":true}}"#);
    assert!(fixture.calls()[10].starts_with("task Award "), "{:?}", fixture.calls());
    assert_eq!(fixture.calls()[11..], ["connect adb 127.0.0.1:5555 General", "start", "stop", "destroy"]);
    assert_eq!(std::fs::read_dir(fixture.folder.path().join("run")).unwrap().count(), 0, "the run file is gone");
}

#[tokio::test]
async fn gpu_and_emulator_extras_reach_maacore() {
    let mut fixture = Fixture::new(vec![("Award", json!({}))]);
    fixture.plan.gpu_ocr = Some("0".into());
    if let Connection::Adb { extras, .. } = &mut fixture.plan.connection {
        *extras = Some(Extras { name: "MuMuEmulator12".into(), settings: json!({"path": "C:/MuMu", "index": 1}).as_object().unwrap().clone() });
    }
    let (_, mut events) = fixture.start().await;
    Seen::to_the_end(&mut events).await;
    assert!(fixture.calls().contains(&"static 2=0".into()));
    assert!(fixture.calls().contains(&r#"extras MuMuEmulator12 {"path":"C:/MuMu","index":1}"#.into()));
}

#[tokio::test]
async fn every_way_to_fail_has_its_code_and_its_line() {
    let task_error = Fixture::new(vec![("Mall", json!({"error": true})), ("Award", json!({}))]);
    let unknown_task = Fixture::new(vec![("Unknown", json!({}))]);
    let mut no_device = Fixture::new(vec![("Award", json!({}))]);
    if let Connection::Adb { address, .. } = &mut no_device.plan.connection {
        *address = "nowhere".into();
    }
    let mut no_library = Fixture::new(vec![("Award", json!({}))]);
    no_library.plan.library = no_library.folder.path().join("none.so");
    let mut no_resource = Fixture::new(vec![("Award", json!({}))]);
    no_resource.plan.resources.push(no_resource.folder.path().join("none"));
    for (fixture, code, text) in [
        (task_error, exit::TASK_ERROR, "Mall Error"),
        (unknown_task, exit::NOT_LOADED, "MaaCore refused the task Unknown"),
        (no_device, exit::NO_CONNECTION, "Failed to connect to android device"),
        (no_library, exit::NOT_LOADED, "MaaCore cannot be loaded"),
        (no_resource, exit::NOT_LOADED, "MaaCore refused the resource in"),
    ] {
        let (_, mut events) = fixture.start().await;
        let seen = Seen::to_the_end(&mut events).await;
        assert_eq!(seen.ended, Some(Ended { code: Some(code), stopped: false }), "{:?}", seen.lines);
        assert!(seen.has(Level::Error, text), "{text}: {:?}", seen.lines);
    }
}

#[tokio::test]
async fn a_device_that_answers_late() {
    let mut fixture = Fixture::new(vec![("Award", json!({}))]);
    if let Connection::Adb { address, .. } = &mut fixture.plan.connection {
        *address = "late".into();
    }
    fixture.plan.reconnects = 3;
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    for tries in 1..3 {
        seen.follow(&mut events, |seen| seen.asked.len() == tries).await;
        sleep(Duration::from_millis(200)).await;
        assert_eq!(fixture.calls().iter().filter(|call| call.starts_with("connect ")).count(), tries, "it waits for the word of the server");
        run.go_on();
    }
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::DONE), stopped: false }), "{:?}", seen.lines);
    assert_eq!(seen.asked.len(), 2, "no more than needed");

    // Not enough tries, and a stop while the worker waits.
    fixture.plan.reconnects = 1;
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.asked.len() == 1).await;
    run.go_on();
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended.unwrap().code, Some(exit::NO_CONNECTION));
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.asked.len() == 1).await;
    run.stop();
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::STOPPED), stopped: true }));
}

#[tokio::test]
async fn what_follows_the_tasks_waits_for_the_server() {
    let mut fixture = Fixture::new(vec![("Award", json!({}))]);
    fixture.plan.hold = true;
    fixture.plan.after = Some(After { home: true, ..After::default() });
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.asked == ["ended"]).await;
    sleep(Duration::from_millis(200)).await;
    assert!(!fixture.calls().contains(&"back_to_home".into()));
    run.go_on();
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::DONE), stopped: false }));
    assert!(fixture.calls().contains(&"back_to_home".into()));
}

#[tokio::test]
async fn a_list_ended_by_its_time_limit() {
    let close = Task { id: "close-down".into(), kind: "CloseDown".into(), name: String::new(), params: Default::default() };
    for (hold, after, asked, closed) in [(true, true, 1, true), (false, false, 0, false)] {
        let mut fixture = Fixture::new(vec![("Roguelike", json!({"sleep_ms": 30000})), ("Mall", json!({}))]);
        fixture.plan.after = Some(After { skip_on_error: true, home: false, close: Some(close.clone()) });
        let (run, mut events) = fixture.start().await;
        let mut seen = Seen::default();
        seen.follow(&mut events, |seen| seen.ticks() > 1).await;
        let began = Instant::now();
        run.finish(hold, after);
        if hold {
            seen.follow(&mut events, |seen| !seen.asked.is_empty()).await;
            assert!(!fixture.calls().iter().any(|call| call.starts_with("task CloseDown")));
            run.go_on();
        }
        seen.follow(&mut events, |_| false).await;
        assert!(began.elapsed() < Duration::from_secs(10));
        assert_eq!((seen.ended, seen.asked.len()), (Some(Ended { code: Some(exit::DONE), stopped: false }), asked), "{:?}", seen.lines);
        assert!(!seen.has(Level::Info, "Mall Start"), "nothing more of the list");
        assert_eq!(seen.has(Level::Info, "CloseDown Completed"), closed, "{:?}", seen.lines);
    }
}

#[tokio::test]
async fn a_crash_of_maacore_ends_only_the_worker() {
    let fixture = Fixture::new(vec![("Award", json!({"crash": true}))]);
    let (_, mut events) = fixture.start().await;
    let seen = Seen::to_the_end(&mut events).await;
    assert_ne!(seen.ended.unwrap().code, Some(exit::DONE));
    assert!(seen.has(Level::Error, "the worker"), "{:?}", seen.lines);
    assert!(seen.has(Level::Info, "Unfinished"), "the summary is still written: {:?}", seen.lines);
}

#[tokio::test]
async fn a_stop_ends_the_run_early() {
    let fixture = Fixture::new(vec![("Award", json!({"sleep_ms": 30000})), ("Mall", json!({}))]);
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.ticks() > 0).await;
    let asked = Instant::now();
    run.stop();
    run.stop();
    seen.follow(&mut events, |_| false).await;
    assert!(asked.elapsed() < Duration::from_secs(5));
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::STOPPED), stopped: true }));
    assert!(seen.has(Level::Warn, "Award Stopped") && !seen.has(Level::Info, "Mall Start"), "{:?}", seen.lines);
    assert_eq!(seen.lines.iter().filter(|line| line.1 == "stopping").count(), 1);
}

#[tokio::test]
async fn a_stop_before_the_worker_answers_starts_nothing() {
    let fixture = Fixture::new(vec![("Award", json!({"sleep_ms": 30000}))]);
    let (run, mut events) = fixture.start().await;
    run.stop();
    let seen = Seen::to_the_end(&mut events).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::STOPPED), stopped: true }), "{:?}", seen.lines);
    assert!(!fixture.calls().contains(&"start".into()));
}

#[tokio::test]
async fn a_worker_that_does_not_stop_is_ended() {
    let mut fixture = Fixture::new(vec![("Award", json!({"hang_on_stop": true, "sleep_ms": 60000}))]);
    fixture.options.stop_limit = Duration::from_millis(700);
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.ticks() > 0).await;
    run.stop();
    seen.follow(&mut events, |_| false).await;
    let ended = seen.ended.unwrap();
    assert!(ended.stopped);
    assert!(seen.has(Level::Warn, "ending it by force"), "{:?}", seen.lines);
    // No exit code on any system: Windows gives a process that is ended this way the code 1, which is "a task had an
    // error", and with a code 完成后 would follow a list that never ended by itself.
    assert_eq!(ended.code, None);
}

#[tokio::test]
async fn a_pause_freezes_the_run_until_it_is_continued() {
    let fixture = Fixture::new(vec![("Award", json!({"sleep_ms": 60000}))]);
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.ticks() > 1).await;
    run.pause().await.unwrap();
    let until = run.status().paused.unwrap().until;
    run.pause().await.unwrap();
    assert_eq!(run.status().paused.unwrap().until, until, "a second pause does not move the end");
    assert_eq!(run.screencap().await, None);

    // What was under way when it froze may still arrive; after that nothing does.
    sleep(Duration::from_millis(300)).await;
    while events.try_recv().is_ok() {}
    sleep(Duration::from_millis(800)).await;
    assert!(events.try_recv().is_err(), "a frozen worker sends nothing");

    run.resume().await;
    assert!(run.status().paused.is_none());
    let before = seen.ticks();
    seen.follow(&mut events, |seen| seen.ticks() > before + 1).await;
    assert!(seen.has(Level::Info, "continued"));

    run.pause().await.unwrap();
    run.stop();
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended, Some(Ended { code: Some(exit::STOPPED), stopped: true }), "{:?}", seen.lines);
    assert!(seen.has(Level::Warn, "stopping (it was paused)"));
}

#[tokio::test]
async fn a_pause_ends_by_itself() {
    let mut fixture = Fixture::new(vec![("Award", json!({"sleep_ms": 1500}))]);
    fixture.options.pause_limit = Duration::from_millis(500);
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.ticks() > 0).await;
    run.pause().await.unwrap();
    seen.follow(&mut events, |_| false).await;
    assert_eq!(seen.ended.unwrap().code, Some(exit::DONE));
    assert!(seen.has(Level::Warn, "continued by itself: a pause lasts at most 0.5 s"), "{:?}", seen.lines);
}

#[tokio::test]
async fn a_view_answers_pictures_and_clicks_until_it_is_stopped() {
    let mut fixture = Fixture::new(vec![]);
    fixture.plan.mode = Mode::View;
    let (run, mut events) = fixture.start().await;
    let mut seen = Seen::default();
    seen.follow(&mut events, |seen| seen.has(Level::Info, "Connected")).await;
    let picture = async {
        loop {
            if let Some(picture) = run.screencap().await {
                break picture;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    assert_eq!(timeout(Duration::from_secs(10), picture).await.unwrap(), b"\x89PNG fake");
    run.click(640, 360);
    run.screencap().await.unwrap();
    run.stop();
    seen.follow(&mut events, |_| false).await;
    assert!(fixture.calls().contains(&"click 640 360".into()));
    assert!(!fixture.calls().contains(&"start".into()));
}

#[cfg(unix)]
fn alive(process: i32) -> bool {
    // A zombie is dead: its parent is just slow to notice.
    let state = std::process::Command::new("ps").args(["-o", "stat=", "-p", &process.to_string()]).output().unwrap();
    let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
    !state.is_empty() && !state.starts_with('Z')
}

#[cfg(unix)]
fn spawned(fixture: &Fixture) -> i32 {
    fixture.calls().iter().find_map(|call| call.strip_prefix("spawned ")?.parse().ok()).expect("a process started by MaaCore")
}

#[cfg(unix)]
#[tokio::test]
async fn what_maacore_started_ends_with_the_run() {
    let fixture = Fixture::new(vec![("Award", json!({"spawn": ["sleep", "300"]}))]);
    let (_, mut events) = fixture.start().await;
    Seen::to_the_end(&mut events).await;
    sleep(Duration::from_millis(200)).await;
    assert!(!alive(spawned(&fixture)));
}

/// The server is killed, once while the worker runs and once while it is frozen: nothing may be left.
#[cfg(unix)]
#[test]
fn no_worker_outlives_its_server() {
    use std::io::Write;
    for frozen in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let at = |path: &str| folder.path().join(path);
        for path in ["maa/profiles", "maa/tasks", "data/lib", "data/resource", "cache"] {
            std::fs::create_dir_all(at(path)).unwrap();
        }
        std::fs::copy(fake_core(), at("data/lib").join(maacpfs_core::LIBRARY_FILE)).unwrap();
        std::fs::write(at("maa/profiles/default.json"), json!({"connection": {"address": "x"}}).to_string()).unwrap();
        std::fs::write(at("maa/tasks/run.json"), json!({"client_type": "Official", "tasks": [{"type": "Award", "params": {"spawn": ["sleep", "300"], "sleep_ms": 300_000}}]}).to_string()).unwrap();
        let mut server = std::process::Command::new(env!("CARGO_BIN_EXE_maacpfs"))
            .arg("run")
            .args(["--maa-config", at("maa").to_str().unwrap(), "--maa-data", at("data").to_str().unwrap(), "--maa-cache", at("cache").to_str().unwrap(), "--state", at("state").to_str().unwrap()])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let calls = || std::fs::read_to_string(at("state/calls.log")).unwrap_or_default();
        let wait = |what: &str, done: &dyn Fn() -> bool| {
            let begin = Instant::now();
            while !done() {
                assert!(begin.elapsed() < Duration::from_secs(15), "{what}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait("the run starts", &|| calls().contains("spawned "));
        let process: i32 = calls().lines().find_map(|call| call.strip_prefix("spawned ")?.parse().ok()).unwrap();
        let worker = String::from_utf8(std::process::Command::new("ps").args(["-o", "ppid=", "-p", &process.to_string()]).output().unwrap().stdout).unwrap().trim().parse().unwrap();
        if frozen {
            server.stdin.as_mut().unwrap().write_all(b"pause\n").unwrap();
            wait("the pause", &|| String::from_utf8_lossy(&std::process::Command::new("ps").args(["-o", "stat=", "-p", &process.to_string()]).output().unwrap().stdout).starts_with('T'));
        }
        server.kill().unwrap();
        server.wait().unwrap();
        wait(&format!("the worker ends (frozen: {frozen})"), &|| !alive(worker));
        if alive(process) {
            // Not started by us in any other way: end the stand-in's `sleep` again.
            std::process::Command::new("kill").arg(process.to_string()).status().unwrap();
            panic!("what MaaCore started is still there (frozen: {frozen})");
        }
    }
}
