<script lang="ts">
  // `options_from: stages` (DESIGN 6.4): suggestions that follow ui.hide_closed_stages, each with the depot stock of
  // what it drops at the end of its row, the checkbox that switches it (a UI setting in config.json, never a task
  // param), the line with what the value drops and how many are in stock, and a note when the value will not work today.
  // The note is a warning only. The source is fetched again (when stale, see the store) whenever the input gets focus,
  // at once when the client type changes, since the form stays open while another view is shown, and when the stock or
  // the stage table's drops have changed.
  import {onMount} from "svelte";
  import {lang, t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {dropParts, dropStock, stageNote, visibleStages} from "../../lib/stages";
  import type {SuggestRow} from "../../lib/suggest";
  import {config, optionEvents, optionsDoc} from "../../state/store.svelte";
  import Suggest from "../Suggest.svelte";
  import {optionLabel, rawText} from "./options";
  import {noteText, stageText} from "./stagetext";
  import type {Field} from "./types";

  let {value = $bindable(""), field, id, placeholder = undefined, oninput}: {value?: string; field: Field; id: string; placeholder?: string; oninput: (text: string) => void} = $props();
  let doc: any = $state.raw(null);
  let hide = $state(!(config.doc.ui && config.doc.ui.hide_closed_stages === false));
  const boxId = nextId("hide");

  const rows: SuggestRow[] = $derived.by(() => {
    lang();
    const seen = new Set<string>();
    const result: SuggestRow[] = [];
    const add = (rowValue: string, text: string, stock: string) => {
      if (seen.has(rowValue)) return;
      seen.add(rowValue);
      result.push({value: rowValue, text: text !== rowValue ? text : "", end: stock, endTitle: stock ? `${t("stages.inventory")} ${stock}` : ""});
    };
    for (const entry of visibleStages(doc, hide)) add(entry.value, stageText(entry), dropStock(doc, entry.value));
    for (const option of field.options || []) add(rawText(option.value), optionLabel(option), "");
    return result;
  });
  // Each part of the line is kept whole where it wraps, so a narrow screen breaks it between items.
  const parts = $derived((lang(), dropParts(doc, value) || []));
  const note = $derived.by(() => {
    lang();
    const found = stageNote(doc, value);
    return found ? noteText(value, found) : "";
  });

  function refresh() {
    optionsDoc(field.options_from!).then((loaded) => {
      if (loaded !== doc) doc = loaded;
    });
  }

  function toggle() {
    config.patch({ui: {hide_closed_stages: hide}});
  }

  onMount(() => {
    refresh();
    return optionEvents.on("stale", (source) => {
      if (source === field.options_from) refresh();
    });
  });
</script>

<Suggest bind:value {rows} {id} {placeholder} wrapClass="field-control suggest-wrap" {oninput} onfocus={refresh} />
<p class="field-drops" hidden={!parts.length}>{#each parts as part, index}{#if index}{" "}{/if}<span class="drop-part">{part}</span>{/each}</p>
<p class="field-note" hidden={!note} aria-live="polite">{note}</p>
<label class="check check-small field-extra" for={boxId}><input type="checkbox" id={boxId} bind:checked={hide} onchange={toggle} /><span>{t("stages.hide_closed")}</span></label>
