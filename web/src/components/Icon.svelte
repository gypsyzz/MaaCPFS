<script lang="ts">
  // One icon of lib/icons.ts, hidden from assistive technology: the button or text around it carries the name.
  import {ICONS} from "../lib/icons";

  let {name, size = 16}: {name: string; size?: number} = $props();
</script>

<svg class="icon" viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" stroke-width={name === "grip" ? "3" : "2"} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
  {#each ICONS[name] || [] as d}<path {d} />{/each}
</svg>
