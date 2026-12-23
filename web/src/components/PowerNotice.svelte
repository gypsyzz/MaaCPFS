<script lang="ts">
  // 完成后: 睡眠 or 关机 is about to follow a list (runState.power, on every account's page): the seconds left, and 取消.
  import {ApiError, errorText, post} from "../lib/api";
  import {t} from "../lib/i18n.svelte";
  import {runState} from "../state/store.svelte";
  import {toast} from "../state/ui.svelte";
  import Icon from "./Icon.svelte";

  let now = $state(Date.now());
  $effect(() => {
    if (!runState.power) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(timer);
  });
  const left = $derived(runState.power ? Math.max(0, Math.ceil((runState.power.until - now) / 1000)) : 0);

  async function cancel() {
    try {
      await post("/api/power/cancel");
    } catch (error) {
      // 409: it has just been cancelled elsewhere, or has happened.
      if (!(error instanceof ApiError && error.status === 409)) toast(errorText(error), "error");
    }
    runState.refresh().catch(() => {});
  }
</script>

{#if runState.power}
  <div class="power-notice" role="alertdialog" aria-live="assertive">
    <Icon name="warn" size={16} /><span>{t(`power.${runState.power.action}`, {n: left})}</span>
    <button type="button" class="btn btn-small" onclick={cancel}>{t("btn.cancel")}</button>
  </div>
{/if}
