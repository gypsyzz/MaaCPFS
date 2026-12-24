<script lang="ts">
  // `oper_plans` (DESIGN 6.5), the GUI's 干员培养 settings: an operator search with 添加, then one compact entry per
  // stored plan (number, name, a select per goal, remove), reordered by dragging the grip or with ↑ / ↓ on it, and 清空
  // with a confirmation; a plan made in 明日方舟工具箱 comes in from the clipboard. Entries the form cannot show are kept as they are, with a note; they can only be moved or
  // removed. Nothing is written unless the user changes something. The rules are in lib/operplans.ts.
  import {onMount, tick} from "svelte";
  import {moveItem, sortable} from "../../lib/drag";
  import {t} from "../../lib/i18n.svelte";
  import {GOALS, ONLINE_EDITOR, entryName, findOperator, goalChoices, goalText, goalValue, newPlan, operatorRows, planEntries, readCopied, setGoal} from "../../lib/operplans";
  import {plainInline} from "../../lib/readonly";
  import type {SuggestRow} from "../../lib/suggest";
  import {optionEvents, optionsDoc} from "../../state/store.svelte";
  import {toast} from "../../state/ui.svelte";
  import {confirmDialog, pasteDialog} from "../dialogs";
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import Suggest from "../Suggest.svelte";
  import type {Field, FormApi} from "./types";

  const GOAL_LABEL: Record<string, [string, Record<string, unknown>?]> = {elite: ["oper.elite"], skill_level: ["oper.skill_level"], m1: ["oper.skill", {n: 1}], m2: ["oper.skill", {n: 2}], m3: ["oper.skill", {n: 3}]};

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  let operators = $state.raw<any[] | null>(null); // the operator list; null while loading or when there is none
  let loaded = $state(false);
  let doc: any = null;
  // svelte-ignore state_referenced_locally
  let stored: any = $state.raw(form.value(field));
  let query = $state("");
  let chosen: any = null;
  let pickNote = $state(false); // 添加 was pressed without an operator of the list
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLOListElement;

  const rows: SuggestRow[] = $derived(operatorRows(operators));
  const entries = $derived(planEntries(stored, operators).entries);
  const isList = $derived(Array.isArray(stored));
  // Nothing can be added without operator data or to a stored value that is not a list.
  const blocked = $derived(!isList || (loaded && !operators));
  const noteKey = $derived(!isList ? "oper.not_list" : loaded && !operators ? "oper.unavailable" : pickNote ? "oper.pick_first" : null);

  function write(next: unknown) {
    form.write(field, next);
    stored = form.value(field);
  }

  async function focusRow(index: number, selector = ".grip") {
    if (index < 0) return;
    await tick();
    (list?.children[index]?.querySelector(selector) as HTMLElement | null)?.focus();
  }

  function changeGoal(entry: any, index: number, goal: string, value: string) {
    const next = (stored as any[]).slice();
    next[index] = setGoal(entry, goal, Number(value));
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
    if (!Array.isArray(stored) || !operators) return;
    const op = chosen || findOperator(rows, query);
    pickNote = !op;
    if (!op) return;
    write([...stored, newPlan(op)]);
    query = "";
    chosen = null;
    await tick();
    list?.lastElementChild?.scrollIntoView({block: "nearest"});
  }

  // The plans of a copied text at the end of the list; false when it has none.
  function take(text: string): boolean {
    const copied = readCopied(text, operators);
    if (!copied || !Array.isArray(stored)) return false;
    if (copied.plans.length) write([...stored, ...copied.plans]);
    const count = copied.plans.length;
    if (copied.left.length) toast(t("oper.paste_left", {count, names: copied.left.join(t("copilot.sep"))}), "warn", 15000);
    else toast(t("oper.paste_done", {count}), "info");
    return true;
  }

  // A browser hands the clipboard over only on this computer's own address or https, and when the user agrees; else the
  // text is pasted into a dialog.
  async function paste() {
    let text: string | null = null;
    try {
      if (navigator.clipboard && window.isSecureContext) text = await navigator.clipboard.readText();
    } catch {
      text = null;
    }
    if (text === null) await pasteDialog({titleKey: "oper.paste_title", helpKey: "oper.paste_help", placeholder: '[{"role": "Warrior", "name": "陈", "elite": 2, "skill_level": 7, "skill_mastery": [0, 0, 3]}]', take: (typed) => (take(typed) ? "" : t("oper.paste_bad"))});
    else if (!take(text)) toast(t("oper.paste_bad"), "error");
  }

  async function clearAll() {
    if (Array.isArray(stored) && !stored.length) return;
    const ok = await confirmDialog({titleKey: "oper.clear_title", message: t("oper.clear_confirm"), okKey: "btn.clear", danger: true});
    if (!ok) return;
    write([]);
  }

  function typed(text: string) {
    chosen = findOperator(rows, text);
    pickNote = false;
  }

  // Enter adds, unless it picked a row of the open list (the list handles that first).
  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.defaultPrevented) {
      event.preventDefault();
      add();
    }
  }

  // The operator data: fetched once per page (the store) and again when it is marked stale (after an update).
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
    // A run has taken reached goals off the list (lib/rebase.ts).
    const unsync = form.sync(field.key, () => {
      stored = form.value(field);
    });
    const off = optionEvents.on("stale", (source) => {
      if (source === field.options_from) load();
    });
    return () => {
      unsync();
      off();
    };
  });
</script>

<!-- Help first, since the list below it can be long. -->
<div class="field-label" id={`${id}-label`} title={field.key}>{label}</div>
<Help help={field.help} />
<div class="field-control oper-plans">
  <a class="external-link" href={ONLINE_EDITOR} target="_blank" rel="noopener noreferrer">{t("oper.online_editor")}</a>
  <div class="plan-add">
    <Suggest bind:value={query} bind:input {rows} {id} labelKey="oper.show_list" placeholder={t("oper.search")} ariaLabel={t("oper.search")} disabled={blocked} oninput={typed} onkeydown={keydown} onPick={(row) => (chosen = row.op)} />
    <button type="button" class="btn" disabled={blocked} onclick={add}>{t("btn.add")}</button>
  </div>
  <p class="field-note" hidden={!noteKey} aria-live="polite">{noteKey ? t(noteKey) : ""}</p>
  <p class="help plan-empty" hidden={entries.length > 0 || !isList}>{t("oper.empty")}</p>
  <ol class="plan-list" aria-labelledby={`${id}-label`} bind:this={list} {@attach sortable({item: ".plan-row", handle: ".grip", onMove: (from, to, how) => move(from, to, how.keyboard)})}>
    {#each entries as entry, index}
      {const name = $derived(entryName(entry))}
      <li class={["plan-row", entry.note && "plan-kept"]} data-index={String(index)}>
        <div class="plan-head">
          <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
          <span class="plan-num">{`${index + 1}.`}</span>
          <span class="plan-name" title={name}>{name}</span>
          <IconButton icon="x" label="btn.delete" onclick={() => remove(index)} />
        </div>
        {#if entry.note}
          <p class="field-note">{t(`oper.kept.${entry.note}`, entry.vars)}</p>
          <code class="plan-raw">{plainInline(entry.plan, true)}</code>
        {:else}
          <div class="plan-goals">
            {#each GOALS as goal}
              {const choices = $derived(goalChoices(entry, goal))}
              {const goalLabel = $derived(GOAL_LABEL[goal])}
              <label class={["plan-goal", `plan-goal-${goal}`]}>
                <span class="plan-goal-label">{t(goalLabel[0], goalLabel[1])}</span>
                <select class="input" data-goal={goal} disabled={choices.values.length === 1 && choices.extra === null} value={String(goalValue(entry, goal))} onchange={(event) => changeGoal(entry, index, goal, event.currentTarget.value)}>
                  {#each choices.values as option}<option value={String(option)}>{goalText(goal, option)}</option>{/each}
                  {#if choices.extra !== null}<option value={String(choices.extra)}>{t("form.current_value", {value: goalText(goal, choices.extra)})}</option>{/if}
                </select>
              </label>
            {/each}
          </div>
        {/if}
      </li>
    {/each}
  </ol>
  <div class="plan-tools"><button type="button" class="btn btn-small btn-quiet" disabled={blocked} onclick={paste}>{t("oper.paste")}</button><button type="button" class="btn btn-small btn-quiet plan-clear" disabled={isList && !stored.length} onclick={clearAll}>{t("btn.clear")}</button></div>
</div>
