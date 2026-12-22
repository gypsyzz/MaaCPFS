<script lang="ts">
  // `string`: one line. With `options_from: operators` the operator search for one operator (the Chinese name is
  // stored, DESIGN 6.6); with `options_from: stages` the stage field of 6.4; otherwise a datalist when it has options.
  import {L} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {formatFieldText} from "../../lib/schema";
  import Help from "../Help.svelte";
  import Datalist from "./Datalist.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import OperatorSuggest from "./OperatorSuggest.svelte";
  import StageInput from "./StageInput.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let value = $state(formatFieldText(field, form.value(field)));
  const listId = nextId("dl");
  const placeholder = $derived(L(field.placeholder) || undefined);
  const write = (text: string) => form.write(field, text);
</script>

<FieldLabel {id} {field} {label} />
{#if field.options_from === "operators"}
  <OperatorSuggest bind:value {id} {placeholder} oninput={write} />
  <Help help={field.help} />
{:else if field.options_from === "stages"}
  <StageInput bind:value {field} {id} {placeholder} oninput={write} />
  <Help help={field.help} />
{:else}
  <div class="field-control">
    <input type="text" {id} class="input" bind:value autocomplete="off" spellcheck="false" {placeholder} list={field.options || field.options_from ? listId : undefined} oninput={() => write(value)} />
    {#if field.options || field.options_from}<Datalist {field} id={listId} />{/if}
  </div>
  <Help help={field.help} />
{/if}
