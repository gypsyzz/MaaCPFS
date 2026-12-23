<script lang="ts">
  // The body of pasteDialog: a line of help, a box for the text, and what is wrong with it.
  import {t} from "../lib/i18n.svelte";
  import type {Pasted} from "../state/ui.svelte";

  let {typed, helpKey, placeholder}: {typed: Pasted; helpKey: string; placeholder: string; close?: (value: unknown) => void} = $props();
</script>

<div class="import-form">
  <p class="help">{t(helpKey)}</p>
  <!-- svelte-ignore a11y_autofocus -->
  <textarea class="input mono" rows="10" spellcheck="false" {placeholder} aria-label={t(helpKey)} bind:value={typed.text} autofocus></textarea>
  <p class="field-error" role="alert" hidden={!typed.error}>{typed.error}</p>
</div>
