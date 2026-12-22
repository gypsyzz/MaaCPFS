<script lang="ts" module>
  // What the page has been told of each 作业 (null: no file on the server), and the last message of each entry. Kept
  // for the page's life, so a rebuilt entry shows them again.
  const summaries = new Map<number, any>();
  const statuses = new Map<string, {message: string; level: string} | null>();
</script>

<script lang="ts">
  // The 作业 of a 抄作业 Copilot entry (DESIGN 7.3), above its options on the 自动战斗 page: a box for a code of prts.plus
  // and 读取, then the entry's rows (`options.jobs`), each with its stage and title and what the 作业 says of itself, 突袭
  // on 自动战斗's rows, remove, and reorder by dragging the grip or with ↑ / ↓ on it. Everything prts.plus wrote is shown
  // as text. The server keeps the files; the page only ever holds numbers. The rules are in lib/copilot.ts.
  import {tick} from "svelte";
  import {ApiError, get, post} from "../../lib/api";
  import {addRows, difficultyText, errorText, jobRows, loadedText, operText, parseCode, sendMode, stageText, storedRows} from "../../lib/copilot";
  import {moveItem, sortable} from "../../lib/drag";
  import {L, t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {catalog} from "../../state/store.svelte";
  import {confirmDialog} from "../dialogs";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";

  // `options` is the entry's live options object; `save()` stores it, `rerender(full)` builds the entry's page again
  // (after a load that ticked 自动编队) and updates its start button.
  let {entry, options, save, rerender}: {entry: any; options: Record<string, any>; save: () => void; rerender: (full: boolean) => void} = $props();

  // A class as a 保全派驻 作业 writes it (the GUI's aliases), in the page's words; anything else as it is.
  const ROLE_ALIASES: Record<string, string> = {pioneer: "Pioneer", vanguard: "Pioneer", warrior: "Warrior", guard: "Warrior", tank: "Tank", defender: "Tank", sniper: "Sniper", caster: "Caster", medic: "Medic", support: "Support", supporter: "Support", special: "Special", specialist: "Special"};

  // svelte-ignore state_referenced_locally
  const type: string = entry.task_type;
  const inputId = nextId("code");
  let code = $state("");
  let loading = $state(false);
  // svelte-ignore state_referenced_locally
  let status: {message: string; level: string} | null = $state(statuses.get(entry.value) || null);
  let version = $state(0); // the rows changed
  let known = $state(0); // summaries arrived
  let open: Set<string> = $state(new Set()); // rows whose summary is shown, when there are several
  let input: HTMLInputElement;
  let list: HTMLOListElement;

  const jobs = $derived.by(() => {
    void version;
    return jobRows(options);
  });
  const mode = $derived(sendMode(type, jobs.rows));

  // A 作业's summary as far as the page knows it (`known` counts the arrivals, so the rows follow them).
  function summaryOf(id: number, _known: number): any {
    return summaries.get(id);
  }

  function roleName(role: unknown): string {
    const alias = ROLE_ALIASES[String(role).toLowerCase()];
    return alias ? t(`oper.role.${alias}`) : String(role);
  }

  function entryLabels() {
    return Object.fromEntries((catalog.minigames.entries || []).map((item) => [item.value, item.label]));
  }

  function setStatus(message: string | null, level = "info") {
    status = message ? {message, level} : null;
    statuses.set(entry.value, status);
  }

  function keep(next: {id: number; raid?: boolean}[]) {
    options.jobs = storedRows(type, next);
    save();
    version += 1;
  }

  async function fetchSummaries(ids: number[]) {
    const missing = ids.filter((id) => !summaries.has(id));
    if (!missing.length) return;
    try {
      const doc = await get(`/api/copilot/summary?ids=${missing.join(",")}`);
      for (const id of missing) summaries.set(id, doc && doc.items ? (doc.items[String(id)] ?? null) : null);
      known += 1;
    } catch (error) {
      console.warn(`copilot summaries: ${(error as Error).message}`);
    }
  }

  $effect(() => {
    const unknown = jobs.rows.map((row) => row.id).filter((id) => !summaries.has(id));
    if (unknown.length) fetchSummaries(unknown);
  });

  $effect(() => {
    if (jobs.bad && !status) setStatus(t("copilot.bad_rows"), "error");
  });

  async function focusRow(index: number, selector = ".grip") {
    if (index < 0) return;
    await tick();
    (list?.children[index]?.querySelector(selector) as HTMLElement | null)?.focus();
  }

  function setRaid(index: number, raid: boolean) {
    const next = jobRows(options).rows;
    next[index] = {...next[index], raid};
    keep(next);
    rerender(false);
  }

  function toggleSummary(key: string, index: number) {
    const next = new Set(open);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    open = next;
    focusRow(index, ".copilot-toggle");
  }

  function remove(index: number) {
    const next = jobRows(options).rows;
    next.splice(index, 1);
    open = new Set();
    keep(next);
    focusRow(Math.min(index, next.length - 1));
    rerender(false);
  }

  function move(from: number, to: number, keyboard: boolean) {
    const next = jobRows(options).rows;
    moveItem(next, from, to);
    open = new Set();
    keep(next);
    focusRow(keyboard ? to : -1);
    rerender(false);
  }

  async function load() {
    const text = code.trim();
    if (!parseCode(text)) {
      setStatus(t("copilot.err.bad_code"), "error");
      input.focus();
      return;
    }
    loading = true;
    setStatus(t("copilot.loading"), "info");
    try {
      const result = await post("/api/copilot/load", {entry: entry.value, code: text});
      for (const [id, summary] of Object.entries(result.items || {})) summaries.set(Number(id), summary);
      known += 1;
      const before = jobRows(options).rows;
      const {rows: next, error} = addRows(type, before, result.jobs || []);
      if (error) {
        setStatus(t("copilot.err.too_many", {max: 50}), "error");
        return;
      }
      let message = loadedText(result, next.length - (type === "SSSCopilot" ? 0 : before.length));
      // A list needs 自动编队, as the GUI ticks it when its list mode is turned on.
      if (type === "Copilot" && sendMode(type, before) !== "list" && sendMode(type, next) === "list" && options.formation !== true) {
        options.formation = true;
        message = `${message} ${t("copilot.formation_on")}`;
      }
      options.jobs = storedRows(type, next);
      save();
      version += 1;
      code = "";
      setStatus(message, "info");
      rerender(true);
    } catch (error) {
      setStatus(error instanceof ApiError ? errorText(error.body, entryLabels()) : String(error), "error");
    } finally {
      loading = false;
    }
  }

  async function clearAll() {
    const ok = await confirmDialog({titleKey: "oper.clear_title", message: t("copilot.clear_confirm"), okKey: "btn.clear", danger: true});
    if (!ok) return;
    open = new Set();
    keep([]);
    setStatus(null);
    rerender(false);
  }
</script>

{#snippet line(labelKey: string, text: string)}
  <p class="copilot-line"><span class="copilot-key">{t(labelKey)}</span><span>{text}</span></p>
{/snippet}

<!-- What a 作业 says of itself: its stage, description, difficulty and operators; plain text only. -->
{#snippet summaryCard(row: {id: number}, summary: any)}
  <div class="copilot-summary">
    {#if !summary}
      <p class="field-note">{t("copilot.no_file", {id: row.id})}</p>
    {:else}
      {const stage = $derived(summary.stage || {})}
      {#if summary.kind === "ParadoxCopilot" && summary.operator}{@render line("copilot.operator", L(summary.operator))}{/if}
      <!-- 保全派驻 names a map, not a stage of the resource's stage files: shown as it is. -->
      {#if summary.kind === "SSSCopilot"}
        {@render line("copilot.stage", stage.name || "?")}
      {:else if stage.known}
        {@render line("copilot.stage", [stage.code, stage.title].filter(Boolean).join(" ") + (stage.name && stage.name !== stage.code ? ` · ${stage.name}` : ""))}
      {:else}
        <p class="field-note">{t("copilot.unknown_stage", {stage: stage.name || "?"})}</p>
      {/if}
      {#if type === "Copilot"}{@render line("copilot.difficulty", difficultyText(summary.difficulty))}{/if}
      {#if summary.details}<p class="copilot-details">{summary.details}</p>{/if}
      {#if summary.opers && summary.opers.length}{@render line("copilot.opers", summary.opers.map(operText).join(t("copilot.sep")))}{/if}
      {#each summary.groups || [] as group}{@render line("copilot.group", `${group.name}: ${(group.opers || []).map(operText).join(" / ")}`)}{/each}
      {#if summary.sss}
        {const sss = $derived(summary.sss)}
        {#if sss.buff}{@render line("copilot.buff", sss.buff)}{/if}
        {#if sss.strategy}{@render line("copilot.strategy", sss.strategy)}{/if}
        {#if sss.tool_men && sss.tool_men.length}{@render line("copilot.tool_men", sss.tool_men.map((item: any) => `${roleName(item.role)} ${item.count}`).join(t("copilot.sep")))}{/if}
        {#if sss.equipment && sss.equipment.length}{@render line("copilot.equipment", sss.equipment.join(t("copilot.sep")))}{/if}
      {/if}
      <p class="muted copilot-id">{t("copilot.job_id", {id: summary.id})}</p>
    {/if}
  </div>
{/snippet}

<section class="copilot">
  <h3 class="sub-title"><label for={inputId}>{t(type === "SSSCopilot" ? "copilot.title_one" : "copilot.title")}</label></h3>
  <div class="plan-add copilot-load">
    <input
      bind:this={input}
      bind:value={code}
      type="text"
      id={inputId}
      class="input"
      autocomplete="off"
      spellcheck="false"
      placeholder={t("copilot.code_placeholder")}
      onkeydown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          load();
        }
      }}
    />
    <button type="button" class="btn btn-primary" disabled={loading} onclick={load}>{t("copilot.load")}</button>
  </div>
  <p class="help">{t(type === "SSSCopilot" ? "copilot.code_help_one" : "copilot.code_help")}</p>
  <p class={["copilot-status", status && status.level === "error" ? "error-text" : "muted"]} hidden={!status} aria-live="polite">{status ? status.message : ""}</p>
  <ol class="plan-list copilot-list" aria-label={t("copilot.list")} hidden={!jobs.rows.length} bind:this={list} {@attach sortable({item: ".copilot-row", handle: ".grip", onMove: (from, to, how) => move(from, to, how.keyboard)})}>
    {#each jobs.rows as row, index}
      {const summary = $derived(summaryOf(row.id, known))}
      {const title = $derived(summary && summary.title ? summary.title : summary === null ? t("copilot.no_file_short") : "")}
      {const several = $derived(jobs.rows.length > 1)}
      {const key = $derived(`${index}:${row.id}`)}
      <li class="plan-row copilot-row">
        <div class="plan-head">
          <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
          <span class="plan-num">{`${index + 1}.`}</span>
          <span class="copilot-stage">{summary === undefined ? "…" : stageText(summary) || `#${row.id}`}</span>
          <span class="plan-name" {title}>{title}</span>
          {#if type === "Copilot"}
            <label class="check copilot-raid"><input type="checkbox" checked={row.raid} onchange={(event) => setRaid(index, event.currentTarget.checked)} /><span>{t("copilot.raid")}</span></label>
          {/if}
          {#if several}
            <IconButton icon="info" label="copilot.show_summary" class="copilot-toggle" aria-expanded={open.has(key)} onclick={() => toggleSummary(key, index)} />
          {/if}
          <IconButton icon="x" label="btn.delete" onclick={() => remove(index)} />
        </div>
        {#if !several || open.has(key)}{@render summaryCard(row, summary)}{/if}
      </li>
    {/each}
  </ol>
  <p class="help copilot-mode" hidden={mode === "none"}>{mode === "none" ? "" : t(`copilot.mode.${type}.${mode}`)}</p>
  <div class="plan-tools" hidden={!jobs.rows.length}><button type="button" class="btn btn-small btn-quiet plan-clear" onclick={clearAll}>{t("btn.clear")}</button></div>
</section>
