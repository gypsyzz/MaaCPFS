<script lang="ts">
  // A field's help under its control: a short text as it is; a long one as a one-line preview that opens into the
  // full text (line breaks kept).
  import {L, type Label} from "../lib/i18n.svelte";

  const INLINE_MAX = 90;
  let {help}: {help: Label} = $props();
  const text = $derived(L(help));
</script>

{#if text}
  {#if !text.includes("\n") && text.length <= INLINE_MAX}
    <p class="help">{text}</p>
  {:else}
    <details class="help"><summary><span class="help-preview">{text.replace(/\s*\n\s*/g, " ").trim()}</span></summary><div class="help-more">{text}</div></details>
  {/if}
{/if}
