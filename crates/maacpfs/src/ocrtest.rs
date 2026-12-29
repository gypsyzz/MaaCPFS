//! 测试 OCR 兼容性 of 设置 → 性能设置, as MAA's GUI has it since v6.24.0-beta.1 (its `OcrCompatTestService.cs`): MaaCore reads
//! the test pictures that come with its resource (`resource/ocr_compat/`) on the GPU and with the backend of the
//! settings, and what it read is compared here with what stands in the pictures. MaaCore does the reading in a process
//! of its own (`maacpfs ocr-test <request file>`, `child`), because a graphics card or its driver may hang or crash
//! there; the server starts that process, waits for it at most `LIMIT` and judges what it printed (`report`).

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use maacpfs_core::{Library, StaticOption};

/// How long the reading may take, as in MAA's GUI.
pub const LIMIT: Duration = Duration::from_secs(60);

/// The child's exit codes: MAA's own for its test process, and one more for a MaaCore from before the check.
pub mod exit {
    pub const READ: u8 = 0;
    pub const NOT_READ: u8 = 1;
    pub const BAD_REQUEST: u8 = 2;
    pub const NO_GPU: u8 = 3;
    pub const FAILED: u8 = 4;
    pub const NO_CHECK: u8 = 5;
}

/// What the server hands the child, in a file.
#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub library: PathBuf,
    /// MaaCore's own folder for this one test: its log goes there.
    pub user_dir: PathBuf,
    /// The GPU as MaaCore's static option takes it (`0`, `webgpu:0`); none: the CPU.
    pub gpu: Option<String>,
    /// What MaaCore's `AsstEvalOcr` gets.
    pub core: Value,
}

/// One picture and what stands in it (`resource/ocr_compat/cases.json`).
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub id: String,
    pub image: String,
    pub roi: Option<Vec<i64>>,
    pub use_char_model: bool,
    pub without_det: bool,
    pub min_score: f64,
    pub expected: Vec<String>,
}

/// The cases of MAA's list for a client type: those for every client and those that name it.
pub fn cases(manifest: &Value, client_type: &str) -> Vec<Case> {
    let fits = |case: &Value| case["clients"].as_array().is_none_or(|clients| clients.is_empty() || clients.iter().filter_map(Value::as_str).any(|client| client.eq_ignore_ascii_case("all") || client.eq_ignore_ascii_case(client_type)));
    let texts = |case: &Value| case["expected_texts"].as_array().into_iter().flatten().filter_map(|text| text.as_str().map(str::to_owned)).collect();
    manifest["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|case| fits(case))
        .filter_map(|case| {
            Some(Case {
                id: case["id"].as_str()?.to_owned(),
                image: case["image"].as_str()?.to_owned(),
                roi: case["roi"].as_array().filter(|roi| roi.len() == 4).map(|roi| roi.iter().filter_map(Value::as_i64).collect::<Vec<_>>()).filter(|roi| roi.len() == 4),
                use_char_model: case["use_char_model"] == true,
                without_det: case["without_det"] == true,
                min_score: case["min_score"].as_f64().unwrap_or(0.8),
                expected: texts(case),
            })
        })
        .collect()
}

/// What MaaCore is asked: the resource folder with the models and the pictures, the client type whose models count
/// (none for the Chinese clients), and the cases.
pub fn core_request(resource: &Path, client_type: &str, cases: &[Case]) -> Value {
    let cases: Vec<Value> = cases
        .iter()
        .map(|case| {
            let mut item = json!({"id": case.id, "image": case.image, "use_char_model": case.use_char_model, "without_det": case.without_det});
            if let Some(roi) = &case.roi {
                item["roi"] = json!(roi);
            }
            item
        })
        .collect();
    let mut request = json!({"resource_dir": resource.to_string_lossy(), "cases": cases});
    if !matches!(client_type, "Official" | "Bilibili" | "") {
        request["global_client"] = json!(client_type);
    }
    request
}

fn say(event: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{event}");
    let _ = out.flush();
}

/// `maacpfs ocr-test <request file>`: loads MaaCore, lets it read the pictures and prints what it says, one JSON object
/// a line: `{"type": "item" | "summary", "details": …}` as MaaCore reports them, `{"type": "done", "ok": …}` at the
/// end, `{"type": "error", "message": …}` when it did not get that far.
pub fn child(request_file: &Path) -> i32 {
    let failed = |code: u8, message: String| {
        say(&json!({"type": "error", "message": message}));
        i32::from(code)
    };
    let request: Request = match std::fs::read(request_file).map_err(|error| error.to_string()).and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string())) {
        Ok(request) => request,
        Err(error) => return failed(exit::BAD_REQUEST, format!("the request {}: {error}", request_file.display())),
    };
    // As the worker: what MaaCore and its libraries load by name later (on Windows) comes from MaaCore's folder too, so
    // that the test reads with the libraries a run uses.
    if let Some(folder) = request.library.parent()
        && let Err(error) = crate::platform::find_libraries_in(folder)
    {
        return failed(exit::FAILED, format!("{}: {error}", folder.display()));
    }
    // SAFETY: the file is the MaaCore the server found installed.
    let library = match unsafe { Library::load(&request.library) } {
        Ok(library) => library,
        Err(error) => return failed(exit::FAILED, error.to_string()),
    };
    let _ = std::fs::create_dir_all(&request.user_dir);
    if let Err(error) = library.set_user_dir(&request.user_dir) {
        return failed(exit::FAILED, error.to_string());
    }
    match &request.gpu {
        Some(gpu) => {
            if let Err(error) = library.set_static_option(StaticOption::GpuOcr, gpu) {
                return failed(exit::NO_GPU, error.to_string());
            }
        }
        None => {
            let _ = library.set_static_option(StaticOption::CpuOcr, "");
        }
    }
    let read = library.eval_ocr(&request.core.to_string(), |_, payload| {
        let Ok(message) = serde_json::from_str::<Value>(payload) else { return };
        let kind = match message["what"].as_str() {
            Some("OcrEvalItem") => "item",
            Some("OcrEvalSummary") => "summary",
            _ => return,
        };
        say(&json!({"type": kind, "details": message["details"]}));
    });
    match read {
        None => failed(exit::NO_CHECK, format!("MaaCore {} has no check of its text recognition", library.version())),
        Some(Err(error)) => failed(exit::FAILED, error.to_string()),
        Some(Ok(ok)) => {
            say(&json!({"type": "done", "ok": ok}));
            i32::from(if ok { exit::READ } else { exit::NOT_READ })
        }
    }
}

/// A text without its white space, as MAA compares them.
fn bare(text: &str) -> String {
    text.chars().filter(|char| !char.is_whitespace()).collect()
}

/// One case, judged as MAA's GUI judges it: every line as it stands in the picture, in order, each read with at least
/// the case's score; a picture without text has to give none.
fn judge(case: &Case, details: &Value) -> Value {
    let lines: Vec<(String, f64)> = details["results"].as_array().into_iter().flatten().map(|line| (line["text"].as_str().unwrap_or_default().to_owned(), line["score"].as_f64().unwrap_or(0.0))).collect();
    let reason = if details["ok"] != true {
        details["error"].as_str().filter(|error| !error.trim().is_empty()).unwrap_or("MaaCore could not read the picture").to_owned()
    } else if lines.len() != case.expected.len() {
        format!("{} line(s) expected, {} read", case.expected.len(), lines.len())
    } else {
        case.expected
            .iter()
            .zip(&lines)
            .enumerate()
            .find_map(|(index, (expected, (text, score)))| {
                if bare(expected) != bare(text) {
                    Some(format!("line {}: '{}' expected, '{}' read", index + 1, bare(expected), bare(text)))
                } else if !score.is_finite() || *score < case.min_score {
                    Some(format!("line {}: score {score:.4} below {:.2}", index + 1, case.min_score))
                } else {
                    None
                }
            })
            .unwrap_or_default()
    };
    json!({
        "id": case.id, "model": if case.use_char_model { "char" } else { "word" }, "without_det": case.without_det, "passed": reason.is_empty(), "reason": reason,
        "backend": details["active_backend"].as_str().unwrap_or_default(), "elapsed_ms": details["elapsed_ms"].as_i64().unwrap_or(0),
        "expected": case.expected, "actual": lines.iter().map(|(text, score)| json!({"text": text, "score": score})).collect::<Vec<_>>(),
    })
}

/// How the child ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// With this code; none when a signal ended it.
    Exit(Option<i32>),
    /// Not within `LIMIT`: it was ended.
    TimedOut,
}

/// What the page shows, from what the child printed (`events`) and how it ended, judged as MAA's GUI judges it.
/// `requested`: `cpu`, or the backend of the settings for a GPU (`auto`, `directml`, `webgpu`).
///
/// `verdict`: `passed`; `recognition_failed` (something was read wrongly); `fallback_to_cpu` (a GPU was asked for and
/// MaaCore computed on the CPU, or on another backend than the one named); `crashed`; `timed_out`; `setup_error` (the
/// test could not start: `message`); `not_available` (a MaaCore from before the check).
pub fn report(cases: &[Case], events: &[Value], ended: Ended, requested: &str) -> Value {
    let of = |kind: &'static str| events.iter().filter(move |event| event["type"] == kind);
    let judged: Vec<Value> = of("item").filter_map(|event| cases.iter().find(|case| event["details"]["id"] == case.id.as_str()).map(|case| judge(case, &event["details"]))).collect();
    let summary = of("summary").next_back().map(|event| event["details"].clone()).unwrap_or(Value::Null);
    let models = [&summary["word_ocr"], &summary["char_ocr"]];
    let mut backends: Vec<String> = models.iter().filter_map(|model| model["active_backend"].as_str()).chain(judged.iter().filter_map(|case| case["backend"].as_str())).filter(|backend| !backend.is_empty() && !backend.eq_ignore_ascii_case("uninitialized")).map(str::to_lowercase).collect();
    backends.sort();
    backends.dedup();
    let fell_back = models.iter().any(|model| model["fell_back_to_cpu"] == true) || of("item").any(|event| event["details"]["fell_back_to_cpu"] == true);
    let mut fallback_reason = models.iter().filter_map(|model| model["fallback_reason"].as_str()).chain(of("item").filter_map(|event| event["details"]["fallback_reason"].as_str())).find(|reason| !reason.is_empty()).unwrap_or_default().to_owned();
    let error = of("error").next_back().and_then(|event| event["message"].as_str()).unwrap_or_default().to_owned();
    let done = of("done").next_back().map(|event| event["ok"] == true);
    let code = match ended {
        Ended::Exit(code) => code,
        Ended::TimedOut => None,
    };
    let passed = judged.iter().filter(|case| case["passed"] == true).count();
    let setup_codes = [exit::BAD_REQUEST, exit::NO_GPU, exit::FAILED].map(i32::from);
    let wrong_backend = || match requested {
        "cpu" => false,
        "directml" | "webgpu" => fell_back || backends.iter().any(|backend| backend != requested),
        // MaaCore chooses: anything but a CPU (`cpu`, and `ncnn_cpu` where it computes with ncnn).
        _ => fell_back || backends.iter().any(|backend| backend == "cpu" || backend.ends_with("_cpu")),
    };
    let verdict = if ended == Ended::TimedOut {
        "timed_out"
    } else if code == Some(i32::from(exit::NO_CHECK)) {
        "not_available"
    } else if done.is_none() {
        if !error.is_empty() && code.is_some_and(|code| setup_codes.contains(&code)) { "setup_error" } else { "crashed" }
    } else if code != Some(i32::from(if done == Some(true) { exit::READ } else { exit::NOT_READ })) {
        // It said that it was done and then ended otherwise: while it let go of the GPU or of its libraries.
        "crashed"
    } else if wrong_backend() {
        if fallback_reason.is_empty() {
            fallback_reason = format!("{requested} asked for, {} used", backends.join("/"));
        }
        "fallback_to_cpu"
    } else if done != Some(true) || judged.len() < cases.len() || passed < judged.len() {
        if judged.is_empty() && done != Some(true) { "setup_error" } else { "recognition_failed" }
    } else {
        "passed"
    };
    json!({
        "verdict": verdict, "passed": passed, "total": cases.len(), "requested": requested, "backend": backends.join("/"), "fell_back": fell_back, "fallback_reason": fallback_reason,
        "message": error, "exit_code": code, "cases": judged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Value {
        json!({"version": 2, "cases": [
            {"id": "word", "clients": ["all"], "image": "ocr_compat/a.png", "use_char_model": false, "without_det": false, "min_score": 0.8, "expected_texts": ["START-MISSION", "AUTO-DEPLOY"]},
            {"id": "strip", "clients": ["ALL"], "image": "ocr_compat/b.png", "roi": [80, 312, 800, 56], "use_char_model": true, "without_det": true, "expected_texts": ["OK"]},
            {"id": "cn", "clients": ["Official", "Bilibili"], "image": "ocr_compat/cn.png", "expected_texts": ["开始行动"]},
            {"id": "jp", "clients": ["YoStarJP"], "image": "ocr_compat/jp.png", "expected_texts": ["作戦開始"]},
            {"id": "empty", "image": "ocr_compat/noise.png", "expected_texts": []},
            {"image": "no id"},
        ]})
    }

    #[test]
    fn the_cases_of_a_client_and_what_maacore_is_asked() {
        let ids = |client: &str| cases(&manifest(), client).into_iter().map(|case| case.id).collect::<Vec<_>>();
        assert_eq!(ids("Official"), ["word", "strip", "cn", "empty"]);
        assert_eq!(ids("Bilibili"), ["word", "strip", "cn", "empty"]);
        assert_eq!(ids("YoStarJP"), ["word", "strip", "jp", "empty"]);
        assert_eq!(ids("txwy"), ["word", "strip", "empty"]);
        let chosen = cases(&manifest(), "YoStarJP");
        assert_eq!((chosen[1].roi.clone(), chosen[1].use_char_model, chosen[1].without_det, chosen[1].min_score), (Some(vec![80, 312, 800, 56]), true, true, 0.8));
        let asked = core_request(Path::new("/core/resource"), "YoStarJP", &chosen[..2]);
        assert_eq!(
            asked,
            json!({"resource_dir": "/core/resource", "global_client": "YoStarJP", "cases": [
                {"id": "word", "image": "ocr_compat/a.png", "use_char_model": false, "without_det": false},
                {"id": "strip", "image": "ocr_compat/b.png", "use_char_model": true, "without_det": true, "roi": [80, 312, 800, 56]},
            ]})
        );
        assert!(core_request(Path::new("r"), "Bilibili", &[]).get("global_client").is_none());
    }

    fn item(id: &str, lines: &[(&str, f64)], backend: &str) -> Value {
        json!({"type": "item", "details": {"id": id, "ok": true, "active_backend": backend, "elapsed_ms": 12, "results": lines.iter().map(|(text, score)| json!({"text": text, "score": score})).collect::<Vec<_>>()}})
    }

    fn summary(backend: &str, fell_back: bool) -> Value {
        json!({"type": "summary", "details": {"word_ocr": {"active_backend": backend, "fell_back_to_cpu": fell_back, "fallback_reason": if fell_back { "no adapter" } else { "" }}, "char_ocr": {"active_backend": "uninitialized"}}})
    }

    #[test]
    fn what_maacore_read_is_judged_as_maas_gui_judges_it() {
        let chosen = cases(&manifest(), "txwy");
        let good = |backend: &str| vec![item("word", &[("START - MISSION", 0.99), ("AUTO-DEPLOY", 0.9)], backend), item("strip", &[("OK", 0.95)], backend), item("empty", &[], backend), summary(backend, false), json!({"type": "done", "ok": true})];
        let read = report(&chosen, &good("cpu"), Ended::Exit(Some(0)), "cpu");
        assert_eq!((read["verdict"].clone(), read["passed"].clone(), read["total"].clone(), read["backend"].clone()), (json!("passed"), json!(3), json!(3), json!("cpu")));
        assert_eq!(
            read["cases"][0],
            json!({"id": "word", "model": "word", "without_det": false, "passed": true, "reason": "", "backend": "cpu", "elapsed_ms": 12, "expected": ["START-MISSION", "AUTO-DEPLOY"], "actual": [{"text": "START - MISSION", "score": 0.99}, {"text": "AUTO-DEPLOY", "score": 0.9}]})
        );
        assert_eq!(read["cases"][1]["model"], "char");

        // A wrong text, a low score, a line too many, noise read as text, a case MaaCore could not read.
        let reason = |events: Vec<Value>| {
            let read = report(&chosen, &events, Ended::Exit(Some(0)), "cpu");
            (read["verdict"].as_str().unwrap().to_owned(), read["cases"].as_array().unwrap().iter().filter_map(|case| case["reason"].as_str()).find(|reason| !reason.is_empty()).unwrap_or_default().to_owned())
        };
        let with = |changed: Value| {
            let mut events = good("cpu");
            let place = events.iter().position(|event| event["details"]["id"] == changed["details"]["id"]).unwrap();
            events[place] = changed;
            events
        };
        assert_eq!(reason(with(item("word", &[("START-MISSION", 0.99), ("AUTO-DEPL0Y", 0.9)], "cpu"))), ("recognition_failed".into(), "line 2: 'AUTO-DEPLOY' expected, 'AUTO-DEPL0Y' read".into()));
        assert_eq!(reason(with(item("strip", &[("OK", 0.5)], "cpu"))), ("recognition_failed".into(), "line 1: score 0.5000 below 0.80".into()));
        assert_eq!(reason(with(item("strip", &[("OK", 0.9), ("X", 0.9)], "cpu"))).1, "1 line(s) expected, 2 read");
        assert_eq!(reason(with(item("empty", &[("x", 0.9)], "cpu"))).1, "0 line(s) expected, 1 read");
        assert_eq!(reason(with(json!({"type": "item", "details": {"id": "strip", "ok": false, "error": "model missing"}}))).1, "model missing");
        // One case never reported.
        let mut short = good("cpu");
        short.remove(1);
        assert_eq!(report(&chosen, &short, Ended::Exit(Some(0)), "cpu")["verdict"], "recognition_failed");

        // A GPU was asked for: the backend named, or any but the CPU when MaaCore chooses.
        let verdict = |events: &[Value], ended: Ended, requested: &str| report(&chosen, events, ended, requested)["verdict"].as_str().unwrap().to_owned();
        assert_eq!(verdict(&good("WebGPU"), Ended::Exit(Some(0)), "webgpu"), "passed");
        assert_eq!(verdict(&good("webgpu"), Ended::Exit(Some(0)), "auto"), "passed");
        assert_eq!(verdict(&good("directml"), Ended::Exit(Some(0)), "webgpu"), "fallback_to_cpu");
        assert_eq!(verdict(&good("cpu"), Ended::Exit(Some(0)), "auto"), "fallback_to_cpu");
        assert_eq!(verdict(&good("ncnn_cpu"), Ended::Exit(Some(0)), "auto"), "fallback_to_cpu");
        assert_eq!(verdict(&good("ncnn_cpu"), Ended::Exit(Some(0)), "cpu"), "passed");
        let mut back = good("cpu");
        back[3] = summary("cpu", true);
        let fallen = report(&chosen, &back, Ended::Exit(Some(0)), "directml");
        assert_eq!((fallen["verdict"].clone(), fallen["fallback_reason"].clone(), fallen["fell_back"].clone()), (json!("fallback_to_cpu"), json!("no adapter"), json!(true)));
        assert_eq!(report(&chosen, &good("cpu"), Ended::Exit(Some(0)), "webgpu")["fallback_reason"], "webgpu asked for, cpu used");

        // How the process ended.
        assert_eq!(verdict(&good("cpu"), Ended::TimedOut, "cpu"), "timed_out");
        assert_eq!(verdict(&good("cpu"), Ended::Exit(Some(139)), "cpu"), "crashed", "done, then gone wrong on its way out");
        assert_eq!(verdict(&good("cpu")[..2], Ended::Exit(None), "cpu"), "crashed");
        assert_eq!(verdict(&[json!({"type": "error", "message": "the static option GpuOcr = 7"})], Ended::Exit(Some(3)), "auto"), "setup_error");
        assert_eq!(verdict(&[json!({"type": "error", "message": "MaaCore v6.23.5 has no check of its text recognition"})], Ended::Exit(Some(5)), "cpu"), "not_available");
        assert_eq!(verdict(&[json!({"type": "done", "ok": false})], Ended::Exit(Some(1)), "cpu"), "setup_error", "nothing read at all");
        let mut not_ok = good("cpu");
        *not_ok.last_mut().unwrap() = json!({"type": "done", "ok": false});
        assert_eq!(verdict(&not_ok, Ended::Exit(Some(1)), "cpu"), "recognition_failed");
        assert_eq!(verdict(&not_ok, Ended::Exit(Some(0)), "cpu"), "crashed");
    }
}
