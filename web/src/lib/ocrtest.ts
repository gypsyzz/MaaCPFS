// 设置 → 性能设置 → 测试 OCR 兼容性, as MAA's GUI has it since v6.24.0-beta.1: the report of POST /api/ocr-test in the
// page's words, as MAA's GUI says it (its PerformanceUserControlModel and OcrCompatTestDialogView).

export interface OcrLine {
  text: string;
  score: number;
}

export interface OcrCase {
  id: string;
  model: string; // "word" or "char"
  without_det: boolean;
  passed: boolean;
  reason: string;
  backend: string;
  elapsed_ms: number;
  expected: string[];
  actual: OcrLine[];
}

export interface OcrReport {
  // passed, recognition_failed, fallback_to_cpu, crashed, timed_out, setup_error, not_available
  verdict: string;
  passed: number;
  total: number;
  requested: string; // "cpu", or the backend of the settings: auto, directml, webgpu
  backend: string; // what MaaCore computed on: "cpu", "webgpu", "cpu/directml"
  fell_back: boolean;
  fallback_reason: string;
  message: string;
  exit_code: number | null;
  cases: OcrCase[];
}

type Translate = (key: string, vars?: Record<string, unknown>) => string;

const KEY = "settings.performance.ocr_test";
const BACKENDS: Record<string, string> = {cpu: "CPU", directml: "DirectML", webgpu: "WebGPU"};

// What MaaCore computed on, as MAA names the backends: "cpu/webgpu" is "CPU / WebGPU"; none known, 未知.
export function backendText(raw: string, t: Translate): string {
  const names = String(raw || "")
    .split("/")
    .map((part) => part.trim())
    .filter((part) => part && part.toLowerCase() !== "uninitialized")
    .map((part) => BACKENDS[part.toLowerCase()] ?? part);
  return names.length ? names.join(" / ") : t(`${KEY}.unknown`);
}

// What the settings asked for: the CPU without a GPU, else the 推理后端 as the select names it.
export function requestedText(requested: string, t: Translate): string {
  return requested === "cpu" ? BACKENDS.cpu : t(`settings.performance.gpu_backend.${["directml", "webgpu"].includes(requested) ? requested : "auto"}`);
}

// An exit code as MAA shows a crashed test's: Windows' codes in hex (0xC0000005), small ones as they are; none (a signal
// ended it), 未知.
export function exitCodeText(code: number | null | undefined, t: Translate): string {
  if (typeof code !== "number" || !Number.isInteger(code)) return t(`${KEY}.unknown`);
  if (code >= 0 && code <= 255) return String(code);
  return `0x${(code >>> 0).toString(16).toUpperCase().padStart(8, "0")}`;
}

// The line under the button: what came out, and whether it is good news.
export function verdictLine(report: OcrReport, t: Translate): {ok: boolean; text: string} {
  const backend = backendText(report.backend, t);
  switch (report.verdict) {
    case "passed":
      return {ok: true, text: t(`${KEY}.result.passed`, {passed: report.passed, total: report.total, backend})};
    case "recognition_failed":
      return {ok: false, text: t(`${KEY}.result.recognition_failed`, {failed: Math.max(report.total - report.passed, 0), total: report.total, backend})};
    case "fallback_to_cpu":
      return {ok: false, text: t(`${KEY}.result.fallback_to_cpu`)};
    case "crashed":
      return {ok: false, text: t(`${KEY}.result.crashed`, {code: exitCodeText(report.exit_code, t)})};
    case "timed_out":
      return {ok: false, text: t(`${KEY}.result.timed_out`)};
    case "not_available":
      return {ok: false, text: t(`${KEY}.result.not_available`)};
    default:
      return {ok: false, text: t(`${KEY}.result.setup_error`, {message: report.message || t(`${KEY}.unknown`)})};
  }
}

// MAA's advice after a failed test, as a key of the page's texts: none when it passed, when it could not start, or for
// a MaaCore from before the test.
export function suggestionKey(report: OcrReport): string | null {
  if (["passed", "setup_error", "not_available"].includes(report.verdict)) return null;
  return report.requested === "cpu" ? `${KEY}.suggestion.cpu_failed` : `${KEY}.suggestion.switch_backend`;
}

// What goes under 查看详情 besides the pictures: the backends, why MaaCore fell back, what the process said.
export function detailFacts(report: OcrReport, t: Translate): {label: string; value: string}[] {
  const facts = [
    {label: t(`${KEY}.requested_backend`), value: requestedText(report.requested, t)},
    {label: t(`${KEY}.actual_backend`), value: backendText(report.backend, t)},
  ];
  if (report.fell_back && report.fallback_reason) facts.push({label: t(`${KEY}.fallback_reason`), value: report.fallback_reason});
  return facts;
}

// What the test process said (its error output after a crash, the time limit), for 查看详情. That of a test that could
// not start stands in its result line already, and a MaaCore from before the test has the page's own words.
export function detailMessage(report: OcrReport): string {
  return ["setup_error", "not_available"].includes(report.verdict) ? "" : String(report.message || "");
}

// One picture's row under 查看详情, as MAA's dialog has it.
export function caseRow(item: OcrCase, t: Translate): {id: string; passed: boolean; status: string; meta: string; reason: string; expected: string; actual: string} {
  const model = [t(`${KEY}.model.${item.model === "char" ? "char" : "word"}`), ...(item.without_det ? [t(`${KEY}.model.without_det`)] : [])].join(" / ");
  const empty = t(`${KEY}.empty_text`);
  const expected = item.expected.length ? item.expected.join(" | ") : empty;
  const actual = item.actual.length ? item.actual.map((line) => t(`${KEY}.read_line`, {text: line.text, score: Number(line.score).toFixed(2)})).join(" | ") : empty;
  return {
    id: item.id,
    passed: item.passed,
    status: t(item.passed ? `${KEY}.case_passed` : `${KEY}.case_failed`),
    meta: `${model} · ${backendText(item.backend, t)} · ${item.elapsed_ms} ms`,
    reason: item.passed ? "" : item.reason,
    expected: `${t(`${KEY}.expected`)}: ${expected}`,
    actual: `${t(`${KEY}.actual`)}: ${actual}`,
  };
}
