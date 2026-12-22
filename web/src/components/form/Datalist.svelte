<script lang="ts">
  // Suggestions for `string` and `list` kinds: the static `options` plus the dynamic `options_from` source.
  import {onMount} from "svelte";
  import {L} from "../../lib/i18n.svelte";
  import {optionsFrom} from "../../state/store.svelte";
  import {optionLabel, rawText} from "./options";
  import type {Field} from "./types";

  let {field, id}: {field: Field; id: string} = $props();
  let loaded: any[] = $state.raw([]);

  const entries = $derived.by(() => {
    const seen = new Set<string>();
    const result: {value: string; label: string}[] = [];
    const add = (value: unknown, label: string) => {
      const text = rawText(value);
      if (seen.has(text)) return;
      seen.add(text);
      result.push({value: text, label: label && label !== text ? label : ""});
    };
    for (const option of field.options || []) add(option.value, optionLabel(option));
    for (const option of loaded) add(option.value, typeof option.label === "string" ? option.label : L(option.label));
    return result;
  });

  onMount(() => {
    if (field.options_from) optionsFrom(field.options_from).then((options) => (loaded = options));
  });
</script>

<datalist {id}>{#each entries as entry}<option value={entry.value}>{entry.label}</option>{/each}</datalist>
