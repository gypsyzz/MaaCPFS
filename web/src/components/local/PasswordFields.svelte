<script lang="ts">
  // A new password typed twice, in two rows of the settings' grid, and the line that says what is wrong with it.
  import {t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";

  let {first = $bindable(""), second = $bindable(""), error = "", disabled = false, oninput}: {first?: string; second?: string; error?: string; disabled?: boolean; oninput?: () => void} = $props();
  const firstId = nextId("password");
  const secondId = nextId("password-repeat");
  const errorId = nextId("password-error");
</script>

<div class="field setting">
  <label class="field-label" for={firstId}>{t("local.password.new")}</label>
  <div class="field-control"><input type="password" class="input" id={firstId} autocomplete="new-password" spellcheck="false" aria-invalid={error ? "true" : undefined} aria-describedby={errorId} {disabled} bind:value={first} {oninput} /></div>
</div>
<div class="field setting">
  <label class="field-label" for={secondId}>{t("local.password.repeat")}</label>
  <div class="field-control"><input type="password" class="input" id={secondId} autocomplete="new-password" spellcheck="false" aria-invalid={error ? "true" : undefined} aria-describedby={errorId} {disabled} bind:value={second} {oninput} /></div>
  <p class="field-error" id={errorId} role="alert" hidden={!error}>{error}</p>
</div>
