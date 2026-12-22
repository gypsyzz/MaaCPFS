<script lang="ts">
  // The login page (SPEC 7), in the look of the user selector: one box with the text, the password and 登录. A login
  // (POST /api/login) sets the session cookie, HttpOnly, and the page goes on to `data-next`, the path it was sent from
  // (a path of this server, else `/`). A refusal says why under the field: a wrong password, too many attempts (with
  // the minutes left), no answer at all.
  import {onMount, tick} from "svelte";
  import {post} from "../../lib/api";
  import {t} from "../../lib/i18n.svelte";
  import {loginErrorText, safeNext} from "../../lib/login";
  import {initShellStrings} from "../../lib/shell";

  const PASSWORD_MAX = 256;
  const body = document.body.dataset;
  initShellStrings(body);
  const next = safeNext(body.next);

  let password = $state("");
  let busy = $state(false);
  let error = $state("");
  let input: HTMLInputElement;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !password) return;
    busy = true;
    error = "";
    try {
      await post("/api/login", {password});
    } catch (failure) {
      busy = false;
      error = loginErrorText(failure, t);
      await tick();
      input.select();
      return;
    }
    location.replace(next);
  }

  onMount(() => input.focus());
</script>

<header class="topbar">
  <div class="brand"><img src="/static/icon.svg" alt="" width="20" height="20" /><span>MaaCPFS</span></div>
</header>
<main class="login">
  <form class="login-box" aria-labelledby="login-title" onsubmit={submit}>
    <h1 class="login-title" id="login-title">{t("login.title")}</h1>
    <p class="login-text">{t("login.text")}</p>
    <label class="login-label" for="login-password">{t("login.password")}</label>
    <div class="login-row">
      <input
        type="password"
        id="login-password"
        class="input"
        autocomplete="current-password"
        maxlength={PASSWORD_MAX}
        aria-invalid={error ? "true" : undefined}
        aria-describedby="login-error"
        readonly={busy}
        bind:value={password}
        bind:this={input}
        oninput={() => (error = "")}
      />
      <button type="submit" class="btn btn-primary" disabled={busy || !password}>{t("login.submit")}</button>
    </div>
    <p class="login-error" id="login-error" role="alert" hidden={!error}>{error}</p>
  </form>
</main>
