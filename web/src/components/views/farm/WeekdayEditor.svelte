<script lang="ts">
  // 周计划 (the GUI's 启用周计划; task types with `weekly_schedule`): the game days on which Link Start! and timers run
  // this task. All seven ticked is the default; 单次运行 ignores the days.
  import {t, weekdayName} from "../../../lib/i18n.svelte";
  import {nextId} from "../../../lib/ids";
  import {WEEKDAYS, setWeekday, taskWeekdays} from "../../../lib/weekdays";
  import {queue, type Task} from "../../../state/store.svelte";

  let {task}: {task: Task} = $props();
  // svelte-ignore state_referenced_locally
  let days = $state(taskWeekdays(task));
  // svelte-ignore state_referenced_locally
  const ids = WEEKDAYS.map((day) => nextId(`task-${task.id}-day${day}`));

  function change(day: number, on: boolean) {
    const live = queue.find(task.id);
    if (!live) return;
    live.weekdays = setWeekday(taskWeekdays(live), day, on);
    days = live.weekdays;
    queue.changed();
  }
</script>

<div class="form">
  <div class="checks" role="group" aria-label={t("tab.weekdays")}>
    {#each WEEKDAYS as day, index}
      <label class="check" for={ids[index]}><input type="checkbox" id={ids[index]} checked={days.includes(day)} onchange={(event) => change(day, event.currentTarget.checked)} /><span>{weekdayName(day)}</span></label>
    {/each}
  </div>
  <p class="help">{t("weekdays.help")}</p>
  <p class="field-note" hidden={days.length > 0} aria-live="polite">{t("weekdays.none")}</p>
</div>
