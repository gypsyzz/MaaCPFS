<script lang="ts">
  // `drops` (指定材料, DESIGN 6.7): a material select (不选择 first, then the GUI's list in its order) and the quantity,
  // shown once a material is chosen. A stored value it cannot show stays selected as the current value, named in plain
  // text, and is sent as it is until another choice replaces it. The rules are in lib/drops.ts.
  import {onMount} from "svelte";
  import {DROP_MAX, DROP_MIN, dropsValue, keptText, readDrops, validCount} from "../../lib/drops";
  import {L, t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {optionEvents, optionsDoc} from "../../state/store.svelte";
  import Help from "../Help.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import type {Field, FormApi} from "./types";

  const KEPT = "\u0000kept";
  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  let items: any[] | null = $state.raw(null);
  let loaded = $state(false);
  // svelte-ignore state_referenced_locally
  let stored: any = $state.raw(form.value(field));
  let countInput: HTMLInputElement;
  let countInvalid: boolean | null = $state(null);
  let countError = $state(false);
  const countId = nextId("drop-count");

  const current = $derived(readDrops(stored, items));
  const selected = $derived(current.state === "one" ? (current as any).id : current.state === "kept" ? KEPT : "");
  const note = $derived(current.state === "kept" ? t("drops.kept") : loaded && !items ? t("drops.unavailable") : "");

  // What the control shows again after a choice or a load: the stored count, no error.
  function reset() {
    stored = form.value(field);
    const state = readDrops(stored, items);
    if (state.state === "one" && countInput) countInput.value = String((state as any).count);
    countError = false;
  }

  function choose(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    if (value === KEPT) return;
    const quantity = Number(countInput.value);
    form.write(field, dropsValue(value, validCount(quantity) ? quantity : DROP_MIN));
    reset();
  }

  function commit(final: boolean) {
    const quantity = Number(countInput.value.trim() === "" ? NaN : countInput.value);
    const ok = validCount(quantity);
    countInvalid = !ok;
    if (ok) {
      countError = false;
      if (selected && selected !== KEPT) {
        form.write(field, dropsValue(selected, quantity));
        stored = form.value(field);
      }
    } else if (final) {
      countError = true;
    }
  }

  function load() {
    optionsDoc(field.options_from!).then((doc) => {
      loaded = true;
      items = doc.available === true && Array.isArray(doc.options) ? doc.options : null;
      reset();
    });
  }

  onMount(() => {
    reset();
    load();
    return optionEvents.on("stale", (source) => {
      if (source === field.options_from) load();
    });
  });
</script>

<FieldLabel {id} {field} {label} />
<div class="field-control drops-control">
  <select {id} class="input" value={selected} onchange={choose}>
    <option value="">{t("drops.none")}</option>
    {#if current.state === "kept"}<option value={KEPT}>{t("form.current_value", {value: keptText(stored, items)})}</option>{/if}
    {#each items || [] as item}<option value={item.value} title={item.value}>{L(item.label, item.value)}</option>{/each}
  </select>
  <div class="drops-count" hidden={current.state !== "one"}>
    <label for={countId}>{t("drops.quantity")}</label>
    <input type="number" id={countId} class="input input-number" min={String(DROP_MIN)} max={String(DROP_MAX)} step="1" inputmode="numeric" bind:this={countInput} aria-invalid={countInvalid === null ? undefined : String(countInvalid) as "true" | "false"} oninput={() => commit(false)} onchange={() => commit(true)} />
  </div>
</div>
<p class="field-error" hidden={!countError} aria-live="polite">{countError ? t("drops.err_count", {max: DROP_MAX}) : ""}</p>
<p class="field-note" hidden={!note}>{note}</p>
<Help help={field.help} />
