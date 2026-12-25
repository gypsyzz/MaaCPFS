// Client-side state: catalog, queue, config, run state. Edits change the local model at once and are saved
// automatically (debounced) with the document's `rev`. Saves run one at a time; edits made while a save is in
// flight are kept and go out with the next save, so a slow save never overwrites newer edits. A 409 reloads the
// document from the server and tells the user the change was not applied, unless the server has only moved a base plan
// on (DESIGN 9.6): then the page takes that and sends its edits again.
//
// The documents are plain objects that the forms edit in place. Each store has a `gen`, state that counts its changes:
// what a template derives from a document reads `gen` and so follows every change. The events are for what has to
// happen once per change (a save, a form shown again).

import {errorText, get, post, put} from "../lib/api";
import {t} from "../lib/i18n.svelte";
import {clone, jsonEqual} from "../lib/paths";
import {applyChanges, serverChanges} from "../lib/rebase";
import {mergeConfig} from "../lib/schema";
import {setSaveState, toast} from "./ui.svelte";

type Listener = (...args: any[]) => void;

export class Emitter {
  listeners = new Map<string, Set<Listener>>();

  on(event: string, listener: Listener): () => void {
    if (!this.listeners.has(event)) this.listeners.set(event, new Set());
    this.listeners.get(event)!.add(listener);
    return () => this.listeners.get(event)!.delete(listener);
  }

  emit(event: string, ...args: any[]) {
    for (const listener of this.listeners.get(event) || []) {
      try {
        listener(...args);
      } catch (error) {
        console.error(error);
      }
    }
  }
}

const RETRY_MS = 5000;

// Serializes saves of one document. `step()` performs one save and returns true on success.
export class Saver {
  name: string;
  step: () => Promise<boolean>;
  delay: number;
  dirty = false;
  timer: ReturnType<typeof setTimeout> | null = null;
  chain: Promise<unknown> = Promise.resolve(true);
  failedOnce = false;

  constructor(name: string, step: () => Promise<boolean>, delay = 450) {
    this.name = name;
    this.step = step;
    this.delay = delay;
  }

  touch() {
    this.dirty = true;
    setSaveState(this.name, "pending");
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), this.delay);
  }

  retryLater() {
    this.dirty = true;
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), RETRY_MS);
  }

  async saveStep(): Promise<boolean> {
    if (!this.dirty) return true;
    this.dirty = false;
    setSaveState(this.name, "saving");
    let ok = false;
    try {
      ok = await this.step();
    } catch (error) {
      console.error(error);
      ok = false;
    }
    if (this.dirty && ok) setSaveState(this.name, "pending");
    else setSaveState(this.name, ok ? "saved" : "failed");
    return ok;
  }

  // Save now (after any save in flight). Resolves true when nothing is left unsaved.
  flush(): Promise<boolean> {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const run = this.chain.then(
      () => this.saveStep(),
      () => this.saveStep(),
    );
    this.chain = run;
    return run;
  }

  // Save, then run `fn` with no other save of this document in between.
  exclusive<T>(fn: (ok: boolean) => Promise<T>): Promise<T> {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const run = this.chain.then(async () => {
      const ok = await this.saveStep();
      return fn(ok);
    });
    this.chain = run.then(
      () => true,
      () => true,
    );
    return run;
  }

  networkFailure(error: unknown) {
    this.retryLater();
    if (!this.failedOnce) toast(`${t("msg.save_failed")}: ${errorText(error)}`, "error");
    this.failedOnce = true;
  }
}

// Catalog ----------------------------------------------------------------------------------------------------------

export interface Catalog {
  tasks: Record<string, any>;
  order: string[];
  minigames: {categories: any[]; event_shop_presets: any[]; entries: any[]};
  i18n: {zh: Record<string, string>; en: Record<string, string>};
  cli_types: string[];
  problems: string[];
}

export const catalog: Catalog = {tasks: {}, order: [], minigames: {categories: [], event_shop_presets: [], entries: []}, i18n: {zh: {}, en: {}}, cli_types: [], problems: []};

export async function loadCatalog(): Promise<Catalog> {
  Object.assign(catalog, await get("/api/catalog"));
  return catalog;
}

export function taskSchema(type: string): any {
  return catalog.tasks[type] || null;
}

const optionCache = new Map<string, {time: number; promise: Promise<any>}>();
// `stale` (source): a cached source was dropped; forms showing it fetch it again.
export const optionEvents = new Emitter();
// Sources that change with the clock are fetched again when a form asks for them after this many ms. `stages`: what
// is open changes at 04:00 server time and when an event starts or ends (and it is dropped when client_type changes).
const OPTION_MAX_AGE: Record<string, number> = {stages: 5 * 60 * 1000};

// Dynamic option sources (`options_from`): the whole response, shared by the page.
export function optionsDoc(source: string): Promise<any> {
  const cached = optionCache.get(source);
  const maxAge = OPTION_MAX_AGE[source];
  if (cached && !(maxAge && Date.now() - cached.time > maxAge)) return cached.promise;
  const entry = {time: Date.now(), promise: Promise.resolve({}) as Promise<any>};
  entry.promise = get(`/api/options/${encodeURIComponent(source)}`)
    .then((doc) => (doc && typeof doc === "object" ? doc : {}))
    .catch((error) => {
      if (optionCache.get(source) === entry) optionCache.delete(source);
      console.warn(`options ${source}: ${errorText(error)}`);
      return {};
    });
  optionCache.set(source, entry);
  return entry.promise;
}

export function optionsFrom(source: string): Promise<any[]> {
  return optionsDoc(source).then((doc) => (Array.isArray(doc.options) ? doc.options : []));
}

// Drop a cached source, so that the forms showing it fetch it again: `stages` after the client type was saved, when the
// depot stock has changed (an event on the log stream, DESIGN 9.4) and when the stage table's drops have arrived (6.4),
// `operators` and `items` after an update run (App.svelte).
export function refreshOptions(source: string) {
  optionCache.delete(source);
  optionEvents.emit("stale", source);
}

// Pieces of information that task forms show (a schema's `info`, DESIGN 6.1): GET /api/info/<name>, fetched when a form
// first shows one, set from the event stream when it changes (`permits`, 9.7) and fetched again after the stream has
// reconnected. `change` (name, doc) tells the open forms.
const infoCache = new Map<string, Promise<any>>();
export const infoEvents = new Emitter();

export function infoDoc(name: string): Promise<any> {
  if (!infoCache.has(name)) {
    const promise: Promise<any> = get(`/api/info/${encodeURIComponent(name)}`).catch((error) => {
      if (infoCache.get(name) === promise) infoCache.delete(name);
      console.warn(`info ${name}: ${errorText(error)}`);
      return null;
    });
    infoCache.set(name, promise);
  }
  return infoCache.get(name)!;
}

export function setInfo(name: string, doc: unknown) {
  infoCache.set(name, Promise.resolve(doc));
  infoEvents.emit("change", name, doc);
}

// Fetch again what a form has asked for before (after the event stream has reconnected).
export function refreshInfo(name: string) {
  if (!infoCache.has(name)) return;
  infoCache.delete(name);
  infoDoc(name).then((doc) => {
    if (doc) infoEvents.emit("change", name, doc);
  });
}

// The links of 设置 → 关于 and of 更新设置 (GET /api/about, DESIGN 11), loaded once with the page; none when that fails.
export const about: {version: string; project: any[]; maa: any[]; changelog: Record<string, string>} = {version: "", project: [], maa: [], changelog: {}};

export async function loadAbout() {
  try {
    Object.assign(about, await get("/api/about"));
  } catch (error) {
    console.warn(`about: ${errorText(error)}`);
  }
}

// Queue --------------------------------------------------------------------------------------------------------------

export interface Task {
  id: string;
  type: string;
  name: string;
  enabled: boolean;
  weekdays?: number[];
  params: Record<string, any>;
  [key: string]: any;
}

class QueueStore extends Emitter {
  tasks: Task[] = [];
  rev = "";
  // The server's tasks at `rev`, which the page's unsaved edits are made on (rebase.ts).
  base: Task[] = [];
  saver: Saver;
  // Counts every change of `tasks`, for templates.
  gen = $state(0);

  constructor() {
    super();
    this.saver = new Saver("queue", () => this.save());
  }

  set(doc: any) {
    const before = this.base;
    this.tasks = Array.isArray(doc.tasks) ? doc.tasks : [];
    this.rev = doc.rev || "";
    this.base = clone(this.tasks);
    this.gen += 1;
    this.emit("base", before, this.base);
  }

  async load() {
    this.set(await get("/api/queue"));
    this.emit("reload");
  }

  find(id: string | null): Task | null {
    return this.tasks.find((task) => task.id === id) || null;
  }

  // Call after changing this.tasks in place.
  changed() {
    this.saver.touch();
    this.gen += 1;
    this.emit("change");
  }

  flush() {
    return this.saver.flush();
  }

  async save(): Promise<boolean> {
    for (let attempt = 0; ; attempt++) {
      const snapshot = clone(this.tasks);
      try {
        const doc = await put("/api/queue", {tasks: snapshot, rev: this.rev});
        const before = this.base;
        this.rev = doc.rev;
        this.base = clone(doc.tasks);
        // The server's list has changed: 自动战斗 may now keep settings the list held (DESIGN 7.4).
        this.emit("base", before, this.base);
        this.saver.failedOnce = false;
        if (!this.saver.dirty && !jsonEqual(doc.tasks, this.tasks)) {
          this.tasks = doc.tasks;
          this.gen += 1;
          this.emit("reload");
        }
        return true;
      } catch (error: any) {
        if (error.status === 0 || error.status >= 500) {
          this.saver.networkFailure(error);
          return false;
        }
        // The server has moved a base plan on meanwhile: take it and send the edits again.
        if (error.status === 409 && attempt < 2 && (await this.rebase().catch(() => false))) continue;
        toast(error.status === 409 ? t("msg.conflict_reloaded") : `${t("msg.save_failed")}: ${errorText(error)}`, error.status === 409 ? "warn" : "error");
        this.saver.dirty = false;
        await this.load().catch(() => {});
        return false;
      }
    }
  }

  // The server's queue, when it differs from `base` only in what the server changes by itself (lib/rebase.ts): its rev and
  // those values are taken, the page's own edits kept, and `server_change` names them. False when it differs in more.
  async rebase(): Promise<boolean> {
    const doc = await get("/api/queue");
    if (doc.rev === this.rev) return true;
    const changes = serverChanges(this.base, this.tasks, doc.tasks);
    if (!changes) return false;
    applyChanges(this.tasks, changes);
    this.rev = doc.rev;
    this.base = clone(doc.tasks);
    if (changes.length) {
      this.gen += 1;
      this.emit("server_change", changes);
    }
    return true;
  }

  // The server has changed the queue (`queue` on the event stream: another page saved, or it changed a value by itself,
  // lib/rebase.ts), or the stream was lost for a while: after any save in flight, take those values and its rev, keeping
  // unsaved edits. When it differs in more (another page saved) and nothing is unsaved, take its document.
  sync() {
    return this.saver.exclusive(async () => {
      try {
        if (!(await this.rebase()) && !this.saver.dirty) await this.load();
      } catch (error) {
        console.warn(`queue: ${errorText(error)}`);
      }
    });
  }

  // After the server changed the queue itself (import): take its document.
  replace(doc: any) {
    this.set(doc);
    this.saver.dirty = false;
    this.emit("reload");
  }
}

export const queue = new QueueStore();

// Config -------------------------------------------------------------------------------------------------------------

class ConfigStore extends Emitter {
  doc: Record<string, any> = {};
  rev = "";
  pending: Record<string, any> = {};
  saver: Saver;
  // Counts every change of `doc`, for templates.
  gen = $state(0);

  constructor() {
    super();
    this.saver = new Saver("config", () => this.save());
  }

  async load() {
    const doc = await get("/api/config");
    this.doc = doc.config;
    this.rev = doc.rev;
    this.pending = {};
    this.gen += 1;
    this.emit("reload");
  }

  // Apply a partial update locally and queue it for saving.
  patch(partial: Record<string, any>) {
    this.doc = mergeConfig(this.doc, partial);
    this.pending = mergeConfig(this.pending, partial, true);
    this.saver.touch();
    this.gen += 1;
    this.emit("change", partial);
  }

  flush() {
    return this.saver.flush();
  }

  async save(): Promise<boolean> {
    const sending = this.pending;
    this.pending = {};
    if (!Object.keys(sending).length) return true;
    try {
      const doc = await put("/api/config", {config: sending, rev: this.rev});
      this.rev = doc.rev;
      this.saver.failedOnce = false;
      const next = mergeConfig(doc.config, this.pending);
      const changed = !jsonEqual(next, this.doc);
      this.doc = next;
      if (changed) {
        this.gen += 1;
        this.emit("reload");
      }
      this.emit("saved", sending);
      return true;
    } catch (error: any) {
      if (error.status === 0 || error.status >= 500) {
        this.pending = mergeConfig(sending, this.pending, true);
        this.saver.networkFailure(error);
        return false;
      }
      // A stale rev is a conflict; any other refusal (also a 409, such as a container change during a run) is shown as it is.
      const conflict = error.status === 409 && (!error.field || error.field === "rev");
      toast(conflict ? t("msg.conflict_reloaded") : `${t("msg.save_failed")}: ${errorText(error)}`, conflict ? "warn" : "error");
      this.saver.dirty = false;
      await this.load().catch(() => {});
      this.emit("failed", error);
      return false;
    }
  }

  // Take the server's current document (after a run changed config.niuza), keeping edits not yet sent.
  async refresh() {
    const doc = await get("/api/config");
    this.rev = doc.rev;
    const next = mergeConfig(doc.config, this.pending);
    if (!jsonEqual(next, this.doc)) {
      this.doc = next;
      this.gen += 1;
      this.emit("reload");
    }
  }

  // The server changed the document by itself (the settings an entry keeps when the list's last shared task has gone,
  // DESIGN 7.4): after any save in flight, take its document and rev, keeping edits not yet sent.
  pickUp() {
    const run = this.saver.chain.then(
      () => this.refresh(),
      () => this.refresh(),
    );
    this.saver.chain = run.then(
      () => true,
      () => true,
    );
    return run;
  }

  // Save pending edits, then run `fn` (which may change the config on the server), then pick up the new rev,
  // all before any other config save goes out.
  exclusive<T>(fn: (ok: boolean) => Promise<T>): Promise<T> {
    return this.saver.exclusive(async (ok) => {
      try {
        return await fn(ok);
      } finally {
        await this.refresh().catch(() => {});
      }
    });
  }
}

export const config = new ConfigStore();

// The stage suggestions follow the client type (server time zone and event list).
config.on("saved", (sent) => {
  if (sent && Object.prototype.hasOwnProperty.call(sent, "client_type")) refreshOptions("stages");
});

// Run state ------------------------------------------------------------------------------------------------------------

export interface Run {
  state: "idle" | "starting" | "running" | "stopping";
  kind: string | null;
  label: string;
  started_at: string | null;
  ended_at: string | null;
  exit_code: number | null;
  paused?: boolean;
  resume_at?: string | null;
  resume_in?: number | null;
}

class RunStore extends Emitter {
  run = $state.raw<Run>({state: "idle", kind: null, label: "", started_at: null, ended_at: null, exit_code: null});
  nextTimer = $state<string | null>(null);
  nextUpdate = $state<string | null>(null);
  version = $state(""); // the server's version (DESIGN 13)
  webuiLatest = $state<string | null>(null); // a newer release
  coreWaiting = $state<string | null>(null); // a version of MaaCore our patch is not ready for
  maaUpdateFailed = $state(false); // the last automatic MAA update failed, and none has succeeded since
  lastAutoUpdate = $state.raw<{at: string; ok: boolean; log_seq: number | null} | null>(null);
  enabled = $state(true); // the timer switch (DESIGN 12.4)
  setupHint = $state(false); // the first-visit hint of 一键长草 (DESIGN 11)
  power: {action: string; until: number} | null = $state.raw(null); // 睡眠 or 关机 about to follow a list
  // While there is a device container in effect (chosen under 设置 → 容器, else the server's default): its planned stop.
  container = $state.raw<{configured: boolean; available?: boolean} | null>(null);
  containerAvailable = $state(false); // docker is there to choose one under 设置 → 容器 (DESIGN 9.2)
  touch = $state(false); // touch input from the screenshot panel is allowed (DESIGN 9.3)
  elevation = $state<string | null>(null); // administrator rights on Windows: has, can (be asked for here), cannot
  deviceKind = $state("adb"); // what the profile runs on: adb, window (the game's Windows client) or playcover
  screenRecording = $state<boolean | null>(null); // whether macOS lets MaaCPFS record the screen; null elsewhere
  system = $state(""); // the server's system: windows, macos, linux (SPEC 5.5 capabilities)
  devicePower = $state(false); // the device is started and stopped by the server: container, Waydroid, emulator
  boot: string | null = null;
  streamConnected = false;
  // For a moment after a run has ended: 停止 and Link Start! are one button, and a click meant for 停止 must not start.
  justEnded = $state(false);
  endedTimer: ReturnType<typeof setTimeout> | undefined;

  get idle() {
    return this.run.state === "idle";
  }

  // The run object of a POST response. While the event stream is connected it already delivers every state
  // change in order, and a response can arrive after a newer event (a stop that ends at once), so it is ignored.
  fromResponse(run: any) {
    if (!this.streamConnected) this.setRun(run);
  }

  setRun(run: any) {
    if (!run || typeof run.state !== "string") return;
    const previous = this.run;
    this.run = run;
    if (previous.state !== "idle" && run.state === "idle") {
      this.justEnded = true;
      clearTimeout(this.endedTimer);
      this.endedTimer = setTimeout(() => (this.justEnded = false), 1500);
    }
    this.emit("run", run, previous);
  }

  async refresh() {
    this.apply(await get("/api/state"));
  }

  // An /api/state document (also the answer of POST /api/enabled).
  apply(doc: any) {
    if (!doc || typeof doc !== "object") return;
    if (doc.boot) this.boot = doc.boot;
    this.enabled = doc.enabled !== false;
    this.nextTimer = doc.next_timer || null;
    this.nextUpdate = doc.next_update || null;
    if (typeof doc.version === "string") this.version = doc.version;
    this.webuiLatest = typeof doc.webui_latest === "string" ? doc.webui_latest : null;
    this.coreWaiting = typeof doc.core_waiting === "string" ? doc.core_waiting : null;
    this.maaUpdateFailed = doc.maa_update_failed === true;
    this.lastAutoUpdate = doc.last_auto_update && typeof doc.last_auto_update === "object" ? doc.last_auto_update : null;
    // Whether this profile has a device container (chosen under 设置 → 容器, else the server's default), and docker to choose one.
    this.container = doc.container && doc.container.configured ? doc.container : null;
    this.containerAvailable = Boolean(doc.container && doc.container.available);
    this.touch = doc.touch === true;
    if (doc.capabilities && typeof doc.capabilities.system === "string") this.system = doc.capabilities.system;
    this.elevation = (doc.capabilities && doc.capabilities.elevation) || null;
    this.deviceKind = (doc.capabilities && doc.capabilities.kind) || "adb";
    this.screenRecording = doc.capabilities && typeof doc.capabilities.screen_recording === "boolean" ? doc.capabilities.screen_recording : null;
    this.devicePower = Boolean(doc.capabilities && doc.capabilities.device_power);
    this.setupHint = doc.setup_hint === true;
    if ("power" in doc) this.power = doc.power && typeof doc.power.seconds === "number" ? {action: doc.power.action, until: Date.now() + doc.power.seconds * 1000} : null;
    if (!this.streamConnected) this.setRun(doc.run);
    this.emit("state", doc);
  }

  async stop() {
    try {
      this.fromResponse(await post("/api/stop"));
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  // Dismiss the first-visit hint for good (on the server, so every page and browser follows).
  async dismissSetupHint() {
    this.setupHint = false;
    this.emit("state", {});
    try {
      this.apply(await post("/api/setup-hint", {show: false}));
    } catch (error) {
      toast(errorText(error), "error");
    }
  }
}

export const runState = new RunStore();
