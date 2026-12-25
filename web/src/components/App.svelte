<script lang="ts">
  // One profile's page: the top bar, four views switched in place (DESIGN 11) and the shared side column (log and
  // screenshot panel). Loads the catalog, config and queue, opens the event stream and routes its events.
  import {onMount, tick} from "svelte";
  import {errorText} from "../lib/api";
  import {ADMIN_IN_TITLE, IN_APP} from "../lib/appwindow";
  import {adminTagShown} from "../lib/device";
  import {initI18n, L, onLangChange, t} from "../lib/i18n.svelte";
  import {LogStore} from "../lib/log";
  import {MULTI, PREFIX} from "../lib/prefix";
  import {hasSideColumn, isView, viewHref, viewOfPath, VIEWS, type View} from "../lib/router";
  import {goneTypes} from "../lib/shared";
  import {UPDATE_HASH, needsReload} from "../lib/webui";
  import {catalog, config, loadAbout, loadCatalog, queue, refreshInfo, refreshOptions, runState, setInfo} from "../state/store.svelte";
  import {openDialog, toast} from "../state/ui.svelte";
  import Dialogs from "./Dialogs.svelte";
  import Icon from "./Icon.svelte";
  import LogPanel from "./LogPanel.svelte";
  import PowerNotice from "./PowerNotice.svelte";
  import RunBadge from "./RunBadge.svelte";
  import SaveState from "./SaveState.svelte";
  import ShotPanel from "./ShotPanel.svelte";
  import Toasts from "./Toasts.svelte";
  import TopTimerSwitch from "./TopTimerSwitch.svelte";
  import UpdateLabel from "./UpdateLabel.svelte";
  import FarmView from "./views/FarmView.svelte";
  import NiuzaView from "./views/NiuzaView.svelte";
  import SettingsView from "./views/SettingsView.svelte";

  const TITLES: Record<View, string> = {farm: "nav.farm", battle: "nav.battle", niuza: "nav.niuza", settings: "nav.settings"};
  const body = document.body.dataset;
  // The profile's display name (empty when it has none), so several tabs of several profiles can be told apart.
  const INSTANCE = body.instanceName || "";
  // The version this page was served with: once the server runs another (after an update, DESIGN 13), the page loads
  // again, so that its scripts are the server's.
  const PAGE_VERSION = body.version || "";
  const LANG = body.lang === "en" ? "en" : "zh";

  let booted = $state(false);
  let bootError: string | null = $state(null);
  let view: View = $state(isView(body.initialView) ? body.initialView : viewOfPath(location.pathname, PREFIX));
  let shown: View | null = $state(null);
  let reloading = false;

  let farm: FarmView | undefined = $state();
  let battle: NiuzaView | undefined = $state();
  let niuza: NiuzaView | undefined = $state();
  let settings: SettingsView | undefined = $state();
  let mainLog: LogPanel | undefined = $state();

  const logStore = new LogStore((run) => runState.setRun(run));
  const pageTitle = (name: View) => [t(TITLES[name]), MULTI ? INSTANCE : "", "MaaCPFS"].filter(Boolean).join(" · ");
  // Under its prefix the name badge links to the user selector at `/?list` (DESIGN 12.3, 12.5); without 多用户模式 there
  // is no badge: one user, nothing to choose.
  const badge = $derived(!MULTI ? "" : PREFIX ? INSTANCE || t("selector.main") : INSTANCE);

  // Router -------------------------------------------------------------------------------------------------------------

  async function show(next: View) {
    const previous = shown;
    if (previous && hasSideColumn(previous)) mainLog?.saveScroll();
    view = next;
    shown = next;
    await tick();
    if (hasSideColumn(next)) mainLog?.restoreScroll();
    const views = {farm, battle, niuza, settings};
    views[next]?.onShow();
    document.title = pageTitle(next);
  }

  function go(next: View) {
    if (next !== shown) history.pushState({view: next}, "", viewHref(next, PREFIX) + location.search);
    return show(next);
  }

  function tabClick(event: MouseEvent, next: View) {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    go(next);
  }

  // Wiring -------------------------------------------------------------------------------------------------------------

  // Send pending edits right away when the page goes away (the requests use keepalive).
  function flushAll() {
    if (queue.saver.dirty) queue.flush();
    if (config.saver.dirty) config.flush();
  }

  function followServer(version: unknown) {
    if (reloading || !needsReload(PAGE_VERSION, version)) return;
    reloading = true;
    flushAll();
    if (shown === "settings") history.replaceState(history.state, "", location.pathname + location.search + UPDATE_HASH);
    location.reload();
  }

  async function openUpdates() {
    await go("settings");
    settings?.showUpdate();
  }

  let warned = false; // the dialog about the game's settings is open

  async function openConnection() {
    await go("settings");
    settings?.showSection("connection");
  }

  function wire(): () => void {
    logStore.onEnabled = () => runState.refresh().catch(() => {});
    // New stock numbers for the stage field after a depot scan or a battle, and new drops from the stage table.
    logStore.onDepot = () => refreshOptions("stages");
    logStore.onStages = () => refreshOptions("stages");
    // The list changed on the server (the next base plan after a base shift, another page's save): the new plan_index
    // and rev without losing unsaved edits, or the new list.
    logStore.onQueue = () => queue.sync();
    // The recruitment permits a Recruit task has read, for the open Recruit form.
    logStore.onPermits = (doc) => {
      if (doc && typeof doc === "object") setInfo("permits", doc);
    };
    // A result of 识别 in 牛杂: 公招识别, or a finished 干员识别 or 仓库识别 (also as a task of the list).
    logStore.onToolbox = () => niuza?.toolChanged();
    logStore.onSetupHint = () => runState.refresh().catch(() => {});
    logStore.onPower = () => runState.refresh().catch(() => {});
    // The app shows a notification of the system as well.
    logStore.onTimerSoon = (notice) => {
      if (notice) toast(t("timers.soon", {n: notice.timer, time: notice.time, minutes: notice.minutes}), "warn", 30000);
    };
    // In the app a window of its own says it, above the others (its `notify.rs`). One at a time.
    logStore.onDeviceWarning = async (warning) => {
      if (IN_APP || warned || !warning) return;
      warned = true;
      await openDialog({title: L(warning.title), message: L(warning.text)});
      warned = false;
    };
    // The label of the top row, the versions of 更新设置 and its own part follow the server (DESIGN 10, 13).
    logStore.onWebui = () => {
      runState.refresh().catch(() => {});
      settings?.onWebuiChanged();
    };
    logStore.onVersions = () => settings?.onVersionsChanged();
    let streamLost = false;
    const status = (connected: boolean) => {
      runState.streamConnected = connected;
      // Catch up on anything missed while the stream was down; after a restart that is also the server's version.
      if (!connected) runState.refresh().catch(() => {});
      if (connected && streamLost) {
        runState.refresh().catch(() => {});
        refreshOptions("stages");
        refreshOptions("operators");
        refreshOptions("items");
        refreshInfo("permits");
        niuza?.toolChanged();
        queue.sync();
      }
      streamLost = !connected;
    };
    logStore.statusListeners.add(status);
    const offs = [
      // An update may have brought a new resource, and with it new operators for the operator lists and new items for 指定材料.
      runState.on("run", (run, previous) => {
        if (previous.kind === "update" && previous.state !== "idle" && run.state === "idle") {
          refreshOptions("operators");
          refreshOptions("items");
        }
      }),
      // The list's last task that 自动战斗 shares has gone: the server keeps its settings with the entry (DESIGN 7.4).
      queue.on("base", (before, after) => {
        if (goneTypes(before, after, catalog.minigames.entries).length) config.pickUp().catch(() => {});
      }),
      runState.on("state", (doc) => followServer(doc && doc.version)),
      onLangChange(() => shown && (document.title = pageTitle(shown))),
    ];
    // next_timer moves on by itself; the run state itself arrives over the event stream.
    const refresher = setInterval(() => runState.refresh().catch(() => {}), 60000);
    const watcher = setInterval(() => logStore.check(), 5000);
    const visibility = () => {
      if (document.visibilityState === "hidden") flushAll();
      else logStore.check();
    };
    const popstate = () => show(viewOfPath(location.pathname, PREFIX));
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("pagehide", flushAll);
    window.addEventListener("popstate", popstate);
    return () => {
      offs.forEach((off) => off());
      logStore.statusListeners.delete(status);
      clearInterval(refresher);
      clearInterval(watcher);
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("pagehide", flushAll);
      window.removeEventListener("popstate", popstate);
      logStore.source?.close();
    };
  }

  async function boot(): Promise<(() => void) | undefined> {
    try {
      await loadCatalog();
    } catch (error) {
      bootError = errorText(error);
      return;
    }
    initI18n(catalog.i18n, LANG);
    try {
      await Promise.all([queue.load(), config.load(), runState.refresh().catch(() => {}), loadAbout()]);
    } catch (error) {
      bootError = errorText(error);
      return;
    }
    booted = true;
    await tick();
    const unwire = wire();
    history.replaceState({view}, "", location.href);
    await show(view);
    // /settings#update (the label's link, or this page loading again after an update): 更新设置, then the plain address.
    if (location.hash === UPDATE_HASH) {
      history.replaceState(history.state, "", location.pathname + location.search);
      if (shown === "settings") settings?.showUpdate();
    }
    followServer(runState.version);
    logStore.connect();
    return unwire;
  }

  onMount(() => {
    const started = boot();
    return () => {
      started.then((unwire) => unwire?.());
    };
  });
</script>

<header class="topbar">
  <div class="brand">
    <img src="/static/icon.svg" alt="" width="20" height="20" /><span>MaaCPFS</span>
    {#if PREFIX && badge}
      <a class="instance-name" href="/?list" title={t("selector.back")}>{badge}</a>
    {:else if badge}
      <span class="instance-name" title={badge}>{badge}</span>
    {/if}
    {#if adminTagShown(runState.elevation, ADMIN_IN_TITLE)}
      <span class="admin-tag" title={t("topbar.admin_help")}><Icon name="shield" size={12} /><span class="admin-tag-text">{t("topbar.admin")}</span></span>
    {/if}
  </div>
  <nav class="tabs" id="tabs">
    {#each VIEWS as name}
      <a class="tab" href={viewHref(name, PREFIX)} data-view={name} aria-current={shown === name ? "page" : undefined} onclick={(event) => tabClick(event, name)}>{t(TITLES[name])}</a>
    {/each}
  </nav>
  <div class="topbar-status">
    <SaveState />
    {#if booted}
      <UpdateLabel onOpen={openUpdates} />
      <TopTimerSwitch />
      <RunBadge />
    {:else}
      <div class="run-badge" role="status" aria-live="polite" data-state="idle"></div>
    {/if}
  </div>
</header>
<PowerNotice />
<main class="app" id="app" data-view={view}>
  {#if booted}
    <FarmView bind:this={farm} active={shown === "farm"} onOpenSettings={openConnection} />
    <NiuzaView bind:this={battle} page="battle" active={shown === "battle"} />
    <NiuzaView bind:this={niuza} page="niuza" active={shown === "niuza"} />
    <SettingsView bind:this={settings} {logStore} active={shown === "settings"} onServerVersion={followServer} />
    <aside class="side">
      <LogPanel bind:this={mainLog} store={logStore} />
      <ShotPanel active={shown !== null && hasSideColumn(shown)} />
    </aside>
  {:else if bootError}
    <p class="boot-message error-text"><strong>MaaCPFS: </strong><span>{bootError}</span> <button type="button" class="btn" onclick={() => location.reload()}>Reload</button></p>
  {:else}
    <p class="boot-message">{t("msg.loading")}</p>
  {/if}
</main>
<Toasts />
<Dialogs />
