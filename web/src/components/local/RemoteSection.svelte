<script lang="ts">
  // 远程访问 (SPEC 7): the switch 让其他设备打开此页面 (host 0.0.0.0, or 127.0.0.1 when off) and, while it is on, the
  // address other devices open (this machine's address on its network, as the server finds it). `top` comes first: the
  // port, so that the switch below it says which port it opens. Switched on without a password, it first offers one (it
  // may be left empty) and says what no password means.
  import {tick, type Snippet} from "svelte";
  import {t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {LOCAL_HOST, REMOTE_HOST, passwordProblem} from "../../lib/local";
  import Icon from "../Icon.svelte";
  import LocalSection from "./LocalSection.svelte";
  import PasswordFields from "./PasswordFields.svelte";

  let {on, urls, hasPassword, listening, error = "", save, setPassword, top}: {on: boolean; urls: string[]; hasPassword: boolean; listening: boolean; error?: string; save: (changes: Record<string, unknown>) => Promise<boolean>; setPassword: (password: string | null) => Promise<string>; top?: Snippet} = $props();

  const labelId = nextId("remote");
  let busy = $state(false);
  // Switching on without a password: the offer of one, under the switch.
  let offering = $state(false);
  let first = $state("");
  let second = $state("");
  let problem = $state("");
  let offer: HTMLElement | undefined = $state();

  async function toggle() {
    if (busy) return;
    if (on) {
      offering = false;
      busy = true;
      await save({host: LOCAL_HOST});
      busy = false;
      return;
    }
    if (hasPassword) {
      busy = true;
      await save({host: REMOTE_HOST});
      busy = false;
      return;
    }
    offering = !offering;
    problem = "";
    if (offering) {
      await tick();
      (offer?.querySelector("input") as HTMLInputElement | null)?.focus();
    }
  }

  async function switchOn(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    if (first !== "" || second !== "") {
      const issue = passwordProblem(first, second);
      if (issue) {
        problem = t(`local.password.${issue}`);
        return;
      }
    }
    busy = true;
    problem = "";
    if (first !== "") {
      const failed = await setPassword(first);
      if (failed) {
        problem = failed;
        busy = false;
        return;
      }
    }
    if (await save({host: REMOTE_HOST})) {
      offering = false;
      first = "";
      second = "";
    }
    busy = false;
  }

  function cancel() {
    offering = false;
    first = "";
    second = "";
    problem = "";
  }
</script>

<LocalSection key="remote">
  {@render top?.()}
  <div class="local-switch-row" data-config-path="host">
    <span class="local-switch-label" id={labelId}>{t("local.remote.switch")}</span>
    <button type="button" class="timer-switch plain-switch" role="switch" aria-checked={on} aria-labelledby={labelId} data-on={String(on)} data-busy={String(busy)} disabled={busy} onclick={toggle}>
      <span class="timer-switch-track" aria-hidden="true"><span class="timer-switch-knob"></span></span>
      <span class="timer-switch-text">{t(on ? "local.on" : "local.off")}</span>
    </button>
  </div>
  <p class="field-error" hidden={!error}>{error}</p>
  <p class="help">{t("local.remote.help")}</p>

  {#if offering && !on}
    <form class="local-offer" aria-label={t("local.remote.offer_title")} bind:this={offer} onsubmit={switchOn}>
      <div class="notice notice-warn"><Icon name="warn" size={16} /><span>{t("local.remote.open_warning")}</span></div>
      <p class="local-offer-text">{t("local.remote.offer_text")}</p>
      <PasswordFields bind:first bind:second error={problem} disabled={busy} oninput={() => (problem = "")} />
      <div class="section-actions">
        <button type="submit" class="btn btn-primary" disabled={busy}>{t(first === "" ? "local.remote.on_without" : "local.remote.on_with")}</button>
        <button type="button" class="btn" disabled={busy} onclick={cancel}>{t("local.cancel")}</button>
      </div>
    </form>
  {/if}

  {#if on}
    {#if !listening}<p class="local-pending">{t("local.remote.pending_on")}</p>{/if}
    {#if !hasPassword}<div class="notice notice-warn"><Icon name="warn" size={16} /><span>{t("local.remote.open_warning")}</span></div>{/if}
    {#if urls.length}
      <p class="local-urls-title">{t("local.remote.addresses")}</p>
      <ul class="local-urls">
        {#each urls as url (url)}
          <li class="local-url"><span class="local-url-text">{url}</span></li>
        {/each}
      </ul>
    {:else}
      <p class="muted">{t("local.remote.no_addresses")}</p>
    {/if}
  {:else if listening}
    <p class="local-pending">{t("local.remote.pending_off")}</p>
  {/if}
</LocalSection>
