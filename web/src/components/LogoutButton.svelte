<script lang="ts">
  // 退出登录 (SPEC 7): shown only to a browser that had to log in (GET /api/session: a password is set and this is
  // not the server's own machine). Ends the session and goes to the login page, which comes back here afterwards.
  // `labelKey`: the selector has only its own strings (selector.logout), a profile's page the whole catalog.
  import {onMount} from "svelte";
  import {request} from "../lib/api";
  import {t} from "../lib/i18n.svelte";
  import {loginHref, logoutShown} from "../lib/login";

  let {labelKey = "login.logout", class: className = ""}: {labelKey?: string; class?: string} = $props();
  let shown = $state(false);
  let busy = $state(false);

  async function logout() {
    busy = true;
    try {
      await request("POST", "/api/logout", undefined, {root: true});
    } catch {
      // The login page follows either way; a session that is still there lets it through to here again.
    }
    location.replace(loginHref(location));
  }

  onMount(() => {
    request("GET", "/api/session", undefined, {root: true})
      .then((session) => (shown = logoutShown(session)))
      .catch(() => {});
  });
</script>

{#if shown}<button type="button" class={["btn", className]} disabled={busy} onclick={logout}>{t(labelKey)}</button>{/if}
