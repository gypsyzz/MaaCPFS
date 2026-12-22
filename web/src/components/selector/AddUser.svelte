<script lang="ts">
  // 添加用户 (DESIGN 12.3, 12.5) in the top bar: a button, and the panel it opens under the top bar (名字, 添加, 取消, one
  // line for an error). The panel lies over the boxes. Escape closes it and gives the button the focus; 取消 or a click
  // or tap outside closes it without that (a focus ring would look like a selection); nothing closes it while an add is
  // under way. Only the name is asked; the server chooses everything else, and the new user's device is then set in its
  // own 设置.
  //
  // `inline`: the form alone, always open, where it stands (the selector's welcome before the first user), without the
  // button and 取消.
  import {tick} from "svelte";
  import {errorText, post} from "../../lib/api";
  import {t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {addErrorText, nameUsable} from "../../lib/instances";
  import Icon from "../Icon.svelte";

  const NAME_MAX = 40;
  let {onAdded, inline = false}: {onAdded: () => void; inline?: boolean} = $props();
  // svelte-ignore state_referenced_locally
  let open = $state(inline);
  const panelId = nextId("add-user");
  const errorId = nextId("add-user-error");
  let name = $state("");
  let busy = $state(false);
  let error = $state("");
  let input: HTMLInputElement | undefined = $state();
  let button: HTMLButtonElement | undefined = $state();
  let panel: HTMLFormElement | undefined = $state();

  async function show() {
    open = true;
    busy = false;
    await tick();
    input?.focus();
  }

  // Closed and emptied; the button gets the focus only after Escape.
  function close(focus = false) {
    open = inline;
    name = "";
    error = "";
    busy = false;
    if (focus) button?.focus();
  }

  function toggle() {
    if (busy) return;
    if (open) close();
    else show();
  }

  function keydown(event: KeyboardEvent) {
    if (inline || event.key !== "Escape" || !open || busy) return;
    event.preventDefault();
    close(true);
  }

  function pointerdown(event: PointerEvent) {
    const target = event.target as Node | null;
    if (inline || !open || busy || panel?.contains(target) || button?.contains(target)) return;
    close();
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !nameUsable(name)) return;
    error = "";
    busy = true;
    try {
      await post("/api/instances", {name});
    } catch (failure) {
      busy = false;
      error = addErrorText(failure, t, errorText);
      await tick();
      input?.focus();
      return;
    }
    close();
    onAdded();
  }
</script>

<svelte:document onkeydown={keydown} onpointerdown={pointerdown} />

{#if !inline}<button type="button" class="btn selector-add-open" aria-expanded={open} aria-controls={panelId} bind:this={button} onclick={toggle}><Icon name="plus" size={14} /><span>{t("selector.add")}</span></button>{/if}
<form class={inline ? "selector-add-inline" : "selector-add-panel"} id={panelId} hidden={!open} aria-label={t("selector.add")} bind:this={panel} onsubmit={submit}>
  <div class="selector-add-row">
    <input
      type="text"
      class="input selector-add-name"
      placeholder={t("selector.add.name")}
      aria-label={t("selector.add.name")}
      maxlength={NAME_MAX}
      autocomplete="off"
      aria-invalid={error ? "true" : undefined}
      aria-describedby={errorId}
      disabled={busy}
      bind:this={input}
      bind:value={name}
      oninput={() => (error = "")}
    />
    <button type="submit" class="btn btn-primary" disabled={busy || !nameUsable(name)}>{t(busy ? "selector.add.busy" : "selector.add.submit")}</button>
    {#if !inline}<button type="button" class="btn" disabled={busy} onclick={() => close()}>{t("selector.add.cancel")}</button>{/if}
  </div>
  <p class="selector-add-error" id={errorId} role="alert" hidden={!error}>{error}</p>
</form>
