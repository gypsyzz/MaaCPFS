<script lang="ts">
  // `duration` (DESIGN 6.1): hours and minutes in two boxes that roll as the GUI's do. The arrows beside a box, and the
  // arrow keys in it, go one hour or one `step` of minutes up or down and roll over at the ends; a typed time outside
  // the limits is clipped to them. What is stored is always a time the field allows, so there is no error to show.
  import {onMount} from "svelte";
  import {t} from "../../lib/i18n.svelte";
  import {clipDuration, durationParts, readDuration, rollDuration} from "../../lib/schema";
  import Help from "../Help.svelte";
  import IconButton from "../IconButton.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  let hours: HTMLInputElement;
  let minutes: HTMLInputElement;
  const minuteStep = $derived(typeof field.step === "number" && field.step > 0 ? field.step : 1);

  function stored(): number | null {
    const value = form.value(field);
    return Number.isSafeInteger(value) && value >= 0 ? value : null;
  }

  function show() {
    [hours.value, minutes.value] = durationParts(stored());
  }

  function set(value: number | null) {
    if (value !== null && value !== stored()) form.write(field, value);
  }

  function step(delta: number) {
    set(rollDuration(field, (stored() ?? clipDuration(field, typeof field.default === "number" ? field.default : 0)) + delta));
    show();
  }

  // Typing stores every time the boxes spell, without touching their text; leaving a box shows the time as stored.
  function typed() {
    set(readDuration(field, hours.value, minutes.value));
  }

  function keydown(event: KeyboardEvent, delta: number) {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    step(event.key === "ArrowUp" ? delta : -delta);
  }

  onMount(() => {
    show();
    return form.sync(field.key, () => {
      // A time being typed that is not one yet stays.
      if ((document.activeElement === hours || document.activeElement === minutes) && readDuration(field, hours.value, minutes.value) === null) return;
      show();
    });
  });
</script>

<label class="field-label" for={id} id={`${id}-label`} title={field.key}>{label}</label>
<div class="field-control duration" role="group" aria-labelledby={`${id}-label`}>
  <span class="duration-part">
    <input bind:this={hours} type="text" {id} class="input input-spin" inputmode="numeric" autocomplete="off" spellcheck="false" maxlength="9" aria-label={t("form.hours")} oninput={typed} onchange={show} onkeydown={(event) => keydown(event, 60)} />
    <span class="spin-arrows">
      <IconButton icon="up" size={12} label="form.hours_up" onclick={() => step(60)} />
      <IconButton icon="down" size={12} label="form.hours_down" onclick={() => step(-60)} />
    </span>
  </span>
  <span class="duration-colon" aria-hidden="true">:</span>
  <span class="duration-part">
    <input bind:this={minutes} type="text" id={`${id}-minutes`} class="input input-spin" inputmode="numeric" autocomplete="off" spellcheck="false" maxlength="9" aria-label={t("form.minutes")} oninput={typed} onchange={show} onkeydown={(event) => keydown(event, minuteStep)} />
    <span class="spin-arrows">
      <IconButton icon="up" size={12} label="form.minutes_up" onclick={() => step(minuteStep)} />
      <IconButton icon="down" size={12} label="form.minutes_down" onclick={() => step(-minuteStep)} />
    </span>
  </span>
</div>
<Help help={field.help} />
