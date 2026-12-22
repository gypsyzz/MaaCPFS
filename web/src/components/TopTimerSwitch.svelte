<script lang="ts">
  // The timer switch in the top bar of every view (DESIGN 12.4): off, no timer starts a run; starting by hand works as
  // before and a run that is active goes on. One click, no confirmation. Changes made elsewhere (another tab, the user
  // selector) arrive as an `enabled` event on the log stream, and with the regular /api/state refresh.
  import {errorText, post} from "../lib/api";
  import {t} from "../lib/i18n.svelte";
  import {runState} from "../state/store.svelte";
  import {toast} from "../state/ui.svelte";
  import TimerSwitch from "./TimerSwitch.svelte";

  let busy = $state(false);

  async function toggle(on: boolean) {
    busy = true;
    try {
      runState.apply(await post("/api/enabled", {enabled: on}));
    } catch (error) {
      toast(t("timers.failed", {error: errorText(error)}), "error");
    } finally {
      busy = false;
    }
  }
</script>

<TimerSwitch on={runState.enabled !== false} name={t("timers.label")} {busy} class="topbar-switch" onToggle={toggle} />
