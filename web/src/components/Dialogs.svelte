<script lang="ts">
  // Every open dialog, in the order they were opened (a confirmation can open over another dialog).
  import {dialogs} from "../state/ui.svelte";
  import Dialog from "./Dialog.svelte";
</script>

{#each dialogs as spec (spec.id)}<Dialog {spec} />{/each}
