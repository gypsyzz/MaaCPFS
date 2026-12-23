<script lang="ts">
  // 候选关卡 (`list` with `options_from: stages`): stages in their order, each with the suggestions and the note of the
  // stage input. The grip drags a row, or moves it with ↑ / ↓; an empty row is not stored.
  import {onMount, tick, untrack} from "svelte";
  import {lang, L, t} from "../../lib/i18n.svelte";
  import {moveItem, sortable} from "../../lib/drag";
  import {stageNote} from "../../lib/stages";
  import {config, optionEvents, optionsDoc} from "../../state/store.svelte";
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import Suggest from "../Suggest.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import {stageRows} from "./stagerows";
  import {noteText} from "./stagetext";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  let next = 0;
  const row = (value: string) => ({key: next++, value});
  // svelte-ignore state_referenced_locally
  const stored = form.value(field);
  let rows = $state((Array.isArray(stored) ? stored.map(String) : []).map(row));
  let doc: any = $state.raw(null);
  let list: HTMLOListElement | undefined = $state();
  const hide = $derived((void config.gen, !(config.doc.ui && config.doc.ui.hide_closed_stages === false)));
  const suggestions = $derived((lang(), stageRows(doc, hide, field)));
  const placeholder = $derived(L(field.placeholder) || undefined);

  const commit = () => form.write(field, rows.map((item) => item.value.trim()).filter(Boolean));

  function note(value: string): string {
    const found = stageNote(doc, value.trim());
    return found ? noteText(value.trim(), found) : "";
  }

  async function add() {
    rows.push(row(""));
    await tick();
    (list?.lastElementChild?.querySelector("input") as HTMLInputElement | null)?.focus();
  }

  function remove(index: number) {
    rows.splice(index, 1);
    commit();
  }

  async function move(from: number, to: number) {
    rows = moveItem(rows.slice(), from, to);
    commit();
    await tick();
    (list?.children[to]?.querySelector(".grip") as HTMLElement | null)?.focus();
  }

  const refresh = () => optionsDoc("stages").then((loaded) => (doc = loaded));
  onMount(() => {
    untrack(refresh);
    return optionEvents.on("stale", (source) => source === "stages" && refresh());
  });
</script>

<FieldLabel {id} {field} {label} group />
<div class="field-control" role="group" aria-labelledby={`${id}-label`}>
  {#if rows.length}
    <ol class="ordered stage-list" bind:this={list} {@attach sortable({item: ".stage-row", handle: ".grip", onMove: move})}>
      {#each rows as item, index (item.key)}
        {const warning = $derived((lang(), note(item.value)))}
        <li class="stage-row">
          <div class="stage-line">
            <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
            <Suggest bind:value={item.value} rows={suggestions} {placeholder} ariaLabel={`${label} ${index + 1}`} oninput={commit} onfocus={refresh} />
            <IconButton icon="x" label="btn.delete" onclick={() => remove(index)} />
          </div>
          <p class="field-note" hidden={!warning} aria-live="polite">{warning}</p>
        </li>
      {/each}
    </ol>
  {/if}
  <button type="button" class="btn btn-small stage-add" onclick={add}><Icon name="plus" size={12} /><span>{t("stages.add_candidate")}</span></button>
</div>
<Help help={field.help} />
