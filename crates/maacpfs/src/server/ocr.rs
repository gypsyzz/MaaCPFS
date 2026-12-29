//! 测试 OCR 兼容性 of 设置 → 性能设置 (`POST /api/ocr-test`): MaaCore reads the test pictures of its resource with the
//! GPU of a profile's saved settings, in a process of its own (`maacpfs ocr-test`, `crate::ocrtest`), and the answer is
//! the verdict as MAA's GUI judges it. One test at a time for the server, whatever the user; at any time otherwise, as
//! in MAA, also during a run.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{Child, Command},
    sync::mpsc,
    time::{Instant, sleep_until, timeout},
};

use super::{
    app::App,
    error::{ApiError, ApiResult},
    install, render, resource,
};
use crate::{
    ocrtest::{self, Ended},
    platform::ProcessTree,
};

/// The list of pictures and what stands in them, in a resource folder.
const MANIFEST: &str = "ocr_compat/cases.json";
/// MaaCore's models for reading text, in a resource folder.
const MODELS: &str = "PaddleOCR";
/// The test's own folders in `<data>/cache/`.
const FOLDER_PREFIX: &str = "ocr-test-";
/// How long the end of its output is waited for once the process has ended, and the process once it was ended.
const DRAIN: Duration = Duration::from_secs(3);
/// What is kept of the process's error output: its end.
const ERROR_OUTPUT: usize = 4000;

pub const BUSY: &str = "an OCR test is already running; try again when it has ended";

/// The data folders whose test is running: one at a time for a server.
static RUNNING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Held while a test runs.
struct Running(PathBuf);

impl Running {
    fn take(data: &Path) -> ApiResult<Self> {
        let mut running = RUNNING.lock().expect("ocr test lock");
        if running.iter().any(|folder| folder == data) {
            return Err(ApiError::conflict(BUSY));
        }
        running.push(data.to_owned());
        Ok(Self(data.to_owned()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.lock().expect("ocr test lock").retain(|folder| *folder != self.0);
    }
}

/// What the test asks of MaaCore's computing: `cpu` without a GPU, else the backend of the settings (`auto`,
/// `directml`, `webgpu`).
fn requested(config: &Value, gpu: Option<&str>) -> &'static str {
    match (gpu, config["static_options"]["gpu_backend"].as_str()) {
        (None, _) => "cpu",
        (Some(_), Some("directml")) => "directml",
        (Some(_), Some("webgpu")) => "webgpu",
        (Some(_), _) => "auto",
    }
}

/// A report for a test that never got to MaaCore, in the shape of `ocrtest::report`.
fn without_child(verdict: &str, message: String, requested: &str) -> Value {
    let mut report = ocrtest::report(&[], &[], Ended::Exit(None), requested);
    report["verdict"] = verdict.into();
    report["message"] = message.into();
    report
}

/// The test with the settings `config` (the profile's saved ones), within `ocrtest::LIMIT`.
pub async fn test(app: &Arc<App>, config: &Value) -> ApiResult<Value> {
    test_within(app, config, ocrtest::LIMIT).await
}

/// As `test`, with another time limit (the tests' own).
pub async fn test_within(app: &Arc<App>, config: &Value, limit: Duration) -> ApiResult<Value> {
    let installed = install::installed(&app.data).ok_or_else(install::not_installed)?;
    let _running = Running::take(&app.data)?;
    // An update waits until the library and the pictures are no longer read.
    let _held = app.install.share()?;
    let client_type = config["client_type"].as_str().unwrap_or("Official").to_owned();
    let gpu = render::gpu_selector(config);
    let requested = requested(config, gpu.as_deref());
    // Of the resource folders the last one with the pictures and the models: MaaCore takes both from one folder, and
    // the folders of the later updates hold no models.
    let Some(folder) = resource::dirs(&installed.installation).into_iter().rev().find(|folder| folder.join(MANIFEST).is_file() && folder.join(MODELS).is_dir()) else {
        return Ok(without_child("not_available", format!("the installed MaaCore {} has no {MANIFEST} in its resource", installed.version), requested));
    };
    let manifest = match std::fs::read(folder.join(MANIFEST)).map_err(|error| error.to_string()).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).map_err(|error| error.to_string())) {
        Ok(manifest) => manifest,
        Err(error) => return Ok(without_child("setup_error", format!("{}: {error}", folder.join(MANIFEST).display()), requested)),
    };
    let cases = ocrtest::cases(&manifest, &client_type);
    if cases.is_empty() {
        return Ok(without_child("setup_error", format!("{MANIFEST} has no picture for the client type {client_type}"), requested));
    }

    let cache = app.data.join("cache");
    forget_earlier(&cache);
    let work = match std::fs::create_dir_all(&cache).and_then(|()| tempfile::Builder::new().prefix(FOLDER_PREFIX).tempdir_in(&cache)) {
        Ok(work) => work,
        Err(error) => return Ok(without_child("setup_error", format!("no folder for the test in {}: {error}", cache.display()), requested)),
    };
    let user_dir = work.path().join("core");
    let request = ocrtest::Request { library: installed.library.clone(), user_dir: user_dir.clone(), gpu, core: ocrtest::core_request(&folder, &client_type, &cases) };
    let request_file = work.path().join("request.json");
    if let Err(error) = std::fs::write(&request_file, serde_json::to_vec(&request).unwrap_or_default()) {
        return Ok(without_child("setup_error", format!("the request {}: {error}", request_file.display()), requested));
    }

    let mut command = Command::new(&app.program);
    command.arg("ocr-test").arg(&request_file).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // Its own process group; on Windows without a console window.
    ProcessTree::prepare(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(without_child("setup_error", format!("cannot start {}: {error}", app.program.display()), requested)),
    };
    let tree = ProcessTree::of(&child).ok();
    let (events, ended, errors) = watch(&mut child, tree.as_ref(), limit).await;

    let mut report = ocrtest::report(&cases, &events, ended, requested);
    if report["message"].as_str().is_none_or(str::is_empty) {
        let message = match report["verdict"].as_str() {
            Some("timed_out") => format!("no answer within {} s", limit.as_secs_f32()),
            Some("crashed") => errors.trim().to_owned(),
            Some("setup_error") => core_errors(&user_dir).unwrap_or_else(|| "MaaCore stopped before it read the first picture".to_owned()),
            _ => String::new(),
        };
        report["message"] = message.into();
    }
    // The folder goes with `work`; one that cannot be removed yet is removed by the next test.
    drop(work);
    Ok(report)
}

/// The process's JSON objects, one a line (other lines are MaaCore's own and left out), how it ended, and the end of
/// its error output. Ended by force after `limit`; what it started ends with it.
async fn watch(child: &mut Child, tree: Option<&ProcessTree>, limit: Duration) -> (Vec<Value>, Ended, String) {
    let (said, mut lines) = mpsc::unbounded_channel();
    if let Some(output) = child.stdout.take() {
        tokio::spawn(async move {
            let mut reader = BufReader::new(output);
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).await.is_ok_and(|read| read > 0) {
                if let Ok(event @ Value::Object(_)) = serde_json::from_slice::<Value>(&line) {
                    let _ = said.send(event);
                }
                line.clear();
            }
        });
    }
    let errors = child.stderr.take().map(|output| {
        tokio::spawn(async move {
            let (mut reader, mut kept, mut chunk) = (output, Vec::new(), [0u8; 4096]);
            while let Ok(read @ 1..) = reader.read(&mut chunk).await {
                kept.extend_from_slice(&chunk[..read]);
                if kept.len() > 2 * ERROR_OUTPUT {
                    kept.drain(..kept.len() - ERROR_OUTPUT);
                }
            }
            let start = kept.len().saturating_sub(ERROR_OUTPUT);
            String::from_utf8_lossy(&kept[start..]).into_owned()
        })
    });

    let mut events = Vec::new();
    let deadline = Instant::now() + limit;
    let ended = loop {
        tokio::select! {
            Some(event) = lines.recv() => events.push(event),
            status = child.wait() => break Ended::Exit(status.ok().and_then(|status| status.code())),
            () = sleep_until(deadline) => break Ended::TimedOut,
        }
    };
    match tree {
        Some(tree) => tree.kill(),
        None => {
            let _ = child.start_kill();
        }
    }
    if ended == Ended::TimedOut {
        let _ = timeout(DRAIN, child.wait()).await;
    }
    // What it printed before it ended, until its output closes.
    let drain = Instant::now() + DRAIN;
    while let Ok(Some(event)) = tokio::time::timeout_at(drain, lines.recv()).await {
        events.push(event);
    }
    let errors = match errors {
        Some(task) => timeout(DRAIN, task).await.ok().and_then(Result::ok).unwrap_or_default(),
        None => String::new(),
    };
    (events, ended, errors)
}

/// The errors in MaaCore's log of this test, its last few.
fn core_errors(user_dir: &Path) -> Option<String> {
    let log = std::fs::read(user_dir.join("debug/asst.log")).ok()?;
    let log = String::from_utf8_lossy(&log);
    let errors: Vec<&str> = log.lines().filter(|line| line.contains("[ERR]")).collect();
    (!errors.is_empty()).then(|| errors[errors.len().saturating_sub(3)..].join("\n"))
}

/// The folders of earlier tests that could not be removed then (a process that held on to its log).
fn forget_earlier(cache: &Path) {
    for entry in std::fs::read_dir(cache).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(FOLDER_PREFIX) && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_asked_of_maacore_s_computing() {
        let config = |gpu: Value, backend: &str| json!({"static_options": {"gpu_ocr": gpu, "gpu_backend": backend}});
        let asked = |config: &Value| requested(config, render::gpu_selector(config).as_deref());
        assert_eq!(asked(&config(Value::Null, "webgpu")), "cpu");
        assert_eq!(asked(&config(json!(0), "auto")), "auto");
        assert_eq!(asked(&config(json!(1), "directml")), "directml");
        assert_eq!(asked(&config(json!(0), "webgpu")), "webgpu");
        assert_eq!(asked(&json!({"static_options": {"gpu_ocr": 0}})), "auto");
        let report = without_child("not_available", "old".into(), "cpu");
        assert_eq!((report["verdict"].clone(), report["message"].clone(), report["total"].clone(), report["exit_code"].clone()), (json!("not_available"), json!("old"), json!(0), Value::Null));
    }

    #[test]
    fn one_test_at_a_time_for_a_data_folder() {
        let first = Running::take(Path::new("/data/one")).unwrap();
        assert_eq!(Running::take(Path::new("/data/one")).err().unwrap().message, BUSY);
        let other = Running::take(Path::new("/data/two")).unwrap();
        drop(first);
        assert!(Running::take(Path::new("/data/one")).is_ok());
        drop(other);
    }
}
