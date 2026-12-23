<script lang="ts">
  // Collapsible screenshot panel (GET /api/screenshot.png) in the side column of 一键长草, 自动战斗 and 牛杂. The picture
  // refreshes every few seconds (设置 → 性能设置 → 截图刷新间隔, lib/shot.ts) while the panel is open, a view with the side column is shown (`active`) and the browser tab is
  // visible; one request at a time. When that becomes true again, a picture older than the interval is replaced at once.
  //
  // With touch input allowed by the server (`touch` in /api/state) and 仅查看 unticked, the picture also taps, swipes
  // and long-presses the device and a Back button sends the back key (DESIGN 9.3, rules in lib/touch.ts). 仅查看 is
  // ticked by default; then the picture is only a picture and the Back button is hidden. While a task runs nothing is
  // sent, unless it is paused: the 暂停任务 / 继续任务 button of the head row (9.8) shows while a task runs, whatever the two say.
  //
  // The head row keeps one height and never wraps, and the hint sits in it, so the picture never moves because of a
  // hint. Short of room, the space between the controls shrinks, then the title's text goes (the toggle keeps its name);
  // only then is a hint cut to two lines.
  import {onDestroy, onMount, tick, untrack} from "svelte";
  import {errorText, followLogin, post} from "../lib/api";
  import {onLangChange, t} from "../lib/i18n.svelte";
  import {nextId} from "../lib/ids";
  import {at, storageKey} from "../lib/prefix";
  import {shotIntervalMs} from "../lib/shot";
  import {blockReason, gestureAction, leftText, pauseShown, resumeDeadline, runBlocks, toImagePoint} from "../lib/touch";
  import {config, runState, type Run} from "../state/store.svelte";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";

  const interval = () => shotIntervalMs(config.doc.ui && config.doc.ui.shot_interval);
  // Per profile: every profile has the same origin, and 仅查看 must not change elsewhere.
  const STORAGE_KEY = storageKey("maa-webui.screenshot");
  const AFTER_ACTION_MS = [400, 1000]; // new pictures after an action: the game animates
  const FIT_STEPS = ["tight", "tighter", "no-title"]; // what the head row gives up when short of room, in order
  const FIT_LAST = "back-icon"; // and only when its controls still do not fit: a paused run in English in a small window

  let {active = false}: {active?: boolean} = $props();

  function loadPrefs(): {open?: boolean; view_only?: boolean} {
    try {
      return JSON.parse(localStorage.getItem(STORAGE_KEY) || "null") || {};
    } catch {
      return {};
    }
  }

  const prefs = loadPrefs();
  const bodyId = nextId("shot");
  const viewOnlyId = nextId("shot-view-only");
  let open = $state(prefs.open === true);
  let viewOnly = $state(prefs.view_only !== false);
  let busy = $state(false);
  let inflight: Promise<void> | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let url: string | null = null;
  let shotAt = 0; // when the last capture started (ms)
  let pictureAt = 0; // when the picture shown was taken (ms)
  let failed = false; // the last refresh failed
  let acting = false; // one touch action at a time, until the picture after it is shown
  let gesture: {id: number; start: {x: number; y: number}; x: number; y: number; at: number; moved: number} | null = null;
  let markTimer: ReturnType<typeof setTimeout> | undefined;
  let gone = false;

  // What the frame shows: the picture, a black screen while the device is off, or a message.
  let imageShown = $state(false);
  let offShown = $state(false);
  let offTextShown = $state(true);
  let message: {key: string | null; text: string; error: boolean} | null = $state({key: "shot.empty", text: "", error: false});
  // The hint of the head row: a key (follows the language) or a text (an error).
  let hint: {key: string | null; text: string | null} = $state({key: null, text: null});
  let pauseBusy = $state(false);

  let head: HTMLDivElement;
  let image: HTMLImageElement;
  let frame: HTMLDivElement;
  let mark: HTMLSpanElement;

  // The game's Windows client has no picture or touch here yet (SPEC 5.4): the panel only says so.
  const touchEnabled = $derived(runState.touch === true && runState.deviceKind !== "window");
  const interactive = $derived(touchEnabled && !viewOnly);
  const blocked = $derived(runBlocks(runState.run));
  const hintText = $derived(hint.key ? t(hint.key) : hint.text || "");

  // 暂停任务 / 继续任务 (DESIGN 9.8): 暂停 while a task runs, 继续 with the time left while it is paused, counted down here every
  // second from `resume_in`, on the page's own clock.
  let pauseRun: Run | null = null;
  let pauseDeadline: number | null = $state(null);
  let now = $state(performance.now());
  const pauseVisible = $derived(pauseShown(runState.run));
  const paused = $derived(pauseDeadline !== null);

  $effect(() => {
    const run = runState.run;
    if (run !== pauseRun) {
      pauseRun = run;
      pauseDeadline = resumeDeadline(run, performance.now());
      now = performance.now();
    }
  });

  $effect(() => {
    if (!pauseVisible || pauseDeadline === null) return;
    const deadline = pauseDeadline;
    let ticker: ReturnType<typeof setTimeout>;
    // Again when the shown second changes; the server's state event ends the pause when the time is up.
    const step = () => {
      now = performance.now();
      if (deadline > now) ticker = setTimeout(step, ((deadline - now) % 1000) + 20);
    };
    step();
    return () => clearTimeout(ticker);
  });

  function save() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({open, view_only: viewOnly}));
    } catch {
      // storage may be unavailable; the panel still works
    }
  }

  async function setOpen(next: boolean) {
    open = next;
    save();
    await tick();
    fit(); // a hint other than an error shows only while open
    resume();
  }

  // The panel opened, back on a view with it, or in a visible tab: take a new picture now if the one shown is old.
  function resume() {
    if (running() && Date.now() - shotAt >= interval()) {
      if (timer) clearTimeout(timer);
      timer = null;
      capture();
    } else {
      schedule(true);
    }
  }

  function running() {
    return open && active && !document.hidden && !gone;
  }

  function schedule(reset = false) {
    if (reset) {
      if (timer) clearTimeout(timer);
      timer = null;
    }
    if (!running() || timer || busy) return;
    timer = setTimeout(() => {
      timer = null;
      capture();
    }, interval());
  }

  function capture(): Promise<void> {
    if (!busy) inflight = doCapture();
    return inflight!;
  }

  // A picture taken after now: waits for one already under way (it may have started before an action).
  async function captureFresh() {
    if (busy) await inflight;
    await capture();
  }

  async function doCapture() {
    busy = true;
    shotAt = Date.now();
    try {
      if (runState.deviceKind === "window") throw Object.assign(new Error(), {code: "no_panel"}); // not asked for in vain
      await config.flush(); // the server reads the saved connection settings
      const response = await fetch(at(`/api/screenshot.png?ts=${Date.now()}`), {cache: "no-store"});
      if (!response.ok) {
        let text = `HTTP ${response.status}`;
        let code = null;
        try {
          const body = await response.json();
          followLogin(response.status, body);
          if (body && body.error) text = body.error;
          if (body && body.code) code = body.code;
        } catch {
          // not JSON
        }
        throw Object.assign(new Error(text), {code});
      }
      const blob = await response.blob();
      const next = URL.createObjectURL(blob);
      await new Promise((resolve, reject) => {
        image.onload = resolve;
        image.onerror = () => reject(new Error("image"));
        image.src = next;
      });
      if (url) URL.revokeObjectURL(url);
      url = next;
      imageShown = true;
      offShown = false;
      message = null;
      failed = false;
      pictureAt = shotAt;
    } catch (error: any) {
      failed = true;
      if (error.code === "container_off") {
        // The device is off: the picture, if there was one, is of a device that no longer runs.
        imageShown = false;
        offShown = true;
        offTextShown = true;
        message = null;
        return; // finally runs
      }
      if (error.code === "no_panel") {
        imageShown = false;
        offShown = false;
        message = {key: "shot.no_panel", text: "", error: false};
        return; // finally runs
      }
      if (error.code === "panel_busy") {
        // PlayCover during a run: MaaCore has the game's one connection for itself (SPEC 5.4).
        imageShown = false;
        offShown = false;
        message = {key: "shot.during_run", text: "", error: false};
        return; // finally runs
      }
      offTextShown = false; // e.g. the device is starting: the screen stays black, the message says why
      message = {key: null, text: errorText(error), error: true};
    } finally {
      busy = false;
      schedule();
    }
  }

  // The row never grows or wraps. While it would overflow, or a hint would be cut, one step more of FIT_STEPS (app.css):
  // less space, less still, then no title text (the toggle keeps it as its name). A hint that still does not fit in
  // two lines is cut, its full text in the tooltip; only controls that do not fit take the text of 返回键 too (FIT_LAST).
  function fit() {
    if (!head) return;
    head.classList.remove(...FIT_STEPS, FIT_LAST);
    if (!head.clientWidth) return; // not shown (设置): measured again when it is
    const hintEl = head.querySelector(".shot-hint") as HTMLElement;
    // Two lines measure 28 px plus a pixel of the glyphs; a hidden hint measures 0.
    const short = () => head.scrollWidth > head.clientWidth || hintEl.scrollHeight > hintEl.clientHeight + 4;
    for (const step of FIT_STEPS) {
      if (!short()) return;
      head.classList.add(step);
    }
    if (head.scrollWidth > head.clientWidth) head.classList.add(FIT_LAST);
  }

  // Every text of the hint, also an error: the full text is its tooltip, since two lines may cut it.
  async function showHint(key: string | null, text: string | null = null) {
    const next = {key, text: key ? null : text};
    if (hint.key !== next.key || hint.text !== next.text) hint = next;
    await tick();
    fit();
  }

  // While a task runs the picture sends nothing; the hint goes away by itself when the run ends or is paused. Looked at
  // again on every change of the run or of what the server allows, as the original panel did.
  $effect(() => {
    void [runState.run, runState.touch, viewOnly];
    untrack(() => {
      if (!interactive) gesture = null;
      if (interactive && blocked) showHint("shot.hint_running");
      else if (hint.key === "shot.hint_running" || !interactive) showHint(null);
    });
  });

  // The row's room changes with what it shows.
  $effect(() => {
    void [pauseVisible, paused, interactive, blocked, touchEnabled];
    tick().then(fit);
  });

  async function togglePause() {
    pauseBusy = true;
    try {
      runState.fromResponse(await post("/api/pause", {paused: pauseDeadline === null}));
      if (hint.text) showHint(null);
    } catch (error) {
      showHint(null, errorText(error));
    } finally {
      pauseBusy = false;
    }
  }

  function pointOf(event: PointerEvent, clampTo = false) {
    return toImagePoint(image.getBoundingClientRect(), {width: image.naturalWidth, height: image.naturalHeight}, {x: event.clientX, y: event.clientY}, clampTo);
  }

  function onDown(event: PointerEvent) {
    if (!interactive || event.button !== 0 || !event.isPrimary) return;
    const start = pointOf(event);
    if (!start) return;
    event.preventDefault();
    image.setPointerCapture(event.pointerId);
    gesture = {id: event.pointerId, start, x: event.clientX, y: event.clientY, at: event.timeStamp, moved: 0};
  }

  function onMove(event: PointerEvent) {
    if (!gesture || event.pointerId !== gesture.id) return;
    event.preventDefault();
    gesture.moved = Math.max(gesture.moved, Math.hypot(event.clientX - gesture.x, event.clientY - gesture.y));
  }

  function onUp(event: PointerEvent) {
    const current = gesture;
    if (!current || event.pointerId !== current.id) return;
    gesture = null;
    event.preventDefault();
    current.moved = Math.max(current.moved, Math.hypot(event.clientX - current.x, event.clientY - current.y));
    const end = pointOf(event, true)!;
    act(gestureAction(current.start, end, current.moved, event.timeStamp - current.at), {x: current.x, y: current.y});
  }

  function onCancel(event: PointerEvent) {
    if (gesture && event.pointerId === gesture.id) gesture = null;
  }

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  async function act(body: any, point: {x: number; y: number} | null) {
    const reason = blockReason({enabled: runState.touch === true, viewOnly, run: runState.run, pictureAt, failed, now: Date.now()}, body.action !== "key");
    if (reason === "off" || acting) return;
    if (reason === "running") {
      showHint("shot.hint_running");
      return;
    }
    if (reason === "stale") {
      // Never on an old picture: this click only refreshes it.
      showHint("shot.hint_stale");
      captureFresh();
      return;
    }
    acting = true;
    showHint(null);
    if (point) showMark(point);
    try {
      await post("/api/touch", body);
    } catch (error) {
      showHint(null, errorText(error));
    }
    try {
      await sleep(AFTER_ACTION_MS[0]);
      await captureFresh();
    } finally {
      acting = false;
    }
    await sleep(AFTER_ACTION_MS[1] - AFTER_ACTION_MS[0]);
    await captureFresh();
  }

  // A short-lived ring where the tap or swipe began (displayed coordinates, set through the CSSOM).
  function showMark(point: {x: number; y: number}) {
    const box = frame.getBoundingClientRect();
    mark.style.left = `${Math.round(point.x - box.left)}px`;
    mark.style.top = `${Math.round(point.y - box.top)}px`;
    mark.hidden = false;
    mark.classList.remove("show");
    void mark.offsetWidth; // restart the animation
    mark.classList.add("show");
    clearTimeout(markTimer);
    markTimer = setTimeout(() => (mark.hidden = true), 900);
  }

  // A long press on a phone must not open the image menu; nothing else of the browser's acts on the picture either.
  function noMenu(event: Event) {
    if (interactive) event.preventDefault();
  }

  // Shown or hidden with its view.
  $effect(() => {
    void active;
    untrack(resume);
    tick().then(fit);
  });

  onMount(() => {
    const visibility = () => resume();
    document.addEventListener("visibilitychange", visibility);
    // The row's room changes with the panel's width (also from hidden to shown) and with the language.
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(() => fit()) : null;
    observer?.observe(head, {box: "border-box"});
    const offLang = onLangChange(() => tick().then(fit));
    return () => {
      document.removeEventListener("visibilitychange", visibility);
      observer?.disconnect();
      offLang();
    };
  });

  onDestroy(() => {
    gone = true;
    if (timer) clearTimeout(timer);
    clearTimeout(markTimer);
    if (url) URL.revokeObjectURL(url);
  });
</script>

<section class={["panel", "shot-panel", open && "open"]}>
  <div class="panel-head shot-head" bind:this={head}>
    <button type="button" class="shot-toggle" aria-expanded={open} aria-controls={bodyId} onclick={() => setOpen(!open)}><Icon name="right" size={14} /><span class="panel-title">{t("shot.title")}</span></button>
    <button type="button" class="btn btn-small shot-pause" hidden={!pauseVisible} title={t(paused ? "shot.resume_title" : "shot.pause_title")} disabled={pauseBusy} onclick={togglePause}><Icon name={paused ? "play" : "pause"} size={12} /><span>{t(paused ? "shot.resume" : "shot.pause")}</span><span class="shot-pause-left" hidden={!paused}>{paused ? leftText(pauseDeadline!, now) : ""}</span></button>
    <div class="shot-note"><p class={["shot-hint", "muted", hint.text && "error-text"]} hidden={!hint.key && !hint.text} title={hintText}>{hintText}</p></div>
    <button type="button" class="btn btn-small shot-back" hidden={!interactive || blocked || runState.deviceKind === "playcover"} title={t("shot.back_title")} onclick={() => act({action: "key", key: "back"}, null)}><Icon name="back" size={12} /><span>{t("shot.back")}</span></button>
    <label class="check check-small" for={viewOnlyId} hidden={!touchEnabled}><input type="checkbox" id={viewOnlyId} bind:checked={viewOnly} onchange={save} /><span>{t("shot.view_only")}</span></label>
    <IconButton icon="refresh" label="btn.refresh" disabled={busy} onclick={() => capture()} />
  </div>
  <div class="shot-body" id={bodyId} hidden={!open}>
    <div class={["shot-frame", interactive && "interactive"]} bind:this={frame}>
      <img class="shot-image" alt="" hidden={!imageShown} draggable="false" bind:this={image} onpointerdown={onDown} onpointermove={onMove} onpointerup={onUp} onpointercancel={onCancel} oncontextmenu={noMenu} ondragstart={noMenu} />
      <div class="shot-off" hidden={!offShown}><span hidden={!offTextShown}>{t("shot.container_off")}</span></div>
      <span class="shot-mark" hidden bind:this={mark}></span>
    </div>
    <p class={["shot-message", "muted", message && message.error && "error-text"]} hidden={!message}>{message ? (message.key ? t(message.key) : message.text) : ""}</p>
  </div>
</section>
