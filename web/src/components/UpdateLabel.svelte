<script lang="ts">
  // The quiet label in the top row (DESIGN 11, 13): a new version (`有新版本 0.3.0`), else a failed automatic MAA update,
  // else a version of MaaCore that waits for our patch.
  // Grey text, a thin border and a small up arrow; on narrow screens only the arrow, with the text as its name. A click
  // opens 设置 at 更新设置; it is a real link, so it also opens in a new tab.
  import {t} from "../lib/i18n.svelte";
  import {at} from "../lib/prefix";
  import {UPDATE_HASH, topNotice} from "../lib/webui";
  import {runState} from "../state/store.svelte";
  import Icon from "./Icon.svelte";

  let {onOpen}: {onOpen: () => void} = $props();
  const notice = $derived(topNotice({webui_latest: runState.webuiLatest, maa_update_failed: runState.maaUpdateFailed, core_waiting: runState.coreWaiting}));
  const words = $derived(!notice ? "" : t({webui: "label.new_version", core_waiting: "label.core_waiting", maa_failed: "label.maa_failed"}[notice.kind as string]!, {version: notice.version ?? ""}));
  const tip = $derived(!notice ? "" : t({webui: "label.new_version_tip", core_waiting: "label.core_waiting_tip", maa_failed: "label.maa_failed_tip"}[notice.kind as string]!, {version: notice.version ?? ""}));

  function click(event: MouseEvent) {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    onOpen();
  }
</script>

<a class="update-label" href={at(`/settings${UPDATE_HASH}`)} hidden={!notice} data-kind={notice ? notice.kind : undefined} aria-label={words || undefined} title={tip || undefined} onclick={click}><Icon name="arrowUp" size={14} /><span class="update-label-text">{words}</span></a>
