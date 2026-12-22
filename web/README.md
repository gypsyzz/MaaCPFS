# The page

The page of MaaCPFS, written in Svelte 5 (runes) and TypeScript and built by Vite into static files that `maacpfs` carries inside itself. It is maa-webui's page written again: the same screens, fields, strings, look, keyboard and ARIA behaviour, against the same HTTP API (maa-webui's `docs/DESIGN.md`, section 8), plus the 添加用户 button of the user selector. Node is needed to build it, never to run it.

## Build and test

```sh
npm ci              # the pinned packages of package-lock.json
npm run build       # dist/
npm test            # vitest: the rules of src/lib and the stores, no browser
npm run check       # svelte-check, types of every .ts and .svelte file; warnings count as errors
```

`npm run dev` serves the page at `http://127.0.0.1:7180/` with the shells' values filled in for trying it out, and passes `/api` on to a running server:

| Variable | Default | Meaning |
|---|---|---|
| `MAACPFS_DEV_API` | `http://127.0.0.1:7100` | where `/api/…` goes; for one profile of a MaaCPFS server, its prefix included (`http://127.0.0.1:7100/<slug>`) |
| `MAACPFS_DEV_PORT` | `7180` | the dev server's port |
| `MAACPFS_DEV_LANG` | `zh` | `zh` or `en` |

The dev page has no prefix; `/selector.html` is the user selector. A server that checks `Origin` must accept the dev server's address.

## What the build gives

```text
dist/index.html          the shell of one profile's page (a template: see below)
dist/selector.html       the shell of the user selector at / (a template)
dist/static/*.js, *.css  the scripts and the stylesheet, names with a content hash: they never change under one name
dist/static/icon.svg     the icon, under a fixed name
```

Everything under `dist/static/` is served at `/static/` for every profile alike; the shells are not served as files. The hashed files may be cached for good; the shells and the icon are best sent with `Cache-Control: no-cache`.

## URL scheme

| Path | |
|---|---|
| `/` | the user selector (`selector.html`). As the gateway does (DESIGN 12.3): with exactly one profile, a 302 to its `/<slug>/farm` (the query kept) unless `?list` is in the query |
| `/<slug>`, `/<slug>/` | 302 to `/<slug>/farm`, the query kept (the page also works there: it shows 一键长草 and keeps the address) |
| `/<slug>/farm`, `/battle`, `/niuza`, `/settings` | one profile's page (`index.html`), the first view by the path |
| `/<slug>/api/…` | that profile's API, DESIGN 8 |
| `/api/instances` | `GET` the selector's states, `POST` 添加用户 (DESIGN 12.5) |
| `/api/instances/enabled` | `POST` a box's timer switch (DESIGN 12.4) |
| `/static/…` | `dist/static/` |

`?lang=zh` or `?lang=en` on a page's address picks its language over the stored one, as in maa-webui; 设置 → 界面设置 removes it from the address when the language is changed there. The page builds every URL of a profile through `src/lib/prefix.ts` from `data-prefix`; module imports and the stylesheet are absolute `/static/` paths. The name badge in the top bar links to `/?list` whenever the page has a prefix. The only browser storage is `maa-webui.screenshot@<slug>` (the screenshot panel's state, DESIGN 11).

## The shells

Each placeholder stands in an attribute value or in the text of `<title>`, never in a script. Replace every occurrence of the exact text (with its two leading and two trailing underscores) and HTML-escape each value (`&`, `<`, `>`, `"` and `'`). The comment at the top of each shell names no placeholder exactly and may stay.

`index.html`, one profile's page:

| Placeholder | Where | Value |
|---|---|---|
| `__MAACPFS_HTML_LANG__` | `<html lang>` | `zh-CN` or `en`: the page's language (`?lang=` when valid, else the profile's `ui.lang`) |
| `__MAACPFS_THEME__` | `<html data-theme>` | `system`, `light` or `dark`: the profile's `ui.theme`, so the page never flashes in the other colours |
| `__MAACPFS_COLOR_SCHEME__` | `<meta name="color-scheme" content>` | `light dark` for `system`, else the theme (`light` or `dark`) |
| `__MAACPFS_TITLE__` | `<title>` | `<display name> · MaaCPFS`, or `MaaCPFS` for a profile without one; the script sets the view's title once it runs |
| `__MAACPFS_LANG__` | `<body data-lang>` | `zh` or `en`, the same language |
| `__MAACPFS_VIEW__` | `<body data-initial-view>` | `farm`, `battle`, `niuza` or `settings`, by the path; `farm` for `/<slug>/` |
| `__MAACPFS_NAME__` | `<body data-instance-name>` | the profile's display name, may be empty (the badge then shows the catalog's `selector.main`) |
| `__MAACPFS_PREFIX__` | `<body data-prefix>` | `/<slug>`; anything that does not match `^/[a-z0-9][a-z0-9_-]{0,31}$` counts as no prefix |
| `__MAACPFS_VERSION__` | `<body data-version>` | the server's version, the same text as `version` in `GET /api/state`; when the two differ (an update) the page sends its edits and loads itself again; empty turns that off |

`selector.html`, the user selector:

| Placeholder | Where | Value |
|---|---|---|
| `__MAACPFS_HTML_LANG__` | `<html lang>` | `zh-CN` or `en` (`?lang=`, else the first of Chinese and English in `Accept-Language`, else Chinese, DESIGN 12.3) |
| `__MAACPFS_TITLE__` | `<title>` | `<selector.title> · MaaCPFS` in that language |
| `__MAACPFS_LANG__` | `<body data-lang>` | `zh` or `en` |
| `__MAACPFS_INSTANCES__` | `<body data-instances>` | JSON array, the list in its order: `[{"slug", "name", "main"}]`, as `GET /api/instances` without the states; the boxes are drawn from it before the first answer |
| `__MAACPFS_STRINGS__` | `<body data-strings>` | JSON object: the catalog's UI strings (`i18n/<lang>.json`) of that language whose keys start with `selector.` or `timers.`, plus `msg.network_error` |
| `__MAACPFS_CAN_ADD__` | `<body data-can-add>` | `true` when users can be added from the page (the 添加用户 button shows at the right end of the top bar), else `false` |

The shell's own loading line and its line for browsers without JavaScript stand there in both languages; `<html lang>` shows one of them.

## Content-Security-Policy

The built output keeps to `default-src 'self'; img-src 'self' blob: data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`: no inline script, no `<style>` element and no `style=""` attribute in the shells or in the components (styles that change are set through the CSSOM, which the policy allows), no `{@html}`, no `eval`. Every text from the server or from prts.plus goes into the page as text.

## Requests

Every request other than `GET` and `HEAD` carries `X-MAA-WebUI: 1`, and `Content-Type: application/json` when it has a body (DESIGN 8). The header's name is one constant, `OWN_HEADER` in `src/lib/api.ts`.

A refused `PUT /api/config` with status 409 is a stale `rev` only when its `field` is absent or `rev`: the page then says the change was not applied. Any other 409 (`"field": "container.name"` during a run or a start or stop of the container) is shown as an error at that field. Either way the page takes the config again.

Fields the page reads that DESIGN 8 does not list:

- `GET /api/catalog`: `problems`, a list of texts, shown under MAA's versions in 软件更新 as `catalog: …`.
- `GET /api/versions`: `notes`, a list of texts, shown there as a warning list.
- `POST /api/queue/import`: `warnings`, a list of texts, shown after the import.
- `GET /api/niuza` and `POST /api/niuza/refresh`: `error`, why the event list could not be fetched, shown in 牛杂's line under its list (and after 刷新).
- `GET /api/webui`: in `eligible`, the values of the sentence that says why 更新到 is disabled: `tag`, `count`, `found`, `repo` (`webui.blocked.<reason>`), and `detail`, a text that names a reason the page has no sentence for (`webui.blocked.other`).
- `GET /api/screenshot.png`: an error answer is JSON `{"error", "code"}`; `code: container_off` draws the black screen.

Fields the server sends that the page does not read yet: `GET /api/state` `capabilities` (SPEC 5.5: `touch`, the actions of the device's kind; `device_power`; `core_patch`, 0 for MAA's own library and null when not known; `system`; `kind`).

## Source

```text
index.html, selector.html   the shells
src/main.ts, selector.ts    the two entries
src/app.css                 maa-webui's stylesheet, with the shells' two-language lines
src/lib/                    rules without the DOM (paths, prefix, schema, stages, weekdays, rebase, log, touch, copilot, …)
src/state/                  the stores: catalog, queue, config, run state (store.svelte.ts), toasts and dialogs (ui.svelte.ts)
src/components/             App, the top bar, log and screenshot panels, dialogs, the combobox
src/components/form/        the generic form and one component per field kind
src/components/views/       一键长草, 自动战斗 and 牛杂 (one component), 设置 (settings/: its rows and the 容器 section)
src/components/selector/    the user selector and its 添加用户 button and panel
tests/                      vitest, with the server's catalog (crates/maacpfs/catalog)
```

The documents (the task list, the config) are plain objects that the forms change in place, as in maa-webui; each store has a `gen` that counts its changes, and what a template shows of a document is derived from it. A form is built for one params object and built again where maa-webui built it again (another task, another tab, a reload), never while the user types in it.

## Differences from maa-webui's page

- The user selector lists the server's profiles, and its 添加用户 button in the top bar (DESIGN 12.3, 12.5) adds one.
- The scripts and the stylesheet are at `/static/` for every profile, under hashed names, not under each profile's prefix.
- The top bar is drawn by the script: before it runs, the shell shows only its loading line.
- After a goal of a 干员培养 entry changes, or a row of an ordered list moves with its ↑ / ↓ buttons, the focus stays on that control; maa-webui rebuilt the row and lost it in the second case.
- Alt+↑ / Alt+↓ on a task's name also shows that task's settings; maa-webui left the previously shown task's settings in the middle column.
- When the settings are taken from the server again, the output panel of an MAA update in 软件更新 starts again from the same line, so a 清空 there is forgotten.
- After a failed request for 作业 summaries the list is not drawn again; maa-webui kept asking while the request failed.
- 软件更新 shows the maa-cli version and 更新 maa-cli only when `GET /api/versions` names an installed maa-cli (`maa_cli` not empty): MaaCPFS has none and refuses the target `cli` (SPEC 4.4).
