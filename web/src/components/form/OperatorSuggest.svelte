<script lang="ts">
  // A string field with `options_from: operators` (指定助战干员): suggestions from the operator list; picking one puts in
  // the Chinese name, which is what MaaCore matches. Typing finds the English name too.
  import {onMount} from "svelte";
  import {operatorName, operatorRows} from "../../lib/operplans";
  import {lang} from "../../lib/i18n.svelte";
  import type {SuggestRow} from "../../lib/suggest";
  import {optionsDoc} from "../../state/store.svelte";
  import Suggest from "../Suggest.svelte";

  let {value = $bindable(""), id, placeholder = undefined, oninput}: {value?: string; id: string; placeholder?: string; oninput: (text: string) => void} = $props();
  let operators: any[] = $state.raw([]);
  const rows: SuggestRow[] = $derived((lang(), operatorRows(operators).map((row) => ({...row, value: row.op.name, text: operatorName(row.op) !== row.op.name ? operatorName(row.op) : ""}))));

  onMount(() => {
    optionsDoc("operators").then((doc) => (operators = doc.available === true && Array.isArray(doc.options) ? doc.options : []));
  });
</script>

<Suggest bind:value {rows} {id} {placeholder} wrapClass="field-control suggest-wrap" labelKey="oper.show_list" {oninput} />
