<script lang="ts">
  // 一键长草: task list (left), settings of the selected task (middle). The log and screenshot panels on the right are
  // shared and belong to App.svelte.
  import {onMount, tick, untrack} from "svelte";
  import {errorText, post} from "../../lib/api";
  import {adminNoteKey, onThisMachine, postActionKey, postActions} from "../../lib/device";
  import {moveItem, sortable} from "../../lib/drag";
  import {L, lang, t, weekdayName} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {clone, isObject} from "../../lib/paths";
  import type {ServerChange} from "../../lib/rebase";
  import {fieldsOfTab} from "../../lib/schema";
  import {entrySharing, newTaskParams} from "../../lib/shared";
  import {WEEKDAYS, settingsTabs} from "../../lib/weekdays";
  import {catalog, config, queue, runState, taskSchema, type Task} from "../../state/store.svelte";
  import {taskLabel} from "../../state/tasks";
  import {toast} from "../../state/ui.svelte";
  import {confirmDialog, openDialog, promptDialog} from "../dialogs";
  import Form from "../form/Form.svelte";
  import AdminNote from "../AdminNote.svelte";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import ImportBody from "./farm/ImportBody.svelte";
  import ReadOnlyTask from "./farm/ReadOnlyTask.svelte";
  import TaskPicker from "./farm/TaskPicker.svelte";
  import WeekdayEditor from "./farm/WeekdayEditor.svelte";

  type Tab = "general" | "advanced" | "weekdays";
  const TABS: Tab[] = ["general", "advanced", "weekdays"];

  let {active = false, onOpenSettings}: {active?: boolean; onOpenSettings: () => void} = $props();

  let selectedId: string | null = $state(queue.tasks.length ? queue.tasks[0].id : null);
  let tab = $state<Tab>("general");
  // Counts the times the settings body is built again (another task, another tab, the list reloaded).
  let built = $state(0);
  let stale = false;
  let starting = $state(false);
  let runningOnce = $state(false);
  let form: Form | undefined = $state();
  let list: HTMLUListElement;
  let upButton: HTMLButtonElement | undefined = $state();
  let downButton: HTMLButtonElement | undefined = $state();
  const tabButtons: Record<string, HTMLButtonElement> = $state({});
  const postId = nextId("post");

  function newTaskId(): string {
    const alphabet = "abcdefghijklmnopqrstuvwxyz0123456789";
    const taken = new Set(queue.tasks.map((task) => task.id));
    for (;;) {
      const bytes = crypto.getRandomValues(new Uint8Array(6));
      const id = [...bytes].map((byte) => alphabet[byte % alphabet.length]).join("");
      if (!taken.has(id)) return id;
    }
  }

  // Left column ------------------------------------------------------------------------------------------------------

  const rows = $derived.by(() => {
    void queue.gen;
    lang();
    return queue.tasks.map((task, index) => ({task, id: task.id, index, label: taskLabel(task), enabled: task.enabled, named: Boolean(task.name), type: task.type, unknown: catalog.cli_types.length > 0 && !catalog.cli_types.includes(task.type)}));
  });
  const selectedIndex = $derived((void queue.gen, queue.tasks.findIndex((task) => task.id === selectedId)));
  const selectedTask = $derived((void queue.gen, queue.find(selectedId)));
  // The task's name may change while it stays the same object: read again with every change of the list.
  const headTitle = $derived((void queue.gen, lang(), selectedTask ? taskLabel(selectedTask) : t("farm.no_selection")));

  async function focusRow(id: string, selector: string) {
    await tick();
    (list.querySelector(`.task-row[data-id="${CSS.escape(id)}"] ${selector}`) as HTMLElement | null)?.focus();
  }

  // The settings body is built again for another task (the focus stays on what had it, a tab button that disappears
  // hands it to the active one).
  async function rebuild() {
    const focusedTab = TABS.find((name) => document.activeElement === tabButtons[name]);
    if (!isObject(queue.find(selectedId)?.params)) {
      const task = queue.find(selectedId);
      if (task) task.params = {};
    }
    built += 1;
    await tick();
    if (focusedTab && !visibleTabs.includes(focusedTab)) tabButtons[tab]?.focus();
  }

  function select(id: string, focus = true) {
    if (selectedId === id) return;
    selectedId = id;
    rebuild();
    if (focus) focusRow(id, ".task-name");
  }

  function moveTask(from: number, to: number, focusSelector: string | null) {
    moveItem(queue.tasks, from, to);
    queue.changed();
    const task = queue.tasks[to];
    if (focusSelector) focusRow(task.id, focusSelector);
  }

  function moveSelected(delta: number, focusSelector: string | null = null) {
    const index = queue.tasks.findIndex((task) => task.id === selectedId);
    const to = index + delta;
    if (index < 0 || to < 0 || to >= queue.tasks.length) return;
    moveTask(index, to, focusSelector);
    if (!focusSelector) tick().then(() => (delta < 0 ? upButton : downButton)?.focus());
  }

  function setAll(rule: (task: Task) => boolean) {
    for (const task of queue.tasks) task.enabled = rule(task);
    queue.changed();
  }

  function setEnabled(task: Task, on: boolean) {
    task.enabled = on;
    queue.changed();
  }

  async function addTask() {
    let chosen: string | null = null;
    await openDialog({titleKey: "farm.add_task_title", body: TaskPicker, props: {choose: (type: string) => (chosen = type)}, buttons: [{key: "btn.cancel", value: null}]});
    if (!chosen) return;
    const type: string = chosen;
    // A first 自动肉鸽 task starts with the settings 自动战斗 has kept for it (DESIGN 7.4).
    const params = newTaskParams(type, queue.tasks, catalog.minigames.entries, config.doc.niuza && config.doc.niuza.options, catalog.tasks[type].defaults);
    const task: Task = {id: newTaskId(), type, name: "", enabled: true, weekdays: WEEKDAYS.slice(), params};
    queue.tasks.push(task);
    queue.changed();
    selectedId = task.id;
    rebuild();
    focusRow(task.id, ".task-name");
  }

  async function renameSelected() {
    const task = queue.find(selectedId);
    if (!task) return;
    const schema = taskSchema(task.type);
    const value = await promptDialog({titleKey: "farm.rename_title", labelKey: "farm.rename_prompt", value: task.name, placeholder: schema ? L(schema.label, task.type) : task.type});
    if (value === null) return;
    const live = queue.find(task.id);
    if (!live) return;
    live.name = value.trim();
    queue.changed();
    focusRow(live.id, ".task-name");
  }

  function duplicateSelected() {
    const index = queue.tasks.findIndex((task) => task.id === selectedId);
    if (index < 0) return;
    const copy = {...clone(queue.tasks[index]), id: newTaskId()};
    queue.tasks.splice(index + 1, 0, copy);
    queue.changed();
    selectedId = copy.id;
    rebuild();
    focusRow(copy.id, ".task-name");
  }

  async function deleteSelected() {
    const task = queue.find(selectedId);
    if (!task) return;
    const ok = await confirmDialog({titleKey: "farm.delete_title", message: t("farm.delete_confirm", {name: taskLabel(task)}), okKey: "btn.delete", danger: true});
    if (!ok) return;
    const index = queue.tasks.findIndex((item) => item.id === task.id);
    if (index < 0) return;
    queue.tasks.splice(index, 1);
    queue.changed();
    const next = queue.tasks[Math.min(index, queue.tasks.length - 1)];
    selectedId = next ? next.id : null;
    rebuild();
    if (next) focusRow(next.id, ".task-name");
  }

  async function importTasks() {
    const status = $state({error: ""});
    let text = "";
    let mode: "append" | "replace" = "append";
    // The tasks before the import, taken when it is sent: the server's `queue` event can bring the new list in before the
    // dialog closes.
    let before = new Set<string>();
    const result = await openDialog({
      titleKey: "import.title",
      body: ImportBody,
      props: {
        status,
        onchange: (nextText: string, nextMode: "append" | "replace") => {
          text = nextText;
          mode = nextMode;
        },
      },
      wide: true,
      buttons: [
        {key: "btn.cancel", value: null},
        {
          key: "btn.import",
          primary: true,
          action: async () => {
            status.error = "";
            if (!(await queue.flush())) return false;
            before = new Set(queue.tasks.map((task) => task.id));
            try {
              return await post("/api/queue/import", {text, mode});
            } catch (failure) {
              status.error = errorText(failure);
              return false;
            }
          },
        },
      ],
    });
    if (!result) return;
    queue.replace(result);
    const added = queue.tasks.filter((task) => !before.has(task.id));
    if (added.length) {
      selectedId = added[0].id;
      rebuild();
    }
    const warnings = Array.isArray(result.warnings) ? result.warnings : [];
    if (warnings.length) toast([t("import.done_warnings", {count: added.length}), ...warnings], "warn", 0);
    else toast(t("import.done", {count: added.length}), "info");
  }

  // Middle column ----------------------------------------------------------------------------------------------------

  // 周计划 only for task types with a weekly schedule; a task without it shows 常规设置 instead.
  const visibleTabs = $derived(settingsTabs(selectedTask ? taskSchema(selectedTask.type) : null) as Tab[]);
  const shownTab = $derived<Tab>(visibleTabs.includes(tab) ? tab : "general");

  function setTab(next: Tab) {
    if (tab === next) return;
    tab = next;
    rebuild();
  }

  function tabKeydown(event: KeyboardEvent) {
    const order = visibleTabs;
    const index = order.indexOf(shownTab);
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      const next = order[(index + (event.key === "ArrowRight" ? 1 : order.length - 1)) % order.length];
      setTab(next);
      tabButtons[next]?.focus();
    }
  }

  // What the settings body shows, decided each time it is built (not on every edit, so a field keeps its text).
  const body = $derived.by(() => {
    void built;
    return untrack(() => {
      const task = queue.find(selectedId);
      if (!task) return {kind: "none" as const};
      if (!isObject(task.params)) task.params = {};
      const current = visibleTabs.includes(tab) ? tab : "general";
      if (current === "weekdays") return {kind: "weekdays" as const, task};
      const schema = taskSchema(task.type);
      if (!schema) return {kind: "no_schema" as const, task};
      if (schema.addable === false) return {kind: "readonly" as const, task, schema};
      const allFields = schema.fields || [];
      const fields = fieldsOfTab(allFields, current);
      if (!fields.length) return {kind: "no_fields" as const, task, allFields};
      const general = current === "general";
      return {kind: "form" as const, task, schema, allFields, fields, help: general ? schema.help : null, info: general ? schema.info : null};
    });
  });

  // The quiet line on the task whose settings 自动战斗 shares (DESIGN 7.4); not on 周计划, which belongs to the list.
  const sharedEntry = $derived((void queue.gen, shownTab === "weekdays" ? null : entrySharing(selectedTask, queue.tasks, catalog.minigames.entries)));

  // 完成后: 退出容器 only with something to stop (DESIGN 9.5).
  const postAction = $derived((void config.gen, config.doc.post_action || "none"));
  const postPower = $derived((void config.gen, config.doc.post_power || "none"));
  const skipOnError = $derived((void config.gen, config.doc.post_skip_on_error === true));
  const postValues = $derived((void config.gen, postActions(postAction, config.doc.connection && config.doc.connection.preset, runState.container || runState.devicePower)));

  const noAdmin = $derived(runState.deviceKind === "window" && adminNoteKey(runState.elevation, onThisMachine(location.hostname)) !== null);

  // Runs ---------------------------------------------------------------------------------------------------------------

  const run = $derived(runState.run);
  const idle = $derived(run.state === "idle");

  async function startOrStop() {
    if (!runState.idle) {
      await runState.stop();
      return;
    }
    starting = true;
    try {
      const saved = await Promise.all([queue.flush(), config.flush()]);
      if (!saved.every(Boolean)) return;
      runState.fromResponse(await post("/api/run", {kind: "queue"}));
    } catch (error: any) {
      // Enabled tasks, but none on today's game day (DESIGN section 8): say so in the page's language.
      const weekday = error.field === "weekdays" && error.body ? error.body.weekday : null;
      if (WEEKDAYS.includes(weekday)) toast(t("farm.nothing_today", {day: weekdayName(weekday)}), "warn");
      else toast(errorText(error), "error");
    } finally {
      starting = false;
    }
  }

  async function runOnce() {
    const task = queue.find(selectedId);
    if (!task || !runState.idle) return;
    runningOnce = true;
    try {
      const saved = await Promise.all([queue.flush(), config.flush()]);
      if (!saved.every(Boolean)) return;
      runState.fromResponse(await post("/api/run", {kind: "task", id: task.id}));
    } catch (error: any) {
      if (error.body?.code === "no_open_stage") toast(t("farm.no_open_stage"), "warn");
      else toast(errorText(error), "error");
    } finally {
      runningOnce = false;
    }
  }

  // The list or the settings shown here changed elsewhere ----------------------------------------------------------------

  // 自动战斗 edits the params of the task it shares (DESIGN 7.4) while this page is hidden: the form is built again when
  // this page is shown.
  export function onShow() {
    if (stale) rebuild();
    stale = false;
  }

  onMount(() => {
    const offs = [
      queue.on("reload", () => {
        if (!queue.find(selectedId)) selectedId = queue.tasks.length ? queue.tasks[0].id : null;
        rebuild();
      }),
      queue.on("change", () => {
        if (!active) stale = true;
      }),
      // The server moved a base plan on (DESIGN 9.6), 使用源石 back to 0, or took reached goals off 干员培养: only that
      // field of the open form changes.
      queue.on("server_change", (changes: ServerChange[]) => {
        for (const {id, key} of changes) if (form && id === selectedId) form.refreshField(key);
      }),
    ];
    return () => offs.forEach((off) => off());
  });
</script>

<section class={["view", "view-farm", active && "active", (runState.setupHint || noAdmin) && "with-hint"]} data-view="farm">
  <!-- First visit (DESIGN 11): while no device has ever answered, a hint that leads to 设置 → 连接设置. -->
  <!-- The PC client without administrator rights: no run can start, so it is said where runs are started. -->
  {#if noAdmin}
    <div class="setup-hint admin-hint" role="note"><Icon name="warn" size={18} /><AdminNote /></div>
  {/if}
  <div class="setup-hint" role="note" hidden={!runState.setupHint || noAdmin}>
    <Icon name="info" size={18} />
    <p class="setup-hint-text">{t("farm.hint.text")}</p>
    <div class="setup-hint-actions">
      <button type="button" class="btn btn-primary" onclick={() => onOpenSettings()}>{t("farm.hint.open")}</button>
      <IconButton icon="x" label="farm.hint.dismiss" class="setup-hint-close" onclick={() => runState.dismissSetupHint()} />
    </div>
  </div>

  <section class="col col-tasks">
    <div class="panel task-panel">
      <div class="task-scroll">
        <ul class="task-list" aria-label={t("farm.task_list")} bind:this={list} {@attach sortable({item: ".task-row", handle: ".grip", onMove: (from, to, how) => moveTask(from, to, how.keyboard ? ".grip" : null)})}>
          {#each rows as row (row.id)}
            {const selected = $derived(row.id === selectedId)}
            <li class={["task-row", selected && "selected", !row.enabled && "off"]} data-id={row.id} data-index={String(row.index)}>
              <button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>
              <input type="checkbox" checked={row.enabled} aria-label={row.label} onchange={(event) => setEnabled(row.task, event.currentTarget.checked)} />
              <button
                type="button"
                class="task-name"
                title={row.named ? `${row.label} (${row.type})` : row.label}
                aria-pressed={selected}
                onclick={() => select(row.id)}
                onkeydown={(event) => {
                  if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
                    event.preventDefault();
                    select(row.id, false);
                    moveSelected(event.key === "ArrowUp" ? -1 : 1, ".task-name");
                  }
                }}>{row.label}</button
              >
              {#if row.unknown}<span class="warn-mark" title={t("msg.needs_newer_cli")}><Icon name="warn" size={14} /></span>{/if}
              <!-- Same action as the name button, so keyboard users get one stop per row for it. -->
              <button type="button" class={["icon-btn", "gear", selected && "active"]} tabindex="-1" aria-label={t("farm.task_settings")} title={t("farm.task_settings")} aria-pressed={selected} onclick={() => select(row.id)}><Icon name="gear" size={16} /></button>
            </li>
          {:else}
            <li class="empty">{t("farm.no_tasks")}</li>
          {/each}
        </ul>
      </div>
      <div class="task-tools">
        <IconButton icon="plus" label="btn.add_task" class="tool-add" onclick={addTask} />
        <IconButton icon="up" label="btn.move_up" bind:element={upButton} disabled={selectedIndex <= 0} onclick={() => moveSelected(-1)} />
        <IconButton icon="down" label="btn.move_down" bind:element={downButton} disabled={selectedIndex < 0 || selectedIndex >= rows.length - 1} onclick={() => moveSelected(1)} />
        <IconButton icon="pencil" label="btn.rename" disabled={selectedIndex < 0} onclick={renameSelected} />
        <IconButton icon="copy" label="btn.duplicate" disabled={selectedIndex < 0} onclick={duplicateSelected} />
        <IconButton icon="trash" label="btn.delete" disabled={selectedIndex < 0} onclick={deleteSelected} />
        <span class="spacer"></span>
        <IconButton icon="import" label="btn.import" onclick={importTasks} />
      </div>
      <div class="segmented segmented-buttons">
        <button type="button" class="seg" onclick={() => setAll(() => true)}>{t("btn.select_all")}</button>
        <button type="button" class="seg" onclick={() => setAll(() => false)}>{t("btn.clear")}</button>
        <button type="button" class="seg" onclick={() => setAll((task) => !task.enabled)}>{t("btn.invert")}</button>
      </div>
    </div>
    <div class="post-action">
      <label for={postId}>{t("post_action.label")}</label>
      <select class="input" id={postId} value={postAction} onchange={(event) => config.patch({post_action: event.currentTarget.value})}>
        {#each postValues as value (value)}<option {value}>{t(postActionKey(value, runState.system, runState.deviceKind))}</option>{/each}
      </select>
      <!-- 睡眠 and 关机 of the computer, after the action above. -->
      <select class="input" aria-label={t("post_power.label")} title={t("post_power.help")} value={postPower} onchange={(event) => config.patch({post_power: event.currentTarget.value})}>
        {#each ["none", "sleep", "shutdown"] as value (value)}<option {value}>{t(`post_power.${value}`)}</option>{/each}
      </select>
      <label class="check check-small" title={t("post_action.skip_on_error_help")} hidden={postAction === "none" && postPower === "none"}><input type="checkbox" checked={skipOnError} onchange={(event) => config.patch({post_skip_on_error: event.currentTarget.checked})} /><span>{t("post_action.skip_on_error")}</span></label>
    </div>
    <button type="button" class={["btn", "btn-start", !idle && "is-stop"]} disabled={run.state === "stopping" || starting || runState.justEnded} onclick={startOrStop}><span>{t(idle ? "btn.link_start" : run.state === "stopping" ? "state.stopping" : "btn.stop")}</span></button>
  </section>

  <section class="col col-settings">
    <div class="panel settings-panel">
      <div class="panel-head">
        <h2 class="panel-title">{headTitle}</h2>
        <span class="muted type-tag">{selectedTask ? selectedTask.type : ""}</span>
      </div>
      <div class="segmented" role="tablist" tabindex="-1" onkeydown={tabKeydown}>
        {#each TABS as name}
          <button type="button" class={["seg", name === shownTab && "active"]} id={`farm-tab-${name}`} role="tab" aria-controls="farm-settings-body" aria-selected={name === shownTab} tabindex={name === shownTab ? 0 : -1} hidden={!visibleTabs.includes(name)} bind:this={tabButtons[name]} onclick={() => setTab(name)}>{t(`tab.${name}`)}</button>
        {/each}
      </div>
      <div class="settings-body" id="farm-settings-body" role="tabpanel" aria-labelledby={`farm-tab-${shownTab}`}>
        {#key built}
          {#if body.kind === "none"}
            <p class="empty">{t("farm.no_selection_help")}</p>
          {:else}
            <p class="help form-help farm-shared" hidden={!sharedEntry}>{sharedEntry ? t("farm.shared", {entry: L(sharedEntry.label, sharedEntry.value)}) : ""}</p>
            {#if body.kind === "weekdays"}
              <WeekdayEditor task={body.task} />
            {:else if body.kind === "no_schema"}
              <p class="empty">{t("farm.no_schema", {type: body.task.type})}</p>
            {:else if body.kind === "readonly"}
              <ReadOnlyTask schema={body.schema} task={body.task} />
            {:else if body.kind === "no_fields"}
              <p class="empty">{t(body.allFields.length ? "farm.no_fields_tab" : "farm.no_fields")}</p>
            {:else if body.kind === "form"}
              {const id = $derived(body.task.id)}
              <Form bind:this={form} fields={body.fields} allFields={body.allFields} getParams={() => queue.find(id)?.params || {}} onChange={() => queue.changed()} idPrefix={`task-${id}`} help={body.help} info={body.info} />
            {/if}
          {/if}
        {/key}
      </div>
      <div class="run-once">
        <span class="spacer"></span>
        <button type="button" class="btn" disabled={!idle || !selectedTask || runningOnce} onclick={runOnce}><Icon name="play" size={14} /><span>{t("btn.run_once")}</span></button>
      </div>
    </div>
  </section>
</section>
