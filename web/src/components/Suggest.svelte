<script lang="ts">
  // A text input with a suggestion list under it (the ARIA combobox pattern), for the Fight stage field (DESIGN 6.4) and
  // the operator search (6.5), in place of a <datalist>, whose rows cannot end with a muted text that is neither matched
  // nor inserted. A click on the input or its arrow, or ArrowDown, shows every row; typing shows the rows whose value,
  // description or other names contain the text. Picking a row puts its value into the input and calls `oninput`, as
  // typing it would. The list opens above the input when there is more room there, and never reaches past the scrolling
  // box it sits in.
  import {nextId} from "../lib/ids";
  import {t} from "../lib/i18n.svelte";
  import {matchRows, type SuggestRow} from "../lib/suggest";
  import Icon from "./Icon.svelte";

  let {
    value = $bindable(""),
    rows,
    id = undefined,
    wrapClass = "suggest-wrap",
    inputClass = "input",
    labelKey = "stages.show_list",
    placeholder = undefined,
    ariaLabel = undefined,
    disabled = false,
    input = $bindable(),
    oninput = undefined,
    onkeydown = undefined,
    onfocus = undefined,
    onPick = undefined,
  }: {
    value?: string;
    rows: SuggestRow[];
    id?: string;
    wrapClass?: string;
    inputClass?: string;
    labelKey?: string;
    placeholder?: string;
    ariaLabel?: string;
    disabled?: boolean;
    input?: HTMLInputElement;
    oninput?: (value: string) => void;
    onkeydown?: (event: KeyboardEvent) => void;
    onfocus?: () => void;
    onPick?: (row: SuggestRow) => void;
  } = $props();

  const listId = nextId("sl");
  let list: HTMLUListElement;
  let open = $state(false);
  let query = $state("");
  let activeValue: string | null = $state(null);
  let up = $state(false);

  const shown = $derived(matchRows(rows, query));
  const visible = $derived(open && shown.length > 0);
  const active = $derived(shown.findIndex((row) => row.value === activeValue));

  function show(text: string) {
    query = text;
    activeValue = null;
    open = true;
  }

  // Below the input, or above it when there is more room there, and never past the scrolling box it sits in.
  function place() {
    if (!input || !list) return;
    const box = input.getBoundingClientRect();
    let top = 0;
    let bottom = window.innerHeight;
    for (let element = list.parentElement; element; element = element.parentElement) {
      if (!/(auto|scroll|hidden)/.test(getComputedStyle(element).overflowY)) continue;
      const rect = element.getBoundingClientRect();
      top = Math.max(top, rect.top);
      bottom = Math.min(bottom, rect.bottom);
    }
    const below = bottom - box.bottom - 6;
    const above = box.top - top - 6;
    up = below < 180 && above > below;
    list.style.maxHeight = `${Math.max(96, Math.min(320, up ? above : below))}px`;
  }

  $effect(() => {
    if (visible) place();
  });

  $effect(() => {
    if (visible && active >= 0) list?.children[active]?.scrollIntoView({block: "nearest"});
  });

  function pick(row: SuggestRow) {
    open = false;
    value = row.value;
    oninput?.(row.value);
    onPick?.(row);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      if (!visible) show("");
      const count = matchRows(rows, query).length;
      if (count) {
        const index = active < 0 ? (step > 0 ? 0 : count - 1) : (active + step + count) % count;
        activeValue = matchRows(rows, query)[index].value;
      }
    } else if (event.key === "Enter" && visible && shown[active]) {
      event.preventDefault();
      pick(shown[active]);
    } else if (event.key === "Escape" && visible) {
      event.preventDefault();
      open = false;
    }
    onkeydown?.(event);
  }
</script>

<div class={wrapClass}>
  <input
    bind:this={input}
    bind:value
    type="text"
    {id}
    class={inputClass}
    {placeholder}
    aria-label={ariaLabel}
    {disabled}
    autocomplete="off"
    spellcheck="false"
    role="combobox"
    aria-autocomplete="list"
    aria-expanded={visible}
    aria-controls={listId}
    aria-activedescendant={visible && active >= 0 ? `${listId}-${active}` : undefined}
    onclick={() => !visible && show("")}
    oninput={() => {
      show(value);
      oninput?.(value);
    }}
    onfocus={() => onfocus?.()}
    onblur={() => (open = false)}
    onkeydown={keydown}
  />
  <button type="button" class="suggest-button" tabindex="-1" aria-label={t(labelKey)} title={t(labelKey)} onmousedown={(event) => event.preventDefault()} onclick={() => {
      if (visible) return (open = false);
      input?.focus();
      show("");
    }}><Icon name="down" size={14} /></button>
  <ul bind:this={list} id={listId} class={["suggest", up && "suggest-up"]} role="listbox" hidden={!visible} onmousedown={(event) => event.preventDefault()}>
    {#if visible}
      {#each shown as row, index}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li id={`${listId}-${index}`} role="option" aria-selected={index === active} class={[index === active && "active"]} onclick={() => pick(row)}>
          <span class="suggest-value">{row.value}</span>{#if row.text}<span class="suggest-text">{row.text}</span>{/if}{#if row.end}<span class="suggest-end" title={row.endTitle || ""}>{row.end}</span>{/if}
        </li>
      {/each}
    {/if}
  </ul>
</div>
