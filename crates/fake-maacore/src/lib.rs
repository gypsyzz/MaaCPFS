//! A stand-in for MaaCore, for the tests of the worker and the engine on every system: it exports the public interface,
//! writes every call to `calls.log` in the user folder and runs each task as the task's params say.
//!
//! Task params it understands: `messages` (a list of `[number, details]` sent as callbacks), `sleep_ms` (how long the
//! task takes; a stop ends it early), `error` (the task ends with TaskChainError), `crash` (the process aborts), `print` (a
//! line on stdout), `hang_on_stop` (a stop does not return) and `spawn` (a command that keeps running in the background).
//! The task type `Unknown` is refused, the address `nowhere` cannot be connected to, `late`
//! only at the third try, and `size-<width>x<height>` is a device of that resolution.

use std::{
    ffi::{CStr, c_char, c_void},
    io::Write,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

type Callback = unsafe extern "system" fn(i32, *const c_char, *mut c_void);

static USER_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

struct Core {
    callback: Callback,
    argument: usize,
    tasks: Mutex<Vec<(i32, String, Value)>>,
    connected: AtomicBool,
    tries: AtomicU32,
    /// The number of the last task; MaaCore never uses one twice.
    numbers: AtomicI32,
    running: AtomicBool,
    stop: AtomicBool,
    hang: AtomicBool,
}

impl Core {
    fn send(&self, message: i32, details: Value) {
        let text = std::ffi::CString::new(details.to_string()).unwrap();
        unsafe { (self.callback)(message, text.as_ptr(), self.argument as *mut c_void) };
    }

    #[expect(clippy::zombie_processes, reason = "left running on purpose: the engine has to end it")]
    fn run(&self) {
        let tasks = std::mem::take(&mut *self.tasks.lock().unwrap());
        for (id, kind, params) in tasks {
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            let chain = |what: i32| self.send(what, json!({"taskchain": kind, "taskid": id, "uuid": "fake"}));
            chain(10001);
            for message in params["messages"].as_array().into_iter().flatten() {
                self.send(message[0].as_i64().unwrap() as i32, message[1].clone());
            }
            if let Some(line) = params["print"].as_str() {
                println!("{line}");
            }
            if let Some(command) = params["spawn"].as_array() {
                let words: Vec<&str> = command.iter().filter_map(Value::as_str).collect();
                let child = std::process::Command::new(words[0]).args(&words[1..]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
                log(&format!("spawned {}", child.id()));
            }
            if params["crash"] == json!(true) {
                std::process::abort();
            }
            self.hang.store(params["hang_on_stop"] == json!(true), Ordering::SeqCst);
            let until = Instant::now() + Duration::from_millis(params["sleep_ms"].as_u64().unwrap_or(0));
            let mut ticks = 0;
            while Instant::now() < until && !self.stop.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
                ticks += 1;
                if ticks % 10 == 0 {
                    self.send(20001, json!({"taskchain": kind, "taskid": id, "subtask": "ProcessTask", "details": {"task": "Tick", "exec_times": ticks / 10}}));
                }
            }
            if self.stop.load(Ordering::SeqCst) {
                chain(10004);
                break;
            }
            chain(if params["error"] == json!(true) { 10000 } else { 10002 });
        }
        if !self.stop.load(Ordering::SeqCst) {
            self.send(3, json!({"taskchain": "", "uuid": "fake", "finished_tasks": []}));
        }
        self.running.store(false, Ordering::SeqCst);
    }
}

fn log(line: &str) {
    if let Some(folder) = USER_DIR.lock().unwrap().as_ref() {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("calls.log")).unwrap();
        writeln!(file, "{line}").unwrap();
    }
}

unsafe fn string(value: *const c_char) -> String {
    unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned()
}

unsafe fn core<'a>(handle: *mut c_void) -> &'a Arc<Core> {
    unsafe { &*handle.cast::<Arc<Core>>() }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstSetUserDir(path: *const c_char) -> u8 {
    *USER_DIR.lock().unwrap() = Some(PathBuf::from(unsafe { string(path) }));
    log("user_dir");
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstLoadResource(path: *const c_char) -> u8 {
    let folder = PathBuf::from(unsafe { string(path) }).join("resource");
    log(&format!("resource {}", folder.display()));
    u8::from(folder.is_dir())
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstSetStaticOption(key: i32, value: *const c_char) -> u8 {
    log(&format!("static {key}={}", unsafe { string(value) }));
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstSetConnectionExtras(name: *const c_char, extras: *const c_char) {
    log(&format!("extras {} {}", unsafe { string(name) }, unsafe { string(extras) }));
}

#[unsafe(no_mangle)]
extern "system" fn AsstGetVersion() -> *const c_char {
    c"v0.0.0-fake".as_ptr()
}

#[unsafe(no_mangle)]
extern "system" fn AsstGetNullSize() -> u64 {
    u64::MAX
}

#[unsafe(no_mangle)]
extern "system" fn AsstMaaCPFSPatch() -> u32 {
    7
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstCreateEx(callback: Callback, argument: *mut c_void) -> *mut c_void {
    let core = Core { callback, argument: argument as usize, tasks: Mutex::default(), connected: AtomicBool::new(false), tries: AtomicU32::new(0), numbers: AtomicI32::new(0), running: AtomicBool::new(false), stop: AtomicBool::new(false), hang: AtomicBool::new(false) };
    Box::into_raw(Box::new(Arc::new(core))).cast()
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstDestroy(handle: *mut c_void) {
    let core = unsafe { Box::from_raw(handle.cast::<Arc<Core>>()) };
    core.stop.store(true, Ordering::SeqCst);
    while core.running.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(5));
    }
    log("destroy");
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstSetInstanceOption(_: *mut c_void, key: i32, value: *const c_char) -> u8 {
    log(&format!("option {key}={}", unsafe { string(value) }));
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstAsyncConnect(handle: *mut c_void, adb: *const c_char, address: *const c_char, config: *const c_char, _: u8) -> i32 {
    let core = unsafe { core(handle) };
    let address = unsafe { string(address) };
    log(&format!("connect {} {address} {}", unsafe { string(adb) }, unsafe { string(config) }));
    let tries = core.tries.fetch_add(1, Ordering::SeqCst) + 1;
    // `size-1600x1000`: a device with this resolution, taken or refused as MaaCore does.
    let size: Option<(i64, i64)> = address.strip_prefix("size-").and_then(|size| size.split_once('x')).and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    let refused = size.is_some_and(|(width, height)| width < 1280 || height < 720 || width * 9 != height * 16);
    if let Some((width, height)) = size {
        let (what, why) = if refused { ("UnsupportedResolution", "Not 16:9") } else { ("ResolutionInfo", "Normal") };
        core.send(2, json!({"uuid": "fake", "what": what, "why": why, "details": {"width": width, "height": height}}));
    }
    if refused || address == "nowhere" || (address == "late" && tries < 3) {
        core.send(2, json!({"what": "ConnectFailed", "why": "ConnectFailed", "uuid": "", "details": {"adb": "adb", "address": address, "config": ""}}));
    } else {
        core.connected.store(true, Ordering::SeqCst);
        core.send(2, json!({"what": "Connected", "uuid": "fake", "details": {}}));
    }
    1
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "system" fn AsstAsyncAttachWindow(handle: *mut c_void, window: *mut c_void, screencap: u64, mouse: u64, keyboard: u64, _: u8) -> i32 {
    log(&format!("window {} {screencap} {mouse} {keyboard}", window as usize));
    unsafe { core(handle) }.connected.store(true, Ordering::SeqCst);
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstConnected(handle: *mut c_void) -> u8 {
    u8::from(unsafe { core(handle) }.connected.load(Ordering::SeqCst))
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstAppendTask(handle: *mut c_void, kind: *const c_char, params: *const c_char) -> i32 {
    let (kind, params) = (unsafe { string(kind) }, unsafe { string(params) });
    log(&format!("task {kind} {params}"));
    let Ok(params) = serde_json::from_str(&params) else { return 0 };
    if kind == "Unknown" {
        return 0;
    }
    let core = unsafe { core(handle) };
    let id = core.numbers.fetch_add(1, Ordering::SeqCst) + 1;
    core.tasks.lock().unwrap().push((id, kind, params));
    id
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstSetTaskParams(_: *mut c_void, id: i32, params: *const c_char) -> u8 {
    log(&format!("params {id} {}", unsafe { string(params) }));
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstStart(handle: *mut c_void) -> u8 {
    let core = Arc::clone(unsafe { core(handle) });
    log("start");
    // A list ended by a stop can be followed by another one, as with MaaCore.
    core.stop.store(false, Ordering::SeqCst);
    core.running.store(true, Ordering::SeqCst);
    thread::spawn(move || core.run());
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstStop(handle: *mut c_void) -> u8 {
    let core = unsafe { core(handle) };
    log("stop");
    while core.hang.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(50));
    }
    core.stop.store(true, Ordering::SeqCst);
    while core.running.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(5));
    }
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstBackToHome(_: *mut c_void) -> u8 {
    log("back_to_home");
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstRunning(handle: *mut c_void) -> u8 {
    u8::from(unsafe { core(handle) }.running.load(Ordering::SeqCst))
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstAsyncClick(_: *mut c_void, x: i32, y: i32, _: u8) -> i32 {
    log(&format!("click {x} {y}"));
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstAsyncScreencap(_: *mut c_void, _: u8) -> i32 {
    log("screencap");
    1
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstGetImage(_: *mut c_void, buffer: *mut c_void, size: u64) -> u64 {
    let picture = b"\x89PNG fake";
    if (size as usize) < picture.len() {
        return u64::MAX;
    }
    unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), buffer.cast(), picture.len()) };
    picture.len() as u64
}

#[unsafe(no_mangle)]
unsafe extern "system" fn AsstGetUUID(_: *mut c_void, buffer: *mut c_char, _: u64) -> u64 {
    unsafe { std::ptr::copy_nonoverlapping(c"fake".as_ptr(), buffer, 4) };
    4
}
