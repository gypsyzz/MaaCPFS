<script lang="ts">
  // Run-state badge in the top bar: state and elapsed time, like the user selector without the names of the tasks.
  // A paused run is still `running` on the server (DESIGN 9.8); the badge says 已暂停.
  import {t} from "../lib/i18n.svelte";
  import {zonedTime} from "../lib/log";
  import {runState} from "../state/store.svelte";

  let now = $state(Date.now());
  const run = $derived(runState.run);
  const shown = $derived(run.paused === true ? "paused" : run.state);
  const idle = $derived(run.state === "idle");

  function elapsed(startedAt: string | null, at: number): string {
    const start = Date.parse(startedAt || "");
    if (Number.isNaN(start)) return "";
    let seconds = Math.max(0, Math.floor((at - start) / 1000));
    const hours = Math.floor(seconds / 3600);
    seconds -= hours * 3600;
    const minutes = Math.floor(seconds / 60);
    seconds -= minutes * 60;
    const pad = (number: number) => String(number).padStart(2, "0");
    return hours ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
  }

  const title = $derived.by(() => {
    const lines = [t(`state.${shown}`)];
    if (idle && run.ended_at && run.exit_code !== null && run.exit_code !== undefined) lines.push(t("badge.last_exit", {code: run.exit_code}));
    if (runState.nextTimer) lines.push(t("badge.next_timer", {time: zonedTime(runState.nextTimer)}));
    return lines.join("\n");
  });

  $effect(() => {
    if (idle) return;
    now = Date.now();
    const ticker = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(ticker);
  });
</script>

<div class="run-badge" id="run-badge" role="status" aria-live="polite" data-state={shown} {title}>
  <span class="dot" aria-hidden="true"></span><span class="badge-state">{t(`state.${shown}`)}</span><span class="badge-time" hidden={idle}>{idle ? "" : elapsed(run.started_at, now)}</span>
</div>
