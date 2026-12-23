<script lang="ts">
  // `bool`: a tick box. One with `ask` is ticked only after its confirmation (取消, the default, leaves it unticked), as MAA's
  // GUI asks before 每日免费单抽.
  import {onDestroy} from "svelte";
  import {L} from "../../lib/i18n.svelte";
  import {confirmDialog} from "../dialogs";
  import Help from "../Help.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  let checked = $state(form.value(field) === true);
  let gone = false;
  onDestroy(() => (gone = true));

  async function change(on: boolean) {
    if (on && field.ask) {
      checked = false;
      const ok = await confirmDialog({title: label, message: L(field.ask), okKey: "btn.confirm", safe: "cancel"});
      if (!ok || gone) return;
      checked = true;
    }
    form.write(field, on);
  }
</script>

<label class="check" for={id} title={field.key}><input type="checkbox" {id} bind:checked onchange={(event) => change(event.currentTarget.checked)} /><span>{label}</span></label>
<Help help={field.help} />
