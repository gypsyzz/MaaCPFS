<script lang="ts">
  // The PC client without administrator rights (SPEC 5.2): that it cannot be connected, and what helps where the page is
  // open. On the computer itself a button restarts MaaCPFS with them, as MAA's GUI offers; Windows' question can only be
  // answered there, so another device is told to do it there.
  import {errorText, post} from "../lib/api";
  import {adminNoteKey, onThisMachine} from "../lib/device";
  import {t} from "../lib/i18n.svelte";
  import {config, runState} from "../state/store.svelte";
  import {toast} from "../state/ui.svelte";

  const owner = onThisMachine(location.hostname);
  const key = $derived(adminNoteKey(runState.elevation, owner));
  let restarting = $state(false);

  async function restart() {
    restarting = true;
    try {
      // The server ends once the permission is given, and the new one takes its place.
      if (await config.flush()) await post("/api/restart-elevated");
      else restarting = false;
    } catch (error: any) {
      restarting = false;
      const declined = Boolean(error.body) && error.body.code === "elevation_declined";
      toast(declined ? t("settings.window.admin_declined") : errorText(error), declined ? "warn" : "error");
    }
  }
</script>

{#if key}
  <p class="admin-text">{t(key)}</p>
  {#if runState.elevation === "can" && owner}
    <button type="button" class="btn" disabled={restarting || !runState.idle} onclick={restart}>{t(restarting ? "settings.window.restarting_admin" : "settings.window.restart_admin")}</button>
  {/if}
{/if}
