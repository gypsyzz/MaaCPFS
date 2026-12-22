<script lang="ts">
  import Help from "../Help.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, id, label}: {field: Field; form: FormApi; id: string; label: string} = $props();
  // svelte-ignore state_referenced_locally
  const checked = form.value(field) === true;
</script>

<label class="check" for={id} title={field.key}><input type="checkbox" {id} {checked} onchange={(event) => form.write(field, event.currentTarget.checked)} /><span>{label}</span></label>
<Help help={field.help} />
