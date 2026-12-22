<script lang="ts">
  // `ordered_multi`: a checklist that can be reordered by dragging the grip, with ↑ / ↓ on it, or the arrow buttons.
  import {tick} from "svelte";
  import {L, t} from "../../lib/i18n.svelte";
  import {moveItem, sortable} from "../../lib/drag";
  import {orderedRows, orderedValue} from "../../lib/schema";
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import {rawText} from "./options";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let rows = $state(orderedRows(field, form.value(field)).map((row, index) => ({...row, key: index})));
  let list: HTMLOListElement;

  function commit() {
    form.write(field, orderedValue(rows));
  }

  async function move(from: number, to: number, focusSelector: string | null) {
    if (to < 0 || to >= rows.length) return;
    rows = moveItem(rows.slice(), from, to);
    commit();
    if (!focusSelector) return;
    await tick();
    // The same button in the row's new place, or its grip when that button is now disabled (first or last row).
    const row = list.children[to];
    const button = row?.querySelector(focusSelector) as HTMLButtonElement | null;
    (button && !button.disabled ? button : (row?.querySelector(".grip") as HTMLElement | null))?.focus();
  }
</script>

<FieldLabel {id} {field} {label} group />
<div class="field-control" role="group" aria-labelledby={`${id}-label`}>
  <ol class="ordered" bind:this={list} {@attach sortable({item: ".ordered-row", handle: ".grip", onMove: (from, to) => move(from, to, ".grip")})}>
    {#each rows as entry, index (entry.key)}
      <li class={["ordered-row", !entry.checked && "off"]}>
        <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
        <label class="check"><input type="checkbox" bind:checked={entry.checked} onchange={commit} /><span>{entry.label ? L(entry.label) : rawText(entry.value)}</span></label>
        <span class="spacer"></span>
        <button type="button" class="icon-btn" data-move="up" aria-label={t("btn.move_up")} title={t("btn.move_up")} disabled={index === 0} onclick={() => move(index, index - 1, "[data-move=up]")}><Icon name="up" size={14} /></button>
        <button type="button" class="icon-btn" data-move="down" aria-label={t("btn.move_down")} title={t("btn.move_down")} disabled={index === rows.length - 1} onclick={() => move(index, index + 1, "[data-move=down]")}><Icon name="down" size={14} /></button>
      </li>
    {/each}
  </ol>
</div>
<Help help={field.help} />
