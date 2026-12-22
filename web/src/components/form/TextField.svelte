<script lang="ts">
  // `text`, `list` and `int_list`: a multi-line box; the lists one item per line. A `list` with suggestions also has a
  // box to pick one, which adds it as a new line.
  import {L, t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {formatFieldText, parseFieldText} from "../../lib/schema";
  import Help from "../Help.svelte";
  import Datalist from "./Datalist.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let text = $state(formatFieldText(field, form.value(field)));
  let invalid: boolean | null = $state(null);
  let error: {key: string; vars?: Record<string, unknown>} | null = $state(null);
  let pick = $state("");
  const listId = nextId("dl");
  const placeholder = $derived(L(field.placeholder) || (field.kind === "list" || field.kind === "int_list" ? t("form.one_per_line") : "") || undefined);
  const adder = $derived(field.kind === "list" && Boolean(field.options || field.options_from));

  function commit(final: boolean) {
    const result = parseFieldText(field, text);
    invalid = !result.ok;
    if (result.ok) {
      error = null;
      form.write(field, result.value);
    } else if (final) {
      error = {key: result.error!, vars: result.vars};
    }
  }

  function add() {
    const item = pick.trim();
    if (!item) return;
    text = text.replace(/\s*$/, "") + (text.trim() ? "\n" : "") + item;
    pick = "";
    commit(true);
  }
</script>

<FieldLabel {id} {field} {label} />
<div class="field-control">
  <textarea {id} class="input" rows="3" bind:value={text} spellcheck="false" {placeholder} aria-invalid={invalid === null ? undefined : String(invalid) as "true" | "false"} oninput={() => commit(false)} onchange={() => commit(true)}></textarea>
  {#if adder}
    <div class="list-adder">
      <input type="text" class="input" autocomplete="off" placeholder={t("form.pick_suggestion")} list={listId} bind:value={pick} onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            add();
          }
        }} />
      <Datalist {field} id={listId} />
      <button type="button" class="btn btn-small" onclick={add}>{t("btn.add")}</button>
    </div>
  {/if}
</div>
<p class="field-error" hidden={!error} aria-live="polite">{error ? t(error.key, error.vars) : ""}</p>
<Help help={field.help} />
