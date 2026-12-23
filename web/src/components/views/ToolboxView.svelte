<script lang="ts">
  // 小工具: 公招识别, 干员识别 and 仓库识别, each a run of its own that begins where the game has been opened, with its last
  // result and, for the latter two, the export of MAA's GUI. A 干员识别 or 仓库识别 of 一键长草 fills the same result.
  import {onMount, untrack} from "svelte";
  import {errorText, get, post} from "../../lib/api";
  import {formatTime, lang, t} from "../../lib/i18n.svelte";
  import {byRarity, exported, EXPORTS, itemName, operName, RECRUIT_FIELDS, recruitRows, TOOLS, type Tool} from "../../lib/toolbox";
  import {config, runState} from "../../state/store.svelte";
  import {toast} from "../../state/ui.svelte";
  import Form from "../form/Form.svelte";
  import Icon from "../Icon.svelte";

  let {active = false}: {active?: boolean} = $props();
  let tool: Tool = $state("recruit");
  let results: any = $state.raw(null);
  let loadError = $state("");
  let starting = $state(false);
  let built = $state(0);
  let format: Record<string, string> = $state({operbox: EXPORTS.operbox[0].value, depot: EXPORTS.depot[0].value});

  const run = $derived(runState.run);
  const idle = $derived(run.state === "idle");
  const settings = $derived((void config.gen, config.doc.recruit_calc || {}));
  const recruit = $derived(results?.recruit || null);
  const combinations = $derived((lang(), recruitRows(recruit, results?.operbox, settings.show_potential !== false)));
  const doc = $derived(tool === "recruit" ? null : results?.[tool] || null);

  async function load() {
    try {
      results = await get("/api/toolbox");
      loadError = "";
    } catch (error) {
      loadError = errorText(error);
    }
  }

  // The server's word that a result has changed; shown at once, or when the page is shown again.
  let stale = false;
  export function changed() {
    if (active) load();
    else stale = true;
  }

  export function onShow() {
    if (stale || !results) load();
    stale = false;
  }

  async function startOrStop() {
    if (!runState.idle) {
      await runState.stop();
      return;
    }
    starting = true;
    try {
      if (!(await config.flush())) return;
      runState.fromResponse(await post("/api/run", {kind: "tool", value: tool}));
    } catch (error) {
      toast(errorText(error), "error");
    } finally {
      starting = false;
    }
  }

  const output = () => exported(tool as "operbox" | "depot", format[tool], doc);

  // Over plain http from another device the browser has no clipboard interface; the old way works there.
  async function copy() {
    const {text} = output();
    try {
      if (navigator.clipboard && window.isSecureContext) await navigator.clipboard.writeText(text);
      else {
        const area = document.createElement("textarea");
        area.value = text;
        area.className = "copy-area";
        document.body.append(area);
        area.select();
        const done = document.execCommand("copy");
        area.remove();
        if (!done) throw new Error();
      }
      toast(t("toolbox.copied"), "info");
    } catch {
      toast(t("toolbox.copy_failed"), "error");
    }
  }

  function download() {
    const {text, name} = output();
    // With a byte order mark, so that a spreadsheet reads the names as what they are.
    const url = URL.createObjectURL(new Blob([name.endsWith(".csv") ? `\ufeff${text}` : text], {type: "text/plain;charset=utf-8"}));
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  }

  const working = () => ({...(untrack(() => config.doc.recruit_calc) || {})});
  let params = working();
  onMount(() =>
    config.on("reload", () => {
      params = working();
      built += 1;
    }),
  );
</script>

<section class={["view", "view-niuza", "view-toolbox", active && "active"]} data-view="toolbox">
  <section class="col col-entries">
    <div class="panel entry-panel">
      <div class="entry-scroll">
        <ul class="entry-list entry-group-list">
          {#each TOOLS as name}
            <li><button type="button" class={["entry", name === tool && "selected"]} aria-pressed={name === tool} onclick={() => (tool = name)}><span class="entry-label">{t(`toolbox.${name}`)}</span></button></li>
          {/each}
        </ul>
      </div>
    </div>
  </section>
  <section class="col col-niuza">
    <div class="panel niuza-panel">
      <div class="niuza-scroll">
        <div class="niuza-detail">
          <div class="panel-head"><h2 class="panel-title">{t(`toolbox.${tool}`)}</h2></div>
          <div class="tip">{t(`toolbox.${tool}_tip`)}</div>
          {#if loadError}<p class="error-text">{loadError}</p>{/if}
          {#if tool === "recruit"}
            <div class="niuza-options">
              {#key built}<Form fields={RECRUIT_FIELDS} getParams={() => params} onChange={() => config.patch({recruit_calc: {...params}})} idPrefix="tool" />{/key}
            </div>
            {#if recruit}
              <div class="tool-result">
                <h3 class="sub-title">{t("toolbox.result")} <span class="muted">{formatTime(recruit.at)}</span></h3>
                <p>{(recruit.tags || []).join("　")}</p>
                {#each combinations as combination}
                  <div class="combination">
                    <p class="combination-tags"><strong>{combination.level}★</strong> {combination.tags.join(" + ")}</p>
                    <p class="opers">{#each combination.opers as oper}<span class="oper" data-level={oper.level}>{oper.name}{#if oper.potential === "new"}<b>{t("toolbox.new")}</b>{:else if oper.potential === "max"}<b>{t("toolbox.max")}</b>{:else if oper.potential !== null}<b>{oper.potential}</b>{/if}</span>{" "}{/each}</p>
                  </div>
                {:else}
                  <p class="muted">{t("toolbox.no_combination")}</p>
                {/each}
              </div>
            {/if}
          {:else if doc}
            <div class="tool-export">
              <span class="muted">{t("toolbox.scanned_at", {time: formatTime(doc.scanned_at)})}</span>
              <span class="tool-export-to"><label for="tool-format">{t("toolbox.export_to")}</label>
              <select class="input" id="tool-format" bind:value={format[tool]}>{#each EXPORTS[tool as "operbox" | "depot"] as item (item.value)}<option value={item.value}>{t(item.key)}</option>{/each}</select>
              <button type="button" class="btn" onclick={copy}>{t("toolbox.copy")}</button>
              <button type="button" class="btn" onclick={download}>{t("toolbox.download")}</button></span>
            </div>
            <div class="tool-result">
              {#if tool === "operbox"}
                {#each [["own", doc.own], ["missing", doc.missing]] as [which, opers]}
                  <h3 class="sub-title">{t(`toolbox.${which}`, {count: opers.length})}</h3>
                  {#each (lang(), byRarity(opers)) as group (group.rarity)}
                    <div class="rarity"><span class="rarity-level">{group.rarity}★</span>
                      <p class="opers">{#each group.opers as oper (oper.id)}<span class="oper" data-level={oper.rarity} title={which === "own" ? t("toolbox.oper_title", {elite: oper.elite, level: oper.level, potential: oper.potential}) : undefined}>{operName(oper)}{#if which === "own"}<b>{t("toolbox.elite", {elite: oper.elite, level: oper.level})}</b>{/if}</span>{" "}{/each}</p>
                    </div>
                  {/each}
                {/each}
              {:else}
                <ul class="depot-items">{#each doc.items as item (item.id)}<li data-level={item.rarity} title={item.id}><span>{(lang(), itemName(item))}</span><b>{item.count.toLocaleString()}</b></li>{/each}</ul>
              {/if}
            </div>
          {:else if results}
            <p class="muted">{t("toolbox.none_yet")}</p>
          {/if}
        </div>
      </div>
      <div class="niuza-start">
        <button type="button" class={["btn", "btn-start", !idle && "is-stop"]} disabled={run.state === "stopping" || starting || runState.justEnded} onclick={startOrStop}><Icon name={idle ? "play" : "stop"} size={14} /><span>{t(idle ? "toolbox.start" : run.state === "stopping" ? "state.stopping" : "btn.stop")}</span></button>
      </div>
    </div>
  </section>
</section>
