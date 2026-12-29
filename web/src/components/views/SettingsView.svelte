<script lang="ts">
  // 设置: 连接设置, 容器 (with a device container, or docker to choose one), 运行设置, 定时执行, 性能设置, 界面设置 (with
  // 退出登录 for a browser that had to log in, SPEC 7), 关于, 更新设置.
  // Every control saves its config path at once (debounced, see the store); the server's validation errors show next to
  // the control that owns the path. 更新设置 has three parts: what both share, MAA (versions and the update buttons) and
  // WebUI (its own releases, DESIGN 13). The controls are built from the config once, and again when the server's
  // config is taken (a `reload`), never while the reader types.
  import {onMount, tick, untrack} from "svelte";
  import {errorText, get, post} from "../../lib/api";
  import {PLAYCOVER_SCREENCAPS, WINDOW_METHODS, addressPlaceholderKey, adminNoteKey, configOption, connectionConfigs, emulatorPatch, extrasKind, TOUCH_MODES, asksToLeaveMaaTouch, gpuBackends, hasContainerSection, hasStartupSection, onThisMachine, presetChoices, presetHelpKey, recordingNoteKey, touchWarningKey} from "../../lib/device";
  import {SHOT_SECONDS} from "../../lib/shot";
  import {formatTime, lang, setLang, t} from "../../lib/i18n.svelte";
  import {chinese} from "../../lib/logtext";
  import {nextId} from "../../lib/ids";
  import {caseRow, detailFacts, detailMessage, suggestionKey, verdictLine, type OcrReport} from "../../lib/ocrtest";
  import {zonedTime, type LogStore} from "../../lib/log";
  import {getPath} from "../../lib/paths";
  import {configPatch} from "../../lib/schema";
  import {blockedText, hasMaaCli, linkUrl, maaUpdateTargets, noteBlocks, runsActive, stepList, topNotice, updateOutcome, whenParts} from "../../lib/webui";
  import {confirmDialog, openDialog} from "../dialogs";
  import {about, catalog, config, runState} from "../../state/store.svelte";
  import {toast} from "../../state/ui.svelte";
  import AdminNote from "../AdminNote.svelte";
  import Icon from "../Icon.svelte";
  import LogPanel from "../LogPanel.svelte";
  import LogoutButton from "../LogoutButton.svelte";
  import Check from "./settings/Check.svelte";
  import ContainerSection from "./settings/ContainerSection.svelte";
  import Part from "./settings/Part.svelte";
  import Row from "./settings/Row.svelte";
  import Section from "./settings/Section.svelte";

  const CLIENT_TYPES = ["Official", "Bilibili", "txwy", "YoStarEN", "YoStarJP", "YoStarKR"];
  const THEMES = ["system", "light", "dark"];
  // 更新设置 last, so that scrolling to the end shows it; 关于 right before it.
  const SECTIONS = ["connection", "container", "emulator", "game", "schedule", "performance", "ui", "about", "update"];
  const STEP_ICONS: Record<string, string> = {done: "check", failed: "x", running: "refresh", pending: "clock", skipped: "check"};

  let {logStore, active, onServerVersion}: {logStore: LogStore; active: boolean; onServerVersion: (version: string) => void} = $props();

  // As the server writes it into the page (the shell): app.css reads data-theme, the browser's own controls the meta.
  function applyTheme(theme: string) {
    document.documentElement.dataset.theme = theme;
    const meta = document.querySelector('meta[name="color-scheme"]') as HTMLMetaElement | null;
    if (meta) meta.content = theme === "system" ? "light dark" : theme;
  }

  // The config the controls are built from: taken again, and the controls built again, on a `reload` only.
  let snapshot: Record<string, any> = $state.raw(config.doc);
  let reloadKey = $state(0);
  const value = (path: string) => getPath(snapshot, path);
  // The setting as it is now, unsaved edits included: for what a control shows or allows by another one.
  const live = (path: string) => (void config.gen, getPath(config.doc, path));

  // MAA's warnings about the touch modes (its GUI since v6.24.0-beta.1).
  function touchChosen(mode: string) {
    const key = touchWarningKey(mode, configName);
    if (key) void openDialog({titleKey: "dialog.warning", message: t(key)});
  }

  async function configChosen(next: string) {
    const before = configName;
    configName = next;
    if (!asksToLeaveMaaTouch(before, next, live("instance_options.touch_mode"))) return;
    const message = `${t("settings.connection.touch_ld_warning")}\n\n${t("settings.connection.touch_ld_switch")}`;
    if (!(await confirmDialog({titleKey: "dialog.warning", message, okKey: "form.yes"}))) return;
    set("instance_options.touch_mode", "MiniTouch");
    // The control of 触控模式 was built with the mode from before: built again, it shows the new one.
    rebuild();
  }

  let content: HTMLDivElement;
  let currentSection = $state("");

  // Errors next to their control, by config path ----------------------------------------------------------------------

  let errors: Record<string, string> = $state({});

  function set(path: string, next: unknown) {
    clearError(path);
    config.patch(configPatch(path, next));
  }

  function clearError(path: string) {
    if (path in errors) delete errors[path];
  }

  function clearErrors() {
    errors = {};
  }

  function showError(error: any) {
    if (!error || !error.field || !content) return;
    // timers.items.3.time -> the timer row; other paths match their control.
    let path: string = error.field;
    while (path && !content.querySelector(`[data-config-path="${CSS.escape(path)}"]`)) path = path.split(".").slice(0, -1).join(".");
    if (path) errors[path] = errorText(error);
  }

  // 连接设置 ------------------------------------------------------------------------------------------------------------

  let preset = $state(String(value("connection.preset")));
  let configName = $state(String(value("connection.config") ?? ""));
  // 检测模拟器 (Windows, SPEC 5.2): the running emulators of GET /api/emulators, null before the first look.
  let emulators: any[] | null = $state(null);
  let finding = $state(false);

  async function findEmulators() {
    finding = true;
    try {
      emulators = (await get("/api/emulators")).emulators || [];
    } catch (error) {
      emulators = null;
      toast(errorText(error), "error");
    } finally {
      finding = false;
    }
  }

  function useEmulator(found: any, address: string) {
    clearError("connection.address");
    clearError("connection.adb_path");
    config.patch(emulatorPatch(found, address));
    rebuild();
  }

  // Programs and folders are changed on the computer itself only (SPEC 4.3).
  const owner = onThisMachine(location.hostname);
  const recordingNote = $derived(recordingNoteKey(runState.screenRecording, String(live("playcover.screencap")), owner));
  const LOCAL_ONLY = "settings.local_only";

  // The controls built again from the current config, where the reader was.
  function rebuild() {
    const top = content.scrollTop;
    snapshot = config.doc;
    preset = String(getPath(config.doc, "connection.preset"));
    configName = String(getPath(config.doc, "connection.config") ?? "");
    timers = timerRows(getPath(config.doc, "timers.items"));
    gpuOn = isSet(getPath(config.doc, "static_options.gpu_ocr"));
    gpuInvalid = null;
    clearErrors();
    reloadKey += 1;
    tick().then(() => (content.scrollTop = top));
  }

  // MuMu's own touch takes the place of the touch mode.
  const mumuTouch = $derived(extrasKind(runState.system, configName) === "mumu" && live("emulator.mumu_extras") === true && live("emulator.mumu_touch") === true);

  // 设置 → 启动设置: its switch needs the emulator's program.
  const emulatorSet = $derived(String(live("emulator.program") ?? "").trim() !== "");

  // 实例编号 of LDPlayer: empty for the number the address stands for.
  function ldIndexInput(event: Event & {currentTarget: HTMLInputElement}) {
    if (event.currentTarget.value.trim() === "") {
      event.currentTarget.setAttribute("aria-invalid", "false");
      set("emulator.ld_index", null);
    } else wholeInput("emulator.ld_index", 0, 1023)(event);
  }
  let testResult: {running?: boolean; ok?: boolean; steps?: {name: string; ok: boolean; detail?: string}[]; error?: string} | null = $state(null);
  let testing = $state(false);

  async function testConnection() {
    testing = true;
    testResult = {running: true};
    try {
      if (!(await config.flush())) {
        testResult = null;
        return;
      }
      testResult = await post("/api/connection/test");
    } catch (error) {
      testResult = {ok: false, steps: [], error: errorText(error)};
    } finally {
      testing = false;
    }
  }

  function stepName(name: string): string {
    const text = t(`conn.step.${name}`);
    return text === `conn.step.${name}` ? name : text;
  }

  // 定时执行 ------------------------------------------------------------------------------------------------------------

  const pad = (number: number) => String(number).padStart(2, "0");
  const HOURS = Array.from({length: 24}, (_, number) => pad(number));
  const MINUTES = Array.from({length: 60}, (_, number) => pad(number));

  // Hour and minute pickers (24 h, like the GUI) rather than <input type=time>, whose format follows the OS locale.
  function timerRows(items: any[]) {
    return (items || []).map((item) => {
      const [hour, minute] = /^\d{2}:\d{2}$/.test(item.time) ? item.time.split(":") : ["00", "00"];
      return {id: nextId("timer"), enabled: item.enabled === true, hour, minute};
    });
  }

  let timers = $state(timerRows(value("timers.items")));

  function updateTimer(index: number) {
    const row = timers[index];
    const list = structuredClone(config.doc.timers.items);
    list[index] = {enabled: row.enabled, time: `${row.hour}:${row.minute}`};
    set("timers.items", list);
  }

  // The timer switch in the top bar (DESIGN 12.4): off, the times below are kept but nothing starts at them.
  const nextTimerText = $derived(runState.enabled === false ? t("settings.schedule.timers_off") : runState.nextTimer ? t("settings.schedule.next", {time: zonedTime(runState.nextTimer)}) : t("settings.schedule.next_none"));

  // 性能设置 ------------------------------------------------------------------------------------------------------------

  const isSet = (gpu: unknown) => gpu !== null && gpu !== undefined;
  const gpuId = nextId("gpu");
  const gpuIndexId = nextId("gpu-index");
  let gpuOn = $state(isSet(value("static_options.gpu_ocr")));
  let gpuIndex: HTMLInputElement | undefined = $state();
  let gpuInvalid: boolean | null = $state(null);

  function updateGpu() {
    if (!gpuOn) {
      set("static_options.gpu_ocr", null);
      return;
    }
    const number = Number(gpuIndex ? gpuIndex.value : NaN);
    if (Number.isInteger(number) && number >= 0) {
      gpuInvalid = false;
      set("static_options.gpu_ocr", number);
    } else {
      gpuInvalid = true;
    }
  }

  // 测试 OCR 兼容性 (MAA's GUI since v6.24.0-beta.1): the server tests with the saved settings, so edits are saved first.
  // A result stands only for the settings it was made with, as in MAA.
  let ocrReport: OcrReport | null = $state.raw(null);
  let ocrError = $state("");
  let ocrTesting = $state(false);
  let ocrTestedFor = $state("");
  const ocrSettings = $derived(JSON.stringify([live("static_options.gpu_ocr"), live("static_options.gpu_backend"), live("client_type")]));
  // What the page shows of it, in the current language; 查看详情 has nothing for a MaaCore from before the test.
  const ocrView = $derived.by(() => {
    lang();
    if (!ocrReport || ocrTestedFor !== ocrSettings) return null;
    return {line: verdictLine(ocrReport, t), suggestion: suggestionKey(ocrReport), details: ocrReport.verdict !== "not_available", facts: detailFacts(ocrReport, t), message: detailMessage(ocrReport), rows: ocrReport.cases.map((item) => caseRow(item, t))};
  });

  async function testOcr() {
    ocrTesting = true;
    ocrReport = null;
    ocrError = "";
    try {
      if (!(await config.flush())) return;
      ocrTestedFor = ocrSettings;
      ocrReport = await post("/api/ocr-test", {});
    } catch (error) {
      ocrError = errorText(error);
    } finally {
      ocrTesting = false;
    }
  }

  // Whole numbers in a range (the container's delay in minutes, the update interval in hours); other input is marked
  // and not saved.
  function wholeInput(path: string, low: number, high: number) {
    return (event: Event & {currentTarget: HTMLInputElement}) => {
      const input = event.currentTarget;
      const number = Number(input.value);
      const ok = /^\s*\d+\s*$/.test(input.value) && number >= low && number <= high;
      input.setAttribute("aria-invalid", String(!ok));
      if (ok) set(path, number);
    };
  }

  // 界面设置 ------------------------------------------------------------------------------------------------------------

  function changeLang(event: Event & {currentTarget: HTMLSelectElement}) {
    const next = event.currentTarget.value;
    config.patch({ui: {lang: next}});
    // A ?lang= in the address would override the saved choice on the next load.
    const url = new URL(location.href);
    if (url.searchParams.has("lang")) {
      url.searchParams.delete("lang");
      history.replaceState(history.state, "", url);
    }
    setLang(next);
  }

  // 更新设置: the shared part ---------------------------------------------------------------------------------------------

  // 上次自动更新：今天 20:07，成功 (DESIGN 10), with its lines when they are still in this server's log.
  const lastAuto = $derived.by(() => {
    lang();
    const last = runState.lastAutoUpdate;
    const when = last && whenParts(last.at);
    if (!last || !when) return null;
    const result = t(last.ok ? "settings.update.last_ok" : "settings.update.last_failed");
    return {text: t("settings.update.last_auto", {when: t(`when.${when.day}`, {time: when.time, date: when.date}), result}), seq: Number.isInteger(last.log_seq) ? (last.log_seq as number) : null};
  });

  // 更新设置: MAA -------------------------------------------------------------------------------------------------------

  let versions: any = $state.raw(null);
  let versionsLoading = $state(false);
  let updateBusy = $state(false);
  let startingUpdate = false;
  // The log of an MAA update below its buttons: the lines after `updateLogSince`, a new view for each update.
  let updateLogSince: number | null = $state(null);
  let updateLogKey = $state(0);
  let updateLogElement: HTMLElement | undefined = $state();

  // 更新 maa-cli and its version only where the server names an installed maa-cli (maa-webui); MaaCPFS has none.
  const updateTargets = $derived(maaUpdateTargets(versions));
  const versionNotes = $derived(versions && !versions.error ? [...(versions.notes || []), ...(catalog.problems || []).map((problem) => `catalog: ${problem}`)] : []);

  async function loadVersions() {
    versionsLoading = true;
    try {
      versions = await get("/api/versions");
    } catch (error) {
      versions = {error: errorText(error)};
    } finally {
      versionsLoading = false;
    }
  }

  function showUpdateLog(since: number) {
    updateLogSince = since;
    updateLogKey += 1;
  }

  async function startUpdate(target: string) {
    if (!runState.idle) return;
    updateBusy = true;
    const since = logStore.lastSeq;
    startingUpdate = true;
    try {
      const run = await post("/api/update", {target});
      showUpdateLog(since);
      runState.fromResponse(run);
      await tick();
      updateLogElement?.scrollIntoView({block: "nearest", behavior: "smooth"});
    } catch (error) {
      toast(errorText(error), "error");
    } finally {
      startingUpdate = false;
      updateBusy = false;
    }
  }

  // MAA's version without our library: what it lacks is said first.
  async function useVanilla(version: string) {
    if (await confirmDialog({title: t("core.vanilla_title", {version}), message: t("core.vanilla_text"), okKey: "core.vanilla_go", safe: "cancel"})) await startUpdate("core-vanilla");
  }

  async function viewAutoLog(seq: number) {
    showUpdateLog(seq);
    await tick();
    updateLogElement?.scrollIntoView({block: "nearest", behavior: "smooth"});
  }

  // 更新设置: WebUI (DESIGN 13) -----------------------------------------------------------------------------------------

  // GET /api/webui, loaded when 设置 is first shown and when the server says something changed; polled only while an
  // update runs, through the restart of the services.
  let webui: any = $state.raw(null);
  let webuiError = $state("");
  let webuiLoading = false;
  let webuiBusy = $state(""); // "check" or "update" while the request is under way
  let webuiLost = $state(false); // the server does not answer during an update: it restarts
  let webuiPoll: ReturnType<typeof setTimeout> | null = null;
  let webuiLogText: string | null = $state(null); // the last update's log, when shown
  let webuiLog: HTMLPreElement | undefined = $state();

  const webuiRunning = $derived(webuiBusy === "update" || webuiLost || Boolean(webui && webui.update && webui.update.status === "running"));
  const outcome = $derived(updateOutcome(webui && webui.update));
  const blocked = $derived(webui && webui.newer && !webuiRunning ? blockedText(webui.eligible) : null);

  function isRunning() {
    return webuiBusy === "update" || webuiLost || Boolean(webui && webui.update && webui.update.status === "running");
  }

  // The update's log keeps its place, or its end when that was in view.
  async function setWebuiLog(text: string | null) {
    const atEnd = !webuiLog || webuiLog.scrollTop + webuiLog.clientHeight >= webuiLog.scrollHeight - 2;
    const top = webuiLog ? webuiLog.scrollTop : 0;
    webuiLogText = text;
    await tick();
    if (webuiLog) webuiLog.scrollTop = atEnd ? webuiLog.scrollHeight : top;
  }

  async function loadWebui() {
    if (webuiLoading) return;
    webuiLoading = true;
    try {
      webui = await get("/api/webui");
      webuiError = "";
      webuiLost = false;
      // A log that is shown follows the update while it runs.
      if (webuiLogText !== null && webui.update && webui.update.status === "running") await setWebuiLog((await get("/api/webui/log")).text || "");
      onServerVersion(webui.version);
    } catch (error) {
      // During an update the server goes away for a moment: it restarts. Otherwise the error is shown.
      if (isRunning()) webuiLost = true;
      else webuiError = errorText(error);
    } finally {
      webuiLoading = false;
      schedulePoll();
    }
  }

  function schedulePoll() {
    if (webuiPoll) clearTimeout(webuiPoll);
    webuiPoll = isRunning() ? setTimeout(() => loadWebui(), 1500) : null;
  }

  async function checkWebui() {
    webuiBusy = "check";
    try {
      webui = await post("/api/webui/check");
      webuiError = "";
    } catch (error) {
      toast(errorText(error), "error");
    } finally {
      webuiBusy = "";
    }
  }

  // Starts the update; the names of the users with a run in progress when it has not, since it would stop those runs.
  async function postWebuiUpdate(version: string, stopRuns: boolean): Promise<string[] | null> {
    try {
      webui = await post("/api/webui/update", stopRuns ? {version, stop_runs: true} : {version});
      return null;
    } catch (error: any) {
      const names = runsActive(error);
      if (names && !stopRuns) return names;
      throw error;
    }
  }

  async function startWebuiUpdate(version: string) {
    webuiBusy = "update";
    webuiLogText = null;
    try {
      const names = await postWebuiUpdate(version, false);
      // A run in progress is only a warning: whoever goes on has it stopped.
      if (names) {
        webuiBusy = "";
        if (!(await confirmDialog({titleKey: "webui.runs_title", message: t("webui.runs_text", {names: names.join(t("webui.runs_and"))}), okKey: "webui.runs_go"}))) return;
        webuiBusy = "update";
        await postWebuiUpdate(version, true);
      }
    } catch (error: any) {
      if (error.status !== 0) toast(errorText(error), "error");
    } finally {
      webuiBusy = "";
      schedulePoll();
    }
  }

  async function toggleWebuiLog() {
    if (webuiLogText !== null) {
      webuiLogText = null;
      return;
    }
    try {
      await setWebuiLog((await get("/api/webui/log")).text || "");
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  const releaseDate = (iso: string | null | undefined) => (iso ? formatTime(iso).slice(0, 10) : "");

  // The side list and where the reader is -------------------------------------------------------------------------------

  // The side list marks the section being read; while the end of the page is in view, what grows there (an update's
  // output, steps and log at the end of 更新设置) stays in view. The content scrolls itself, or on narrow screens the window.
  let jumped: string | null = null;
  let atEnd = false;
  let pinned = false; // brought to the end by showUpdate: stays there while the page loads, until the reader does something
  let frame = 0;
  let resizer: ResizeObserver | null = null;

  const showsContainer = $derived(hasContainerSection(runState.system, runState.container, runState.containerAvailable));
  const showsStartup = $derived(hasStartupSection(runState.system, preset));
  // On a Mac an emulator is an app: other words for its path and arguments.
  const forMac = $derived(runState.system === "macos" ? "_macos" : "");

  // 系统屏幕捕捉 for PlayCover: macOS asks on the Mac itself, once; later its settings open at the right place.
  async function allowRecording() {
    try {
      const answer = await post("/api/screen-recording");
      if (answer && answer.allowed) await runState.refresh();
    } catch (error: any) {
      toast(errorText(error), "error");
    }
  }
  const navSections = $derived(SECTIONS.filter((section) => (section !== "container" || showsContainer) && (section !== "emulator" || showsStartup)));

  // Where the sections are seen: the content's own box, or below the top bar when the window scrolls (narrow screens).
  function viewBox() {
    if (getComputedStyle(content).overflowY !== "visible") {
      const box = content.getBoundingClientRect();
      return {top: box.top, height: content.clientHeight, end: content.scrollTop + content.clientHeight >= content.scrollHeight - 2};
    }
    const top = document.querySelector(".topbar")?.getBoundingClientRect().bottom ?? 0;
    return {top, height: window.innerHeight - top, end: window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 2};
  }

  function toEnd() {
    if (getComputedStyle(content).overflowY !== "visible") content.scrollTo({top: content.scrollHeight, behavior: "instant"});
    else window.scrollTo({top: document.documentElement.scrollHeight, behavior: "instant"});
  }

  // The section being read: the one jumped to, until the reader scrolls by hand (the last ones are shorter than the
  // window and never reach its top), else the last whose top has passed a third of the view, or the last of all at the end.
  function markSection() {
    if (!active || !content) return;
    const sections = [...content.querySelectorAll(".settings-section")] as HTMLElement[];
    if (!sections.length) return;
    const view = viewBox();
    let current = jumped && content.querySelector(`#settings-${jumped}`) ? `settings-${jumped}` : null;
    if (!current) current = (view.end ? sections[sections.length - 1] : sections.filter((section) => section.getBoundingClientRect().top <= view.top + view.height / 3).at(-1) || sections[0]).id;
    currentSection = current;
  }

  function observeSections() {
    if (!resizer || !content) return;
    resizer.disconnect();
    for (const section of content.querySelectorAll(".settings-section")) resizer.observe(section);
  }

  function jumpTo(event: Event | null, key: string) {
    if (event) event.preventDefault();
    const target = content && (content.querySelector(`#settings-${key}`) as HTMLElement | null);
    if (!target) return;
    jumped = key;
    pinned = false;
    target.scrollIntoView({block: "start", behavior: "smooth"});
    const title = target.querySelector("h2") as HTMLElement;
    title.setAttribute("tabindex", "-1");
    title.focus({preventScroll: true});
    markSection();
  }

  // The view's API for App.svelte ---------------------------------------------------------------------------------------

  export function onShow() {
    if (!versions && !versionsLoading) loadVersions();
    if (!webui && !webuiLoading) loadWebui();
    // Where another view was scrolled says nothing about this one.
    atEnd = false;
    requestAnimationFrame(() => markSection());
  }

  // Show one section, as its link in the side list does (the first-visit hint of 一键长草 opens 连接设置).
  export function showSection(key: string) {
    requestAnimationFrame(() => jumpTo(null, key));
  }

  // What the label in the top row is about: the web UI's part with its update button, the last of the page, which then
  // stays in view while it loads or grows; a failed automatic MAA update: 更新设置 from its top, with that result and MAA.
  export function showUpdate() {
    const notice = topNotice({webui_latest: runState.webuiLatest, maa_update_failed: runState.maaUpdateFailed, core_waiting: runState.coreWaiting});
    if (notice && notice.kind !== "webui") return showSection("update");
    requestAnimationFrame(() => {
      jumped = "update";
      pinned = true;
      toEnd();
      const title = content.querySelector("#update-part-webui") as HTMLElement | null;
      if (title) {
        title.setAttribute("tabindex", "-1");
        title.focus({preventScroll: true});
      }
      markSection();
    });
  }

  // The MAA installation has changed (an update here or for another profile): versions shown before are loaded again.
  export function onVersionsChanged() {
    if (versions && !versionsLoading) loadVersions();
  }

  // A new release is known, or an update has ended: the WebUI part, when it has been shown.
  export function onWebuiChanged() {
    if (webui) loadWebui();
  }

  // After the content was built (again), or the container section came or went: watch the sections' sizes, mark one.
  $effect(() => {
    reloadKey;
    showsContainer;
    untrack(() => {
      observeSections();
      markSection();
    });
  });

  onMount(() => {
    const scrolled = () => {
      if (!frame)
        frame = requestAnimationFrame(() => {
          frame = 0;
          if (!active) return;
          atEnd = viewBox().end;
          markSection();
        });
    };
    const handled = () => {
      jumped = null;
      pinned = false;
    };
    const targets: (HTMLElement | Window)[] = [content, window];
    for (const target of targets) {
      target.addEventListener("scroll", scrolled, {passive: true});
      for (const type of ["wheel", "touchstart", "pointerdown", "keydown"]) target.addEventListener(type, handled, {passive: true});
    }
    resizer = new ResizeObserver(() => {
      if ((atEnd || pinned) && active) toEnd();
    });
    observeSections();

    const offs = [
      config.on("reload", rebuild),
      config.on("saved", (sent) => {
        // The state has what follows from these: the next timer, what the device is and whether it can be stopped.
        if (sent.timers || sent.updates || sent.container || sent.connection || sent.emulator) runState.refresh().catch(() => {});
        clearErrors();
      }),
      config.on("failed", (error) => showError(error)),
      runState.on("run", (run, previous) => {
        // An update this page did not start (the automatic one): show its output here too.
        if (run.kind === "update" && run.state !== "idle" && previous && previous.state === "idle" && !startingUpdate) showUpdateLog(logStore.lastSeq);
        // The next automatic update and the last one; the versions come with the `versions` event.
        if (previous && previous.kind === "update" && previous.state !== "idle" && run.state === "idle") runState.refresh().catch(() => {});
      }),
    ];
    return () => {
      for (const off of offs) off();
      for (const target of targets) {
        target.removeEventListener("scroll", scrolled);
        for (const type of ["wheel", "touchstart", "pointerdown", "keydown"]) target.removeEventListener(type, handled);
      }
      resizer?.disconnect();
      if (frame) cancelAnimationFrame(frame);
      if (webuiPoll) clearTimeout(webuiPoll);
    };
  });
</script>

{#snippet changelog(key: string)}
  {#if about.changelog && about.changelog[key]}<a class="external-link" href={about.changelog[key]} target="_blank" rel="noopener noreferrer">{t("update.changelog")}</a>{/if}
{/snippet}

{#snippet linkGroup(key: string, links: any[])}
  <div class="link-group" role="group" aria-labelledby={`about-group-${key}`}>
    <h3 class="part-title" id={`about-group-${key}`}>{t(`about.group.${key}`)}</h3>
    <ul class="link-list">
      {#each links || [] as link}<li><a class="external-link" href={linkUrl(link.url, lang())} target="_blank" rel="noopener noreferrer">{t(`about.link.${link.key}`)}</a></li>{/each}
    </ul>
  </div>
{/snippet}

{#snippet select(path: string, options: {value: string; key?: string; text?: string}[], id: string, onchange?: (value: string) => void)}
  <select class="input" {id} value={String(value(path))} onchange={(event) => {
      set(path, event.currentTarget.value);
      onchange?.(event.currentTarget.value);
    }}>
    {#each options as option}<option value={option.value}>{option.key ? t(option.key) : option.text}</option>{/each}
  </select>
{/snippet}

<!-- One of MaaCore's methods for the game's window, by its number. -->
{#snippet methodSelect(path: string, choices: number[], id: string, disabled: boolean)}
  <select class="input" {id} value={String(value(path))} {disabled} onchange={(event) => set(path, Number(event.currentTarget.value))}>
    {#each choices as choice}<option value={String(choice)}>{t(`settings.${path}.${choice}`)}</option>{/each}
  </select>
{/snippet}

<!-- A tick box whose label is named after its config path. -->
{#snippet box(path: string, helpKey?: string)}
  <Check {path} labelKey={`settings.${path}`} {helpKey} checked={value(path) === true} error={errors[path]} onchange={(checked) => set(path, checked)} />
{/snippet}

{#snippet text(path: string, id: string, placeholderKey?: string, disabled: boolean = false)}
  <input type="text" class="input" {id} {disabled} value={value(path) ?? ""} autocomplete="off" spellcheck="false" placeholder={placeholderKey ? t(placeholderKey) : undefined} oninput={(event) => set(path, event.currentTarget.value)} />
{/snippet}

{#snippet releaseNotes(release: any)}
  <div class="release-notes">
    <h4 class="notes-title">{t("webui.whats_new")}</h4>
    {#each noteBlocks(release.notes) as block}
      {#if block.kind === "heading"}
        <p class="notes-heading">{block.text}</p>
      {:else if block.kind === "list"}
        <ul>{#each block.items as item}<li>{item}</li>{/each}</ul>
      {:else}
        <p>{#each block.lines as line, index}{#if index}<br />{/if}{line}{/each}</p>
      {/if}
    {/each}
    {#if release.url}<a class="notes-link" href={release.url} target="_blank" rel="noopener noreferrer">{t("webui.view_release")}</a>{/if}
  </div>
{/snippet}

<!-- The update under way or the last one: its steps, how it ended, and its log. -->
{#snippet updateResult(info: any)}
  {const steps = $derived(stepList(info.update))}
  <div class="webui-result" aria-live="polite">{#if outcome.kind !== "none" || webuiBusy === "update"}
      {#if outcome.kind === "running" || webuiBusy === "update"}
        <p class="test-summary">{t("webui.running", {version: (outcome as any).to || (info.newer ?? "")})}</p>
        {#if webuiLost}<p class="muted">{t("webui.restarting")}</p>{/if}
      {:else if outcome.kind === "done"}
        {const done = $derived(outcome as any)}
        <p class="test-summary ok">{done.at ? t("webui.done_at", {version: done.to, time: formatTime(done.at)}) : t("webui.done", {version: done.to})}</p>
      {:else}
        {const ended = $derived(outcome as any)}
        <p class="test-summary bad">{t(ended.kind === "back" ? "webui.back" : "webui.failed", {version: ended.to, from: ended.from, reason: ended.reason})}</p>
        {#if ended.problems.length}
          <p class="error-text">{t("webui.rollback_problems")}</p>
          <ul class="notes">{#each ended.problems as problem}<li>{problem}</li>{/each}</ul>
        {/if}
      {/if}
      {#if outcome.kind !== "done" && steps.length}
        <ol class="steps update-steps">
          {#each steps as step}
            <li class={["step", step.state === "done" && "ok", step.state === "failed" && "bad", `step-${step.state}`]}><Icon name={STEP_ICONS[step.state]} size={14} /><span class="step-name">{t(`webui.step.${step.name}`)}</span><span class="step-detail">{step.state === "skipped" ? t("webui.step.skipped") : ""}</span></li>
          {/each}
        </ol>
      {/if}
      {#if outcome.kind !== "none"}
        <div class="section-actions"><button type="button" class="btn btn-small btn-quiet" onclick={toggleWebuiLog}>{t(webuiLogText === null ? "webui.show_log" : "webui.hide_log")}</button></div>
        {#if webuiLogText !== null}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <pre class="webui-log" tabindex="0" bind:this={webuiLog}>{webuiLogText || t("webui.log_empty")}</pre>
        {/if}
      {/if}
    {/if}</div>
{/snippet}

<section class={["view", "view-settings", active && "active"]} data-view="settings">
  <nav class="settings-nav" aria-label={t("nav.settings")}>
    <ul>
      {#each navSections as key (key)}
        <li><a href={`#settings-${key}`} class="nav-link" aria-current={currentSection === `settings-${key}` ? "location" : undefined} onclick={(event) => jumpTo(event, key)}>{t(`settings.section.${key}`)}</a></li>
      {/each}
    </ul>
  </nav>
  <div class="settings-content" bind:this={content}>
    {#key reloadKey}
      {#if snapshot && snapshot.connection}
        <Section key="connection">
          <!-- With the preset Waydroid the address may stay empty (DESIGN 9.5): another placeholder and help line. -->
          <Row path="connection.preset" labelKey="settings.connection.preset" helpKey={presetHelpKey(preset, runState.system)} error={errors["connection.preset"]}>
            {#snippet children(id)}{@render select("connection.preset", presetChoices(runState.system, preset).map((option: string) => (option === "PC" ? {value: option, key: "settings.connection.preset_pc"} : option === "PlayCover" ? {value: option, key: "settings.connection.preset_playcover"} : {value: option, text: option})), id, (next) => (preset = next))}{/snippet}
          </Row>
          {#if preset === "PC"}
            {#if adminNoteKey(runState.elevation, owner)}<div class="admin-note"><AdminNote /></div>{/if}
            <Row path="window.screencap" labelKey="settings.window.screencap" helpKey={Number(live("window.mouse")) === 256 ? "settings.window.printwindow_only" : undefined} error={errors["window.screencap"]}>
              {#snippet children(id)}{@render methodSelect("window.screencap", WINDOW_METHODS.screencap, id, Number(live("window.mouse")) === 256)}{/snippet}
            </Row>
            <Row path="window.mouse" labelKey="settings.window.mouse" error={errors["window.mouse"]}>
              {#snippet children(id)}{@render methodSelect("window.mouse", WINDOW_METHODS.mouse, id, false)}{/snippet}
            </Row>
            <Row path="window.keyboard" labelKey="settings.window.keyboard" error={errors["window.keyboard"]}>
              {#snippet children(id)}{@render methodSelect("window.keyboard", WINDOW_METHODS.keyboard, id, false)}{/snippet}
            </Row>
            {@render box("window.mute")}
          {:else if preset === "PlayCover"}
            <Row path="connection.address" labelKey="settings.connection.address" helpKey="settings.playcover.address_help" error={errors["connection.address"]}>
              {#snippet children(id)}{@render text("connection.address", id, addressPlaceholderKey(preset))}{/snippet}
            </Row>
            <Row path="playcover.screencap" labelKey="settings.playcover.screencap" helpKey={live("playcover.screencap") === "MacSCK" ? "settings.playcover.screencap_help" : undefined} error={errors["playcover.screencap"]}>
              {#snippet children(id)}{@render select("playcover.screencap", PLAYCOVER_SCREENCAPS.map((option) => ({value: option, key: `settings.playcover.screencap.${option}`})), id)}{/snippet}
            </Row>
            {#if recordingNote}
              <div class="admin-note"><p class="admin-text">{t(recordingNote)}</p>{#if owner}<button type="button" class="btn" onclick={allowRecording}>{t("settings.playcover.allow")}</button>{/if}</div>
            {/if}
          {:else}
          <Row path="connection.address" labelKey="settings.connection.address" error={errors["connection.address"]}>
            {#snippet children(id)}{@render text("connection.address", id, addressPlaceholderKey(preset))}{/snippet}
          </Row>
          <Row path="connection.adb_path" labelKey="settings.connection.adb_path" helpKey={owner ? undefined : LOCAL_ONLY} error={errors["connection.adb_path"]}>
            {#snippet children(id)}{@render text("connection.adb_path", id, undefined, !owner)}{/snippet}
          </Row>
          <Row path="connection.config" labelKey="settings.connection.config" helpKey="settings.connection.config_help" error={errors["connection.config"]}>
            {#snippet children(id)}{@render select("connection.config", [{value: "", key: "settings.connection.config_auto"}, ...connectionConfigs(runState.system, configName).map(configOption)], id, configChosen)}{/snippet}
          </Row>
          {#if configName === "ARPS"}
            <!-- A real phone: its screen before, during and after a run. -->
            <p class="help">{t("settings.arps.help")}</p>
            {@render box("arps.power_on")}
            {@render box("arps.keep_on")}
            <Row path="arps.exit" labelKey="settings.arps.exit" error={errors["arps.exit"]}>
              {#snippet children(id)}{@render select("arps.exit", ["restore_previous", "keep_on", "turn_off"].map((option) => ({value: option, key: `settings.arps.exit.${option}`})), id)}{/snippet}
            </Row>
          {:else if extrasKind(runState.system, configName) === "mumu"}
            <Check path="emulator.mumu_extras" labelKey="settings.emulator.mumu_extras" helpKey="settings.emulator.mumu_extras_help" checked={value("emulator.mumu_extras") === true} error={errors["emulator.mumu_extras"]} onchange={(checked) => set("emulator.mumu_extras", checked)} />
            {#if live("emulator.mumu_extras") === true}
              <Row path="emulator.mumu_path" labelKey="settings.emulator.mumu_path" helpKey={owner ? undefined : LOCAL_ONLY} error={errors["emulator.mumu_path"]}>
                {#snippet children(id)}{@render text("emulator.mumu_path", id, "settings.emulator.mumu_placeholder", !owner)}{/snippet}
              </Row>
              {@render box("emulator.mumu_touch", "settings.emulator.mumu_touch_help")}
              <Check path="emulator.mumu_bridge" labelKey="settings.emulator.mumu_bridge" helpKey="settings.emulator.mumu_bridge_help" checked={value("emulator.mumu_bridge") === true} error={errors["emulator.mumu_bridge"]} onchange={(checked) => set("emulator.mumu_bridge", checked)} />
              {#if live("emulator.mumu_bridge") === true}
                <Row path="emulator.mumu_index" labelKey="settings.emulator.index" error={errors["emulator.mumu_index"]}>
                  {#snippet children(id)}<input type="number" class="input input-number" {id} min="0" max="1023" step="1" value={String(value("emulator.mumu_index") ?? 0)} inputmode="numeric" oninput={wholeInput("emulator.mumu_index", 0, 1023)} />{/snippet}
                </Row>
              {/if}
            {/if}
          {:else if extrasKind(runState.system, configName) === "ld"}
            <Check path="emulator.ld_extras" labelKey="settings.emulator.ld_extras" helpKey="settings.emulator.ld_extras_help" checked={value("emulator.ld_extras") === true} error={errors["emulator.ld_extras"]} onchange={(checked) => set("emulator.ld_extras", checked)} />
            {#if live("emulator.ld_extras") === true}
              <Row path="emulator.ld_path" labelKey="settings.emulator.ld_path" helpKey={owner ? undefined : LOCAL_ONLY} error={errors["emulator.ld_path"]}>
                {#snippet children(id)}{@render text("emulator.ld_path", id, "settings.emulator.ld_placeholder", !owner)}{/snippet}
              </Row>
              <Row path="emulator.ld_index" labelKey="settings.emulator.index" error={errors["emulator.ld_index"]}>
                {#snippet children(id)}<input type="number" class="input input-number" {id} min="0" max="1023" step="1" value={value("emulator.ld_index") === null || value("emulator.ld_index") === undefined ? "" : String(value("emulator.ld_index"))} placeholder={t("settings.emulator.ld_index_placeholder")} inputmode="numeric" oninput={ldIndexInput} />{/snippet}
              </Row>
            {/if}
          {/if}
          {#if !mumuTouch}
            <Row path="instance_options.touch_mode" labelKey="settings.connection.touch_mode" error={errors["instance_options.touch_mode"]}>
              {#snippet children(id)}{@render select("instance_options.touch_mode", TOUCH_MODES.map((option) => ({value: option, key: `touch_mode.${option}`})), id, touchChosen)}{/snippet}
            </Row>
          {/if}
          {@render box("connection.adb_restart")}
          {@render box("connection.adb_hard_restart", "settings.connection.adb_restart_help")}
          <Check path="instance_options.adb_lite_enabled" labelKey="settings.connection.adb_lite" helpKey="settings.connection.adb_lite_help" checked={value("instance_options.adb_lite_enabled") === true} error={errors["instance_options.adb_lite_enabled"]} onchange={(checked) => set("instance_options.adb_lite_enabled", checked)} />
          <Check path="instance_options.kill_adb_on_exit" labelKey="settings.connection.kill_adb_on_exit" checked={value("instance_options.kill_adb_on_exit") === true} error={errors["instance_options.kill_adb_on_exit"]} onchange={(checked) => set("instance_options.kill_adb_on_exit", checked)} />
          <Check path="instance_options.deployment_with_pause" labelKey="settings.connection.deployment_with_pause" checked={value("instance_options.deployment_with_pause") === true} error={errors["instance_options.deployment_with_pause"]} onchange={(checked) => set("instance_options.deployment_with_pause", checked)} />
          {/if}
          <div class="section-actions">
            <button type="button" class="btn" disabled={testing} onclick={testConnection}><Icon name="check" size={14} /><span>{t("btn.test_connection")}</span></button>
            {#if runState.system === "windows" && owner && preset !== "PC"}<button type="button" class="btn" disabled={finding} onclick={findEmulators}><Icon name="search" size={14} /><span>{t(finding ? "settings.connection.finding" : "btn.find_emulators")}</span></button>{/if}
          </div>
          {#if emulators}
            <div class="found-emulators" aria-live="polite">
              {#if emulators.length === 0}
                <p class="muted">{t("settings.connection.no_emulators")}</p>
              {:else}
                <p class="help">{t("settings.connection.emulators_help")}</p>
                {#each emulators as found}
                  {#if !found.adb_listed}<p class="muted">{t(found.addresses.length ? "settings.connection.emulator_usual" : "settings.connection.emulator_no_address", {name: found.name})}</p>{/if}
                  {#if !found.adb}<p class="muted">{t("settings.connection.emulator_no_adb", {name: found.name})}</p>{/if}
                  <div class="emulator-addresses">
                    {#each found.addresses as address}<button type="button" class="btn btn-small" onclick={() => useEmulator(found, address)}>{`${found.name} · ${address}`}</button>{/each}
                  </div>
                {/each}
              {/if}
            </div>
          {/if}
          <div class="test-result" aria-live="polite">{#if testResult}
              {#if testResult.running}
                <p class="muted">{t("settings.connection.testing")}</p>
              {:else}
                <p class={["test-summary", testResult.ok ? "ok" : "bad"]}>{t(testResult.ok ? "settings.connection.test_ok" : "settings.connection.test_failed")}</p>
                <ol class="steps">
                  {#each testResult.steps || [] as step}
                    <li class={["step", step.ok ? "ok" : "bad"]}><Icon name={step.ok ? "check" : "x"} size={14} /><span class="step-name">{stepName(step.name)}</span><span class="step-detail">{step.detail || ""}</span></li>
                  {/each}
                </ol>
                {#if testResult.error}<p class="error-text">{testResult.error}</p>{/if}
              {/if}
            {/if}</div>
        </Section>

        {#if showsContainer}
          <!-- The device's container: chosen among the Android containers docker finds, started before a run
               (DESIGN 9.2); 完成后 on 一键长草 stops it. -->
          <ContainerSection {value} {errors} {set} />
        {/if}
        {#if showsStartup}
          <!-- 设置 → 启动设置 (SPEC 5.3), as in MAA's GUI: the emulator's program, started when the device does not answer. 完成后 on 一键长草 closes it. -->
          <Section key="emulator">
            {#if preset === "PC"}
              {@render box("window.start", "settings.window.start_help")}
              <Row path="window.program" labelKey="settings.window.program" helpKey={owner ? "settings.window.program_help" : LOCAL_ONLY} error={errors["window.program"]}>
                {#snippet children(id)}{@render text("window.program", id, "settings.window.program_placeholder", !owner)}{/snippet}
              </Row>
              <Row path="window.args" labelKey="settings.emulator.args" error={errors["window.args"]}>
                {#snippet children(id)}{@render text("window.args", id, undefined, !owner)}{/snippet}
              </Row>
              <Row path="window.wait_seconds" labelKey="settings.window.wait" helpKey="settings.window.wait_help" error={errors["window.wait_seconds"]}>
                {#snippet children(id)}<input type="number" class="input input-number" {id} min="10" max="900" step="1" value={String(value("window.wait_seconds") ?? 60)} inputmode="numeric" oninput={wholeInput("window.wait_seconds", 10, 900)} />{/snippet}
              </Row>
            {:else}
              <Row path="emulator.program" labelKey="settings.emulator.program" helpKey={owner ? `settings.emulator.program_help${forMac}` : LOCAL_ONLY} error={errors["emulator.program"]}>
                {#snippet children(id)}{@render text("emulator.program", id, `settings.emulator.program_placeholder${forMac}`, !owner)}{/snippet}
              </Row>
              <Row path="emulator.args" labelKey="settings.emulator.args" error={errors["emulator.args"]}>
                {#snippet children(id)}{@render text("emulator.args", id, forMac ? undefined : "settings.emulator.args_placeholder", !owner)}{/snippet}
              </Row>
              <Row path="emulator.wait_seconds" labelKey="settings.emulator.wait" helpKey="settings.emulator.wait_help" error={errors["emulator.wait_seconds"]}>
                {#snippet children(id)}<input type="number" class="input input-number" {id} min="10" max="900" step="1" value={String(value("emulator.wait_seconds") ?? 120)} inputmode="numeric" oninput={wholeInput("emulator.wait_seconds", 10, 900)} />{/snippet}
              </Row>
              <Check path="container.start" labelKey="settings.emulator.start" helpKey="settings.emulator.start_help" checked={value("container.start") === true} disabled={!emulatorSet} error={errors["container.start"]} onchange={(checked) => set("container.start", checked)} />
            {/if}
          </Section>
        {/if}

        <Section key="game">
          <Row path="client_type" labelKey="settings.game.client_type" helpKey="settings.game.client_type_help" error={errors["client_type"]}>
            {#snippet children(id)}{@render select("client_type", CLIENT_TYPES.map((option) => ({value: option, key: `client_type.${option}`})), id)}{/snippet}
          </Row>
          <!-- Programs, so only on this computer (SPEC 4.3). -->
          {#each ["script_before", "script_after"] as key}
            <Row path={`run.${key}`} labelKey={`settings.run.${key}`} helpKey={!owner ? LOCAL_ONLY : key === "script_after" ? "settings.run.script_help" : undefined} error={errors[`run.${key}`]}>
              {#snippet children(id)}
                <span class="script-line">
                  <input type="checkbox" checked={value(`run.${key}_on`) === true} aria-label={t("settings.run.script_on", {name: t(`settings.run.${key}`)})} title={t("settings.run.script_on", {name: t(`settings.run.${key}`)})} data-config-path={`run.${key}_on`} onchange={(event) => set(`run.${key}_on`, event.currentTarget.checked)} />
                  {@render text(`run.${key}`, id, `settings.run.${key}_placeholder${runState.system === "windows" ? ".windows" : ""}`, !owner)}
                </span>
              {/snippet}
            </Row>
          {/each}
          {@render box("run.script_on_battle")}
          {@render box("run.script_on_stop", "settings.run.script_on_stop_help")}
          {@render box("run.limit", "settings.run.limit_help")}
          {#if live("run.limit") === true}
            <Row path="run.limit_minutes" labelKey="settings.run.limit_minutes" error={errors["run.limit_minutes"]}>
              {#snippet children(id)}<input type="number" class="input input-number" {id} min="1" max="11451" step="1" value={String(value("run.limit_minutes") ?? 240)} inputmode="numeric" oninput={wholeInput("run.limit_minutes", 1, 11451)} />{/snippet}
            </Row>
            {@render box("run.limit_post_action")}
          {/if}
          {@render box("run.keep_awake")}
          {#if live("run.keep_awake") === true}{@render box("run.keep_screen_on")}{/if}
        </Section>

        <Section key="schedule">
          <Check path="timers.force" labelKey="settings.schedule.force" helpKey="settings.schedule.force_help" checked={value("timers.force") === true} error={errors["timers.force"]} onchange={(checked) => set("timers.force", checked)} />
          {@render box("timers.notify", "settings.timers.notify_help")}
          {#if live("timers.notify") === true}
            <Row path="timers.notify_minutes" labelKey="settings.timers.notify_minutes" error={errors["timers.notify_minutes"]}>
              {#snippet children(id)}<input type="number" class="input input-number" {id} min="1" max="1439" step="1" value={String(value("timers.notify_minutes") ?? 5)} inputmode="numeric" oninput={wholeInput("timers.notify_minutes", 1, 1439)} />{/snippet}
            </Row>
          {/if}
          <div class="setting" data-config-path="timers.items">
            <div class="timer-grid">
              {#each timers as row, index (row.id)}
                <div class="timer-row setting" data-config-path={`timers.items.${index}`}>
                  <label class="check" for={row.id}><input type="checkbox" id={row.id} bind:checked={row.enabled} onchange={() => updateTimer(index)} /><span>{t("settings.schedule.timer_n", {n: index + 1})}</span></label>
                  <div class={["timer-time", !row.enabled && "off"]}>
                    <select class="input input-hm" aria-label={t("settings.schedule.hour_n", {n: index + 1})} bind:value={row.hour} onchange={() => updateTimer(index)}>
                      {#each HOURS as option}<option value={option}>{option}</option>{/each}
                    </select>
                    <span aria-hidden="true">:</span>
                    <select class="input input-hm" aria-label={t("settings.schedule.minute_n", {n: index + 1})} bind:value={row.minute} onchange={() => updateTimer(index)}>
                      {#each MINUTES as option}<option value={option}>{option}</option>{/each}
                    </select>
                  </div>
                  <p class="field-error" hidden={!errors[`timers.items.${index}`]}>{errors[`timers.items.${index}`] || ""}</p>
                </div>
              {/each}
            </div>
            <p class="field-error" hidden={!errors["timers.items"]}>{errors["timers.items"] || ""}</p>
          </div>
          <p class={["next-timer", runState.enabled === false && "timers-off"]}>{nextTimerText}</p>
          <p class="help">{t("settings.schedule.no_coordination")}</p>
        </Section>

        <Section key="performance">
          {const gpu = $derived(value("static_options.gpu_ocr"))}
          <div class="field field-bool setting" data-config-path="static_options.gpu_ocr">
            <label class="check" for={gpuId}><input type="checkbox" id={gpuId} checked={isSet(gpu)} onchange={(event) => {
                  gpuOn = event.currentTarget.checked;
                  updateGpu();
                }} /><span>{t("settings.performance.gpu")}</span></label>
            <div class="inline-field">
              <label for={gpuIndexId}>{t("settings.performance.gpu_index")}</label>
              <input bind:this={gpuIndex} type="number" class="input input-number" id={gpuIndexId} min="0" step="1" value={gpu === null || gpu === undefined ? "0" : String(gpu)} disabled={!gpuOn} aria-invalid={gpuInvalid === null ? undefined : (String(gpuInvalid) as "true" | "false")} oninput={updateGpu} />
            </div>
            <p class="field-error" hidden={!errors["static_options.gpu_ocr"]}>{errors["static_options.gpu_ocr"] || ""}</p>
            <p class="help">{t("settings.performance.gpu_help")}</p>
          </div>
          {#if gpuOn}
            <Row path="static_options.gpu_backend" labelKey="settings.performance.gpu_backend" helpKey={`settings.performance.gpu_backend_help.${runState.system === "windows" || runState.system === "macos" ? runState.system : "linux"}`} error={errors["static_options.gpu_backend"]}>
              {#snippet children(id)}{@render select("static_options.gpu_backend", gpuBackends(runState.system, String(live("static_options.gpu_backend"))).map((option) => ({value: option, key: `settings.performance.gpu_backend.${option}`})), id)}{/snippet}
            </Row>
          {/if}
          <div class="ocr-test">
            <div class="section-actions">
              <button type="button" class="btn" disabled={ocrTesting} onclick={testOcr}><Icon name="check" size={14} /><span>{t("settings.performance.ocr_test.button")}</span></button>
            </div>
            <p class="help">{t("settings.performance.ocr_test.button_help")}</p>
            <div class="test-result" aria-live="polite">{#if ocrTesting}
                <p class="muted">{t("settings.performance.ocr_test.testing")}</p>
              {:else if ocrError}
                <p class="error-text">{ocrError}</p>
              {:else if ocrView}
                <p class={["test-summary", ocrView.line.ok ? "ok" : "bad"]}>{ocrView.line.text}</p>
                {#if ocrView.suggestion}<p class="help">{t(ocrView.suggestion)}</p>{/if}
                {#if ocrView.details}
                  <details class="ocr-details">
                    <summary>{t("settings.performance.ocr_test.view_details")}</summary>
                    <dl class="version-list">
                      {#each ocrView.facts as fact}<dt>{fact.label}</dt><dd>{fact.value}</dd>{/each}
                    </dl>
                    {#if ocrView.message}<p class="step-detail ocr-message">{ocrView.message}</p>{/if}
                    <ol class="steps ocr-cases">
                      {#each ocrView.rows as row}
                        <li>
                          <div class={["step", row.passed ? "ok" : "bad"]}><Icon name={row.passed ? "check" : "x"} size={14} /><span class="step-name">{`${row.status} ${row.id}`}</span><span class="step-detail">{row.meta}</span></div>
                          {#if row.reason}<p class="error-text">{row.reason}</p>{/if}
                          <p class="step-detail">{row.expected}</p>
                          <p class="step-detail">{row.actual}</p>
                        </li>
                      {/each}
                    </ol>
                  </details>
                {/if}
              {/if}</div>
          </div>
          <Row path="ui.shot_interval" labelKey="settings.performance.shot_interval" helpKey="settings.performance.shot_interval_help" error={errors["ui.shot_interval"]}>
            {#snippet children(id)}<input type="number" class="input input-number" {id} min={SHOT_SECONDS.low} max={SHOT_SECONDS.high} step="1" value={String(value("ui.shot_interval") ?? SHOT_SECONDS.usual)} inputmode="numeric" oninput={wholeInput("ui.shot_interval", SHOT_SECONDS.low, SHOT_SECONDS.high)} />{/snippet}
          </Row>
        </Section>

        <Section key="ui">
          <Row path="ui.lang" labelKey="settings.ui.lang" error={errors["ui.lang"]}>
            {#snippet children(id)}
              <select class="input" {id} value={snapshot.ui && snapshot.ui.lang === "en" ? "en" : "zh"} onchange={changeLang}>
                <option value="zh">简体中文</option>
                <option value="en">English</option>
              </select>
            {/snippet}
          </Row>
          <Row path="ui.theme" labelKey="settings.ui.theme" error={errors["ui.theme"]}>
            {#snippet children(id)}{@render select("ui.theme", THEMES.map((option) => ({value: option, key: `settings.ui.theme.${option}`})), id, applyTheme)}{/snippet}
          </Row>
          <!-- 退出登录, for a browser that had to log in (SPEC 7). -->
          <div class="section-actions logout-row"><LogoutButton /></div>
        </Section>

        <!-- 关于: the version and the links of this project and of MAA (DESIGN 11). MAA's own support channels are left out. -->
        <Section key="about">
          <p class="about-name">{`MaaCPFS ${about.version || runState.version}`}</p>
          <p class="help">{t("about.text")}</p>
          {@render linkGroup("project", about.project)}
          {@render linkGroup("maa", about.maa)}
        </Section>

        <Section key="update">
          <Part key="common">
            <Check path="updates.auto" labelKey="settings.update.auto" helpKey="settings.update.auto_help" checked={value("updates.auto") === true} error={errors["updates.auto"]} onchange={(checked) => set("updates.auto", checked)} />
            <Row path="updates.interval_hours" labelKey="settings.update.interval" error={errors["updates.interval_hours"]}>
              {#snippet children(id)}<input type="number" class="input input-number" {id} min="1" max="168" step="1" value={String(value("updates.interval_hours") ?? 24)} inputmode="numeric" oninput={wholeInput("updates.interval_hours", 1, 168)} />{/snippet}
            </Row>
            <p class="next-timer" hidden={!runState.nextUpdate}>{runState.nextUpdate ? t("settings.update.next", {time: formatTime(runState.nextUpdate)}) : ""}</p>
            <p class="last-auto" hidden={!lastAuto}>{#if lastAuto}<span>{lastAuto.text}</span>{#if lastAuto.seq !== null}{" "}<button type="button" class="btn btn-small btn-quiet" onclick={() => viewAutoLog(lastAuto.seq as number)}>{t("settings.update.view_log")}</button>{/if}{/if}</p>
          </Part>
          <!-- With the output of MAA's updates, by hand or automatic, right below their buttons. -->
          <Part key="maa">
            <div class="versions">
              {#if !versions}
                <p class="muted">{t("msg.loading")}</p>
              {:else if versions.error}
                <p class="error-text">{versions.error}</p>
              {:else}
                {const resource = $derived(versions.resource || {})}
                <dl class="version-list">
                  {#each [...(hasMaaCli(versions) ? [["versions.maa_cli", versions.maa_cli]] : []), ["versions.maa_core", versions.maa_core], ["versions.resource_date", resource.last_updated], ["versions.activity", resource.activity]] as [key, shown]}
                    <dt>{t(key)}</dt>
                    <dd>{shown || "—"}</dd>
                  {/each}
                </dl>
                {#if versionNotes.length}
                  <div class="notice notice-warn"><Icon name="warn" size={16} /><ul class="notes">{#each versionNotes as note}<li>{lang() === "zh" ? chinese(note, () => null) : note}</li>{/each}</ul></div>
                {/if}
                {#if versions.core_waiting}
                  <div class="notice notice-warn core-waiting"><Icon name="warn" size={16} /><div><p>{t("core.waiting", {version: versions.core_waiting, current: versions.maa_core})}</p>
                    <button type="button" class="btn btn-small" disabled={updateBusy || !runState.idle} onclick={() => useVanilla(versions.core_waiting)}>{t("core.vanilla", {version: versions.core_waiting})}</button></div></div>
                {/if}
                {#if versionsLoading}<p class="muted">{t("msg.loading")}</p>{/if}
              {/if}
            </div>
            <div class="section-actions">
              {#each updateTargets as target (target)}
                <button type="button" class="btn" data-target={target} disabled={updateBusy || !runState.idle} onclick={() => startUpdate(target)}>{t(`update.${target}`)}</button>
              {/each}
              <span class="spacer"></span>
              {@render changelog("maa")}
            </div>
            <p class="help">{t("update.help")}</p>
            <div class="update-log">{#if updateLogSince !== null}{#key updateLogKey}<LogPanel store={logStore} titleKey="update.log_title" sinceSeq={updateLogSince} compact bind:element={updateLogElement} />{/key}{/if}</div>
          </Part>
          <Part key="webui">
            <div class="webui-update">
              {#if !webui}
                {#if webuiError}<p class="error-text">{webuiError}</p>{:else}<p class="muted">{t("msg.loading")}</p>{/if}
              {:else}
                {const info = $derived(webui)}
                {const release = $derived(info.release)}
                <dl class="version-list">
                  <dt>{t("webui.current")}</dt>
                  <dd>{info.version}</dd>
                  <dt>{t("webui.latest")}</dt>
                  <dd>{release ? (release.published_at ? t("webui.latest_value", {version: release.version, date: releaseDate(release.published_at)}) : release.version) : t(info.checked_at ? "webui.no_release" : "webui.not_checked")}{#if release && !info.newer}<span class="muted">{` · ${t("webui.up_to_date")}`}</span>{/if}</dd>
                  <dt>{t("webui.checked_at")}</dt>
                  <dd>{info.checked_at ? formatTime(info.checked_at) : "—"}</dd>
                </dl>
                {#if info.error}<p class="muted quiet-error">{info.error.code === "rate_limited" ? t("webui.rate_limited") : t("webui.check_failed", {text: info.error.text})}</p>{/if}
                {#if info.newer && release}{@render releaseNotes(release)}{/if}
                <div class="section-actions">
                  {#if info.newer}
                    <button type="button" class="btn btn-primary" disabled={webuiRunning || Boolean(webuiBusy) || !runState.idle || !(info.eligible && info.eligible.ok)} onclick={() => startWebuiUpdate(info.newer)}>{t("webui.update_to", {version: info.newer})}</button>
                  {/if}
                  <button type="button" class="btn" disabled={Boolean(webuiBusy) || webuiRunning || !info.enabled} onclick={checkWebui}><Icon name="refresh" size={14} /><span>{t(webuiBusy === "check" ? "webui.checking" : "webui.check")}</span></button>
                  <span class="spacer"></span>
                  {@render changelog("webui")}
                </div>
                {#if blocked}
                  <div class="webui-blocked">
                    <p class="help">{t(blocked.key, blocked.vars)}</p>
                    {#if info.eligible.commands && info.eligible.commands.length}<pre class="commands"><code>{info.eligible.commands.join("\n")}</code></pre>{/if}
                  </div>
                {/if}
                {@render updateResult(info)}
                <p class="help">{t("webui.help")}</p>
              {/if}
            </div>
          </Part>
        </Section>
      {/if}
    {/key}
  </div>
</section>
