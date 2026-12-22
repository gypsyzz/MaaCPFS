<script lang="ts">
  // 添加用户 (DESIGN 12.3, 12.5): under the grid, as wide as it and not one of its boxes, a slim strip. At rest one
  // button; clicked, a form in its place (名字, 添加, 取消) and one line under it for an error. Only the name is asked;
  // the server chooses everything else, and the new user's device is then set in its own 设置.
  import {tick} from "svelte";
  import {errorText, post} from "../../lib/api";
  import {t} from "../../lib/i18n.svelte";
  import {addErrorText, nameUsable} from "../../lib/instances";
  import Icon from "../Icon.svelte";

  const NAME_MAX = 40;
  let {onAdded}: {onAdded: () => void} = $props();
  let open = $state(false);
  let name = $state("");
  let busy = $state(false);
  let error = $state("");
  let input: HTMLInputElement | undefined = $state();
  let button: HTMLButtonElement | undefined = $state();

  async function start() {
    open = true;
    busy = false;
    await tick();
    input?.focus();
  }

  // Back to the button. It gets the focus only after Escape: after a click or a finished add, a focus ring on it would
  // look like a selection.
  async function rest(focus = false) {
    open = false;
    name = "";
    error = "";
    busy = false;
    if (!focus) return;
    await tick();
    button?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || busy) return;
    event.preventDefault();
    rest(true);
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
    rest();
    onAdded();
  }
</script>

<div class="selector-add">
  <button type="button" class="selector-add-open" hidden={open} bind:this={button} onclick={start}><Icon name="plus" size={18} /><span>{t("selector.add")}</span></button>
  <!-- Escape anywhere in the form returns to the button. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form class="selector-add-form" hidden={!open} onkeydown={keydown} onsubmit={submit}>
    <input
      type="text"
      class="input selector-add-name"
      placeholder={t("selector.add.name")}
      aria-label={t("selector.add.name")}
      maxlength={NAME_MAX}
      autocomplete="off"
      aria-invalid={error ? "true" : undefined}
      aria-describedby="add-user-error"
      disabled={busy}
      bind:this={input}
      bind:value={name}
      oninput={() => (error = "")}
    />
    <button type="submit" class="btn btn-primary" disabled={busy || !nameUsable(name)}>{t(busy ? "selector.add.busy" : "selector.add.submit")}</button>
    <button type="button" class="btn" disabled={busy} onclick={() => rest()}>{t("selector.add.cancel")}</button>
  </form>
  <p class="selector-add-error" id="add-user-error" role="alert" hidden={!error}>{error}</p>
</div>
