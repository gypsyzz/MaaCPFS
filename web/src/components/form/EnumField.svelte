<script lang="ts">
  // A select of the field's options. A stored value no option has is shown as the current value, named in plain
  // text, and kept until another option is chosen. Option values keep their JSON type (number, boolean or string).
  import {t} from "../../lib/i18n.svelte";
  import {enumIndex} from "../../lib/schema";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import {optionLabel, rawText} from "./options";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  const current = form.value(field);
  // svelte-ignore state_referenced_locally
  const index = enumIndex(field, current);
  let selected = $state(index < 0 ? "custom" : String(index));

  function change() {
    if (selected === "custom") return;
    form.write(field, field.options![Number(selected)].value);
  }
</script>

<FieldLabel {id} {field} {label} />
<div class="field-control">
  <select {id} class="input" bind:value={selected} onchange={change}>
    {#if index < 0}<option value="custom">{t("form.current_value", {value: rawText(current)})}</option>{/if}
    {#each field.options || [] as option, optionIndex}<option value={String(optionIndex)}>{optionLabel(option)}</option>{/each}
  </select>
</div>
<Help help={field.help} />
