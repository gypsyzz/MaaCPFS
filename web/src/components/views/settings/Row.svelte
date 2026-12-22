<script lang="ts">
  // A setting with its label, its control (given the id to use), the server's error for its config path and its help;
  // `after`, a line of its own under them.
  import type {Snippet} from "svelte";
  import {t} from "../../../lib/i18n.svelte";
  import {nextId} from "../../../lib/ids";

  let {path, labelKey, helpKey = undefined, error = "", children, after = undefined}: {path: string; labelKey: string; helpKey?: string; error?: string; children: Snippet<[string]>; after?: Snippet} = $props();
  const id = nextId("set");
</script>

<div class="field setting" data-config-path={path}>
  <label class="field-label" for={id}>{t(labelKey)}</label>
  <div class="field-control">{@render children(id)}</div>
  <p class="field-error" hidden={!error}>{error}</p>
  {#if helpKey}<p class="help">{t(helpKey)}</p>{/if}
  {@render after?.()}
</div>
