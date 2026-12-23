<script lang="ts">
  // A `list` of a few places (`slots`: their names): a select each, 不要求 for an empty one. What is stored has no gaps.
  import {L, t} from "../../lib/i18n.svelte";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import {optionLabel} from "./options";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  const stored = form.value(field);
  // svelte-ignore state_referenced_locally
  let chosen: string[] = $state(field.slots.map((_: unknown, index: number) => (Array.isArray(stored) && stored[index]) || ""));
</script>

<FieldLabel {id} {field} {label} group />
<div class="field-control slots" role="group" aria-labelledby={`${id}-label`}>
  {#each field.slots as slot, index}
    <select class="input" aria-label={L(slot)} bind:value={chosen[index]} onchange={() => form.write(field, chosen.filter(Boolean))}>
      <option value="">{t("form.slot_none")}</option>
      {#each field.options || [] as option (option.value)}<option value={option.value}>{optionLabel(option)}</option>{/each}
    </select>
  {/each}
</div>
<Help help={field.help} />
