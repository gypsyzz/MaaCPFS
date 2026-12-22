<script lang="ts">
  // `multi`: a checkbox per option; the stored list in option order. An option with `ask` is ticked only after its
  // confirmation (取消, the default, leaves it unticked).
  import {onDestroy} from "svelte";
  import {L} from "../../lib/i18n.svelte";
  import {jsonEqual} from "../../lib/paths";
  import {askBefore, toggleMulti} from "../../lib/schema";
  import {confirmDialog} from "../dialogs";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import {optionLabel} from "./options";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  const chosen = form.value(field);
  // svelte-ignore state_referenced_locally
  let ticked = $state((field.options || []).map((option) => Array.isArray(chosen) && chosen.some((value) => jsonEqual(value, option.value))));
  let gone = false;
  onDestroy(() => (gone = true));

  async function change(index: number, checked: boolean) {
    const option = field.options![index];
    const ask = askBefore(field, form.value(field), option.value, checked);
    if (ask) {
      ticked[index] = false;
      const ok = await confirmDialog({title: optionLabel(option), message: L(ask), okKey: "btn.enable", safe: "cancel"});
      if (!ok || gone) return;
      ticked[index] = true;
    }
    form.write(field, toggleMulti(field, form.value(field), option.value, checked));
  }
</script>

<FieldLabel {id} {field} {label} group />
<div class="field-control" role="group" aria-labelledby={`${id}-label`}>
  <div class="checks">
    {#each field.options || [] as option, index}
      <label class="check"><input type="checkbox" bind:checked={ticked[index]} onchange={(event) => change(index, event.currentTarget.checked)} /><span>{optionLabel(option)}</span></label>
    {/each}
  </div>
</div>
<Help help={field.help} />
