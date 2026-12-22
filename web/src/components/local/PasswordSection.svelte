<script lang="ts">
  // 密码 (SPEC 7): whether the page has one; set or change it (typed twice, 4 to 256 characters), or remove it. It
  // applies at once, and every browser logs in again; this machine never needs it.
  import {t} from "../../lib/i18n.svelte";
  import {passwordProblem} from "../../lib/local";
  import {openDialog} from "../../state/ui.svelte";
  import LocalSection from "./LocalSection.svelte";
  import PasswordFields from "./PasswordFields.svelte";

  let {hasPassword, remote, setPassword}: {hasPassword: boolean; remote: boolean; setPassword: (password: string | null) => Promise<string>} = $props();

  let first = $state("");
  let second = $state("");
  let problem = $state("");
  // What was done here, while it is still so (the switch of 远程访问 may set a password after a removal here).
  let done: {text: string; password: boolean} | null = $state(null);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const issue = passwordProblem(first, second);
    done = null;
    if (issue) {
      problem = t(`local.password.${issue}`);
      return;
    }
    busy = true;
    problem = await setPassword(first);
    busy = false;
    if (problem) return;
    first = "";
    second = "";
    done = {text: t("local.password.done_set"), password: true};
  }

  async function remove() {
    if (busy) return;
    done = null;
    const sure = await openDialog({
      titleKey: "local.password.remove",
      message: t(remote ? "local.password.remove_open" : "local.password.remove_text"),
      buttons: [
        {key: "local.cancel", value: false, focus: true},
        {key: "local.password.remove", value: true, danger: true},
      ],
    });
    if (sure !== true) return;
    busy = true;
    problem = await setPassword(null);
    busy = false;
    if (!problem) done = {text: t("local.password.done_removed"), password: false};
  }
</script>

<LocalSection key="password">
  <p class="local-state" data-on={String(hasPassword)}>{t(hasPassword ? "local.password.is_set" : "local.password.not_set")}</p>
  <form class="local-form" aria-label={t(hasPassword ? "local.password.change" : "local.password.set")} onsubmit={submit}>
    <PasswordFields bind:first bind:second error={problem} disabled={busy} oninput={() => {
        problem = "";
        done = null;
      }} />
    <div class="section-actions">
      <button type="submit" class="btn btn-primary" disabled={busy || first === ""}>{t(hasPassword ? "local.password.change" : "local.password.set")}</button>
      {#if hasPassword}<button type="button" class="btn" disabled={busy} onclick={remove}>{t("local.password.remove")}</button>{/if}
      <span class="local-done" role="status">{done && done.password === hasPassword ? done.text : ""}</span>
    </div>
  </form>
  <p class="help">{t("local.password.help")}</p>
</LocalSection>
