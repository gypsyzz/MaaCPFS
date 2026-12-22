<script lang="ts">
  // An icon-only button with a translated accessible name and tooltip.
  import {t} from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {icon, label, onclick, class: className = "", size = 16, element = $bindable(), ...rest}: {icon: string; label: string; onclick?: (event: MouseEvent) => void; class?: string; size?: number; element?: HTMLButtonElement; [key: string]: any} = $props();
</script>

<button bind:this={element} type="button" class={["icon-btn", className]} aria-label={t(label)} title={t(label)} {onclick} {...rest}><Icon name={icon} {size} /></button>
