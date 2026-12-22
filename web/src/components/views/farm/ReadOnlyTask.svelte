<script lang="ts">
  // A task of a type that cannot be added any more (DESIGN 6.1): what it sends, as plain text, under one quiet line that
  // says where the feature lives now (the schema's `help`) or that it can only be removed. Nothing is editable; the
  // list's rename, tick, order, duplicate and delete work as for any task.
  import {L, t} from "../../../lib/i18n.svelte";
  import {readOnlyRows} from "../../../lib/readonly";
  import type {Task} from "../../../state/store.svelte";

  let {schema, task}: {schema: any; task: Task} = $props();
  const rows = $derived(readOnlyRows(schema, task.params));
</script>

<div class="form readonly-form">
  <p class="help form-help">{L(schema.help) || t("farm.readonly")}</p>
  {#if rows.length}
    <dl class="readonly-list">
      {#each rows as row}
        <dt title={row.key}>{row.label}</dt>
        <dd>{#each row.lines as line}<div>{line}</div>{:else}<span class="muted">—</span>{/each}</dd>
      {/each}
    </dl>
  {:else}
    <p class="empty">{t("farm.readonly_empty")}</p>
  {/if}
</div>
