<script lang="ts">
  // Short messages in a corner; errors stay longer and are read out at once.
  import {t} from "../lib/i18n.svelte";
  import {dismissToast, toasts} from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="toasts" id="toasts" aria-live="polite">
  {#each toasts as item (item.id)}
    <div class={["toast", `toast-${item.level}`]} role={item.level === "error" ? "alert" : "status"}>
      <Icon name={item.level === "error" || item.level === "warn" ? "warn" : "info"} size={16} />
      <div class="toast-text">
        {#if Array.isArray(item.message)}
          <strong>{item.message[0]}</strong>
          <ul>{#each item.message.slice(1) as line}<li>{line}</li>{/each}</ul>
        {:else}
          {item.message}
        {/if}
      </div>
      <button type="button" class="icon-btn toast-close" aria-label={t("btn.close")} onclick={() => dismissToast(item.id)}><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>
