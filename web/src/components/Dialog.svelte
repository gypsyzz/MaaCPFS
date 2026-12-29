<script lang="ts">
  // One modal dialog (native <dialog>, shown with showModal, so Escape and the focus trap are the browser's). The
  // focus starts on the button marked `focus`, else on an element of the body with `autofocus`, else the browser's
  // first focusable element.
  import {onMount} from "svelte";
  import {t} from "../lib/i18n.svelte";
  import {dialogClosed, isOpeningKeystroke, type DialogButton, type DialogSpec} from "../state/ui.svelte";

  let {spec}: {spec: DialogSpec} = $props();
  let element: HTMLDialogElement;
  let buttons: HTMLButtonElement[] = $state([]);
  let busy: boolean[] = $state([]);
  let result: unknown = null;
  let opened = 0;

  function close(value: unknown) {
    result = value;
    element.close();
  }

  async function press(button: DialogButton, index: number) {
    if (!button.action) return close(button.value);
    busy[index] = true;
    let outcome: unknown;
    try {
      outcome = await button.action();
    } finally {
      busy[index] = false;
    }
    if (outcome === false) return;
    close(outcome === undefined ? button.value : outcome);
  }

  onMount(() => {
    opened = performance.now();
    element.showModal();
    const index = spec.buttons.findIndex((button) => button.focus);
    if (index >= 0) buttons[index]?.focus();
  });
</script>

<dialog bind:this={element} class={["dialog", spec.wide && "dialog-wide"]} onclose={() => dialogClosed(spec.id, result)}>
  <h2 class="dialog-title">{spec.titleKey ? t(spec.titleKey) : spec.title || ""}</h2>
  <div class="dialog-body">
    {#if spec.body}
      <spec.body {...spec.props || {}} {close} />
    {:else if spec.message !== undefined}
      <p class="dialog-message">{spec.message}</p>
    {/if}
  </div>
  <div class="dialog-buttons">
    {#each spec.buttons as button, index}
      <button bind:this={buttons[index]} type="button" class={["btn", button.primary && "btn-primary", button.danger && "btn-danger"]} disabled={busy[index]} onclick={(event) => isOpeningKeystroke(event.detail, performance.now() - opened) || press(button, index)}>{t(button.key)}</button>
    {/each}
  </div>
</dialog>
