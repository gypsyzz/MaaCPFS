<script lang="ts">
  // 用户 (SPEC 4.1, 4.3): 多用户模式 (off: one user, `/` opens its 一键长草; on: the user selector and 添加用户; at once),
  // every profile with 重命名 (at once) and 移除 (its folder goes to the data folder's removed/, never deleted; refused
  // while it has a run). Two or more are moved by dragging the grip, with ↑ / ↓ on it, or by the arrow buttons, as the
  // lists of the forms: the user selector shows them in this order, and without 多用户模式 `/` opens the first.
  import {tick} from "svelte";
  import {ApiError, errorText} from "../../lib/api";
  import {moveItem, sortable} from "../../lib/drag";
  import {t} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import {openDialog} from "../../state/ui.svelte";
  import Icon from "../Icon.svelte";
  import LocalSection from "./LocalSection.svelte";

  interface Profile {
    slug: string;
    name: string;
  }

  const NAME_MAX = 40;
  let {profiles, orderError = "", onReorder, multi, multiError = "", ask, save, onChanged}: {profiles: Profile[]; orderError?: string; onReorder: (next: Profile[]) => void; multi: boolean; multiError?: string; ask: (method: string, path: string, body?: unknown) => Promise<any>; save: (changes: Record<string, unknown>) => Promise<boolean>; onChanged: () => Promise<void>} = $props();

  let editing: string | null = $state(null);
  let editName = $state("");
  let busy = $state(false);
  let rowErrors: Record<string, string> = $state({});
  let removedNote = $state("");
  let editInput: HTMLInputElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();

  const shown = (profile: Profile) => profile.name || profile.slug;
  const multiId = nextId("multi");
  let switching = $state(false);

  async function toggleMulti() {
    if (switching) return;
    switching = true;
    await save({multi_user: !multi});
    switching = false;
  }
  const path = (slug: string) => `/local/api/profiles/${encodeURIComponent(slug)}`;

  async function move(from: number, to: number, focusSelector: string) {
    if (to < 0 || to >= profiles.length) return;
    onReorder(moveItem(profiles.slice(), from, to));
    await tick();
    // The same button in the row's new place, or its grip when that button is now disabled (first or last row).
    const row = list?.children[to];
    const button = row?.querySelector(focusSelector) as HTMLButtonElement | null;
    (button && !button.disabled ? button : (row?.querySelector(".grip") as HTMLElement | null))?.focus();
  }

  async function startRename(profile: Profile) {
    editing = profile.slug;
    editName = profile.name || "";
    rowErrors[profile.slug] = "";
    await tick();
    editInput?.select();
  }

  function stopRename() {
    editing = null;
    editName = "";
  }

  async function rename(event: SubmitEvent, profile: Profile) {
    event.preventDefault();
    if (busy || editName.trim() === "") return;
    busy = true;
    rowErrors[profile.slug] = "";
    try {
      await ask("POST", `${path(profile.slug)}/rename`, {name: editName.trim()});
      stopRename();
      await onChanged();
    } catch (error) {
      rowErrors[profile.slug] = renameError(error);
    } finally {
      busy = false;
    }
  }

  function renameError(error: unknown): string {
    if (error instanceof ApiError && error.body && error.body.code === "name_taken") return t("local.profiles.name_taken");
    if (error instanceof ApiError && error.status === 400 && error.field === "name") return t("local.profiles.name_bad");
    return errorText(error);
  }

  async function remove(profile: Profile) {
    if (busy) return;
    removedNote = "";
    rowErrors[profile.slug] = "";
    const sure = await openDialog({
      titleKey: "local.profiles.remove_title",
      message: t("local.profiles.remove_text", {name: shown(profile)}),
      buttons: [
        {key: "local.cancel", value: false, focus: true},
        {key: "local.profiles.remove", value: true, danger: true},
      ],
    });
    if (sure !== true) return;
    busy = true;
    try {
      const answer = await ask("POST", `${path(profile.slug)}/remove`);
      removedNote = t("local.profiles.removed", {name: shown(profile), path: answer && answer.kept_in ? String(answer.kept_in) : "removed/"});
      await onChanged();
    } catch (error) {
      rowErrors[profile.slug] = error instanceof ApiError && error.status === 409 ? t("local.profiles.busy") : errorText(error);
    } finally {
      busy = false;
    }
  }

  function editKey(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    stopRename();
  }
</script>

<LocalSection key="profiles">
  <div class="local-switch-row" data-config-path="multi_user">
    <span class="local-switch-label" id={multiId}>{t("local.profiles.multi")}</span>
    <button type="button" class="timer-switch plain-switch" role="switch" aria-checked={multi} aria-labelledby={multiId} data-on={String(multi)} data-busy={String(switching)} disabled={switching} onclick={toggleMulti}>
      <span class="timer-switch-track" aria-hidden="true"><span class="timer-switch-knob"></span></span>
      <span class="timer-switch-text">{t(multi ? "local.on" : "local.off")}</span>
    </button>
  </div>
  <p class="field-error" hidden={!multiError}>{multiError}</p>
  <p class="help">{t("local.profiles.multi_help")}</p>
  {#if profiles.length}
    <ul class="local-profiles" bind:this={list} {@attach sortable({item: ".local-profile", handle: ".grip", onMove: (from, to) => move(from, to, ".grip")})}>
      {#each profiles as profile, index (profile.slug)}
        <li class="local-profile">
          {#if editing === profile.slug}
            <form class="local-profile-edit" onsubmit={(event) => rename(event, profile)}>
              <input type="text" class="input" aria-label={t("local.profiles.name_of", {name: shown(profile)})} maxlength={NAME_MAX} autocomplete="off" disabled={busy} bind:value={editName} bind:this={editInput} onkeydown={editKey} />
              <button type="submit" class="btn btn-small btn-primary" disabled={busy || editName.trim() === ""}>{t("local.profiles.save")}</button>
              <button type="button" class="btn btn-small" disabled={busy} onclick={stopRename}>{t("local.cancel")}</button>
            </form>
          {:else}
            {#if profiles.length > 1}<button type="button" class="grip" aria-label={t("btn.drag")} title={t("btn.drag")}><Icon name="grip" size={14} /></button>{/if}
            <span class="local-profile-name" title={shown(profile)}>{shown(profile)}</span>
            <span class="local-profile-slug">/{profile.slug}</span>
            <span class="spacer"></span>
            <span class="local-profile-actions">
              {#if profiles.length > 1}
                <button type="button" class="icon-btn" data-move="up" aria-label={t("btn.move_up")} title={t("btn.move_up")} disabled={index === 0} onclick={() => move(index, index - 1, "[data-move=up]")}><Icon name="up" size={14} /></button>
                <button type="button" class="icon-btn" data-move="down" aria-label={t("btn.move_down")} title={t("btn.move_down")} disabled={index === profiles.length - 1} onclick={() => move(index, index + 1, "[data-move=down]")}><Icon name="down" size={14} /></button>
              {/if}
              <button type="button" class="btn btn-small" disabled={busy} onclick={() => startRename(profile)}><Icon name="pencil" size={13} /><span>{t("local.profiles.rename")}</span></button>
              <button type="button" class="btn btn-small" disabled={busy} onclick={() => remove(profile)}><Icon name="trash" size={13} /><span>{t("local.profiles.remove")}</span></button>
            </span>
          {/if}
          <p class="field-error" role="alert" hidden={!rowErrors[profile.slug]}>{rowErrors[profile.slug] || ""}</p>
        </li>
      {/each}
    </ul>
    <p class="field-error" role="alert" data-config-path="order" hidden={!orderError}>{orderError}</p>
    {#if profiles.length > 1}<p class="help">{t("local.profiles.order_help")}</p>{/if}
  {:else}
    <p class="muted">{t("local.profiles.none")}</p>
  {/if}
  <p class="local-done" role="status" hidden={!removedNote}>{removedNote}</p>
</LocalSection>
