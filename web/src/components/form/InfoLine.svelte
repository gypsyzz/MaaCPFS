<script lang="ts">
  // A schema's `info` (DESIGN 6.1): one quiet line at the top of the form, empty and hidden until there is something
  // to say, and changed in place when the server tells (the store's infoEvents), never by building the form again.
  import {onMount} from "svelte";
  import {lang} from "../../lib/i18n.svelte";
  import {infoText, knownInfo} from "../../lib/info";
  import {infoDoc, infoEvents} from "../../state/store.svelte";

  let {name}: {name: string} = $props();
  let doc: any = $state.raw(null);
  const text = $derived((lang(), infoText(name, doc)));

  onMount(() => {
    infoDoc(name).then((loaded) => (doc = loaded));
    return infoEvents.on("change", (changed, next) => {
      if (changed === name) doc = next;
    });
  });
</script>

{#if knownInfo(name)}<p class="help form-info" hidden={!text} aria-live="polite">{text}</p>{/if}
