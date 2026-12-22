<script lang="ts">
  // 设置 → 容器 (DESIGN 9.2): the device's Docker container, chosen from the Android containers docker finds, started
  // before a run and stopped when it has ended. The list (GET /api/containers) is asked for when the section is drawn
  // (again with the other controls, on a `reload`) and again when the select gets the focus. Choosing saves at once; a
  // refusal shows at the field, and the config taken again puts the select back on the stored choice.
  import {onMount} from "svelte";
  import {get} from "../../../lib/api";
  import {containerChoices} from "../../../lib/device";
  import {t} from "../../../lib/i18n.svelte";
  import {getPath} from "../../../lib/paths";
  import {config, runState} from "../../../state/store.svelte";
  import Check from "./Check.svelte";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";

  let {
    value,
    errors,
    set,
  }: {
    value: (path: string) => any;
    errors: Record<string, string>;
    set: (path: string, next: unknown) => void;
  } = $props();

  let answer: any = $state.raw(null);
  let failed = $state(false);
  let loading = false;

  // The stored choice as it is now (a change of the select sets it at once); null is the server's default.
  const stored = $derived((void config.gen, getPath(config.doc, "container.name")));
  const choices = $derived(containerChoices(answer, stored, t));
  const problem = $derived(choices.problem || (failed ? "settings.container.problem.failed" : null));
  // The rows below need a container: the one chosen, or while that is not known yet, whether the server has one.
  const chosen = $derived(choices.known ? choices.selected !== "" : Boolean(runState.container));

  async function load() {
    if (loading) return;
    loading = true;
    try {
      answer = await get("/api/containers");
      failed = false;
    } catch {
      failed = !answer;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    load();
  });
</script>

<Section key="container">
  <Row path="container.name" labelKey="settings.container.name" error={errors["container.name"]}>
    {#snippet children(id)}
      <select class="input" {id} value={choices.selected} disabled={!answer} onchange={(event) => set("container.name", event.currentTarget.value)} onfocus={load}>
        {#each choices.options as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
      </select>
    {/snippet}
    {#snippet after()}<p class="field-note" hidden={!problem}>{problem ? t(problem) : ""}</p>{/snippet}
  </Row>
  <Check path="container.start" labelKey="settings.container.start" helpKey="settings.container.start_help" checked={value("container.start") === true} disabled={!chosen} error={errors["container.start"]} onchange={(checked) => set("container.start", checked)} />
  <Check path="container.stop" labelKey="settings.container.stop" helpKey="settings.container.stop_help" checked={value("container.stop") === true} disabled={!chosen} error={errors["container.stop"]} onchange={(checked) => set("container.stop", checked)} />
</Section>
