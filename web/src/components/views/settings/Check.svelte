<script lang="ts">
  // A tick box setting: its label beside it, the server's error for its config path and its help.
  import {t} from "../../../lib/i18n.svelte";
  import {nextId} from "../../../lib/ids";

  let {path, labelKey, helpKey = undefined, checked, error = "", onchange}: {path: string; labelKey: string; helpKey?: string; checked: boolean; error?: string; onchange: (checked: boolean) => void} = $props();
  const id = nextId("set");
</script>

<div class="field field-bool setting" data-config-path={path}>
  <label class="check" for={id}><input type="checkbox" {id} {checked} onchange={(event) => onchange(event.currentTarget.checked)} /><span>{t(labelKey)}</span></label>
  <p class="field-error" hidden={!error}>{error}</p>
  {#if helpKey}<p class="help">{t(helpKey)}</p>{/if}
</div>
