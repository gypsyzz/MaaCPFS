<script lang="ts">
  // The selector before the first user (first run): the language (the page again with `?lang=`), the form of 添加用户
  // as the next step, and where MaaCore is installed afterwards. Gone once a user is there.
  import {lang, t} from "../../lib/i18n.svelte";
  import AddUser from "./AddUser.svelte";

  const LANGS = [
    {value: "zh", tag: "zh-CN", text: "简体中文"},
    {value: "en", tag: "en", text: "English"},
  ];
  let {canAdd, onAdded}: {canAdd: boolean; onAdded: () => void} = $props();
</script>

<section class="welcome" aria-labelledby="welcome-title">
  <h2 class="welcome-title" id="welcome-title">{t("selector.welcome.title")}</h2>
  <nav class="welcome-langs" aria-label={t("selector.welcome.lang")}>
    {#each LANGS as option (option.value)}
      <a class="welcome-lang" href={`?lang=${option.value}`} hreflang={option.tag} lang={option.tag} aria-current={lang() === option.value ? "true" : undefined}>{option.text}</a>
    {/each}
  </nav>
  <p class="welcome-text">{t("selector.welcome.text")}</p>
  {#if canAdd}<AddUser inline {onAdded} />{/if}
  <p class="help welcome-note">{t("selector.welcome.core")}</p>
</section>
