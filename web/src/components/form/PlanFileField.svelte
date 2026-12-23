<script lang="ts">
  // 自定义基建配置文件 (`string` with `options_from: infrast_plans`): MaaCore's own schedules, the files this user has given
  // MaaCPFS and a path stored before; 选择文件 sends a file from this device. The plans of the chosen one are named under it,
  // with the number 基建计划 counts them by.
  import {onMount} from "svelte";
  import {errorText, post, type ApiError} from "../../lib/api";
  import {L, lang, t} from "../../lib/i18n.svelte";
  import {optionEvents, optionsDoc, refreshOptions} from "../../state/store.svelte";
  import {toast} from "../../state/ui.svelte";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let value = $state(String(form.value(field) || ""));
  let files: any[] = $state.raw([]);
  let picker: HTMLInputElement;
  let sending = $state(false);

  const chosen = $derived(files.find((file) => file.value === value) || null);
  const builtin = $derived(files.filter((file) => file.builtin));
  const own = $derived(files.filter((file) => !file.builtin));
  const plans = $derived((lang(), chosen ? chosen.plans.map((name: string, index: number) => `${index}. ${name || t("infrast.unnamed_plan")}`).join("　") : ""));

  function write(next: string) {
    value = next;
    form.write(field, next);
  }

  async function send() {
    const file = picker.files?.[0];
    picker.value = "";
    if (!file) return;
    sending = true;
    try {
      const saved = await post("/api/infrast/files", {name: file.name, text: await file.text()});
      refreshOptions("infrast_plans");
      write(saved.value);
    } catch (error) {
      const code = (error as ApiError).body?.code;
      toast(code === "not_a_plan" ? t("infrast.not_a_plan") : errorText(error), "error");
    } finally {
      sending = false;
    }
  }

  const refresh = () => optionsDoc("infrast_plans").then((doc) => (files = Array.isArray(doc.options) ? doc.options : []));
  onMount(() => {
    refresh();
    return optionEvents.on("stale", (source) => source === "infrast_plans" && refresh());
  });
</script>

<FieldLabel {id} {field} {label} />
<div class="field-control plan-file">
  <select {id} class="input" {value} onchange={(event) => write(event.currentTarget.value)}>
    <option value="">{t("infrast.no_file")}</option>
    {#if builtin.length}<optgroup label={t("infrast.builtin")}>{#each builtin as file (file.value)}<option value={file.value}>{L(file.label, file.value)}</option>{/each}</optgroup>{/if}
    {#if own.length}<optgroup label={t("infrast.own")}>{#each own as file (file.value)}<option value={file.value}>{file.value}</option>{/each}</optgroup>{/if}
    {#if value && !chosen}<option {value}>{value.replace(/^builtin:/, "")}</option>{/if}
  </select>
  <input type="file" accept=".json,application/json" hidden bind:this={picker} onchange={send} />
  <button type="button" class="btn" disabled={sending} onclick={() => picker.click()}>{t("infrast.choose_file")}</button>
</div>
<p class="field-error" hidden={!chosen?.error}>{chosen?.error ? t("infrast.bad_file", {reason: chosen.error}) : ""}</p>
<p class="help" hidden={!plans}>{plans}</p>
<Help help={field.help} />
