<script lang="ts">
  // 正在保存 / 已保存 / 保存失败 in the top bar, for the list and the settings together.
  import {t} from "../lib/i18n.svelte";
  import {saveIndicator} from "../state/ui.svelte";

  const key = $derived(saveIndicator.shown === "failed" ? "msg.save_failed" : saveIndicator.shown === "saving" ? "msg.saving" : "msg.saved");
</script>

<span class="save-state" id="save-state" role="status" hidden={!saveIndicator.visible} data-state={saveIndicator.shown}>{t(key)}</span>
