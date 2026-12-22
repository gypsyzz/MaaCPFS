<script lang="ts">
  // A field's label: a <label> for one control, or a plain line naming a group (`group`: its id for aria-labelledby).
  import type {Field} from "./types";

  let {id, field, label, group = false}: {id: string; field: Field; label: string; group?: boolean} = $props();
</script>

{#if group}
  <div class="field-label" id={`${id}-label`} title={field.key}>{label}</div>
{:else}
  <label class="field-label" for={id} title={field.key}>{label}</label>
{/if}
