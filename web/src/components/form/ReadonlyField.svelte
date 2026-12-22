<script lang="ts">
  // `readonly`: shown, never edited: the stored value as plain text.
  import {plainLines} from "../../lib/readonly";
  import Help from "../Help.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, label}: {field: Field; form: FormApi; label: string} = $props();
  // svelte-ignore state_referenced_locally
  const lines = plainLines(form.value(field));
</script>

<div class="field-label" title={field.key}>{label}</div>
<div class="field-control readonly-value">
  {#each lines as line}<div>{line}</div>{:else}<span class="muted">—</span>{/each}
</div>
<Help help={field.help} />
