<script lang="ts">
  // The body of promptDialog: one labelled text box; Enter presses the dialog's prominent button.
  import {t} from "../lib/i18n.svelte";

  let {labelKey, value = "", placeholder = "", onvalue}: {labelKey: string; value?: string; placeholder?: string; onvalue: (value: string) => void; close?: (value: unknown) => void} = $props();
  // svelte-ignore state_referenced_locally
  let text = $state(value);

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    ((event.currentTarget as HTMLElement).closest("dialog")?.querySelector(".btn-primary") as HTMLButtonElement | null)?.click();
  }
</script>

<!-- svelte-ignore a11y_autofocus -->
<label class="dialog-field"><span>{t(labelKey)}</span><input type="text" class="input" bind:value={text} {placeholder} oninput={() => onvalue(text)} onkeydown={keydown} autofocus /></label>
