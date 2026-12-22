<script lang="ts">
  // The body of 添加任务: one button per task type that can be added, in the catalog's order; a type the installed MAA
  // does not know is shown, disabled, with a note.
  import {L, t} from "../../../lib/i18n.svelte";
  import {catalog} from "../../../state/store.svelte";

  let {choose, close}: {choose: (type: string) => void; close: (value: unknown) => void} = $props();
  const types = catalog.order.filter((type) => catalog.tasks[type] && catalog.tasks[type].addable);
  const known = (type: string) => !catalog.cli_types.length || catalog.cli_types.includes(type);
</script>

<div class="picker">
  {#each types as type}
    <button type="button" class="picker-item" disabled={!known(type)} onclick={() => {
        choose(type);
        close(null);
      }}>
      <span class="picker-label">{L(catalog.tasks[type].label, type)}</span><span class="muted">{type}</span>
      {#if !known(type)}<span class="picker-note">{t("msg.needs_newer_cli")}</span>{/if}
    </button>
  {/each}
</div>
