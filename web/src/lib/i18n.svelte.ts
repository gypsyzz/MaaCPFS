// UI strings (catalog/i18n/*.json, from GET /api/catalog) and schema labels ({zh, en}). The language is state: every
// template that calls t() or L() follows a change of language by itself. A few strings are built in, for the top bar
// and the loading line before the catalog has arrived.

export type Lang = "zh" | "en";
export type Strings = Record<string, string>;
export type Label = string | {zh?: string; en?: string} | null | undefined;

const BUILT_IN: Record<Lang, Strings> = {
  zh: {"nav.farm": "一键长草", "nav.battle": "自动战斗", "nav.niuza": "牛杂", "nav.settings": "设置", "msg.loading": "正在加载……"},
  en: {"nav.farm": "Farming", "nav.battle": "Auto battle", "nav.niuza": "Useful Tasks", "nav.settings": "Settings", "msg.loading": "Loading…"},
};

const state = $state({lang: "zh" as Lang});
let tables = $state.raw<Record<Lang, Strings>>({zh: {}, en: {}});
const listeners = new Set<(lang: Lang) => void>();

export function initI18n(strings: Partial<Record<Lang, Strings>> | null | undefined, lang: unknown) {
  tables = {zh: (strings && strings.zh) || {}, en: (strings && strings.en) || {}};
  state.lang = lang === "en" ? "en" : "zh";
}

export function lang(): Lang {
  return state.lang;
}

function other(): Lang {
  return state.lang === "zh" ? "en" : "zh";
}

function fill(text: string, vars?: Record<string, unknown> | null): string {
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (match, name) => (Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match));
}

// A UI string: current language, then the other language, then the key itself.
export function t(key: string, vars?: Record<string, unknown> | null): string {
  const current = state.lang;
  const text = tables[current][key] ?? tables[other()][key] ?? BUILT_IN[current][key] ?? key;
  return fill(text, vars);
}

// A schema label {zh, en}: current language, then the other one, then `fallback` (usually the key).
export function L(value: Label, fallback = ""): string {
  if (value === null || value === undefined) return fallback;
  if (typeof value === "string") return value;
  return value[state.lang] || value[other()] || fallback;
}

// A time for display: local date and time to the minute, from an ISO string.
export function formatTime(iso: string | null | undefined): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return String(iso);
  const pad = (number: number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

// Short weekday name in the current language; 1 is Monday, 7 is Sunday (1 January 2024 was a Monday).
export function weekdayName(day: number): string {
  return new Intl.DateTimeFormat(state.lang === "zh" ? "zh-CN" : "en", {weekday: "short", timeZone: "UTC"}).format(new Date(Date.UTC(2024, 0, day)));
}

export function setLang(next: unknown) {
  const value: Lang = next === "en" ? "en" : "zh";
  if (value === state.lang) return;
  state.lang = value;
  if (typeof document !== "undefined") document.documentElement.lang = value === "zh" ? "zh-CN" : "en";
  for (const listener of listeners) listener(value);
}

// For what is not a template: the document's title, the screenshot panel's measuring.
export function onLangChange(listener: (lang: Lang) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
