//! The worker: a short-lived process that loads MaaCore, runs one list of tasks and reports every callback (SPEC 3).

use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Write},
    net::{Shutdown, TcpStream},
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use maacpfs_core::{Assistant, InstanceOption, Library, StaticOption};
use serde_json::Value;

use crate::{
    platform,
    protocol::{After, Connection, FromWorker, InstanceOptions, Mode, Plan, RunFile, Task, ToWorker, exit, msg},
};

/// A worker whose server is gone stops MaaCore; when MaaCore does not stop within this time, the process ends itself.
const ORPHAN_LIMIT: Duration = Duration::from_secs(20);
/// How long MaaCore may take to end its tasks for `Finish`; then what follows them is left out.
const FINISH_LIMIT: Duration = Duration::from_secs(60);

/// The way to the server. A message is with the system when `send` returns, so the last ones before a crash of MaaCore
/// still arrive.
#[derive(Clone)]
struct Out(Arc<Mutex<TcpStream>>);

impl Out {
    fn send(&self, message: FromWorker) {
        let mut line = serde_json::to_vec(&message).expect("a message is always JSON");
        line.push(b'\n');
        // It fails only when the server is gone, which the reader notices.
        let _ = self.0.lock().unwrap_or_else(PoisonError::into_inner).write_all(&line);
    }
}

/// `ToWorker::Finish`.
#[derive(Clone, Copy)]
struct Finish {
    hold: bool,
    after: bool,
}

#[derive(Default)]
struct Shared {
    go: AtomicBool,
    stop: AtomicBool,
    /// The server has gone away.
    orphan: AtomicBool,
    task_error: AtomicBool,
    /// MaaCore does not take the device's resolution: no other try to connect changes that.
    refused: AtomicBool,
    /// The server's answer to a question of the worker.
    go_on: AtomicBool,
    finish: Mutex<Option<Finish>>,
    assistant: Mutex<Option<Arc<Assistant>>>,
    /// MaaCore's numbers of the looks before a task (`clears_before`), which are no tasks of the list.
    looks: Mutex<HashSet<i64>>,
}

impl Shared {
    fn assistant(&self) -> Option<Arc<Assistant>> {
        self.assistant.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn finish(&self) -> Option<Finish> {
        *self.finish.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ask the server and wait for its `GoOn`; false when the run is stopped instead.
    fn ask(&self, out: &Out, question: FromWorker) -> bool {
        self.go_on.store(false, Ordering::SeqCst);
        out.send(question);
        while !self.go_on.load(Ordering::SeqCst) {
            if self.stop.load(Ordering::SeqCst) {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn set_assistant(&self, assistant: Option<Arc<Assistant>>) {
        let before = std::mem::replace(&mut *self.assistant.lock().unwrap_or_else(PoisonError::into_inner), assistant);
        // Outside the lock: destroying the instance calls back.
        drop(before);
    }
}

struct Failure {
    code: i32,
    why: String,
}

fn failure(code: i32) -> impl FnOnce(maacpfs_core::Error) -> Failure {
    move |error| Failure { code, why: error.to_string() }
}

/// Run the worker with this run file and return its exit code.
pub fn run(file: &Path) -> i32 {
    let run = match read_run_file(file) {
        Ok(run) => run,
        Err(why) => {
            eprintln!("run file {}: {why}", file.display());
            return exit::NO_SERVER;
        }
    };
    let stream = match TcpStream::connect(&run.channel).and_then(|stream| stream.set_nodelay(true).and(Ok(stream))) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("no server at {}: {error}", run.channel);
            return exit::NO_SERVER;
        }
    };
    let (Ok(reading), Ok(writing)) = (stream.try_clone(), stream.try_clone()) else { return exit::NO_SERVER };
    let out = Out(Arc::new(Mutex::new(writing)));
    out.send(FromWorker::Hello { token: run.token });

    let shared = Arc::new(Shared::default());
    let view = run.plan.mode == Mode::View;
    thread::spawn({
        let (shared, out) = (Arc::clone(&shared), out.clone());
        move || read_commands(reading, &shared, &out, view)
    });
    while !shared.go.load(Ordering::SeqCst) && !shared.stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(5));
    }

    let code = match work(&run.plan, &shared, &out) {
        Ok(code) => code,
        Err(Failure { code, why }) => {
            out.send(FromWorker::Failed { why });
            code
        }
    };
    // The last reference: MaaCore ends its instance here.
    shared.set_assistant(None);
    if shared.orphan.load(Ordering::SeqCst) {
        platform::end_own_tree();
    }
    out.send(FromWorker::End { ok: code == exit::DONE });
    let _ = stream.shutdown(Shutdown::Write);
    code
}

/// The end of a worker's process, after `run` has done all there is to do. On macOS without C++'s destructors: one of
/// MaaCore's locks a mutex that is gone by then, and MaaCore ends the process with code 1, so that every run counted as
/// failed (seen on an Intel Mac, 2026-12-26).
pub fn leave(code: i32) -> ! {
    #[cfg(target_os = "macos")]
    {
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        // Safety: no thread's work is left to be saved; C's buffered output is written first.
        unsafe {
            libc::fflush(std::ptr::null_mut());
            libc::_exit(code)
        }
    }
    #[cfg(not(target_os = "macos"))]
    std::process::exit(code)
}

fn read_run_file(file: &Path) -> Result<RunFile, String> {
    let text = std::fs::read(file).map_err(|error| error.to_string())?;
    let run = serde_json::from_slice(&text).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(file);
    Ok(run)
}

fn read_commands(stream: TcpStream, shared: &Shared, out: &Out, view: bool) {
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        let assistant = shared.assistant();
        match serde_json::from_str(&line) {
            Ok(ToWorker::Go) => shared.go.store(true, Ordering::SeqCst),
            Ok(ToWorker::Stop) => shared.stop.store(true, Ordering::SeqCst),
            Ok(ToWorker::GoOn) => shared.go_on.store(true, Ordering::SeqCst),
            Ok(ToWorker::Finish { hold, after }) => *shared.finish.lock().unwrap_or_else(PoisonError::into_inner) = Some(Finish { hold, after }),
            Ok(ToWorker::Screencap) => {
                let picture = assistant.and_then(|assistant| if view { assistant.screencap() } else { assistant.last_image() });
                out.send(FromWorker::Image { png: picture.map(|png| BASE64.encode(png)) });
            }
            Ok(ToWorker::Click { x, y }) => {
                if let Some(assistant) = assistant {
                    assistant.click(x, y);
                }
            }
            Err(error) => eprintln!("unknown command from the server: {error}"),
        }
    }
    // The server is gone: nobody else ends what MaaCore has started.
    shared.orphan.store(true, Ordering::SeqCst);
    shared.stop.store(true, Ordering::SeqCst);
    thread::sleep(ORPHAN_LIMIT);
    platform::end_own_tree();
    std::process::abort();
}

fn work(plan: &Plan, shared: &Arc<Shared>, out: &Out) -> Result<i32, Failure> {
    let stopped = || shared.stop.load(Ordering::SeqCst);
    if stopped() {
        return Ok(exit::STOPPED);
    }
    let library = load(plan)?;
    let (patch, level) = (library.patch(), library.level());
    out.send(FromWorker::Ready { core: library.version(), patch, level });
    // A task of our crafting code goes to MaaCore only when it has our patch (9.2 of the spec).
    if library.patch() == 0
        && let Some(task) = plan.tasks.iter().find(|task| needs_patch(task))
    {
        return Err(Failure { code: exit::NOT_LOADED, why: format!("the task {} needs MaaCPFS's patched MaaCore (合成数量, 库存合成); this MaaCore is MAA's own", if task.name.is_empty() { &task.kind } else { &task.name }) });
    }

    if level < SHOP_SINCE
        && let Some(task) = plan.tasks.iter().find(|task| is_shop(task))
    {
        return Err(Failure { code: exit::NOT_LOADED, why: format!("the task {} needs a newer patched MaaCore than the installed one (紫票商店); update MaaCore", if task.name.is_empty() { &task.kind } else { &task.name }) });
    }

    if let Connection::Adb { address, .. } = &plan.connection
        && !adb_address(address)
    {
        return Err(Failure { code: exit::NO_CONNECTION, why: format!("the device address {address:?} may hold only letters, digits and . _ - : [ ] %") });
    }
    if let Connection::Adb { extras: Some(extras), .. } = &plan.connection {
        library.set_connection_extras(&extras.name, &Value::Object(extras.settings.clone()).to_string()).map_err(failure(exit::NO_CONNECTION))?;
    }
    let assistant = Arc::new(new_assistant(library, shared, out).map_err(failure(exit::NOT_LOADED))?);
    set_options(&assistant, &plan.options, &plan.connection).map_err(failure(exit::NOT_LOADED))?;
    shared.set_assistant(Some(Arc::clone(&assistant)));

    let append = |task: &Task| {
        let task = &for_level(task, level);
        let params = Value::Object(task.params.clone()).to_string();
        let name = if task.name.is_empty() { &task.kind } else { &task.name };
        let task_id = assistant.append_task(&task.kind, &params).map_err(|_| Failure { code: exit::NOT_LOADED, why: format!("MaaCore refused the task {name} with the params {params}") })?;
        out.send(FromWorker::Appended { id: task.id.clone(), task_id });
        Ok(())
    };
    // Before the connection, as maa-cli does: a task MaaCore refuses ends the run before the device is touched.
    for task in &plan.tasks {
        // The look is a help, never a reason for a run not to start.
        if plan.looks
            && level >= CLEAR_SINCE
            && plan.mode == Mode::Run
            && clears_before(task)
            && let Ok(look) = assistant.append_task("Custom", CLEAR_PARAMS)
        {
            shared.looks.lock().unwrap_or_else(PoisonError::into_inner).insert(i64::from(look));
        }
        append(task)?;
    }
    if stopped() {
        return Ok(exit::STOPPED);
    }
    let mut reconnects = plan.reconnects;
    // After a refused resolution MaaCore calls itself connected all the same, and every task then fails after its many
    // tries (seen on a real emulator, 2026-12-24).
    let refused = || shared.refused.load(Ordering::SeqCst);
    while connect(&assistant, &plan.connection).is_err() || refused() {
        if stopped() {
            return Ok(exit::STOPPED);
        }
        if reconnects == 0 || refused() {
            return Err(Failure { code: exit::NO_CONNECTION, why: "no connection to the device".into() });
        }
        reconnects -= 1;
        if !shared.ask(out, FromWorker::NoConnection) {
            return Ok(exit::STOPPED);
        }
    }
    out.send(FromWorker::Connected { uuid: assistant.uuid().unwrap_or_default() });

    if plan.mode == Mode::Run && !stopped() {
        assistant.start().map_err(failure(exit::NOT_LOADED))?;
    }
    while !stopped() && shared.finish().is_none() && (plan.mode == Mode::View || assistant.running()) {
        thread::sleep(Duration::from_millis(50));
    }
    let finish = shared.finish();
    if finish.is_some() && !stopped() {
        // MaaCore's tasks end here, its instance stays for what follows them.
        let _ = assistant.stop();
        let until = Instant::now() + FINISH_LIMIT;
        while !stopped() && assistant.running() {
            if Instant::now() >= until {
                return Err(Failure { code: exit::TASK_ERROR, why: format!("MaaCore did not end its tasks within {} s", FINISH_LIMIT.as_secs()) });
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    if finish.map_or(plan.hold, |finish| finish.hold) && !stopped() {
        shared.ask(out, FromWorker::TasksEnded);
    }
    // A list ended by its time limit has no error to skip 完成后 for, as in MAA's GUI.
    let follows = |after: &&After| match finish {
        Some(finish) => finish.after,
        None => !(after.skip_on_error && shared.task_error.load(Ordering::SeqCst)),
    };
    if let Some(after) = plan.after.as_ref().filter(follows).filter(|_| !stopped()) {
        if after.home {
            assistant.back_to_home().map_err(failure(exit::TASK_ERROR))?;
        }
        if let Some(task) = &after.close {
            append(task)?;
            assistant.start().map_err(failure(exit::NOT_LOADED))?;
            while !stopped() && assistant.running() {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    let code = match (stopped(), shared.task_error.load(Ordering::SeqCst)) {
        (true, _) => exit::STOPPED,
        (false, true) => exit::TASK_ERROR,
        (false, false) => exit::DONE,
    };
    // MaaCore answers a stop once the step under way has ended.
    let _ = assistant.stop();
    Ok(code)
}

/// A task only our patched MaaCore runs (core-patch/): MaaCore as MAA publishes it would take a Custom task with
/// `maacpfs` for its own crafting, which crafts what the game says is missing, so it is refused instead.
fn needs_patch(task: &Task) -> bool {
    task.kind == "Custom" && task.params.contains_key("maacpfs")
}

/// The numbers below are levels (`Library::level`): what a library of ours can do, counted on also when the patch
/// number starts again at 1 for a new MAA release. For MAA v6.23.5 they are its patch numbers.
///
/// The first level that knows `bonus_only` of 库存合成 (仅在有对应加成干员时加工).
pub const BONUS_ONLY_SINCE: u32 = 4;

/// The first level that knows the kind `elite` of 库存合成's items (a 精英材料 below purple, which only
/// 自定义材料 asks for).
pub const ELITE_KIND_SINCE: u32 = 4;

/// The first level that has the look before a task (`maacpfs.clear`).
pub const CLEAR_SINCE: u32 = 5;

/// The first level of our library that has 紫票商店 (`maacpfs.shop`). A library of ours from before it refuses the key,
/// and MaaCore's line for that names only the params.
pub const SHOP_SINCE: u32 = 6;

fn is_shop(task: &Task) -> bool {
    task.kind == "Custom" && task.params.get("maacpfs").is_some_and(|ours| ours.get("shop").is_some())
}

/// The look before a task, as a task of its own for MaaCore: our code in the library looks at the screen once and, on
/// a page without a back arrow, taps the X of a popup that was left open (an event's rewards after 领取奖励, an
/// announcement). It starts nothing, logs in nowhere and leaves a page with a back arrow as it is.
const CLEAR_PARAMS: &str = r#"{"task_names":["MiniGame@MaterialSynthesis@Begin"],"maacpfs":{"clear":true}}"#;

/// Whether the look goes before this task of a list run (`Plan::looks`; a run started by hand for one thing has none).
/// It does before the daily tasks, which find their own way from the main screen, where a popup stops them: MaaCore's
/// way in knows the back arrow, not a popup. It goes before nothing else (the user's choice, 2026-12-28): not before
/// 开始唤醒, which closes popups itself, 关闭游戏, the three that go on with a game of their own (自动肉鸽, 生息演算,
/// 卫戍协议), and the tasks that start on a page the user opened, where an X may belong to that page (自动战斗 in its
/// three kinds, 自定任务 and 合成数量 from a list of before they had their own pages).
fn clears_before(task: &Task) -> bool {
    match task.kind.as_str() {
        "Fight" | "Infrast" | "Recruit" | "Mall" | "Award" | "Depot" | "OperBox" | "OperProgress" => true,
        "Custom" => task.params.get("maacpfs").is_some_and(|ours| ours.get("stock").is_some()),
        _ => false,
    }
}

/// The task as the loaded library takes it. A library of our patch from before `bonus_only` refuses a task with that
/// key, and with it the whole run, so the key is left out for it and 库存合成 crafts as it did (the server's log says
/// so). One from before the kind `elite` refuses that name; it knows the items of the workshop's 精英材料 list as `gold`
/// and `purple`, which it treats alike, so `elite` goes to it as `purple` and the item is found and crafted the same.
/// Everything else goes as it is.
fn for_level(task: &Task, level: u32) -> Task {
    let mut task = task.clone();
    if needs_patch(&task)
        && let Some(stock) = task.params.get_mut("maacpfs").and_then(|ours| ours.get_mut("stock")).and_then(Value::as_object_mut)
    {
        if level < BONUS_ONLY_SINCE {
            stock.remove("bonus_only");
        }
        if level < ELITE_KIND_SINCE {
            for item in stock.get_mut("items").and_then(Value::as_object_mut).into_iter().flat_map(|items| items.values_mut()) {
                if item["kind"] == "elite" {
                    item["kind"] = Value::from("purple");
                }
            }
        }
    }
    task
}

fn load(plan: &Plan) -> Result<Arc<Library>, Failure> {
    if let Some(folder) = plan.library.parent() {
        crate::platform::find_libraries_in(folder).map_err(|error| Failure { code: exit::NOT_LOADED, why: format!("{}: {error}", folder.display()) })?;
    }
    // Safety: the server names MaaCore's library here, from its own installation folder.
    let library = unsafe { Library::load(&plan.library) }.map_err(failure(exit::NOT_LOADED))?;
    std::fs::create_dir_all(&plan.user_dir).map_err(|error| Failure { code: exit::NOT_LOADED, why: format!("{}: {error}", plan.user_dir.display()) })?;
    library.set_user_dir(&plan.user_dir).map_err(failure(exit::NOT_LOADED))?;
    match &plan.gpu_ocr {
        Some(gpu) => library.set_static_option(StaticOption::GpuOcr, gpu),
        None => library.set_static_option(StaticOption::CpuOcr, "1"),
    }
    .map_err(failure(exit::NOT_LOADED))?;
    for folder in &plan.resources {
        library.load_resource(folder).map_err(failure(exit::NOT_LOADED))?;
    }
    Ok(Arc::new(library))
}

fn new_assistant(library: Arc<Library>, shared: &Arc<Shared>, out: &Out) -> maacpfs_core::Result<Assistant> {
    let (shared, out) = (Arc::downgrade(shared), out.clone());
    Assistant::new(library, move |code, details| {
        let details = serde_json::from_str(details).unwrap_or_else(|_| Value::String(details.to_owned()));
        if let Some(shared) = shared.upgrade() {
            // A look before a task shows in the log only by what its own line says it did.
            if (msg::TASK_CHAIN_ERROR..msg::REPORT_REQUEST).contains(&code) && code != msg::SUB_TASK_EXTRA_INFO && details["taskid"].as_i64().is_some_and(|number| shared.looks.lock().unwrap_or_else(PoisonError::into_inner).contains(&number)) {
                return;
            }
            match code {
                msg::TASK_CHAIN_ERROR => shared.task_error.store(true, Ordering::SeqCst),
                msg::CONNECTION_INFO if details["what"] == "UnsupportedResolution" => shared.refused.store(true, Ordering::SeqCst),
                _ => {}
            }
        }
        out.send(FromWorker::Msg { code, details });
    })
}

fn set_options(assistant: &Assistant, options: &InstanceOptions, connection: &Connection) -> maacpfs_core::Result<()> {
    let flag = |value: bool| if value { "1" } else { "0" };
    let touch_mode = if matches!(connection, Connection::PlayCover { .. }) { Some("MacPlayTools") } else { options.touch_mode.as_deref() };
    if let Some(mode) = touch_mode {
        assistant.set_option(InstanceOption::TouchMode, mode)?;
    }
    for (option, value) in [(InstanceOption::DeploymentWithPause, options.deployment_with_pause), (InstanceOption::AdbLiteEnabled, options.adb_lite_enabled), (InstanceOption::KillAdbOnExit, options.kill_adb_on_exit)] {
        if let Some(value) = value {
            assistant.set_option(option, flag(value))?;
        }
    }
    if let Some(client) = &options.client_type {
        assistant.set_option(InstanceOption::ClientType, client)?;
    }
    Ok(())
}

fn connect(assistant: &Assistant, connection: &Connection) -> maacpfs_core::Result<()> {
    match connection {
        Connection::Adb { adb_path, address, config, .. } => assistant.connect(&command_word(adb_path), address, config),
        Connection::PlayCover { address, config } => assistant.connect("", address, config),
        #[cfg(windows)]
        Connection::Window { window, screencap, mouse, keyboard } => unsafe { assistant.attach_window(*window as usize as *mut _, *screencap, *mouse, *keyboard) },
        #[cfg(not(windows))]
        Connection::Window { .. } => Err(maacpfs_core::Error::Refused("the window (only on Windows)".into())),
    }
}

/// MaaCore puts the adb path and the device address as they are into its adb commands, on Linux and macOS a line for
/// `sh`. A path with a space needs quoting there: the adb MaaCPFS downloads on a Mac lies under "Application Support".
#[cfg(unix)]
fn command_word(path: &str) -> std::borrow::Cow<'_, str> {
    if !path.is_empty() && path.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_./-+:@%,=".contains(&byte)) { path.into() } else { format!("'{}'", path.replace('\'', r"'\''")).into() }
}

/// Windows starts the program itself, without a shell.
#[cfg(not(unix))]
fn command_word(path: &str) -> std::borrow::Cow<'_, str> {
    path.into()
}

/// An adb serial or `host:port`: one word in any of those commands.
fn adb_address(address: &str) -> bool {
    address.chars().all(|letter| letter.is_alphanumeric() || "._-:[]%".contains(letter))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn task(kind: &str, params: Value) -> Task {
        Task { id: "a".into(), kind: kind.into(), name: String::new(), params: params.as_object().cloned().unwrap_or_default() }
    }

    #[test]
    fn a_library_from_before_the_byproduct_check_gets_no_key_it_would_refuse() {
        let stock = task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"stock": {"items": {}, "wants": [], "bonus_only": true}}}));
        let without = json!({"items": {}, "wants": []});
        for patch in [1, 3] {
            assert_eq!(for_level(&stock, patch).params["maacpfs"]["stock"], without, "patch {patch}");
        }
        for patch in [BONUS_ONLY_SINCE, 9] {
            assert_eq!(for_level(&stock, patch).params, stock.params, "patch {patch}");
        }
        // Nothing else is touched: 合成数量, and a task of MAA's own with a key of that name.
        let count = task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"count": 5}}));
        let own = task("Fight", json!({"stage": "1-7", "bonus_only": true}));
        for other in [&count, &own] {
            assert_eq!(for_level(other, 3).params, other.params);
        }
    }

    /// A 精英材料 below purple (自定义材料) has the kind `elite`, which a library before patch 4 refuses: it gets the
    /// name it has for the items of that list.
    #[test]
    fn a_library_from_before_the_kind_elite_gets_a_name_it_knows() {
        let items = |lower: &str| json!({"30013": {"kind": lower, "recipe": {"30012": 5}}, "30012": {"kind": "other"}, "30014": {"kind": "purple", "recipe": {"30013": 4}}, "3303": {"kind": "skill"}});
        let stock = task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"stock": {"items": items("elite"), "wants": [{"id": "30013", "target": 5}]}}}));
        for patch in [1, 3] {
            let sent = for_level(&stock, patch);
            assert_eq!(sent.params["maacpfs"]["stock"]["items"], items("purple"), "patch {patch}");
            assert_eq!(sent.params["maacpfs"]["stock"]["wants"], stock.params["maacpfs"]["stock"]["wants"]);
        }
        for patch in [ELITE_KIND_SINCE, 9] {
            assert_eq!(for_level(&stock, patch).params, stock.params, "patch {patch}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_shell_reads_the_adb_path_as_one_word() {
        assert_eq!(command_word("adb"), "adb");
        assert_eq!(command_word("/usr/lib/android-sdk/platform-tools/adb"), "/usr/lib/android-sdk/platform-tools/adb");
        for path in ["/Users/a/Library/Application Support/MaaCPFS/tools/platform-tools/adb", "/home/it's $HOME/(x)/adb", "/srv/模拟器/adb"] {
            let out = std::process::Command::new("sh").args(["-c", &format!("printf %s {}", command_word(path))]).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), path);
        }
    }

    #[test]
    fn device_addresses_are_one_word() {
        for address in ["127.0.0.1:5555", "emulator-5554", "[fe80::1%en0]:5555", "adb-R58M123-abc._adb-tls-connect._tcp", ""] {
            assert!(adb_address(address), "{address}");
        }
        for address in ["127.0.0.1:5555 x", "a;b", "$(x)", "a|b", "a&b", "a>b", "a`b`", "a\nb", "a'b", "a\"b"] {
            assert!(!adb_address(address), "{address}");
        }
    }

    #[test]
    fn the_look_for_a_popup_goes_before_the_tasks_that_find_their_own_way_in() {
        let stock = task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"stock": {"items": {}, "wants": []}}}));
        for kind in ["Fight", "Infrast", "Recruit", "Mall", "Award", "Depot", "OperBox", "OperProgress"] {
            assert!(clears_before(&task(kind, json!({}))), "{kind}");
        }
        assert!(clears_before(&stock), "库存合成");
        // 开始唤醒 closes popups itself; 自动肉鸽, 生息演算 and 卫戍协议 go on with a game of their own; the others start on
        // a page the user opened, which may have an X of its own.
        let count = task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"count": 5}}));
        let niuza = task("Custom", json!({"task_names": ["MiniGame@SecretFront@Begin"]}));
        for other in [&count, &niuza] {
            assert!(!clears_before(other));
        }
        for kind in ["StartUp", "CloseDown", "Roguelike", "Reclamation", "StrongholdProtocol", "Copilot", "SSSCopilot", "ParadoxCopilot", "SingleStep", "VideoRecognition", "SwitchTheme"] {
            assert!(!clears_before(&task(kind, json!({}))), "{kind}");
        }
        // What MaaCore gets for it is what the library reads.
        let sent: Value = serde_json::from_str(CLEAR_PARAMS).unwrap();
        assert_eq!(sent, json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"clear": true}}));
        assert!(needs_patch(&task("Custom", sent)), "MAA's own MaaCore would craft with it");
    }

    #[test]
    fn only_crafting_tasks_need_the_patch() {
        assert!(needs_patch(&task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"], "maacpfs": {"count": 2}}))));
        assert!(!needs_patch(&task("Custom", json!({"task_names": ["MiniGame@MaterialSynthesis@Begin"]}))));
        assert!(!needs_patch(&task("Fight", json!({"maacpfs": {}}))));
    }
}
