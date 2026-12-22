<script lang="ts">
  // A view of the log (lib/log.ts): the lines after `sinceSeq`, batched once a frame (a timer in hidden tabs). It sticks
  // to the end while the end is in view; scrolled up, a button leads back. 清空 empties this view only, never the
  // server's log. One panel is shared by 一键长草, 自动战斗 and 牛杂; 软件更新 shows an update's output in its own.
  import {onDestroy, onMount, tick} from "svelte";
  import {L, lang, t} from "../lib/i18n.svelte";
  import {levelOf, MAX_LINES, timeOf, type LogLine, type LogStore} from "../lib/log";
  import {chinese} from "../lib/logtext";
  import {taskSchema} from "../state/store.svelte";
  import Icon from "./Icon.svelte";

  const NEAR_BOTTOM = 24;
  let {store, titleKey = "log.title", sinceSeq = 0, compact = false, element = $bindable()}: {store: LogStore; titleKey?: string; sinceSeq?: number; compact?: boolean; element?: HTMLElement} = $props();

  // svelte-ignore state_referenced_locally
  let since = sinceSeq;
  let lines: LogLine[] = $state.raw([]);
  let pending: LogLine[] = [];
  let frame: number | null = null;
  let frameIsTimer = false;
  let stick = $state(true);
  let savedTop: number | null = null;
  // svelte-ignore state_referenced_locally
  let connected = $state(store.connected);
  let scroller: HTMLDivElement;

  // On a Chinese page the log is Chinese (lib/logtext.ts); the server's own line shows as the tooltip.
  function shown(text: string | undefined): string {
    if (!text || lang() !== "zh") return text || "";
    return chinese(text, (type) => {
      const schema = taskSchema(type);
      return schema ? L(schema.label, type) : null;
    });
  }

  const view = {
    push(line: LogLine) {
      if (line.seq <= since) return;
      pending.push(line);
      if (pending.length > MAX_LINES) pending.splice(0, pending.length - MAX_LINES);
      schedule();
    },
    reset() {
      since = 0;
      pending = [];
      lines = [];
    },
  };

  function schedule() {
    if (frame !== null) return;
    // requestAnimationFrame does not run in hidden tabs; a timer still batches there.
    const run = () => {
      frame = null;
      flush();
    };
    frameIsTimer = document.hidden;
    frame = frameIsTimer ? (setTimeout(run, 250) as unknown as number) : requestAnimationFrame(run);
  }

  async function flush() {
    if (!pending.length) return;
    const atBottom = stick;
    const next = lines.concat(pending);
    pending = [];
    lines = next.length > MAX_LINES ? next.slice(next.length - MAX_LINES) : next;
    await tick();
    if (atBottom && scroller) scroller.scrollTop = scroller.scrollHeight;
  }

  function visible() {
    return scroller && scroller.clientHeight > 0;
  }

  function onScroll() {
    if (!visible()) return;
    const {scrollTop, scrollHeight, clientHeight} = scroller;
    stick = scrollHeight - scrollTop - clientHeight <= NEAR_BOTTOM;
  }

  function toBottom() {
    stick = true;
    scroller.scrollTop = scroller.scrollHeight;
  }

  // Empties the page's view only; the server's log is untouched.
  function clearView() {
    since = store.lastSeq;
    pending = [];
    lines = [];
    tick().then(toBottom);
  }

  // Called around hiding and showing the panel, so its scroll position survives.
  export function saveScroll() {
    if (visible()) savedTop = scroller.scrollTop;
  }

  export function restoreScroll() {
    if (!scroller) return;
    if (stick) scroller.scrollTop = scroller.scrollHeight;
    else if (savedTop !== null) scroller.scrollTop = savedTop;
  }

  const status = (value: boolean) => (connected = value);
  onMount(() => {
    store.views.add(view);
    store.statusListeners.add(status);
    pending = store.lines.filter((line) => line.seq > since);
    schedule();
  });
  onDestroy(() => {
    store.views.delete(view);
    store.statusListeners.delete(status);
    if (frame !== null) {
      if (frameIsTimer) clearTimeout(frame);
      else cancelAnimationFrame(frame);
    }
  });
</script>

<section class={["log-panel", compact && "log-compact"]} bind:this={element}>
  <div class="panel-head">
    <h2 class="panel-title">{t(titleKey)}</h2>
    <span class="log-status" hidden={connected} title={t("log.reconnecting")}>{t("log.reconnecting")}</span>
    <span class="spacer"></span>
    <!-- Labelled, like 返回键 of the screenshot panel: an icon alone was not recognised. This page's view only. -->
    <button type="button" class="btn btn-small log-clear" title={t("log.clear_view")} onclick={clearView}><Icon name="clear" size={12} /><span>{t("log.clear")}</span></button>
  </div>
  <div class="log-body">
    <!-- role=log would announce every line; the run badge announces state changes instead. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="log-scroll" tabindex="0" role="log" aria-live="off" bind:this={scroller} onscroll={onScroll}>
      <p class="log-empty" hidden={lines.length > 0}>{t("log.empty")}</p>
      <ol class="log-lines">
        {#each lines as line (line.seq)}
          <li class={["log-line", `log-${levelOf(line)}`]} data-seq={String(line.seq)}><time class="log-time" title={line.ts || ""}>{timeOf(line.ts)}</time><span class="log-text" title={shown(line.text) === line.text ? undefined : line.text}>{shown(line.text)}</span></li>
        {/each}
      </ol>
    </div>
    <button type="button" class="log-jump" hidden={stick} onclick={toBottom}><Icon name="arrowDown" size={14} /><span>{t("log.jump")}</span></button>
  </div>
</section>
