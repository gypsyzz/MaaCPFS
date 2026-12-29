// 设置 → 性能设置 → 测试 OCR 兼容性 (src/lib/ocrtest.ts): the report of POST /api/ocr-test in MAA's words, with the
// server's own texts in both languages.

import assert from "./assert";
import {test} from "vitest";

import {strings} from "./catalog";
import {backendText, caseRow, detailFacts, detailMessage, exitCodeText, requestedText, suggestionKey, verdictLine, type OcrReport} from "../src/lib/ocrtest";

// As the page's t(): the text of the key with its places filled; the key itself when there is no text.
const translator = (lang: "zh" | "en") => (key: string, vars?: Record<string, unknown>) => (strings[lang][key] ?? key).replace(/\{(\w+)\}/g, (place, name) => (vars && name in vars ? String(vars[name]) : place));
const zh = translator("zh");
const en = translator("en");

const WORD = {id: "word_multiline", model: "word", without_det: false, passed: true, reason: "", backend: "cpu", elapsed_ms: 12, expected: ["START-MISSION", "AUTO-DEPLOY"], actual: [{text: "START - MISSION", score: 0.991}, {text: "AUTO-DEPLOY", score: 0.9}]};
const STRIP = {id: "char_strip", model: "char", without_det: true, passed: false, reason: "line 1: 'OK' expected, '0K' read", backend: "webgpu", elapsed_ms: 3, expected: ["OK"], actual: [{text: "0K", score: 0.97}]};
const EMPTY = {id: "empty_noise", model: "word", without_det: false, passed: true, reason: "", backend: "cpu", elapsed_ms: 1, expected: [], actual: []};

function report(changes: Partial<OcrReport>): OcrReport {
  return {verdict: "passed", passed: 2, total: 2, requested: "cpu", backend: "cpu", fell_back: false, fallback_reason: "", message: "", exit_code: 0, cases: [WORD, EMPTY], ...changes};
}

test("the result line says what came out, with MAA's numbers", () => {
  assert.deepEqual(verdictLine(report({}), zh), {ok: true, text: "测试通过（2/2，实际后端：CPU）"});
  assert.deepEqual(verdictLine(report({}), en), {ok: true, text: "Test passed (2/2, backend: CPU)"});
  assert.equal(verdictLine(report({verdict: "recognition_failed", passed: 5, total: 8, backend: "cpu/webgpu"}), zh).text, "测试未通过：3/8 项识别异常（实际后端：CPU / WebGPU）", "the ones that failed, of all");
  assert.equal(verdictLine(report({verdict: "fallback_to_cpu", requested: "webgpu"}), zh).text, "测试未通过：GPU 初始化失败并已回退到 CPU");
  assert.equal(verdictLine(report({verdict: "crashed", exit_code: null}), zh).text, "测试未通过：测试进程异常崩溃（退出码：未知）", "a signal ended it");
  assert.equal(verdictLine(report({verdict: "crashed", exit_code: -1073741819}), en).text, "Test failed: the test process crashed (exit code: 0xC0000005)");
  assert.equal(verdictLine(report({verdict: "timed_out"}), zh).text, "测试未通过：测试超时");
  assert.equal(verdictLine(report({verdict: "setup_error", message: "the static option GpuOcr = 7"}), zh).text, "无法启动测试：the static option GpuOcr = 7");
  assert.equal(verdictLine(report({verdict: "setup_error"}), en).text, "Unable to start test: Unknown");
  assert.equal(verdictLine(report({verdict: "something new", message: "x"}), en).text, "Unable to start test: x");
  const old = verdictLine(report({verdict: "not_available", total: 0, cases: []}), zh);
  assert.ok(!old.ok && old.text.includes("早于此测试") && old.text.includes("更新 MaaCore"), old.text);
});

test("MAA's advice after a failure: for the GPU or for the CPU, none when it passed or could not start", () => {
  assert.equal(suggestionKey(report({})), null);
  assert.equal(suggestionKey(report({verdict: "setup_error"})), null);
  assert.equal(suggestionKey(report({verdict: "not_available"})), null);
  assert.equal(suggestionKey(report({verdict: "recognition_failed"})), "settings.performance.ocr_test.suggestion.cpu_failed");
  assert.equal(suggestionKey(report({verdict: "crashed", requested: "cpu"})), "settings.performance.ocr_test.suggestion.cpu_failed");
  for (const requested of ["auto", "directml", "webgpu"]) assert.equal(suggestionKey(report({verdict: "fallback_to_cpu", requested})), "settings.performance.ocr_test.suggestion.switch_backend", requested);
  assert.ok(zh("settings.performance.ocr_test.suggestion.switch_backend").includes("「使用 GPU 加速推理」"), "the page's own name of the setting");
});

test("backends and exit codes by their names", () => {
  assert.deepEqual(["cpu", "WebGPU", "directml/cpu", "", "uninitialized", "ncnn_cpu"].map((raw) => backendText(raw, zh)), ["CPU", "WebGPU", "DirectML / CPU", "未知", "未知", "ncnn_cpu"]);
  assert.deepEqual(["cpu", "auto", "directml", "webgpu", "other"].map((requested) => requestedText(requested, zh)), ["CPU", "自动（推荐）", "DirectML", "WebGPU（实验性）", "自动（推荐）"]);
  assert.deepEqual([0, 4, 255, -1073741819, 3221225477, 1.5, null, undefined].map((code) => exitCodeText(code, en)), ["0", "4", "255", "0xC0000005", "0xC0000005", "Unknown", "Unknown", "Unknown"]);
});

test("查看详情: the backends, the reason MaaCore fell back, and one row per picture", () => {
  assert.deepEqual(detailFacts(report({}), zh), [
    {label: "所选后端", value: "CPU"},
    {label: "实际后端", value: "CPU"},
  ]);
  const fallen = report({verdict: "fallback_to_cpu", requested: "webgpu", backend: "cpu", fell_back: true, fallback_reason: "no adapter"});
  assert.deepEqual(detailFacts(fallen, en), [
    {label: "Selected Backend", value: "WebGPU (Experimental)"},
    {label: "Actual Backend", value: "CPU"},
    {label: "Fallback Reason", value: "no adapter"},
  ]);
  assert.equal(detailFacts({...fallen, fell_back: false}, en).length, 2, "a backend other than the one named, without a reason of MaaCore's");

  assert.deepEqual(caseRow(WORD, zh), {
    id: "word_multiline",
    passed: true,
    status: "通过",
    meta: "通用 OCR · CPU · 12 ms",
    reason: "",
    expected: "预期: START-MISSION | AUTO-DEPLOY",
    actual: "实际: START - MISSION（置信度 0.99） | AUTO-DEPLOY（置信度 0.90）",
  });
  assert.deepEqual(caseRow(STRIP, en), {
    id: "char_strip",
    passed: false,
    status: "Failed",
    meta: "Char OCR / No Det · WebGPU · 3 ms",
    reason: "line 1: 'OK' expected, '0K' read",
    expected: "Expected: OK",
    actual: "Actual: 0K (score 0.97)",
  });
  const empty = caseRow(EMPTY, zh);
  assert.deepEqual([empty.expected, empty.actual], ["预期: （无文字）", "实际: （无文字）"]);

  assert.equal(detailMessage(report({verdict: "crashed", message: "thread 'main' panicked"})), "thread 'main' panicked");
  assert.equal(detailMessage(report({verdict: "timed_out", message: "no answer within 60 s"})), "no answer within 60 s");
  assert.equal(detailMessage(report({verdict: "setup_error", message: "in the result line"})), "");
  assert.equal(detailMessage(report({verdict: "not_available", message: "the server's words"})), "");
});

test("every text of the test is there in both languages", () => {
  const reports = ["passed", "recognition_failed", "fallback_to_cpu", "crashed", "timed_out", "setup_error", "not_available"].map((verdict) => report({verdict, requested: "webgpu", fell_back: true, fallback_reason: "x", cases: [WORD, STRIP, EMPTY]}));
  for (const tr of [zh, en]) {
    const said = reports.flatMap((one) => [verdictLine(one, tr).text, ...detailFacts(one, tr).map((fact) => fact.label), ...one.cases.flatMap((item) => Object.values(caseRow(item, tr)).map(String)), tr(suggestionKey({...one, verdict: "crashed"}) || "")]);
    said.push(tr("settings.performance.ocr_test.button"), tr("settings.performance.ocr_test.button_help"), tr("settings.performance.ocr_test.testing"), tr("settings.performance.ocr_test.view_details"), tr(suggestionKey(report({verdict: "crashed"})) || ""));
    assert.deepEqual(said.filter((text) => text.includes("settings.performance")), []);
  }
});
