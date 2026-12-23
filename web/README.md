# The page

The page of MaaCrossPlatform, written in Svelte 5 (runes) and TypeScript and built by Vite into static files that `maacpfs` carries inside itself. It is maa-webui's page written again: the same screens, fields, strings, look, keyboard and ARIA behaviour, against the same HTTP API (maa-webui's `docs/DESIGN.md`, section 8), plus the 添加用户 button of the user selector. Node is needed to build it, never to run it.

## Build and test

```sh
npm ci              # the pinned packages of package-lock.json
npm run build       # dist/
npm test            # vitest: the rules of src/lib and the stores, no browser
npm run check       # svelte-check, types of every .ts and .svelte file; warnings count as errors
```

`npm run dev` serves the page at `http://127.0.0.1:7180/` with the shells' values filled in for trying it out, and passes `/api` on to a running server and `/local/api` to the same server's origin:

| Variable | Default | Meaning |
|---|---|---|
| `MAACPFS_DEV_API` | `http://127.0.0.1:7100` | where `/api/…` goes; for one profile of a MaaCrossPlatform server, its prefix included (`http://127.0.0.1:7100/<slug>`) |
| `MAACPFS_DEV_PORT` | `7180` | the dev server's port |
| `MAACPFS_DEV_LANG` | `zh` | `zh` or `en` |

The dev page has no prefix; `/selector.html` is the user selector, `/login.html` the login, `/local.html` the local settings (with `#token=…`). A server that checks `Origin` must accept the dev server's address.

## What the build gives

```text
dist/index.html          the shell of one profile's page (a template: see below)
dist/selector.html       the shell of the user selector at / (a template)
dist/login.html          the shell of the login at /login (a template)
dist/local.html          the shell of the local settings at /local/ (a template)
dist/static/*.js, *.css  the scripts and the stylesheet, names with a content hash: they never change under one name
dist/static/icon.svg     the icon, under a fixed name
```

Everything under `dist/static/` is served at `/static/` for every profile alike; the shells are not served as files. The hashed files may be cached for good; the shells and the icon are best sent with `Cache-Control: no-cache`.

## URL scheme

| Path | |
|---|---|
| `/` | the user selector (`selector.html`). As the gateway does (DESIGN 12.3): with exactly one profile, a 302 to its `/<slug>/farm` (the query kept) unless `?list` is in the query |
| `/<slug>`, `/<slug>/` | 302 to `/<slug>/farm`, the query kept (the page also works there: it shows 一键长草 and keeps the address) |
| `/<slug>/farm`, `/battle`, `/niuza`, `/toolbox`, `/settings` | one profile's page (`index.html`), the first view by the path |
| `/<slug>/api/…` | that profile's API, DESIGN 8 |
| `/api/instances` | `GET` the selector's states, `POST` 添加用户 (DESIGN 12.5) |
| `/api/instances/enabled` | `POST` a box's timer switch (DESIGN 12.4) |
| `/login` | the login (`login.html`, SPEC 7), `?next=<path>` where it goes afterwards; a 302 to `next` when no login is needed |
| `/api/login`, `/api/logout`, `/api/session` | `POST {"password"}` (200 sets the session cookie, 401 `wrong_password`, 429 `too_many` with `retry_in` in seconds); `POST` ends the session; `GET {"password", "logged_in", "local"}` |
| `/local/` | the local settings (`local.html`, SPEC 4.3 and 6), for this machine only (403 from anywhere else) |
| `/local/api/…` | the local settings' API: `settings` (`GET`, `PUT`), `password`, `restart`, `profiles/<slug>/rename`, `profiles/<slug>` (`DELETE`); every request with `Authorization: Bearer <token>` |
| `/static/…` | `dist/static/` |

`?lang=zh` or `?lang=en` on a page's address picks its language over the stored one, as in maa-webui; 设置 → 界面设置 removes it from the address when the language is changed there. The selector's boxes carry a `?lang=` of its own address on to the profile's page (the first-run welcome's choice of language). The page builds every URL of a profile through `src/lib/prefix.ts` from `data-prefix`, except the server's own `/api/session`, `/api/logout` and `/login` (`request(…, {root: true})`); module imports and the stylesheet are absolute `/static/` paths. The name badge in the top bar links to `/?list` whenever the page has a prefix. The browser storage is `maa-webui.screenshot@<slug>` (the screenshot panel's state, DESIGN 11) and, in `sessionStorage` for its tab only, the local settings' token (`maacpfs.local-token`).

**Login (SPEC 7).** With a password set, a page asked for without a session gets a 302 to `/login?next=…` from the server; an API request gets 401 `{"code": "login"}`. Every request of the page and the selector goes through `src/lib/api.ts`, which on that answer sends the page to `/login?next=<path and query, encoded>` (`location.replace`, once) and still fails the request as before; the screenshot's own `fetch` asks it too (`followLogin`). Other 401s (`wrong_password`, the local settings' `token`) stay where they are. The event stream only errors; the state asked for then gets the 401. 退出登录 shows in the selector's top bar and in 设置 → 界面设置 when `GET /api/session` says `password: true` and `local: false`; it `POST`s `/api/logout` and goes to the login.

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
| `__MAACPFS_VIEW__` | `<body data-initial-view>` | `farm`, `battle`, `niuza`, `toolbox` or `settings`, by the path; `farm` for `/<slug>/` |
| `__MAACPFS_NAME__` | `<body data-instance-name>` | the profile's display name, may be empty (the badge then shows the catalog's `selector.main`) |
| `__MAACPFS_PREFIX__` | `<body data-prefix>` | `/<slug>`; anything that does not match `^/[a-z0-9][a-z0-9_-]{0,31}$` counts as no prefix |
| `__MAACPFS_VERSION__` | `<body data-version>` | the server's version, the same text as `version` in `GET /api/state`; when the two differ (an update) the page sends its edits and loads itself again; empty turns that off |
| `__MAACPFS_MULTI__` | `<body data-multi>` | `true` with 多用户模式 (the name badge links to the selector), `false` without it (no badge, no user's name in the title) |

`selector.html`, the user selector:

| Placeholder | Where | Value |
|---|---|---|
| `__MAACPFS_HTML_LANG__` | `<html lang>` | `zh-CN` or `en` (`?lang=`, else the machine's language of 设置 → 界面, `lang` in `server.json`, else the first of Chinese and English in `Accept-Language`, else Chinese, DESIGN 12.3) |
| `__MAACPFS_THEME__` | `<html data-theme>` | `system`, `light` or `dark`: the machine's theme of 设置 → 界面 (`theme` in `server.json`) |
| `__MAACPFS_COLOR_SCHEME__` | `<meta name="color-scheme" content>` | `light dark` for `system`, else the theme |
| `__MAACPFS_TITLE__` | `<title>` | `<selector.title> · MaaCPFS` in that language |
| `__MAACPFS_LANG__` | `<body data-lang>` | `zh` or `en` |
| `__MAACPFS_INSTANCES__` | `<body data-instances>` | JSON array, the list in its order: `[{"slug", "name", "main"}]`, as `GET /api/instances` without the states; the boxes are drawn from it before the first answer |
| `__MAACPFS_STRINGS__` | `<body data-strings>` | JSON object: the catalog's UI strings (`i18n/<lang>.json`) of that language whose keys start with `selector.` or `timers.`, plus `msg.network_error` |
| `__MAACPFS_CAN_ADD__` | `<body data-can-add>` | `true` when users can be added from the page (the 添加用户 button shows at the right end of the top bar), else `false` |

Without any profile the selector shows a short welcome in the boxes' place: the language (`?lang=`), the form of 添加用户 and a line on installing MaaCore from the new profile's 设置 → 更新设置.

`login.html`, the login:

| Placeholder | Where | Value |
|---|---|---|
| `__MAACPFS_HTML_LANG__` | `<html lang>` | `zh-CN` or `en`, as the selector's |
| `__MAACPFS_THEME__`, `__MAACPFS_COLOR_SCHEME__` | | as the selector's |
| `__MAACPFS_TITLE__` | `<title>` | `<login.title> · MaaCPFS` in that language |
| `__MAACPFS_LANG__` | `<body data-lang>` | `zh` or `en` |
| `__MAACPFS_STRINGS__` | `<body data-strings>` | JSON object: the catalog's strings whose keys start with `login.`, plus `msg.network_error` |
| `__MAACPFS_NEXT__` | `<body data-next>` | where to go after the login: a path of this server (not `//…`, not `/login…`), `/` otherwise; the page checks it again |

`local.html`, the local settings:

| Placeholder | Where | Value |
|---|---|---|
| `__MAACPFS_HTML_LANG__` | `<html lang>` | `zh-CN` or `en`, as the selector's |
| `__MAACPFS_THEME__`, `__MAACPFS_COLOR_SCHEME__` | | as the selector's |
| `__MAACPFS_TITLE__` | `<title>` | `<local.title> · MaaCPFS` in that language |
| `__MAACPFS_LANG__` | `<body data-lang>` | `zh` or `en` |
| `__MAACPFS_STRINGS__` | `<body data-strings>` | JSON object: the catalog's strings whose keys start with `local.` or `login.`, plus `msg.network_error` |
| `__MAACPFS_VERSION__` | `<body data-version>` | the server's version, shown at the foot |

The app opens the local settings as `/local/#token=<64 hex>`. The page takes the token from the fragment, keeps it in `sessionStorage` and takes it out of the address (`history.replaceState`); without one (or with a wrong one, 401 `token`) it says where to get it: the tray's 设置, or the file `local-token` in the data folder. A field is sent when it is changed (`PUT /local/api/settings`, its key alone; empty is `null`, the default), a refusal shows at its field (`field`); after an answer with `restart: true` a bar offers `POST /local/api/restart`, after which the page waits for `GET /api/session` to answer again (up to 30 s) and loads itself again. The page offers no quit (the app's tray has it). Its first section, 界面, sets `lang` (`zh`, `en`, or `null` for the browser's) and `theme` (`system`, `light`, `dark`) for the machine's own screens (the selector, the login, the local settings and the app's tray; each profile's page keeps its own 界面设置); those apply at once (`restart` stays false), the theme in place and a language by loading the page again. 用户 starts with 多用户模式 (`multi_user`, off by default, at once): off, `/` opens the one user's 一键长草 (made as 默认 at `/default` when there is none), 添加用户 is refused (409 `single_user`), and a profile's page shows no name badge (`data-multi="false"`); on, the user selector as before. The page calls this screen just 设置 (Settings), as the tray does; each profile's page has its own 设置 tab.

The shell's own loading line and its line for browsers without JavaScript stand there in both languages; `<html lang>` shows one of them.

## Content-Security-Policy

The built output keeps to `default-src 'self'; img-src 'self' blob: data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`: no inline script, no `<style>` element and no `style=""` attribute in the shells or in the components (styles that change are set through the CSSOM, which the policy allows), no `{@html}`, no `eval`. Every text from the server or from prts.plus goes into the page as text.

## Requests

Every request other than `GET` and `HEAD` carries `X-MAA-WebUI: 1`, and `Content-Type: application/json` when it has a body (DESIGN 8). The header's name is one constant, `OWN_HEADER` in `src/lib/api.ts`. The local settings add `Authorization: Bearer <token>` to theirs.

A refused `PUT /api/config` with status 409 is a stale `rev` only when its `field` is absent or `rev`: the page then says the change was not applied. Any other 409 (`"field": "container.name"` during a run or a start or stop of the container) is shown as an error at that field. Either way the page takes the config again.

Fields the page reads that DESIGN 8 does not list:

- `GET /api/catalog`: `problems`, a list of texts, shown under MAA's versions in 更新设置 as `catalog: …`.
- `GET /api/versions`: `notes`, a list of texts, shown there as a warning list.
- `POST /api/queue/import`: `warnings`, a list of texts, shown after the import.
- `GET /api/niuza` and `POST /api/niuza/refresh`: `error`, why the event list could not be fetched, shown in 牛杂's line under its list (and after 刷新).
- `GET /api/webui`: in `eligible`, the values of the sentence that says why 更新到 is disabled: `tag`, `count`, `found`, `repo` (`webui.blocked.<reason>`), and `detail`, a text that names a reason the page has no sentence for (`webui.blocked.other`).
- `GET /api/screenshot.png`: an error answer is JSON `{"error", "code"}`; `code: container_off` draws the black screen.

Fields the server sends that the page does not read yet: `GET /api/state` `capabilities` (SPEC 5.5: `touch`, the actions of the device's kind; `device_power`; `core_patch`, 0 for MAA's own library and null when not known; `system`; `kind`).

## Source

```text
index.html, selector.html   the shells; login.html, local.html too
src/main.ts, selector.ts    the entries; src/login.ts, local.ts too
src/app.css                 maa-webui's stylesheet, with the shells' two-language lines
src/lib/                    rules without the DOM (paths, prefix, schema, stages, weekdays, rebase, log, touch, copilot, …)
src/state/                  the stores: catalog, queue, config, run state (store.svelte.ts), toasts and dialogs (ui.svelte.ts)
src/components/             App, the top bar, log and screenshot panels, dialogs, the combobox
src/components/form/        the generic form and one component per field kind
src/components/views/       一键长草, 自动战斗 and 牛杂 (one component), 设置 (settings/: its rows and the 容器 section)
src/components/selector/    the user selector, its 添加用户 button and panel, and the first run's welcome
src/components/login/       the login page
src/components/local/       the local settings: their sections, the password fields
tests/                      vitest, with the server's catalog (crates/maacpfs/catalog)
```

The documents (the task list, the config) are plain objects that the forms change in place, as in maa-webui; each store has a `gen` that counts its changes, and what a template shows of a document is derived from it. A form is built for one params object and built again where maa-webui built it again (another task, another tab, a reload), never while the user types in it.

## Differences from maa-webui's page

- The user selector lists the server's profiles, and its 添加用户 button in the top bar (DESIGN 12.3, 12.5) adds one. Without any profile it shows a welcome instead.
- The login, 退出登录 and the local settings are MaaCrossPlatform's own (SPEC 6, 7).
- The scripts and the stylesheet are at `/static/` for every profile, under hashed names, not under each profile's prefix.
- The top bar is drawn by the script: before it runs, the shell shows only its loading line.
- After a goal of a 干员培养 entry changes, or a row of an ordered list moves with its ↑ / ↓ buttons, the focus stays on that control; maa-webui rebuilt the row and lost it in the second case.
- Alt+↑ / Alt+↓ on a task's name also shows that task's settings; maa-webui left the previously shown task's settings in the middle column.
- When the settings are taken from the server again, the output panel of an MAA update in 更新设置 starts again from the same line, so a 清空 there is forgotten.
- 小工具 (公招识别, 干员识别, 仓库识别 with their results and exports), 候选关卡, the choice of a base plan file and 任务出错时跳过 are not in maa-webui.
- 牛杂 starts the entries that spend something in the game (活动商店, 绿票商店, 黄票商店, 生息演算商店, 自动提升潜能, 缺口材料合成) at once, as MAA's GUI does; maa-webui asks first.
- After a failed request for 作业 summaries the list is not drawn again; maa-webui kept asking while the request failed.
- 更新设置 shows the maa-cli version and 更新 maa-cli only when `GET /api/versions` names an installed maa-cli (`maa_cli` not empty): MaaCrossPlatform has none and refuses the target `cli` (SPEC 4.4).
