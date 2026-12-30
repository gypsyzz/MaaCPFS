<script lang="ts">
  // 牛杂 and 自动战斗: the entries of one page by category (left), tip + options + start (middle). The log on the right is
  // the shared panel. A category names its page (DESIGN 6.2); each page saves its selected entry under its own key of
  // config.niuza, and each entry's options under config.niuza.options. An entry that shares the list's task (自动肉鸽,
  // DESIGN 7.4) shows and edits that task's params while the list has one.
  import {onMount, tick, untrack} from "svelte";
  import {ApiError, errorText, get, post} from "../../lib/api";
  import {errorText as copilotError, jobRows} from "../../lib/copilot";
  import {L, formatTime, lang, t} from "../../lib/i18n.svelte";
  import {chinese} from "../../lib/logtext";
  import {clone, isObject} from "../../lib/paths";
  import {countOfType, sharedTask} from "../../lib/shared";
  import {fieldsOfTab} from "../../lib/schema";
  import {summaries} from "../../lib/summaries.svelte";
  import {TOOLS, toolOf} from "../../lib/toolbox";
  import {catalog, config, queue, runState, taskSchema} from "../../state/store.svelte";
  import {taskLabel} from "../../state/tasks";
  import {toast} from "../../state/ui.svelte";
  import Form from "../form/Form.svelte";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import CopilotJobs from "./CopilotJobs.svelte";
  import ToolPanel from "./ToolPanel.svelte";

  // The key of config.niuza that holds a page's selected entry (SELECTED_KEYS of DESIGN 3).
  const SELECTED_KEYS = {niuza: "selected", battle: "selected_battle"};

  let {page = "niuza", active = false}: {page?: "niuza" | "battle"; active?: boolean} = $props();
  // svelte-ignore state_referenced_locally
  const selectedKey = SELECTED_KEYS[page];
  let entries = $state.raw<any[] | null>(null);
  let info: any = $state.raw({source: "none", fetched_at: null});
  let loading = $state(false);
  let stale = false;
  const working = new Map<string, Record<string, any>>(); // entry value -> options object the form edits
  let listEl: HTMLDivElement;

  // What the middle column shows, built where the original builds it again (a choice, a reload, a load), never on a
  // keystroke: the forms in it edit `options` in place.
  interface Detail {
    entry: any;
    options: Record<string, any> | null;
    shared: any;
    allFields: any[];
    general: any[];
    advanced: any[];
    onChange: () => void;
  }
  let detail = $state.raw<Detail | null>(null);
  let detailKey = $state(0);
  let runTick = $state(0); // the start button looks again (a 作业 was loaded or removed)

  const selectedValue = $derived((config.gen, (config.doc.niuza && config.doc.niuza[selectedKey]) || ""));
  const selected = $derived(entries ? entries.find((entry) => entry.value === selectedValue) || null : null);
  // 牛杂 begins with the group 识别: entries of the page itself, saved as `tool:<name>`, each a run of the kind `tool`.
  const tool = $derived(page === "niuza" ? toolOf(selectedValue) : null);
  let toolPanel: ToolPanel | undefined = $state();

  // The categories of this page in order, then any other category the entries name; empty ones are skipped.
  const groups = $derived.by(() => {
    if (!entries) return [];
    const categories = (catalog.minigames.categories || []).filter((category) => (category.page || "niuza") === page);
    const known = new Set(categories.map((category) => category.key));
    const all = categories.map((category) => ({key: category.key, label: L(category.label, category.key)}));
    for (const entry of entries) {
      if (!known.has(entry.category)) {
        known.add(entry.category);
        all.push({key: entry.category, label: String(entry.category || "")});
      }
    }
    const tools = page === "niuza" ? [{key: "tools", label: t("toolbox.title"), items: TOOLS.map((name) => ({value: `tool:${name}`, label: t(`toolbox.${name}`), usable: true}) as any)}] : [];
    return [...tools, ...all.map((group) => ({...group, items: entries!.filter((entry) => entry.category === group.key)})).filter((group) => group.items.length)];
  });

  function selectedEntry() {
    if (!entries) return null;
    const value = (config.doc.niuza && config.doc.niuza[selectedKey]) || "";
    return entries.find((entry) => entry.value === value) || null;
  }

  // The list's task whose params a sharing entry shows, while the list has one (DESIGN 7.4).
  function sharedTaskOf(entry: any) {
    return entry && entry.shared_with_list ? sharedTask(queue.tasks, entry.task_type) : null;
  }

  function sharesSelected() {
    const entry = selectedEntry();
    return Boolean(entry && entry.shared_with_list);
  }

  // The options object of an entry: the shared task's params, the saved one, or defaults (a task's defaults for `build: task`).
  function optionsOf(entry: any): Record<string, any> {
    const task = sharedTaskOf(entry);
    if (task) {
      if (!isObject(task.params)) task.params = {};
      return task.params;
    }
    if (!working.has(entry.value)) {
      const saved = config.doc.niuza && config.doc.niuza.options ? config.doc.niuza.options[entry.value] : undefined;
      let options;
      if (isObject(saved)) options = clone(saved);
      else if (entry.build === "task") options = clone((taskSchema(entry.task_type) || {}).defaults || {});
      else options = {};
      working.set(entry.value, options);
    }
    return working.get(entry.value)!;
  }

  function renderDetail() {
    const entry = selectedEntry();
    if (!entry) {
      detail = null;
    } else {
      let allFields = entry.fields || [];
      if (entry.build === "task") allFields = (taskSchema(entry.task_type) || {}).fields || [];
      const shared = sharedTaskOf(entry);
      const options = allFields.length || entry.build === "copilot" ? optionsOf(entry) : null;
      // A shared task is saved with the list, as 一键长草 saves it; the other entries with config.niuza.
      const onChange = shared ? () => queue.changed() : () => config.patch({niuza: {options: {[entry.value]: clone(optionsOf(entry))}}});
      detail = {entry, options, shared, allFields, general: fieldsOfTab(allFields, "general"), advanced: fieldsOfTab(allFields, "advanced"), onChange};
    }
    detailKey += 1;
  }

  async function render(focusSelected = false) {
    renderDetail();
    if (!focusSelected) return;
    await tick();
    (listEl?.querySelector(".entry.selected") as HTMLElement | null)?.focus();
  }

  // One quiet line: which task of the list the settings are shared with, or that they are kept here (DESIGN 7.4).
  function sharedText(entry: any, task: any): string {
    const type = L((taskSchema(entry.task_type) || {}).label, entry.task_type);
    const parts = task ? [t("battle.shared", {name: taskLabel(task)})] : [t("battle.own", {type})];
    const count = countOfType(queue.tasks, entry.task_type);
    if (task && count > 1) parts.push(t("battle.shared_first", {count, type}));
    return parts.join(" ");
  }

  const start = $derived.by(() => {
    runTick;
    detailKey;
    const run = runState.run;
    const idle = run.state === "idle";
    if (tool) return {idle, key: idle ? "toolbox.start" : run.state === "stopping" ? "state.stopping" : "btn.stop", disabled: run.state === "stopping", note: ""};
    const entry = selected;
    const noJob = Boolean(entry && entry.build === "copilot" && entry.usable && !jobRows(optionsOf(entry)).rows.length);
    return {
      idle,
      key: idle ? "btn.link_start" : run.state === "stopping" ? "state.stopping" : "btn.stop",
      disabled: run.state === "stopping" || (idle && (!(entry && entry.usable) || noJob)),
      note: idle && noJob ? t("copilot.start_needs_job") : "",
    };
  });
  let starting = $state(false);

  // A result of 识别 has changed.
  export function toolChanged() {
    toolPanel?.changed();
  }

  export function onShow() {
    if (!entries && !loading) load(false);
    else if (stale) render();
    stale = false;
  }

  async function load(force: boolean) {
    loading = true;
    try {
      const doc = force ? await post("/api/niuza/refresh") : await get("/api/niuza");
      entries = (Array.isArray(doc.entries) ? doc.entries : []).filter((entry: any) => (entry.page || "niuza") === page);
      info = doc;
      if (force && doc.error) toast(doc.error, "warn");
    } catch (error) {
      toast(errorText(error), "error");
      if (!entries) entries = [];
    } finally {
      loading = false;
      render();
    }
  }

  // Why an entry cannot be used, in the page's language: the server words it once, in English (lib/logtext.ts).
  const why = (reason: string | undefined) => (reason && lang() === "zh" ? chinese(reason, () => null) : reason || "");

  function select(value: string) {
    if (value === selectedValue) return;
    config.patch({niuza: {[selectedKey]: value}});
    render(true);
  }

  async function startOrStop() {
    if (!runState.idle) {
      await runState.stop();
      return;
    }
    if (tool) {
      starting = true;
      try {
        if (await config.flush()) runState.fromResponse(await post("/api/run", {kind: "tool", value: tool}));
      } catch (error) {
        toast(errorText(error), "error");
      } finally {
        starting = false;
      }
      return;
    }
    const entry = selectedEntry();
    if (!entry || !entry.usable) return;
    const options = clone(optionsOf(entry));
    starting = true;
    try {
      // A shared task runs from the list as it is stored: its edits are saved first (DESIGN 7.4).
      if (sharedTaskOf(entry) && !(await queue.flush())) return;
      await config.exclusive(async (saved) => {
        if (!saved) return;
        runState.fromResponse(await post("/api/run", {kind: "niuza", value: entry.value, options}));
        // The start has fetched again the 作业 files the server had lost: their rows are no longer "missing".
        if (entry.build === "copilot") summaries.forgetMissing();
      });
    } catch (error) {
      // A 抄作业 run refused for its 作业 (a file that could not be downloaded again, a 作业 of another kind) says so in
      // the page's words.
      const words = entry.build === "copilot" && error instanceof ApiError && error.body && error.body.vars ? copilotError(error.body, Object.fromEntries((entries || []).map((item) => [item.value, item.label]))) : errorText(error);
      toast(words, "error");
    } finally {
      starting = false;
      runTick += 1;
    }
  }

  // An update (MaaCore, the resources) changes which entries the installed resource has: once it has ended, their
  // usable and reason are asked again, at once when this view is shown, else when it is shown next.
  let updating = false;
  $effect(() => {
    const run = runState.run;
    const now = run.kind === "update" && run.state !== "idle";
    if (updating && !now) {
      untrack(() => {
        if (active) load(false);
        else entries = null;
      });
    }
    updating = now;
  });

  onMount(() => {
    const offs = [
      config.on("reload", () => {
        working.clear();
        render();
      }),
      // The list's task an entry shares (DESIGN 7.4): the server's list taken (another page saved) shows at once; a
      // change made in 一键长草 shows when this page is shown again (its own edits change the same params in place).
      queue.on("reload", () => {
        if (sharesSelected()) render();
      }),
      queue.on("change", () => {
        if (!active) stale = true;
      }),
    ];
    render();
    return () => offs.forEach((off) => off());
  });
</script>

<section class={["view", "view-niuza", `view-${page}`, active && "active"]} data-view={page}>
  <section class="col col-entries">
    <div class="panel entry-panel">
      <div class="entry-scroll">
        <div class="entry-list" bind:this={listEl}>
          {#if !entries}
            <p class="empty">{t("msg.loading")}</p>
          {:else}
            {#each groups as group (group.key)}
              <section class="entry-group">
                <h3 class="entry-group-title">{group.label}</h3>
                <ul class="entry-group-list">
                  {#each group.items as entry (entry.value)}
                    {const isSelected = $derived(entry.value === selectedValue)}
                    <li>
                      <button type="button" class={["entry", isSelected && "selected", !entry.usable && "unusable"]} aria-pressed={isSelected} title={group.key === "tools" ? undefined : entry.usable ? entry.value : `${entry.value}\n${why(entry.reason)}`} onclick={() => select(entry.value)}>
                        <span class="entry-label">{L(entry.label, entry.value)}</span>
                        {#if !entry.usable && entry.reason}<span class="entry-reason">{why(entry.reason)}</span>{:else if entry.expire}<span class="entry-reason">{t("niuza.until", {time: formatTime(entry.expire)})}</span>{/if}
                      </button>
                    </li>
                  {/each}
                </ul>
              </section>
            {/each}
            {#if !entries.length}<p class="empty">{t("niuza.no_entries")}</p>{/if}
          {/if}
        </div>
      </div>
      <!-- The activity list feeds 牛杂 only. -->
      {#if page === "niuza"}
        <div class="entry-foot">
          <p class="niuza-info">
            {#if !entries}
              {t("msg.loading")}
            {:else}
              <span>{t(`niuza.source.${info.source || "none"}`)}</span>{#if info.fetched_at}<span title={info.fetched_at}>{` · ${formatTime(info.fetched_at)}`}</span>{/if}{#if info.error}<span class="error-text" title={info.error}>{` · ${info.error}`}</span>{/if}
            {/if}
          </p>
          <IconButton icon="refresh" label="niuza.refresh" disabled={loading} onclick={() => load(true)} />
        </div>
      {/if}
    </div>
  </section>
  <section class="col col-niuza">
    <div class="panel niuza-panel">
      <div class="niuza-scroll">
        <div class="niuza-detail">
          {#if tool}<ToolPanel bind:this={toolPanel} {tool} active={active && page === "niuza"} />{/if}
          {#key detailKey}
            {#if tool}
              <!-- The panel above, which keeps its form while the entries load. -->
            {:else if !detail}
              <p class="empty">{t(entries ? "niuza.pick" : "msg.loading")}</p>
            {:else}
              {const entry = $derived(detail.entry)}
              <div class="panel-head"><h2 class="panel-title">{L(entry.label, entry.value)}</h2><span class="muted type-tag">{entry.build === "task" ? entry.task_type : entry.value}</span></div>
              {#if !entry.usable}<p class="notice notice-warn"><Icon name="warn" size={16} /><span>{why(entry.reason)}</span></p>{/if}
              {const meta = $derived([entry.expire ? t("niuza.until", {time: formatTime(entry.expire)}) : "", entry.minimum_required ? t("niuza.minimum", {version: entry.minimum_required}) : ""].filter(Boolean))}
              {#if meta.length}<p class="muted niuza-meta">{meta.join(" · ")}</p>{/if}
              <!-- An entry without a tip has no box. -->
              {#if L(entry.tip)}<div class="tip">{L(entry.tip)}</div>{/if}
              {#if entry.shared_with_list}<p class="help form-help niuza-shared">{sharedText(entry, detail.shared)}</p>{/if}
              {#if entry.build === "copilot" && detail.options}
                <CopilotJobs
                  {entry}
                  options={detail.options}
                  save={detail.onChange}
                  rerender={(full) => {
                    if (full) renderDetail();
                    runTick += 1;
                  }}
                />
              {/if}
              {#if detail.allFields.length && detail.options}
                {const options = $derived(detail.options)}
                <div class="niuza-options">
                  <h3 class="sub-title">{t("niuza.options")}</h3>
                  {#if detail.general.length}<Form fields={detail.general} allFields={detail.allFields} getParams={() => options} onChange={detail.onChange} idPrefix="nz" />{/if}
                  {#if detail.advanced.length}
                    <h3 class="sub-title">{t("tab.advanced")}</h3>
                    <Form fields={detail.advanced} allFields={detail.allFields} getParams={() => options} onChange={detail.onChange} idPrefix="nz" />
                  {/if}
                </div>
              {/if}
            {/if}
          {/key}
        </div>
      </div>
      <div class="niuza-start">
        <!-- Why Start cannot be pressed: a 抄作业 entry without a 作业 (DESIGN 7.3). -->
        <p class="niuza-start-note muted" hidden={!start.note} aria-live="polite">{start.note}</p>
        <button type="button" class={["btn", "btn-start", !start.idle && "is-stop"]} disabled={start.disabled || starting || runState.justEnded} onclick={startOrStop}><span>{t(start.key)}</span></button>
      </div>
    </div>
  </section>
</section>
