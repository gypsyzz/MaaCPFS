<script lang="ts">
  // The timer switch (DESIGN 12.4): a button with role="switch" that says its state in words (定时已启用 / 定时已停用) and
  // moves a knob, so it reads without colour. Used in the top bar of every profile's page and on every box of the user
  // selector. Enter and Space work as on any button.
  import {t} from "../lib/i18n.svelte";

  let {on, name, usable = true, busy = false, hidden = false, class: className = "", onToggle}: {on: boolean; name: string; usable?: boolean; busy?: boolean; hidden?: boolean; class?: string; onToggle: (on: boolean) => void} = $props();

  function click(event: MouseEvent) {
    // Never a click on what lies under it (the selector's box is a link next to it, not around it).
    event.preventDefault();
    event.stopPropagation();
    if (!usable || busy) return;
    onToggle(!on);
  }
</script>

<button type="button" class={["timer-switch", className]} role="switch" aria-checked={on} aria-label={name} data-on={String(on)} data-busy={String(busy)} disabled={!usable} {hidden} onclick={click}>
  <span class="timer-switch-track" aria-hidden="true"><span class="timer-switch-knob"></span></span>
  <span class="timer-switch-text">{t(on ? "timers.on" : "timers.off")}</span>
</button>
