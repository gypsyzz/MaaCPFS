<script lang="ts">
  // An `int` whose bits are choices (`flags`: each a value, its label and what it does): a tick box each, the stored
  // number their sum. Bits no choice has are kept.
  import {L} from "../../lib/i18n.svelte";
  import {flagSet, withFlag} from "../../lib/schema";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let sum = $state(form.value(field));
  // The choices in their order, a new block for each `group`.
  const groups = $derived.by(() => {
    const blocks: {label: any; flags: any[]}[] = [];
    for (const flag of field.flags || []) {
      if (!blocks.length || L(blocks[blocks.length - 1].label) !== L(flag.group)) blocks.push({label: flag.group, flags: []});
      blocks[blocks.length - 1].flags.push(flag);
    }
    return blocks;
  });

  function change(flag: number, on: boolean) {
    sum = withFlag(sum, flag, on);
    form.write(field, sum);
  }
</script>

<FieldLabel {id} {field} {label} group />
<div class="field-control" role="group" aria-labelledby={`${id}-label`}>
  {#each groups as group}
    {#if group.label}<p class="flag-group">{L(group.label)}</p>{/if}
    <div class="checks">
      {#each group.flags as flag (flag.value)}
        <label class="check" title={L(flag.tip) || undefined}><input type="checkbox" checked={flagSet(sum, flag.value)} onchange={(event) => change(flag.value, event.currentTarget.checked)} /><span>{L(flag.label, String(flag.value))}</span></label>
      {/each}
    </div>
  {/each}
</div>
<Help help={field.help} />
