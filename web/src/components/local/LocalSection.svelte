<script lang="ts">
  // One section of the local settings, with its heading (`local.<key>.title`), in the look of 设置's sections.
  // `folded`: closed until its heading is opened (设备命令, 高级).
  import type {Snippet} from "svelte";
  import {t} from "../../lib/i18n.svelte";

  let {key, folded = false, children}: {key: string; folded?: boolean; children: Snippet} = $props();
</script>

{#if folded}
  <details class="local-section local-folded" id={`local-${key}`}>
    <summary class="section-title">{t(`local.${key}.title`)}</summary>
    <div class="section-body">{@render children()}</div>
  </details>
{:else}
  <section class="panel settings-section local-section" id={`local-${key}`} aria-labelledby={`local-${key}-title`}>
    <h2 class="section-title" id={`local-${key}-title`}>{t(`local.${key}.title`)}</h2>
    <div class="section-body">{@render children()}</div>
  </section>
{/if}
