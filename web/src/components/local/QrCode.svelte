<script lang="ts">
  // The QR code of an address, black on white with its quiet zone of four modules in both colour schemes (a phone's
  // camera reads it so), scaled by CSS.
  import {t} from "../../lib/i18n.svelte";
  import {qrShape} from "../../lib/qr";

  const QUIET = 4;
  let {text}: {text: string} = $props();
  const shape = $derived(qrShape(text));
  const side = $derived(shape.size + 2 * QUIET);
</script>

<svg class="qr-code" viewBox={`${-QUIET} ${-QUIET} ${side} ${side}`} role="img" aria-label={t("local.remote.qr_for", {url: text})} shape-rendering="crispEdges">
  <rect x={-QUIET} y={-QUIET} width={side} height={side} fill="#fff" />
  <path d={shape.path} fill="#000" />
</svg>
