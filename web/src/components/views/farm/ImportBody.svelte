<script lang="ts">
  // The body of 导入: a maa-cli task file pasted as text, and whether its tasks are added or replace the list. What is
  // typed goes to the dialog's owner through `onchange`; the owner's `error` is shown under it.
  import {t} from "../../../lib/i18n.svelte";
  import {nextId} from "../../../lib/ids";

  let {status, onchange}: {status: {error: string}; onchange: (text: string, mode: "append" | "replace") => void; close?: (value: unknown) => void} = $props();
  const name = nextId("mode");
  let text = $state("");
  let mode: "append" | "replace" = $state("append");
</script>

<div class="import-form">
  <p class="help">{t("import.help")}</p>
  <!-- svelte-ignore a11y_autofocus -->
  <textarea class="input mono" rows="12" spellcheck="false" placeholder={t("import.placeholder")} bind:value={text} oninput={() => onchange(text, mode)} autofocus></textarea>
  <div class="radio-row">
    <label class="check"><input type="radio" {name} value="append" bind:group={mode} onchange={() => onchange(text, mode)} /><span>{t("import.append")}</span></label>
    <label class="check"><input type="radio" {name} value="replace" bind:group={mode} onchange={() => onchange(text, mode)} /><span>{t("import.replace")}</span></label>
  </div>
  <p class="field-error" role="alert" hidden={!status.error}>{status.error}</p>
</div>
