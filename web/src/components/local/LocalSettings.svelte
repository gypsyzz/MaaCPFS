<script lang="ts">
  // The local settings at /local/ (SPEC 4.3, 6), for this machine only: 界面, 远程访问 (the port first), 密码, 用户, then
  // 设备命令 and 高级 folded, and the data folder and the version at the foot. Every request to /local/api carries the app's
  // token (from the address's fragment, kept for the tab: src/local.ts); without one the page says where to get it.
  //
  // A field is sent once it is changed (PUT /local/api/settings, its key alone; empty is null, the default). The
  // server takes those at its next start: after an answer with `restart`, the bar under the top bar offers 立即重启,
  // which waits for the server to come back and loads the page again. A refusal shows at its field (`field`). The
  // password applies at once. No 退出 here: the app's tray has it.
  import {onMount} from "svelte";
  import {ApiError, errorText, request} from "../../lib/api";
  import {t} from "../../lib/i18n.svelte";
  import {containerNameUsable, containersValue, listText, listValue, nextSettings, optionalText, portValue, remoteOn, remoteUrls, waitForRestart} from "../../lib/local";
  import Dialogs from "../Dialogs.svelte";
  import Icon from "../Icon.svelte";
  import Row from "../views/settings/Row.svelte";
  import LocalSection from "./LocalSection.svelte";
  import PasswordSection from "./PasswordSection.svelte";
  import ProfilesSection from "./ProfilesSection.svelte";
  import RemoteSection from "./RemoteSection.svelte";

  let {token, version, forget}: {token: string | null; version: string; forget: () => void} = $props();

  // The program names the server uses when its setting is empty (ServerSettings' defaults).
  const PROGRAMS: [string, string][] = [
    ["docker", "docker"],
    ["waydroid", "waydroid"],
    ["systemd_run", "systemd-run"],
  ];
  const TEXTS = ["activity_url", "copilot_url"];
  const LISTS = ["allowed_hosts", "stage_table_urls"];

  let doc: any = $state.raw(null);
  let settings: Record<string, any> = $state.raw({});
  let profiles: any[] = $state.raw([]);
  let loadError = $state("");
  let badToken = $state(false);
  let errors: Record<string, string> = $state({});
  let restartNeeded = $state(false);
  let restarting: "" | "waiting" | "failed" = $state("");
  let saveState: "" | "saving" | "saved" | "failed" = $state("");
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  // What the fields show, by settings key; `containers` by profile.
  let texts: Record<string, string> = $state({});
  let containers: Record<string, string> = $state({});

  const port = $derived(Number(settings.port) || Number(location.port) || 80);
  const on = $derived(remoteOn(settings));
  const urls = $derived(doc ? remoteUrls(settings, doc.addresses, port) : []);

  function ask(method: string, path: string, body?: unknown) {
    return request(method, path, body, {headers: {Authorization: `Bearer ${token}`}});
  }

  // A wrong token (401 `token`): the page without it, as without any.
  function tokenRefused(error: unknown): boolean {
    if (!(error instanceof ApiError) || error.status !== 401) return false;
    badToken = true;
    forget();
    return true;
  }

  function fill(key: string) {
    if (key === "port") texts.port = settings.port === undefined ? "" : String(settings.port);
    else if (LISTS.includes(key)) texts[key] = listText(settings[key]);
    else if (key === "containers") containers = Object.fromEntries(profiles.map((profile) => [profile.slug, (settings.containers && settings.containers[profile.slug]) || ""]));
    else texts[key] = typeof settings[key] === "string" ? settings[key] : "";
  }

  function fillAll() {
    for (const key of ["port", ...PROGRAMS.map(([key]) => key), ...TEXTS, ...LISTS, "containers"]) fill(key);
  }

  // The users' order (用户): shown at once, saved one after the other, and taken from the server again after a refusal.
  let ordering: Promise<unknown> = Promise.resolve();

  function reorder(next: any[]) {
    profiles = next;
    ordering = ordering.then(async () => {
      if (!(await save({order: next.map((profile) => profile.slug)}))) await loadProfiles().catch(() => {});
    });
  }

  async function loadProfiles() {
    const list = await request("GET", "/api/instances", undefined, {root: true});
    profiles = Array.isArray(list) ? list : [];
  }

  async function load() {
    loadError = "";
    try {
      const [answer] = await Promise.all([ask("GET", "/local/api/settings"), loadProfiles()]);
      settings = answer.settings || {};
      doc = answer;
      fillAll();
    } catch (error) {
      if (!tokenRefused(error)) loadError = errorText(error);
    }
  }

  function showSaved(state: typeof saveState) {
    clearTimeout(saveTimer);
    saveState = state;
    if (state === "saved") saveTimer = setTimeout(() => (saveState = ""), 2500);
  }

  // One change (a key, or a few that go together): true when the server took it.
  async function save(changes: Record<string, unknown>): Promise<boolean> {
    for (const key of Object.keys(changes)) delete errors[key];
    showSaved("saving");
    try {
      const answer = await ask("POST", "/local/api/settings", changes);
      settings = nextSettings(settings, changes, answer.settings);
      doc = {...doc, password: answer.password, addresses: answer.addresses, remote: answer.remote, data: answer.data};
      if (answer.restart) restartNeeded = true;
      for (const key of Object.keys(changes)) if (key in texts || key === "containers") fill(key);
      showSaved("saved");
      return true;
    } catch (error) {
      showSaved("failed");
      if (!tokenRefused(error)) errors[error instanceof ApiError && error.field && error.field in changes ? error.field : Object.keys(changes)[0]] = error instanceof ApiError ? error.message : errorText(error);
      return false;
    }
  }

  // 界面 (the machine's own screens): applies at once, the theme in place, a language by loading the page again (its
  // strings come with the page).
  async function saveUi(changes: Record<string, unknown>) {
    if (!(await save(changes))) return;
    if ("theme" in changes) {
      const theme = String(changes.theme);
      document.documentElement.dataset.theme = theme;
      document.querySelector('meta[name="color-scheme"]')?.setAttribute("content", theme === "system" ? "light dark" : theme);
    }
    if ("lang" in changes) location.reload();
  }

  // POST /local/api/password: "" when it was taken, else what went wrong.
  async function setPassword(password: string | null): Promise<string> {
    try {
      const answer = await ask("POST", "/local/api/password", {password});
      doc = {...doc, password: Boolean(answer && answer.password)};
      return "";
    } catch (error) {
      if (tokenRefused(error)) return "";
      return error instanceof ApiError ? error.message : errorText(error);
    }
  }

  function savePort() {
    const value = portValue(texts.port || "");
    if (value === null) {
      errors.port = t("local.port.bad");
      return;
    }
    if (value !== settings.port) save({port: value});
    else delete errors.port;
  }

  function saveText(key: string) {
    save({[key]: optionalText(texts[key] || "")});
  }

  function saveList(key: string) {
    save({[key]: listValue(texts[key] || "")});
  }

  // Each name is checked here first, at its own field; the server's refusal of the whole map shows under them.
  function saveContainers() {
    let usable = true;
    for (const [slug, name] of Object.entries(containers)) {
      const key = `containers.${slug}`;
      if (containerNameUsable(name)) delete errors[key];
      else {
        errors[key] = t("local.commands.container_bad");
        usable = false;
      }
    }
    if (usable) save({containers: containersValue(containers, settings.containers)});
  }

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  // 立即重启: the server ends and starts again. On another port the page cannot ask it (its policy allows this address
  // only): once this one has stopped answering, the page goes there.
  async function restartNow() {
    restarting = "waiting";
    try {
      await ask("POST", "/local/api/restart");
    } catch (error) {
      if (tokenRefused(error)) return;
      // It may have gone before it answered.
    }
    const here = Number(location.port) || (location.protocol === "https:" ? 443 : 80);
    const moved = Number(settings.port) > 0 && Number(settings.port) !== here;
    const back = await waitForRestart(() => request("GET", "/api/session", undefined, {root: true}), {sleep, now: Date.now, upWithin: moved ? 8000 : 30000});
    if (back) location.reload();
    else if (moved) location.replace(`${location.protocol}//${location.hostname}:${settings.port}/local/#token=${token}`);
    else restarting = "failed";
  }

  onMount(() => {
    document.getElementById("shell-message")?.remove();
    if (token) load();
    return () => clearTimeout(saveTimer);
  });
</script>

<header class="topbar">
  <div class="brand"><img src="/static/icon.svg" alt="" width="20" height="20" /><span>MaaCPFS</span></div>
  <h1 class="local-title">{t("local.title")}</h1>
  <span class="save-state local-save" role="status" hidden={!saveState} data-state={saveState}>{saveState ? t(`local.${saveState}`) : ""}</span>
</header>
{#if (restartNeeded || restarting) && !badToken}
  <div class="local-restart" role="status">
    <Icon name="refresh" size={16} />
    <span class="local-restart-text">{t(restarting === "waiting" ? "local.restart.waiting" : restarting === "failed" ? "local.restart.failed" : "local.restart.text")}</span>
    {#if restarting === "failed"}
      <button type="button" class="btn btn-small" onclick={() => location.reload()}>{t("local.restart.reload")}</button>
    {:else}
      <button type="button" class="btn btn-small btn-primary" disabled={restarting === "waiting"} onclick={restartNow}>{t("local.restart.button")}</button>
    {/if}
  </div>
{/if}
<main class="local">
  {#if !token || badToken}
    <section class="panel settings-section local-section" aria-labelledby="local-token-title">
      <h2 class="section-title" id="local-token-title">{t("local.no_token.title")}</h2>
      <div class="section-body">
        {#if badToken}<p class="error-text">{t("local.no_token.bad")}</p>{/if}
        <p class="local-text">{t("local.no_token.text")}</p>
        <p class="help">{t("local.no_token.file")}</p>
      </div>
    </section>
  {:else if loadError}
    <p class="boot-message error-text">{loadError} <button type="button" class="btn" onclick={load}>{t("local.retry")}</button></p>
  {:else if !doc}
    <p class="boot-message">{t("local.loading")}</p>
  {:else}
    <LocalSection key="ui">
      <p class="help">{t("local.ui.help")}</p>
      <Row path="lang" labelKey="local.ui.lang" error={errors.lang}>
        {#snippet children(id)}<select class="input" {id} value={settings.lang ?? ""} onchange={(event) => saveUi({lang: event.currentTarget.value || null})}>
            <option value="">{t("local.ui.auto")}</option>
            <option value="zh">简体中文</option>
            <option value="en">English</option>
          </select>{/snippet}
      </Row>
      <Row path="theme" labelKey="local.ui.theme" error={errors.theme}>
        {#snippet children(id)}<select class="input" {id} value={settings.theme ?? "system"} onchange={(event) => saveUi({theme: event.currentTarget.value})}>
            <option value="system">{t("local.ui.auto")}</option>
            <option value="light">{t("local.ui.light")}</option>
            <option value="dark">{t("local.ui.dark")}</option>
          </select>{/snippet}
      </Row>
    </LocalSection>

    <RemoteSection {on} {urls} hasPassword={doc.password === true} listening={doc.remote === true} error={errors.host} {save} {setPassword}>
      {#snippet top()}
        <!-- The port first, so that the switch below it says which port it opens. -->
        <Row path="port" labelKey="local.port.label" helpKey="local.port.help" error={errors.port}>
          {#snippet children(id)}<input type="number" class="input input-number" {id} min="1024" max="65535" step="1" inputmode="numeric" aria-invalid={errors.port ? "true" : undefined} value={texts.port} oninput={(event) => (texts.port = event.currentTarget.value)} onchange={savePort} />{/snippet}
        </Row>
      {/snippet}
    </RemoteSection>

    <PasswordSection hasPassword={doc.password === true} remote={on} {setPassword} />

    <ProfilesSection {profiles} orderError={errors.order} onReorder={reorder} multi={settings.multi_user === true} multiError={errors.multi_user} {ask} {save} onChanged={() => loadProfiles().then(() => fill("containers")).catch(() => {})} />

    <!-- docker, Waydroid and systemd-run are on Linux only. -->
    {#if doc.system === "linux"}
      <LocalSection key="commands" folded>
        <p class="help">{t("local.commands.help")}</p>
        {#each PROGRAMS as [key, program] (key)}
          <Row path={key} labelKey={`local.commands.${key}`} error={errors[key]}>
            {#snippet children(id)}<input type="text" class="input mono" {id} autocomplete="off" spellcheck="false" placeholder={program} bind:value={texts[key]} onchange={() => saveText(key)} />{/snippet}
          </Row>
        {/each}
        <h3 class="part-title">{t("local.commands.containers")}</h3>
        <p class="help">{t("local.commands.containers_help")}</p>
        {#if profiles.length}
          {#each profiles as profile (profile.slug)}
            {const id = $derived(`local-container-${profile.slug}`)}
            {const error = $derived(errors[`containers.${profile.slug}`] || "")}
            <div class="field setting" data-config-path={`containers.${profile.slug}`}>
              <label class="field-label" for={id}>{profile.name || profile.slug}</label>
              <div class="field-control"><input type="text" class="input mono" {id} autocomplete="off" spellcheck="false" placeholder={t("local.commands.no_container")} aria-invalid={error ? "true" : undefined} bind:value={containers[profile.slug]} onchange={saveContainers} /></div>
              <p class="field-error" hidden={!error}>{error}</p>
            </div>
          {/each}
        {:else}
          <p class="muted">{t("local.profiles.none")}</p>
        {/if}
        <p class="field-error" data-config-path="containers" hidden={!errors.containers}>{errors.containers || ""}</p>
      </LocalSection>
    {/if}

    <LocalSection key="advanced" folded>
      <Row path="allowed_hosts" labelKey="local.advanced.allowed_hosts" helpKey="local.advanced.allowed_hosts_help" error={errors.allowed_hosts}>
        {#snippet children(id)}<textarea class="input mono" {id} rows="3" autocomplete="off" spellcheck="false" placeholder="maa.example.test:6001" bind:value={texts.allowed_hosts} onchange={() => saveList("allowed_hosts")}></textarea>{/snippet}
      </Row>
      {#each TEXTS as key (key)}
        <Row path={key} labelKey={`local.advanced.${key}`} error={errors[key]}>
          {#snippet children(id)}<input type="url" class="input mono" {id} autocomplete="off" spellcheck="false" placeholder={t("local.advanced.default")} bind:value={texts[key]} onchange={() => saveText(key)} />{/snippet}
        </Row>
      {/each}
      <Row path="stage_table_urls" labelKey="local.advanced.stage_table_urls" helpKey="local.advanced.stage_table_urls_help" error={errors.stage_table_urls}>
        {#snippet children(id)}<textarea class="input mono" {id} rows="3" autocomplete="off" spellcheck="false" placeholder={t("local.advanced.default")} bind:value={texts.stage_table_urls} onchange={() => saveList("stage_table_urls")}></textarea>{/snippet}
      </Row>
    </LocalSection>

    <footer class="local-foot">
      <dl class="version-list">
        <dt>{t("local.foot.data")}</dt>
        <dd>{doc.data || "—"}</dd>
        <dt>{t("local.foot.version")}</dt>
        <dd>{version || "—"}</dd>
      </dl>
    </footer>
  {/if}
</main>
<Dialogs />
