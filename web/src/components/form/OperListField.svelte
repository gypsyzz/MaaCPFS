<script lang="ts">
  // `oper_skills` and `oper_support` (DESIGN 6.6): the operator search of 干员培养 with 添加, then one row per stored
  // operator (number, name, its skill or 助战, remove), reordered by dragging the grip or with ↑ / ↓ on it, and 清空 with a
  // confirmation. Rows the form cannot show are kept as they are, with a note, and can only be moved or removed. Nothing
  // is written unless the user changes something. The rules are in lib/operlist.ts.
  import {onMount, tick} from "svelte";
  import {moveItem, sortable} from "../../lib/drag";
  import {t} from "../../lib/i18n.svelte";
  import {EXTRA, MAX_ROWS, canAdd, hasName, newItem, readItems, sameClass, setExtra, skillChoices} from "../../lib/operlist";
  import {findOperator, operatorName, operatorRows} from "../../lib/operplans";
  import {plainInline} from "../../lib/readonly";
  import type {SuggestRow} from "../../lib/suggest";
  import {optionEvents, optionsDoc} from "../../state/store.svelte";
  import {confirmDialog} from "../dialogs";
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import Suggest from "../Suggest.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  const kind = $derived(field.kind as "oper_skills" | "oper_support");
  let operators = $state.raw<any[] | null>(null);
  let loaded = $state(false);
  let doc: any = null;
  // svelte-ignore state_referenced_locally
  let stored: any = $state.raw(form.value(field));
  let query = $state("");
  let chosen: any = null;
  let pickNote: string | null = $state(null); // why 添加 did nothing: "oper.pick_first" or "oper.already_listed"
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLOListElement;

  const rows: SuggestRow[] = $derived(operatorRows(operators));
  const entries = $derived(readItems(stored, kind, operators).rows);
  const isList = $derived(Array.isArray(stored));
  const full = $derived(isList && !canAdd(kind, stored));
  const blocked = $derived(!isList || (loaded && !operators) || full);
  const noteKey = $derived(!isList ? "oper.not_list" : loaded && !operators ? "oper.unavailable_list" : full ? "oper.full" : pickNote);

  function write(next: unknown) {
    form.write(field, next);
    stored = form.value(field);
  }

  async function focusRow(index: number, selector = ".grip") {
    if (index < 0) return;
    await tick();
    (list?.children[index]?.querySelector(selector) as HTMLElement | null)?.focus();
  }

  function setRow(row: any, index: number, value: unknown) {
    const next = (stored as any[]).slice();
    next[index] = setExtra(row, kind, value);
    write(next);
  }

  function remove(index: number) {
    const next = (stored as any[]).slice();
    next.splice(index, 1);
    write(next);
    focusRow(Math.min(index, next.length - 1));
    if (!next.length) input?.focus();
  }

  function move(from: number, to: number, keyboard: boolean) {
    const next = (stored as any[]).slice();
    moveItem(next, from, to);
    write(next);
    focusRow(keyboard ? to : -1);
  }

  async function add() {
    if (!canAdd(kind, stored) || !operators) return;
    const op = chosen || findOperator(rows, query);
    pickNote = !op ? "oper.pick_first" : hasName(entries, op.name) ? "oper.already_listed" : null;
    if (pickNote) return;
    write([...stored, newItem(kind, op)]);
    query = "";
    chosen = null;
    await tick();
    list?.lastElementChild?.scrollIntoView({block: "nearest"});
  }

  async function clearAll() {
    if (Array.isArray(stored) && !stored.length) return;
    const ok = await confirmDialog({titleKey: "oper.clear_title", message: t("oper.clear_list_confirm"), okKey: "btn.clear", danger: true});
    if (!ok) return;
    write([]);
  }

  function typed(text: string) {
    chosen = findOperator(rows, text);
    pickNote = null;
  }

  // Enter adds, unless it picked a row of the open list (the list handles that first).
  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.defaultPrevented) {
      event.preventDefault();
      add();
    }
  }

  function load() {
    optionsDoc(field.options_from!).then((loadedDoc) => {
      if (loadedDoc === doc && loaded) return;
      doc = loadedDoc;
      loaded = true;
      operators = doc.available === true && Array.isArray(doc.options) ? doc.options : null;
      chosen = findOperator(operatorRows(operators), query);
    });
  }

  onMount(() => {
    load();
    return optionEvents.on("stale", (source) => {
      if (source === field.options_from) load();
    });
  });
</script>

<!-- Help first, as for the plan list. -->
<div class="field-label" id={`${id}-label`} title={field.key}>{label}</div>
<Help help={field.help} />
<div class={["field-control", "oper-plans", `oper-list-${EXTRA[kind]}`]}>
  <div class="plan-add">
    <Suggest bind:value={query} bind:input {rows} {id} labelKey="oper.show_list" placeholder={t("oper.search")} ariaLabel={t("oper.search")} disabled={blocked} oninput={typed} onkeydown={keydown} onPick={(row) => (chosen = row.op)} />
    <button type="button" class="btn" disabled={blocked} onclick={add}>{t("btn.add")}</button>
  </div>
  <p class="field-note" hidden={!noteKey} aria-live="polite">{noteKey ? t(noteKey, {max: MAX_ROWS[kind]}) : ""}</p>
  <p class="help plan-empty" hidden={entries.length > 0 || !isList}>{t(kind === "oper_support" ? "oper.empty_start" : "oper.empty_extra")}</p>
  <ol class="plan-list oper-list" aria-labelledby={`${id}-label`} bind:this={list} {@attach sortable({item: ".plan-row", handle: ".grip", onMove: (from, to, how) => move(from, to, how.keyboard)})}>
    {#each entries as row, index}
      {const name = $derived(row.op ? operatorName(row.op, true) : row.note ? "?" : row.item.name)}
      <li class={["plan-row", "oper-row", row.note && "plan-kept"]} data-index={String(index)}>
        <div class="plan-head">
          <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
          <span class="plan-num">{`${index + 1}.`}</span>
          <span class="plan-name" title={name}>{name}</span>
          {#if !row.note}
            {#if kind === "oper_support"}
              <label class="check oper-extra"><input type="checkbox" checked={row.item.use_support === true} onchange={(event) => setRow(row, index, event.currentTarget.checked)} /><span>{t("oper.support")}</span></label>
            {:else}
              {const choices = $derived(skillChoices(row))}
              <label class="oper-extra">
                <select class="input" aria-label={t("oper.skill_of")} disabled={choices.values.length === 1 && choices.extra === null} value={String(Number.isInteger(row.item.skill) ? row.item.skill : 0)} onchange={(event) => setRow(row, index, Number(event.currentTarget.value))}>
                  {#each choices.values as option}<option value={String(option)}>{option ? t("copilot.skill_n", {n: option}) : t("copilot.skill_default")}</option>{/each}
                  {#if choices.extra !== null}<option value={String(choices.extra)}>{t("form.current_value", {value: String(choices.extra)})}</option>{/if}
                </select>
              </label>
            {/if}
          {/if}
          <IconButton icon="x" label="btn.delete" onclick={() => remove(index)} />
        </div>
        {#if row.note}
          <p class="field-note">{t(`oper.kept.${row.note}`, row.vars)}</p>
          <code class="plan-raw">{plainInline(row.item, true)}</code>
        {:else if row.unlisted}
          <p class="field-note">{t("oper.unlisted")}</p>
        {/if}
      </li>
    {/each}
  </ol>
  <p class="field-note" hidden={!(kind === "oper_support" && sameClass(entries))}>{t("oper.same_class")}</p>
  <div class="plan-tools"><button type="button" class="btn btn-small btn-quiet plan-clear" disabled={isList && !stored.length} onclick={clearAll}>{t("btn.clear")}</button></div>
</div>
