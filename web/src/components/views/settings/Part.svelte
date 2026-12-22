<script lang="ts">
  // One part of 软件更新, with a heading of its own.
  import type {Snippet} from "svelte";
  import {t} from "../../../lib/i18n.svelte";

  let {key, children}: {key: string; children: Snippet} = $props();
</script>

<div class="update-part" role="group" aria-labelledby={`update-part-${key}`}>
  <h3 class="part-title" id={`update-part-${key}`}>{t(`update.part.${key}`)}</h3>
  {@render children()}
</div>
