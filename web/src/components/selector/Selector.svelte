<script lang="ts">
  // The user selector (DESIGN 12.3) at `/`: one large box per user (a profile of the server), two per row. A box is a
  // plain link to that user's 一键长草, /<slug>/farm. The run states come from /api/instances every 5 s while the page is
  // visible; the boxes are there before the first answer.
  //
  // Each box has the user's timer switch (DESIGN 12.4) in a strip at its foot. The strip is not part of the link, so a
  // click on the switch, or beside it, never opens the user's page.
  //
  // At the right end of the top bar, when the server can add users, a button 添加用户 that opens a small panel under it
  // with a form asking for a name (AddUser.svelte). When the top bar is short of room, the title gives way; the button
  // keeps its text. After it, 退出登录 for a browser that had to log in (SPEC 7).
  //
  // Without any user (the first run) a short welcome takes the boxes' place, with the form of 添加用户 in it.
  import {onMount} from "svelte";
  import {errorText, get, post} from "../../lib/api";
  import {t} from "../../lib/i18n.svelte";
  import {boxHref, boxName, rowsFor, sameInstances, statusLine, switchFor, withLang} from "../../lib/instances";
  import {zonedTime} from "../../lib/log";
  import {initShellStrings, shellJson} from "../../lib/shell";
  import Icon from "../Icon.svelte";
  import LogoutButton from "../LogoutButton.svelte";
  import TimerSwitch from "../TimerSwitch.svelte";
  import AddUser from "./AddUser.svelte";
  import Welcome from "./Welcome.svelte";

  interface Entry {
    slug: string;
    name: string;
    main?: boolean;
    state?: string;
    label?: string;
    next_timer?: string | null;
    enabled?: boolean | null;
  }

  const POLL_MS = 5000;
  const MARKS: Record<string, string> = {starting: "play", running: "play", stopping: "stop", offline: "x"};
  const body = document.body.dataset;

  initShellStrings(body);
  const canAdd = body.canAdd === "true";
  const title = t("selector.title");
  // The boxes link on in the language of `?lang=`, when the address has one.
  const search = location.search;

  const listed = shellJson(body.instances, []);
  const initial: Entry[] = (Array.isArray(listed) ? listed : []).map(({slug, name, main}: Entry) => ({slug, name, main: Boolean(main)}));
  let entries: Entry[] = $state.raw(initial);
  const firstRun = $derived(entries.length === 0);
  // Per box, by slug: a switch request under way, and the error it ended with.
  let busy: Record<string, boolean> = $state({});
  let errors: Record<string, string> = $state({});
  let grid: HTMLElement | undefined = $state();
  let titleElement: HTMLElement;
  let squeezed = $state(false);
  let asking = false;
  let askAgain = false; // a switch changed while a poll was under way: ask once more when it ends
  // slug -> {on, at}: a switch changed here. An answer asked for before that change does not undo it on the page.
  const switched = new Map<string, {on: boolean; at: number}>();

  const boxes = $derived(
    entries.map((entry) => {
      const label = boxName(entry, t);
      return {entry, label, line: statusLine(entry, t, zonedTime), view: switchFor(entry), name: t("timers.label_for", {name: label})};
    }),
  );

  $effect(() => {
    grid?.style.setProperty("--rows", String(rowsFor(entries.length)));
  });

  async function toggle(entry: Entry, on: boolean) {
    busy[entry.slug] = true;
    errors[entry.slug] = "";
    try {
      const answer = await post("/api/instances/enabled", {slug: entry.slug, enabled: on});
      switched.set(entry.slug, {on: answer.enabled, at: Date.now()});
      entries = entries.map((item) => (item.slug === entry.slug ? {...item, enabled: answer.enabled} : item));
    } catch (error) {
      errors[entry.slug] = errorText(error);
    } finally {
      busy[entry.slug] = false;
    }
    if (asking) askAgain = true;
    else poll();
  }

  async function poll() {
    if (asking) return;
    asking = true;
    const askedAt = Date.now();
    try {
      const list = await get("/api/instances");
      if (!Array.isArray(list)) return;
      for (const entry of list) {
        const mine = switched.get(entry.slug);
        if (mine && mine.at > askedAt && entry.state !== "offline") Object.assign(entry, {enabled: mine.on, next_timer: mine.on ? entry.next_timer : null});
      }
      // A changed list builds the boxes again; the same list only changes their states.
      entries = sameInstances(list, entries) ? list : list.map((entry: Entry) => ({...entry, main: Boolean(entry.main)}));
    } catch {
      // Keep the last states; the boxes stay links.
    } finally {
      asking = false;
      if (askAgain) {
        askAgain = false;
        poll();
      }
    }
  }

  function added() {
    if (asking) askAgain = true;
    else poll();
  }

  // The title gives way first: cut with its ellipsis, and hidden once there would be hardly more than the ellipsis left.
  function squeezeTitle() {
    if (typeof ResizeObserver === "undefined") return () => {};
    const observer = new ResizeObserver(() => {
      squeezed = titleElement.clientWidth < 2 * parseFloat(getComputedStyle(titleElement).fontSize);
    });
    observer.observe(titleElement);
    return () => observer.disconnect();
  }

  onMount(() => {
    const unsqueeze = squeezeTitle();
    poll();
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") poll();
    }, POLL_MS);
    const visibility = () => {
      if (document.visibilityState === "visible") poll();
    };
    document.addEventListener("visibilitychange", visibility);
    return () => {
      unsqueeze();
      clearInterval(timer);
      document.removeEventListener("visibilitychange", visibility);
    };
  });
</script>

<header class="topbar">
  <div class="brand"><img src="/static/icon.svg" alt="" width="20" height="20" /><span>MaaCPFS</span></div>
  <h1 class={["selector-title", squeezed && "is-squeezed"]} bind:this={titleElement}>{title}</h1>
  {#if canAdd && !firstRun}<AddUser onAdded={added} />{/if}
  <LogoutButton labelKey="selector.logout" class="selector-logout" />
</header>
<main class={["selector", firstRun && "is-first-run"]}>
  {#if firstRun}
    <Welcome {canAdd} onAdded={added} />
  {:else}
    <nav class="selector-grid" id="instances" aria-label={title} bind:this={grid}>
      {#each boxes as box (box.entry.slug)}
        <div class="instance-cell" data-timers={box.view.usable && !box.view.on ? "off" : "on"}>
          <a class="instance-box" href={withLang(boxHref(box.entry.slug), search)} data-state={box.line.state}>
            <span class="instance-box-name" title={box.label}>{box.label}</span>
            <span class="instance-box-status"><span class="instance-box-mark" aria-hidden="true">{#if MARKS[box.line.state]}<Icon name={MARKS[box.line.state]} size={14} />{/if}</span><span class="instance-box-text" title={box.line.text}>{box.line.text}</span></span>
            <span class="instance-box-timer" hidden={!box.line.timer}>{box.line.timer}</span>
          </a>
          <div class="instance-box-foot">
            <span class="instance-box-error" role="status" hidden={!errors[box.entry.slug]} title={errors[box.entry.slug] || ""}>{errors[box.entry.slug] || ""}</span>
            <TimerSwitch on={box.view.on} name={box.name} usable={box.view.usable && !busy[box.entry.slug]} busy={Boolean(busy[box.entry.slug])} hidden={!box.view.usable} class="box-switch" onToggle={(on) => toggle(box.entry, on)} />
          </div>
        </div>
      {/each}
    </nav>
  {/if}
</main>
