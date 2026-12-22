<script lang="ts">
  // One section of 设置, with its heading; the side list links to it by its id.
  import type {Snippet} from "svelte";
  import {t} from "../../../lib/i18n.svelte";

  let {key, children}: {key: string; children: Snippet} = $props();
</script>

<section class="panel settings-section" id={`settings-${key}`} aria-labelledby={`settings-${key}-title`}>
  <h2 class="section-title" id={`settings-${key}-title`}>{t(`settings.section.${key}`)}</h2>
  <div class="section-body">{@render children()}</div>
</section>
