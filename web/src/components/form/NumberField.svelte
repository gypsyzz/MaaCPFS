<script lang="ts">
  // `int` and `float`: a number input. A text that is no number in range is marked and its error shown once the box is
  // left; every valid one is stored as it is typed.
  import {onMount} from "svelte";
  import {L, t} from "../../lib/i18n.svelte";
  import {formatFieldText, parseFieldText} from "../../lib/schema";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  let input: HTMLInputElement;
  let invalid: boolean | null = $state(null);
  let error: {key: string; vars?: Record<string, unknown>} | null = $state(null);
  // svelte-ignore state_referenced_locally
  const initial = formatFieldText(field, form.value(field));
  const step = $derived(typeof field.step === "number" ? String(field.step) : field.kind === "int" ? "1" : "any");

  function commit(final: boolean) {
    const result = parseFieldText(field, input.value);
    invalid = !result.ok;
    if (result.ok) {
      error = null;
      form.write(field, result.value);
    } else if (final) {
      error = {key: result.error!, vars: result.vars};
    }
  }

  onMount(() =>
    form.sync(field.key, () => {
      // A number being typed that is not one yet stays; the user's next valid one is stored over the new value.
      if (document.activeElement === input && !parseFieldText(field, input.value).ok) return;
      input.value = formatFieldText(field, form.value(field));
      invalid = false;
      error = null;
    }),
  );
</script>

<FieldLabel {id} {field} {label} />
<div class="field-control">
  <input
    bind:this={input}
    type="number"
    {id}
    class="input input-number"
    value={initial}
    inputmode={field.kind === "int" ? "numeric" : "decimal"}
    min={typeof field.min === "number" ? String(field.min) : undefined}
    max={typeof field.max === "number" ? String(field.max) : undefined}
    {step}
    placeholder={L(field.placeholder) || undefined}
    aria-invalid={invalid === null ? undefined : String(invalid) as "true" | "false"}
    oninput={() => commit(false)}
    onchange={() => commit(true)}
  />
</div>
<p class="field-error" hidden={!error} aria-live="polite">{error ? t(error.key, error.vars) : ""}</p>
<Help help={field.help} />
