# MaaCrossPlatform: specification

The design of MaaCrossPlatform, and the contract between its parts: change it first, then the code. The repository, the program and its files are named MaaCPFS, for "cross-platform full stack": a local server, an app and a remote web page, not a web front end alone. It is not made by the MAA team.

It takes over the functions of [maa-webui](https://github.com/gypsyzz/maa-webui), whose `docs/DESIGN.md` describes them in detail; "DESIGN" below means that file, "today" means maa-webui 0.2.2. Section 14 says what is built.

## 1. What it is

One program for Windows, macOS and Linux, in a new repository, that does what today's maa-webui does, built directly on the MaaCore library, without maa-cli. It has three faces, the way Transmission has a daemon, a desktop client and a web page:

- a **local server** on the machine that reaches the game: it owns the settings, the timers, the log and MaaCore;
- an **app** on that same machine: a window and a tray icon, the first-run setup, and the settings that must never be reachable from the network;
- the **remote web UI**: today's page, served by the server to any browser that is allowed to reach it.

Fixed points:

1. MaaCore is MAA's, with a small patch of ours that is put on every MAA release again and never becomes a separate MaaCore (section 9). The program also works with MaaCore exactly as MAA publishes it, then without the functions the patch adds.
2. Same functions as today's web UI. Parity with the Windows GUI is not the goal.
3. Every connection method MAA supports: emulators on Windows, PlayCover and emulators on macOS, Docker and Waydroid on Linux, a real device over adb, and the game's Windows client.
4. Code may be taken from MAA's repositories (the main one with the Windows GUI, and the Mac GUI), with credit (section 10).
5. A new project with its own repository. maa-webui stays what it is, for Linux and on maa-cli, until this one can take over (section 13).
6. Rust with Tauri. Linux first, then Windows, then macOS.

Not in this specification: changes to MaaCore beyond section 9, features the Windows GUI has and today's web UI does not, a server that runs on the phone itself (MAA does publish MaaCore for Android, so it stays possible), user accounts, and opening the page to the internet.

## 2. Parts

```text
                    browser on a phone or another computer
                                   │  HTTP (LAN, VPN)
┌──────────── the machine that reaches the game ────────────────────────────┐
│  app (window + tray) ── HTTP, loopback ──►  server  ── one worker per run ─┼─► MaaCore ─► device
│        local-only settings ───────────────►    │                           │
│                                                └── adb, emulator, Docker ──┼─► device
└────────────────────────────────────────────────────────────────────────────┘
```

| Part | What it is | Lives |
|---|---|---|
| Server | one long-running process for all profiles: HTTP API, the page's files, store, scheduler, log, updates, device start and stop | always, also without the app (headless Linux) |
| Worker | a short-lived process that loads MaaCore, runs one list of tasks and reports every MaaCore callback | one per run |
| App | a window on the same page plus a tray icon; starts the server when none answers; holds the local-only settings screens | while the user is logged in; optional |
| Page | written again in Svelte with TypeScript, with the screens and functions of maa-webui's page (11) | in any browser |

The parts meet only at two contracts: the HTTP API (section 8 of maa-webui's `docs/DESIGN.md`, plus the additions in 4.3) and the worker protocol (3.2). Any part can later be rewritten in another language without touching the others.

MaaCore is never loaded into the server. Reasons: a crash in MaaCore must not take the server down; MaaCore and its OCR models hold several hundred MB that should be freed after a run; its user folder, resources and static options are set once per process, and profiles differ in them; and pausing a run means freezing a process.

## 3. Worker

### 3.1 What it does with MaaCore

MaaCore's public interface is 26 C functions on Linux (`AsstCaller.h`; Windows adds the two window functions). In order:

1. Load the library from the installed MaaCore folder: the patched one when it is there and belongs to this version (section 9), else MAA's own (`MaaCore.dll`, `libMaaCore.dylib`, `libMaaCore.so`). On Linux with `RTLD_DEEPBIND`, so that its libraries call each other and not the ones the app's window brings into the program: MaaCore's OpenCV and the window have different versions of libjpeg, and up to 0.1.7 every battle in the app ended with a crash when the picture of its map was saved.
2. `AsstSetUserDir` (the profile's `state/`, where MaaCore writes `debug/asst.log`), `AsstSetStaticOption` (OCR on the CPU or a GPU).
3. `AsstLoadResource` once per resource layer, in this order: the installed resource; the hot update (MaaResource); the tasks MAA's server changes between releases; for clients other than Official and Bilibili, `global/<client>` of each; with PlayCover, `platform_diff/iOS` of each (as the Mac GUI does), with the PC client `platform_diff/PC` (as the Windows GUI does) and, for the PC client of a client other than Official and Bilibili, then `platform_diff/PC/global/<client>` of each (as the Windows GUI does since MAA #19825); last, the web UI's own generated task files (the longer waits, the permit reading, the mail's popup, and the support list's swipes, section 8). The tasks of our crafting code are not among them: the patched library adds them itself when one of its tasks starts (9.2).
4. `AsstSetConnectionExtras` for the MuMu and LDPlayer screenshot modes, when set.
5. `AsstCreateEx` with the callback; `AsstSetInstanceOption` for touch mode (MaaCore's own spelling: `adb`, `minitouch`, `maatouch`), deployment with pause, ADB Lite, kill adb on exit, client type.
6. `AsstAppendTask` per task. Before the connection, as maa-cli does it: a task MaaCore refuses ends the run before the device is touched. A task of our crafting code (a `Custom` task with `maacpfs` in its params, 9.2) is refused here when the library has no patch: MAA's own would take it for its own crafting, which crafts what the game says is missing.
7. Connect: `AsstAsyncConnect(adb path, address, config)`, or on Windows `AsstAsyncAttachWindow(window, screenshot method, mouse method, keyboard method)`.
8. `AsstStart`, wait until `AsstRunning` says no.
9. `AsstStop`, also when told to; `AsstDestroy`; exit.

The web UI's own files loading last is new (maa-cli loads its user resource before the client folders). It should let the longer waits also apply where a client folder sets a step today; to be confirmed on a non-Official client.

One more process loads MaaCore: the OCR test (3.4).

### 3.2 Protocol

The server starts `maacpfs worker <run file>`. The run file (JSON, written per run, removed after) holds everything from 3.1: folders, options, the connection, and the tasks as `{"id", "type", "params"}`.

Messages travel on a channel of their own: a loopback connection the server opens for that run, with a one-time token from the run file. The worker's stdout and stderr stay plain text and go to the log as today, because MaaCore prints there.

| Worker → server | Meaning |
|---|---|
| `{"t": "hello", "token": ""}` | the first message; whoever does not know the token is sent away |
| `{"t": "ready", "core": "v6.24.0-beta.1", "patch": 1, "level": 5}` | library and resources loaded; `patch` is the number of our patch, 0 with MAA's own library; `level` is what our library can do (9.2), its patch number for our libraries of v6.23.5, 0 with MAA's own |
| `{"t": "appended", "id": "k3f9a1", "task_id": 3}` | MaaCore's number for a task of the list |
| `{"t": "connected", "uuid": ""}` | connected; when it fails, `failed` comes instead |
| `{"t": "no_connection"}` | the device does not answer and the plan's `reconnects` allow another try; the worker waits for `go_on` |
| `{"t": "tasks_ended"}` | the tasks have ended and the plan (or `finish`) says to `hold`; the worker waits for `go_on` before `after` |
| `{"t": "failed", "why": ""}` | something before the start failed; the exit code says which step |
| `{"t": "msg", "code": 10002, "details": {…}}` | every MaaCore callback, its JSON untouched |
| `{"t": "image", "png": "<base64>"}` | answer to `screencap`; `null` without a picture |
| `{"t": "end", "ok": true}` | all done, MaaCore's instance destroyed, about to exit |

A message is with the system before the callback returns, so the last ones before a crash of MaaCore still arrive.

| Server → worker | Meaning |
|---|---|
| `{"cmd": "go"}` | begin. Sent once the server has the worker's process under control, so nothing it starts can escape a stop or a pause |
| `{"cmd": "stop"}` | `AsstStop`, then exit |
| `{"cmd": "go_on"}` | the answer to `no_connection` and `tasks_ended` |
| `{"cmd": "finish", "hold": false, "after": true}` | end the tasks as if the list were done (the time limit of a run); `after` then follows, or not |
| `{"cmd": "screencap"}`, `{"cmd": "click", "x": 0, "y": 0}` | for devices without adb (5.4). In a run, `screencap` gives MaaCore's latest picture; in a view, a new one |

Exit codes: 0 all tasks completed; 1 a task ended with an error; 2 no connection; 3 library, resource or a task refused; 4 stopped; 5 no server.

- **Stop:** `stop`, and after 20 s the worker and everything it started are killed (process group on Linux and macOS, a Job Object on Windows).
- **Pause** (DESIGN 9.8, unchanged for the page): the worker's whole process tree is frozen, by SIGSTOP to its group on Linux and macOS and by suspending every process of its Job Object on Windows; 5 minutes at most, then it continues by itself.
- **Orphans:** a worker whose channel closes stops MaaCore and ends itself with everything it started, after 20 s by force; a frozen worker whose server dies is ended by the system (Linux and macOS send SIGHUP and SIGCONT to a stopped group that has lost its parent). On Windows the job object ends it with the server. This replaces `lockhold.py` and systemd's `KillMode`.
- **Views:** started with `"mode": "view"` a worker connects, runs nothing, and only answers `screencap` and `click` (5.4).

### 3.3 What takes maa-cli's place

| maa-cli did | Now |
|---|---|
| `maa run` with a profile file and a task file | worker and run file |
| copied `client_type` into StartUp, Fight and CloseDown; made a relative base plan file absolute | the renderer; it also names the `server` for the reports of Fight and Recruit, as maa-cli does on its main branch |
| printed one line per callback (`Fight Start`, `Recruit Completed`) | the server writes the lines from the callbacks: first with the same wording, so the log does not change, except that a finished 仓库识别 or 干员识别 gives one line instead of its whole result as JSON (4.2); the Chinese GUI wording of the parked `gui-log` branch becomes a second set of texts, no parser needed |
| stdout read for depot stock, drops and the end of a base shift; `asst.log` read for the recruitment permits | the same facts taken from the callback JSON (`SubTaskExtraInfo` and the task chain messages) |
| `maa install`, `maa update` | the server's own updater (4.4) |
| `maa hot-update`, and the changed tasks fetched before a run | the server's own updater (4.4) |
| sent the drop reports (企鹅物流, 一图流): MaaCore only writes them and hands them over with `ReportRequest` | the server sends them, beside the run |
| `maa self update` | gone |
| decided which task types exist | MaaCore decides: a type it does not know is refused by `AsstAppendTask`, reported as a clear error. Types maa-cli 0.7.8 lacks (卫戍协议) become possible, though adding them is outside this specification |
| its Waydroid preset | already replaced in 0.2.x |
| carried the preload library into MaaCore's process | gone, with the library (section 9) |

### 3.4 The OCR test

测试 OCR 兼容性 of 设置 → 性能设置, as MAA's GUI has it since v6.24.0-beta.1 (its `OcrCompatTestService.cs`). `POST /api/ocr-test` of a profile starts the hidden command `maacpfs ocr-test <request file>` (`crate::ocrtest::child`), a process of its own in a process group of its own, because a graphics card or its driver may hang or crash there; after 60 s (MAA's limit) it is ended with everything it started. It loads the library a run would load, with its own user folder under `cache/ocr-test-*` (removed after, or by the next test), sets the GPU of the profile's saved settings (`AsstSetStaticOption`), and calls MaaCore's `AsstEvalOcr` with the last resource folder that has `ocr_compat/cases.json` and the models (`PaddleOCR`), the pictures for the profile's client type and, for a client other than Official and Bilibili, that client's models. It prints each of MaaCore's answers as a line of JSON and ends as a worker does (`worker::leave`); the server judges them as MAA's GUI does (`ocrtest::report`: `passed`, `recognition_failed`, `fallback_to_cpu`, `crashed`, `timed_out`, `setup_error`, `not_available`) and answers the page with the verdict, the backends asked for and used, and each picture. A MaaCore without the pictures in its resource or without `AsstEvalOcr` (before v6.24.0-beta.1) gives `not_available`. The test needs no idle profile and may run beside a run, as in MAA; one at a time for the server; it holds the installation lock's shared side, so it is refused while an update runs, and no update starts while it runs (`server/ocr.rs`; `docs/logic/run.md`, R43, R44).

## 4. Server

### 4.1 Profiles

One server holds every profile (today: one process per instance plus a gateway). The addresses stay as the gateway has them: `/` lists the profiles, `/<slug>/` is one. Each profile keeps what an instance has today: `config.json`, `queue.json`, `state.json`, `depot.json`, `permits.json`, logs, 作业, its own timers and timer switch, one run at a time. Profiles run side by side, each with its own worker. The installation lock becomes a lock inside the server: runs share it, an update of MaaCore or the resources takes it alone. Two profiles on one device stay possible and unguarded, as today.

**Adding a profile** works as maa-webui's 添加用户 on the gateway's page (its DESIGN 12.5): the selector sends a display name alone (1 to 40 printable characters, none shown already in any letter case), and the server picks the folder name: the name with its Chinese characters as pinyin without tones (`ü` as `v`), in lower case with `-` for spaces, at most 32 characters; when that is taken, the smallest number from 2 that makes it free; when nothing is left (kana, emoji), `user<N>`. At most 32 profiles. maa-webui ran pypinyin, which knows phrases; MaaCrossPlatform uses the `pinyin` crate, which reads each character alone, so a character with several readings takes its first (重庆 gives `zhongqing`, pypinyin `chongqing`). That only names a folder, and migrated profiles keep theirs. The new profile has the default settings and list; its device is set in its own 设置. Renaming and removing are local (4.3). The selector lists them in the order of 设置 → 用户 (`order` in `server.json`, slugs; the user's choice, 2026-12-23; one added later comes last); without one, the main profile (`main`, as `migrate` sets it) first, then the others in the order they were added, as the gateway did by port.

### 4.2 Folders

| | Data folder |
|---|---|
| Linux | `$XDG_DATA_HOME/maacpfs`, else `~/.local/share/maacpfs` |
| Windows | `%LOCALAPPDATA%\MaaCPFS\data`, beside the program the installer puts in `%LOCALAPPDATA%\MaaCPFS`; a `data` folder beside the program wins when present (the portable zip, as MAA itself) |
| macOS | `~/Library/Application Support/MaaCPFS` |

```text
server.json            local-only settings: host, port, allowed_hosts, main (the profile listed first), lang and theme (the machine's own screens, 6), multi_user (6), activity_url, copilot_url, stage_table_urls, docker, waydroid, systemd_run, containers (a profile's default container), remote access, password hash, per profile the device's start and stop
profiles/<slug>/       as an instance's data/ today, plus profile.json (display name, when added); state/ is MaaCore's user folder, generated/ the layer of our task files (generated/resource/…), files/infrast/ the plan files of 基建换班 named without a folder
core/<version>/        MaaCore and its resource, as unpacked from MAA's release, and beside MAA's library our patched one under another name (libMaaCore.maacpfs.so, MaaCore.maacpfs.dll, libMaaCore.maacpfs.dylib), since MAA's libraries find each other in their own folder; core/current is a text file naming the version folder in use
hot/                   MaaResource
cache/                 activity list, stage table, release checks; cache/changed/ the tasks MAA's server changes between releases
adb/                   Google's platform tools, only when downloaded on request
```

**Size limits.** Nothing in the data folder grows without end; each of a profile's two logs stays under 128 MB:

- `profiles/<slug>/logs/YYYY-MM-DD.log`, the run log: kept 3 days (today and the two before), and at most 128 MB per profile in all, the oldest days removed first, checked when a day's file is opened and as it grows. When today's file alone reaches 128 MB it stops with one line saying so; the page's live log goes on. The lines of a scan are one line per finished scan (3.3), which keeps a day well below that: maa-webui's day files were 20 to 120 KB, except on days with 仓库识别 or 干员识别, whose JSON maa-cli printed in full (52 MB on one day).
- `state/debug/asst.log`, MaaCore's own: MaaCore keeps it and one older copy of up to 64 MB each, so 128 MB.
- `core/`: the version in use and the one before, for going back; older ones are removed after an update. A downloaded package is removed once it is unpacked (maa-cli keeps every package it ever downloaded: 20 of them, 4.5 GB, on the machine where this was written).

### 4.3 HTTP API

Everything in DESIGN section 8 stays, path by path, under `/<slug>/api/…`. Additions:

- **GET and POST are the only methods** (the user's choice, 2026-12-25, from 0.1.15): GET reads and changes nothing, POST is everything else. What DESIGN has as `PUT /api/config` and `PUT /api/queue` is `POST` on the same paths with the same bodies and answers; likewise `POST /local/api/settings`, and a profile is removed with `POST /local/api/profiles/<slug>/remove`. A PUT there is answered 405, and the address the DELETE had is gone (404). Here the requests differ from maa-webui's.
- `GET /api/state` gains `capabilities` (5.5).
- `GET /api/instances` (the gateway's list), `POST /api/instances` (添加用户, 4.1) and `POST /api/instances/enabled` are answered by the server itself, with the gateway's bodies, codes and errors.
- `/local/api/…`: profiles (rename, remove, their order), each profile's device start and stop, adb location, emulator folders, remote access, password, quit. Accepted only from the loopback address and with the app's token (a random value in a file only the user can read). Nothing under it is reachable from the remote page. This keeps the standing rule that commands, container names and paths are never settable through the page. The token is `<data>/local-token` (64 hex characters, mode 0600, made at the first start), sent as `Authorization: Bearer <token>`; the request must come from a loopback address with a loopback Host, and the usual guards apply (`X-MAA-WebUI: 1` on changes). Built so far: `GET`/`PUT /local/api/settings` (the keys of `server.json` but the password's hash, the machine's LAN addresses, whether the server listens beyond loopback; a `PUT` checks each key and writes `server.json`, which the server takes at its next start: `restart` says whether anything changed), `POST /local/api/password` (`{"password": "…"}` or `null`; at once, and every browser logs in again), `POST /local/api/profiles/<slug>/rename`, `DELETE /local/api/profiles/<slug>` (the folder goes to `removed/<slug>-<time>/`, refused during a run) and `POST /local/api/quit`.

The request guards of today (Host, Origin, the own header `X-MAA-WebUI: 1`, JSON bodies, `Sec-Fetch-Site`) and the security headers stay as they are, the header's name included: the same page and the same requests then work against both servers, which the comparison test needs. Accepted hosts: the bound address with its port, the loopback names, and `allowed_hosts` in `server.json`.

### 4.4 Updates of MaaCore and the resources

- **MaaCore:** the version from `https://api.maa.plus/MaaAssistantArknights/api/version/stable.json`, or the release in `core-patch/base` while that stable version is older than it, as it is while the base is one of MAA's pre-releases (0.1.18-beta.1 on v6.24.0-beta.1; the user's choice, 2026-12-29; 0.1.18 is on the stable v6.24.0); later pre-releases are not followed, and a line in the log says when the base is taken instead of the stable version (`update::wanted`). The package for this system from MAA's release (`MAA-<v>-win-x64.zip`, `-win-arm64.zip`, `-macos-runtime-universal.zip`, `-linux-x86_64.tar.gz`, `-linux-aarch64.tar.gz`; 190 to 280 MiB each in v6.23.5), its SHA-256 checked against the digest GitHub reports, unpacked into `core/<version>/`, then `core/current` switched. The previous version stays for going back. Mirrors as in MAA's own updaters.
- **The patched library** for that version and system, about 4 MB, from this project's releases, checked by digest and laid beside MAA's own (9.4): the release `maacore-<version>` holds `MaaCore-<version>-maacpfs-<system>.gz` (`linux-x86_64`, `linux-aarch64`, `win-x64`, `win-arm64`, `macos-universal`), gzipped, put there by `.github/workflows/core.yml` with `publish`. The SHA-256 of MAA's package and of ours is the `digest` GitHub's release API reports for the asset; without one nothing is installed. The package is unpacked into `core/<version>.partial/` and renamed when complete, so a version folder that exists is whole; an update that finds it unpacked does not download it again. While a patched library is in use, a new version without a library of ours is not installed, however old the version in use gets, and nothing of it is downloaded: it is noted as waiting (`core/waiting`), and 更新设置 offers MAA's own library (9.4; until 0.1.12 the update waited a day and then went ahead with MAA's own). Kept: the version in use and the one before it; older ones and anything cut short are removed.
- **Where from:** `update_sources` in `server.json` may change each address (`maa_api`, `github_api`, `maa_repo`, `own_repo`, `resource_zip`, `resource_version`, `platform_tools`), for mirrors and for the tests' stand-ins.
- **Resources:** MaaResource as GitHub's archive of its main branch, downloaded when its `resource/version.json` (read from raw.githubusercontent.com) is newer than the one in `hot/`, as MAA's Windows GUI does, unpacked beside it and swapped in whole (no git needed). MAA's changed tasks: the six `tasks.json` files maa-cli fetches from `<maa_api>/resource/…`, by ETag, into `cache/changed/resource/`; by `hot-update`, and before a run when the last fetch is more than 10 minutes old (maa-cli's interval), a failure being one warning line while the files from before are used. A run does not wait long for it (the user's choice, 2026-12-24): 10 s for each file and one more try, and the first file without an answer in both ends the fetch, so a server that does not answer costs a run about 20 s.
- The page's buttons, the daily automatic update, the label in the top row and their rules stay as they are. Only what happens behind `POST /api/update` changes: `cli` disappears as a target.
- **adb on Windows and macOS:** 更新 MaaCore and 全部更新 download Google's platform-tools into `tools/platform-tools/` once, when there is no adb on the PATH (MAA's GUI fetches the same; a failure is only a warning). MaaCore's run, the connection test and the screenshot panel use the connection's adb when a path is set there, and only that; for the plain `adb`, the PATH's, else that one. On Windows the server starts the adb server itself before a run, so that it is not in the worker's job object (section 15).
- 更新 MaaCore also installs the resources (MaaResource and the changed tasks) when none are installed yet, as MAA's own installer comes with them: without them every task added since MaaCore's release is missing (an event's mini-game in 牛杂, seen 2026-12-22).

### 4.5 Scheduler, store, catalog, 牛杂, 自动战斗, stages, drops

Same behaviour as in maa-webui. They do not touch maa-cli today, apart from the points in 3.3.

## 5. Connections

### 5.1 Kinds

| Kind | Systems | What it is | MaaCore call |
|---|---|---|---|
| `adb` | all | anything that speaks adb: emulators, Docker (Redroid), Waydroid, AVD, a real device by cable or Wi-Fi | `AsstAsyncConnect` |
| `playcover` | macOS, Apple Silicon | the iOS game under PlayCover with MaaTools switched on; touch mode `MacPlayTools`, address `localhost:<port>` | `AsstAsyncConnect` |
| `window` | Windows | the game's own Windows client, by its window | `AsstAsyncAttachWindow` |

### 5.2 Settings per kind

**`adb`**
- Address, adb location, touch mode (`minitouch`, `maatouch`, `adb`), ADB Lite, kill adb on exit, deployment with pause: as today. MaaFwAdb, which MAA took out with v6.24.0-beta.1, is gone: a stored one becomes MaaTouch, the default, when the settings are loaded. As MAA's GUI since that release, the page warns when ADB Input is chosen and when MaaTouch is chosen with the config LDPlayer, and choosing LDPlayer while MaaTouch is set asks whether to switch to Minitouch (`web/src/lib/device.ts`).
- Connection config: the names of MaaCore's own `resource/config.json` (18 in v6.23.5), offered per system as MAA's GUIs offer them. Windows: General, BlueStacks, MuMuEmulator12, MuMuArm, LDPlayer, Androws, AVD, Nox, XYAZ, WSA, Compatible, SecondResolution, GeneralWithoutScreencapErr. macOS: CompatMac, Compatible. Linux: General, CompatPOSIXShell, Waydroid.
- Windows extras, as in the GUI: MuMu 截图增强 (install folder, instance number, bridge mode) and 雷电截图增强 (install folder, instance number, process id), passed with `AsstSetConnectionExtras`.
- In the profile's `config.json`, section `emulator`: `mumu_extras`, `mumu_path`, `mumu_bridge`, `mumu_index`, `mumu_arm` (below), `ld_extras`, `ld_path`, `ld_index` (null: from the address). MaaCore gets them as MAA's GUI passes them: MuMu `{path, touch, client_type[, index with the bridge]}`, where `touch` is `mumu_touch` (启用 MuMu 触控增强), which also sets the touch mode `MumuExtras`, LDPlayer `{path, index, pid}` with the process id from `ldconsole list2`. `server/emulator.rs` holds MAA's tables (process names, adb places, usual addresses, the instance number from an address, the consoles that stop an instance), as plain functions tested on every system.
- **Find it for me** (Windows, `GET /api/emulators`): the running emulator by its process name (`HD-Player`, `dnplayer`, `Nox`, `MuMuPlayer`, `MuMuNxDevice`, `MEmu`), its own adb beside it, the addresses from `adb devices`, else the GUI's list of usual ports per emulator. BlueStacks under Hyper-V: the port read from `bluestacks.conf` at every start. 应用宝 (Androws) by its installation in the registry, as its process runs as administrator. MuMu on Windows ARM (`nemux-shell-winui`) by the address in its instance's `state.json`, looked up again for every connection, because it changes when the instance starts (`emulator::current_address`). An address picked from this list keeps the number of its instance beside it (`emulator.mumu_arm`: `{"index", "address"}`, null otherwise; it counts while the connection has that address): that instance is followed and no other is used in its place, as two users may have one each. For an address typed by hand the only running instance is taken, as MAA's GUI does; with several the stored address counts. Under 应用宝, which is listed whenever it is installed, only its own usual address shows, and not when another emulator found has it: every adb lists the devices of all.
- **ARPS** (every system, MaaCore's own connection config for real phones with Android 12 or later): the profile's section `arps` holds `power_on`, `keep_on` and `exit` (`restore_previous`, `keep_on`, `turn_off`), passed as the extras `ARPS`. When MaaCore reports another way of taking screenshots the run ends with the reason, as in MAA's GUI. Not tried on a phone yet.
- **No connection:** as MAA's GUI does, the server tries `adb disconnect`, then `connection.adb_restart` (`kill-server`, `start-server`), then `connection.adb_hard_restart` (the adb processes ended by force), each followed by one more try of MaaCore. The adb server is left alone while another account's run uses it.
- adb itself: the emulator's own when found; else one on `PATH`; else Google's platform tools, downloaded when the user asks (the GUI's 强制替换 ADB).

**`playcover`**
- Screenshot mode as in the Mac GUI: 系统屏幕捕捉 (config `MacSCK`, needs the system's screen recording permission), 优化加速模式 (`MacBGR`), 默认兼容模式.
- Requirements are MAA's: the PlayCover fork with MaaTools, and the game window neither minimised, full screen nor on another display in the screen-capture mode.

**`window`**
- Screenshot method (FramePool, PrintWindow, ScreenDC, DesktopDup of the window), mouse method (Seize, SendMessage with cursor position, SendMessage with window position), keyboard method (Seize, SendMessage, PostMessage): the choices and numbers of the Windows GUI.
- The server must run in the logged-in desktop session, never as a Windows service.
- 启动设置 for this client: `window.start` (PC 客户端连接失败时尝试启动客户端), `window.program`, `window.args` and `window.wait_seconds`, as MAA's GUI has them. For the list and 开始唤醒 the program is started when the window is not found, and the window waited for (7 s and 5 more on a real PC, 2026-12-23).
- `window.mute` (任务运行时游戏静音): the game's sessions in the volume mixer are muted during a run and get back what they had before a task or 完成后 closes the game (`mute.rs`).
- AnchoredTouch moves the pointer after all, to 10 pixels from a corner of the screen, where the game over the whole screen draws its own over 返回; `pointer.rs` sends it back from there during a run (found on a PC, 2026-12-23).
- 干员识别, 仓库识别 and with it 库存合成 do not work on this client: MaaCore's pictures are the mobile game's.
- As built (M5): the connection preset `PC`, offered on Windows; the profile's section `window` holds `screencap`, `mouse` and `keyboard` by MaaCore's numbers, by default FramePool (WGC, 2), AnchoredTouch (1024) and SendMessage (2). The GUI's defaults, PrintWindow (16) and PostMessage with the window's position (256, which forces PrintWindow), do not work on the client as it is: tried on a real PC on 2026-12-22 (CN client, 1920x1080 without a border), it ignores those clicks, and PrintWindow does not see its announcement, which is another window. FramePool works with AnchoredTouch, also while another window covers the game (the first click brings the game to the front). ScreenDC (32) works with AnchoredTouch, with PostMessage at the cursor's position (64) and with Seize (1), which takes the pointer, but it copies the screen: covered, it sees the window on top (0.1.3 had it as the default). DesktopDup was not tried. 开始唤醒 is sent with `start_game_enabled: false`: MaaCore cannot start this client. 退出明日方舟 works. MaaCore loads `MaaWin32ControlUnit.dll` by name, so the worker names MaaCore's folder with `SetDllDirectoryW` first. Before a run the window is found by its exact title for the client type (明日方舟, Arknights, アークナイツ, 명일방주) and the class of a Unity game's window (`UnityWndClass`: the JP launcher's window has the same title), and MaaCrossPlatform must run as administrator, as MAA's GUI asks. 以管理员身份重启 (`POST /api/restart-elevated`, from this machine only, not during a run; 409 `elevated` when it has them already) starts the app again with those rights (`ShellExecuteW` `runas`; Windows asks the user) with `--after=<pid>`, `--data=<folder>` and `--hidden`, and ends this one once the permission is given; `capabilities.elevation` is `has`, `can`, `cannot` or null. With the rights the page's top bar has the mark 管理员 behind the name and the user's name (the user's wish, 2026-12-25; on a phone's width a small shield on the icon's corner instead, so that the row stays as it is) and the app's main window the title `MaaCPFS (管理员)`, as the title of MAA's GUI (0.1.15); nothing marks their absence. Without the rights 一键长草 and 设置 say that the PC client cannot be connected; on another device, where nobody can answer Windows' question, that it must be restarted on the computer itself. Without them the run ends with the reason before MaaCore starts. The connection test checks both. The screenshot panel answers that it is not available for this kind yet (5.4's view worker is not built).

### 5.3 Starting and stopping the device

What 退出容器 and the container settings do today for Docker and Waydroid, widened. All of it is set in the app only (4.3).

| Device | Start | Stop |
|---|---|---|
| Docker container (Linux) | as today | as today |
| Waydroid (Linux) | as today | as today |
| Windows emulator | program or shortcut, extra arguments, seconds to wait (the GUI's 启动设置) | per emulator, as the GUI does: MuMu `MuMuManager api -v <n> shutdown_player`, LDPlayer console `quit --index <n>`, Nox and 逍遥 through their consoles, BlueStacks by window or port; else the process that owns the adb port |
| PlayCover game (macOS) | open its app from PlayCover's folder, as the Mac GUI does, before a run with 开始唤醒 and 是否启动客户端, then wait up to 90 s for MaaTools | MaaTools `TERM` (MaaCore's own, for 退出 明日方舟) |
| Mac emulator | `open` the app of 设置 → 启动设置, with its arguments | SIGTERM to the processes of that app (no permission needed, unlike Apple Events) |
| Real device, the Windows client | none | none |

**Per system** (the user's choice, 2026-12-23): 设置 → 容器 is there on Linux only, and a container named in a config or in `server.json` counts for nothing on Windows and macOS. Recommended are an emulator or the PC client on Windows, and PlayCover on a Mac. adb stays on a Mac for emulators and phones: an emulator is opened and closed (退出 模拟器) only when its app is set under 启动设置 and the address is on that Mac; without it adb only connects.

**Which run starts the device** (the user's choice, 2026-12-23): 一键长草, a timer, and a single run of 开始唤醒 with 是否启动客户端. Any other 单次运行, 牛杂 and 自动战斗 begin at a place in the game that the player has opened, so they go straight to MaaCore, which fails when the device is off. The same for containers, Waydroid and emulators.

The Docker container is chosen under 设置 → 容器 as in maa-webui (its DESIGN 9.2): `container.name` in the profile's `config.json` from the Android containers docker lists, else the profile's default in `server.json` (`containers`, by slug; it stands for `MAA_WEBUI_CONTAINER`), and `docker` there for `MAA_WEBUI_DOCKER_BIN`. The start before a run, the wait for Android, its log lines and `GET /api/containers` are maa-webui's; when it is stopped is not (below). Waydroid (its DESIGN 9.5) is one session of the desktop user, so it is one object of the server with one lock that every profile with the preset Waydroid shares; its user unit is `maacpfs-waydroid`.

As built for Windows emulators (M5): 设置 → 启动设置 holds the program or shortcut (`emulator.program`, opened with its arguments as Explorer does, `ShellExecuteW`), its arguments and the longest wait for Android (`wait_seconds`, 10 to 900, default 120); with the preset ADB, an address of this machine, and a connection config or program that names an emulator, that emulator is the profile's device: ADB 连接失败时尝试启动模拟器 (`container.start`, with a program set) and 完成后: 退出 模拟器 apply to it. With adb over the network nothing here is started or closed. Started when the device does not answer, then the boot is awaited by `sys.boot_completed`. MuMu's own program is started with `-v <n>` for the instance of the address unless arguments are set: its window stays open when an instance is closed, and without a number it opens none (seen on a real PC, 2026-12-22, MuMuPlayer 6.8.24). Stopped after `adb disconnect` by the emulator's own console for its instance (MuMu `MuMuManager control -v <n> shutdown`, LDPlayer `ldconsole quit --index <n>`, Nox `NoxConsole quit -index:<n>`, MEmu `memuc stop -i <n>`, as in MAA's GUI at v6.23.5), else by asking its window to close (BlueStacks only), else by ending the process that listens on the address's port, only for an address of this machine.

The program, its arguments and the install folders of the extras are in the profile's `config.json`, but only a request from this machine (section 7) may change them: from another device `POST /api/config` answers 403 `local_only`, whoever is logged in, and the page greys the fields. The same holds for `connection.adb_path`, on every system since 2026-12-24 (before, on Windows only). This keeps 4.3's rule for remote devices; it is looser than 4.3's `/local/api` with the token, which also keeps out other accounts of the same computer.

**When a device is stopped** (the user's choice, 2026-12-22): only by 完成后 on 一键长草 (退出 容器, 退出 模拟器), as in MAA's GUI. maa-webui's switch `container.stop` is gone (a config that had it on gets that choice), with its delay `stop_delay_minutes`, its postponement before a timer and its planned stop in `state.json`. It is stopped at once when a run of the whole list (Link Start! or a timer) has ended by itself, whatever its exit code, for containers and emulators alike, as MAA's GUI does. 单次运行, 牛杂 and 自动战斗 never stop it. After 停止, a forced timer, or a run whose MaaCore never started it stays on; also when a timer's run is already waiting. A run that starts the device, begun while it is being stopped, waits for that and starts it again when 运行前启动 is on.

**The log** is written in English once, into the log and the day files; a Chinese page shows it in Chinese (`web/src/lib/logtext.ts`), with MAA's own sentences where its GUI has them, older lines included, the English line as the tooltip. A test reads the server's source and fails for a line without its Chinese.

**Words:** the settings of emulators, the PC client and 完成后 use the texts of MAA's GUI in both languages (`Res/Localizations`, v6.23.5), so that a user of MAA finds the same names. Two differ after our test (5.2): MAA recommends PostMsg-WindowPos for the PC client, which did not click; here 推荐 stands at the modes that worked. And ScreenDC says that it must not be covered.

The rule that the game is never started by itself stays: an emulator or container may be started before a run as today, but the game only by a 开始唤醒 task. With PlayCover the device is the game, so it is opened only for a run whose list has 开始唤醒.

### 5.4 Screenshot and touch outside a run

- `adb` devices: through adb directly, as today (tap, swipe, long press, back key).
- How often the panel takes a picture is a setting (the user's choice, 2026-12-23): 性能设置 → 截图刷新间隔, `ui.shot_interval`, 1 to 60 s, by default 3: the wait after a picture has arrived, so the pace is approximate.
- Always on, not a setting (the user's choice, 2026-12-22, in place of maa-webui's `MAA_WEBUI_TOUCH`, which was off by default): `/api/state` always says `touch: true`, and 仅查看 in the panel turns it off for that page. Anyone who may open the page may therefore tap the game: with remote access on, a password keeps it to whoever has it.
- `playcover` (as built, M6): the server speaks the MaaTools protocol itself (`server/playcover.rs`): a connection for each picture and each touch, with tap, swipe and long press; iOS has no back key, so the page hides 返回键. During a run, paused or not, MaaCore has the game for itself: no picture and no touch, and the panel says so. To check: whether MaaTools takes a second connection, which would lift that.
- `window`: not built. The plan was a view worker (3.2) while somebody has the screenshot panel open, ended two minutes after the last request and at once when a run starts, with a tap only, as MaaCore's interface has no swipe, long press or key.

### 5.5 Capabilities

`GET /api/state` → `"capabilities": {"touch": ["tap", "swipe", "key"], "device_power": true, "core_patch": 1, "system": "windows", "kind": "adb"}`. The page hides or greys what a profile cannot do, with the reason, through the `usable` and `reason` it already shows for 牛杂 entries. This and the connection form per kind are what the page adds to maa-webui's.

## 6. App

- **Window:** the system's own web view (WebView2, WKWebView, WebKitGTK) on `http://127.0.0.1:<port>/`. No second user interface is written.
- **How it is built** (`crates/maacpfs-app`, Tauri 2): one program. Started without arguments (or with `--hidden`, as the start with the system does: the tray only) it is the app; with any other arguments it is `maacpfs`'s command line, so the server it runs starts its workers from the same program. It uses the server that answers on the port of `server.json` (a systemd user unit, say: Quit then leaves it running) or runs one in its own process (Quit ends it gracefully through `/local/api/quit`, its runs stop). One app at a time: a second start shows the window. The page uses no Tauri API: the window is an ordinary browser on the server's address, and the app's own files are only a page that says why the server did not start. A link that leaves the server (a new window, or an address elsewhere) opens in the system's browser. The tray icon is declared in `tauri.conf.json` (`app.trayIcon`) and gets its menu in code: only so does Tauri's bundler see the tray and put its library (libayatana-appindicator3 with libdbusmenu and libayatana-indicator) into the AppImage, whose own GLib is too old for the host's. The `.deb` is the package `maacpfs` (the program `/usr/bin/maacpfs-app`), needing WebKitGTK 4.1, GTK 3 and libayatana-appindicator3.
- **Tray icon:** open, open in the browser, this machine's settings, the state of each profile (running and its task, its next timer, or timers off), switch off all timers, start with the system, quit. It also shows the notice before a timer (section 8). Closing the window leaves the app in the tray and the server running. Texts in Chinese, or English when the system's language is.
- **Start with the system:** optional; a login item, not a service.
- **First run:** language; download MaaCore (the size is shown first); find or download adb; first profile: kind, find it for me, connection test with a picture of the screen.
- **Local settings** (through `/local/api`): the look of the machine's own screens, profiles, device start and stop, emulator folders, adb, remote access, updates of the program. 界面 sets `lang` (`zh`, `en`, or none for the browser's) and `theme` (`system`, `light`, `dark`) for the user selector, the login, the local settings and the tray menu, at once (each profile's page keeps its own 界面设置); `?lang=` in an address still wins. 多用户模式 (`multi_user`, off by default, the user's choice of 2026-12-22): off, there is one user, made as 默认 at `/default` when there is none, `/` opens its 一键长草, adding users is refused, and its page shows no name; on, the user selector and 添加用户 as in maa-webui's gateway; `migrate` switches it on for more than one instance. The app and its page call the local settings just 设置 (Settings). A page of its own at `/local/` (served to this machine only), which the app opens in a second window with the token in the address's fragment (`/local/#token=…`): no request carries the fragment, and the page keeps the token for the tab only. A change the server takes at its next start offers `POST /local/api/restart`.
- **macOS:** asks for the screen recording permission when the screen-capture mode is chosen. To confirm on a Mac: that the permission given to the app also covers the worker it starts.
- **Without the app** (headless Linux): the same settings by `maacpfs config …` or by editing `server.json`; a systemd user unit as today. `maacpfs config show`, `config set <key> <value>` (JSON when the value parses as JSON, else text; `null` takes the key away) and `config password` (one line from the standard input, or `--remove`): through the running server's `/local/api` when it answers (the password applies at once), else into `server.json` with the same checks.

In the app's windows the page's top bar leaves out the icon and the name, which the title bar shows (the user's wish, 2026-12-24): the app marks its windows by a script before each page (`window.MAACPFS_APP`). With 多用户模式 the user's name stays there. The administrator's mark is left out too when the title has it, which is when the server is the app's own (`window.MAACPFS_ADMIN`). A browser shows all of it.

## 7. Remote web UI

**The page is plain HTTP without encryption, meant for this machine and the local network only. It must not be forwarded or exposed to the public internet; from outside, use a VPN such as WireGuard, or SSH** (the user's words for the documents, 2026-12-24; the READMEs say how).

- Out of the box the server listens on `127.0.0.1` only.
- **Let other devices open the page** (app only): listens on every address (`host` `0.0.0.0`); this machine's LAN addresses are then accepted as Host names besides `allowed_hosts`. The local settings show the one address other devices open: the source address of the machine's main route (so a USB modem's or a VPN's network beside it is left out), as text, without a QR code (the user's choice, 2026-12-22). A specific address stays possible by `maacpfs config set host …`, but then the app's own window is another device too.
- A password can be set there. With one, the page asks once per browser (cookie, HttpOnly, SameSite=Strict, attempts limited). Without one it behaves as today: open to the LAN. The app asks for a password when remote access is switched on, and it may be left empty.
- How: the password's argon2id hash is `password` in `server.json`. A login (`POST /api/login` `{"password"}`) sets the cookie `maacpfs_session` (a random token, HttpOnly, SameSite=Strict, Path=/, a year); only the SHA-256 of each token is kept, in `sessions.json`, so a restart logs nobody out. Five wrong passwords from one address within 15 minutes: 429 `too_many` with `retry_in` (seconds) for the rest of them. Without a session a page is sent to `/login?next=<path>` and any other request gets 401 with the code `login`; `/login`, `/api/login`, `/api/logout`, `/api/session` (`{"password", "logged_in", "local"}`) and `/static/` stay open. A request from this machine (a loopback peer with a loopback Host) never needs the password. A reverse proxy on the same machine is asked like any other device: it is known by a header it adds (`auth::PASSED_ON`: `X-Forwarded-For`, `Forwarded`, `Via` and the like) or by the visitor's Host when it keeps that. nginx by default adds none and sets the Host to the loopback address, which nothing here can tell from the machine itself; the READMEs name the line it needs.
- The server never opens a port on the router and never listens on a public address by itself. From outside: VPN or SSH, as today.

## 8. Functions carried over

| Today | In this design |
|---|---|
| 一键长草: list, forms, 单次运行, Link Start!, 停止, 周计划, 完成后, import of a maa-cli task file | unchanged; runs go to a worker |
| 定时执行, 强制定时启动, timer switch per profile | unchanged |
| Timers, the user's choices of 2026-12-27. The times are read on the clock of the server's computer, as in MAA's GUI, not in the zone of the game's server; the page writes the next timer as that clock has it, with its zone (`2026-12-28 04:02 UTC+8`), also when the browser is in another zone. Every profile is looked at as a task of its own: a look that takes long (a forced timer waiting for its run to end, a list's start asking for the open stages) or that fails holds up no other profile's timers. Before, the profiles were looked at one after the other | on every system |
| 定时执行前发送系统通知 (`timers.notify`, `notify_minutes`; the user's choice, 2026-12-24): as in MAA's GUI, so many minutes before a timer, not for one that a run would make the server skip. The server puts it into the log, the event `timer_soon` (a message on an open page) and `notice` in `/api/instances`; the app sees it there and shows a notification of the system (`notify.rs`). A server without the app shows none | on every system with the app |
| 干员培养: 从剪贴板读取 for the list that 明日方舟工具箱 exports to MAA, and the link to it (the same choice). Where the browser keeps the clipboard to itself (plain http from another device), the text is pasted into a dialog | on every system |
| 领取奖励: the 获得物资 popup of the mail is closed when it opens only after MAA's steps have taken the mail for collected (`server/generated.rs`, `mail.json` in the profile's own layer; the user's choice, 2026-12-24). MAA's own steps end the whole task there. Left out when MAA's resource closes it by itself | on every system |
| Settings of the game that MaaCore cannot work with (`server/fit.rs`; the user's choice, 2026-12-24): a resolution it refuses when it connects (not 16:9, or below 1280x720; any other it takes is left alone), on every connection, and on the PC client UI 缩放 other than exactly 100% (`uiScaler` in the settings the game saves in the user's registry; the key by the names in the program's `app.info`, so for the client of every region; one that cannot be read gets a line in the log), looked at once its window is there. A line in the log and one popup: by the app in a window of its own, on Windows above the game (`device_warning` in `/api/instances`, for a minute), and as a dialog on a page open in a browser (the event `device_warning`). After a refused resolution the worker ends the run (MaaCore calls itself connected all the same); with UI 缩放 alone the run goes on. One popup at a time: something else that comes meanwhile follows it | on every system; UI 缩放 on Windows |
| 干员培养: a goal that a run has reached leaves the list, and an operator with their last goal, as in MAA's GUI (`server/facts.rs`, from MaaCore's `OperProgressDetail`; the user's choice, 2026-12-24); here as each goal is reported instead of at the end, so a stopped run leaves no empty entry. A mastery goal counts when the training of its last level begins. The log has a line for each goal and one for the end. A task without a plan is left out of the run | on every system |
| 自动战斗: 作业 by code from prts.plus, 肉鸽 and the other modes with shared settings | unchanged |
| 识别, the first section of 牛杂 (MAA's 小工具): 公招识别, 干员识别, 仓库识别 (`server/toolbox.rs`, `GET /api/toolbox`, runs of the kind `tool`), with the export formats of MAA's GUI (下载文件 in the app's window: into the downloads folder, shown by the file manager); 干员识别 leaves out the operators the game only lends (预备干员, Sharp and the like), as MAA's GUI does; not in maa-webui (the user's choice, 2026-12-23) | on every system |
| What the list makes of the day (`server/today.rs`, the same choice): 候选关卡 of 理智作战 (the first open one), 过期活动关卡重置为 当前/上次 (decided at each run, the stored stage stays; 当前/上次 for new tasks as in MAA, off for those from before), 活动结束前 48H 吃当周过期理智药, 使用源石 for one run only unless 允许使用源石保存状态 is ticked (back to 0 in the list as the run starts), 一日只执行一次 of 信用收支, whose OF-1 is left out when a 理智作战 of the list fights 当前/上次; 完成后: 返回主屏幕 and 任务出错时跳过, which the worker does after the list (`after` in the run file) | on every system; 返回主屏幕 on Android only |
| 完成后: 睡眠 and 关机 of the computer (`server/power.rs`, setting `post_power`): after everything else, 60 s in which `POST /api/power/cancel` or any run that starts cancels it (`power` in `/api/state`, a notice on every account's page), and only when no other account runs. A debug build never does it; `power` in `server.json` names a stand-in | on every system |
| 设置 → 运行设置 (the same choice; section `run`): 开始前脚本 and 结束后脚本 (`server/script.rs`; for the whole list, for 自动战斗 and after 停止 when ticked; settable only on the computer itself, 4.3; since v6.24.0-beta.1 each with a switch, as in MAA's GUI, which a config from before gets on for a line that is filled in, and which can be set from any device), 限制单次运行时长 (the whole list, from the connection on), 运行任务时阻止休眠 (`platform::KeepAwake`) | on every system |
| 性能: 推理后端 (`static_options.gpu_backend`): 自动 is MaaCore's choice, DirectML on Windows, CoreML on a Mac and none on Linux, where OCR stays on the CPU; WebGPU by name. 测试 OCR 兼容性 (since v6.24.0-beta.1, as in MAA's GUI): MaaCore reads its test pictures with the saved GPU and backend in a process of its own, and the page shows MAA's verdict and advice (3.4) | on every system; DirectML on Windows only |
| 信用收支 (`server/mall.rs`): the names our list offers go to MaaCore in the client's language, and the operators the store sells are always on the blacklist, both as in MAA's GUI | on every system |
| 牛杂: shops, 自动提升潜能, 干员培养, 缺口材料合成, event entries | unchanged |
| 紫票商店 on 牛杂 (the user's choice of 2026-12-29, level 6 of our library) | new; MAA has no task for 情报凭证区. Everything in stock is bought, the most of each, but what is ticked (龙门币, 作战记录, 技巧概要) or typed. Our code in MaaCore reads the page as text, so it needs no picture of an item (`docs/logic/stock.md`, K42 to K44). Tried on the Chinese and the Japanese client; the other clients' words are in the library untried. With the patched MaaCore |
| 库存合成: 自定义材料 (`custom`, `custom_items`, the user's choice of 2026-12-28) | new: a box with one line of entries `item@number`, separated by `;` (`D32钢@20;RMA70-24@5`): a name in the client's language or the item's number, `@`, its target of 1 to 9999. `@` stands in no item name on any server (a dash does: `RMA70-24`, the English `Skill Summary - 3`; `#` is the game's mark in a player's name). Anything the workshop crafts or the factory makes can be named, also the green and blue 精英材料 that no box holds. They are crafted last, in the order typed; an item that a ticked box holds too follows the line. What the line cannot name is left out with a warning. A 精英材料 below purple goes to the library as the kind `elite` (patch 4); a library of ours before it gets `purple`, which it treats the same |
| The stock numbers of the chip stages (the user's choice, 2026-12-28) | each stage has the stock of what it drops, for its two classes: 芯片 for PR-X-1 (`PR-A-1: 奶&盾芯片 (库存 49&16)`), 芯片组 for PR-X-2. MAA's GUI and maa-webui give both stages of a pair one line with all three tiers, 双芯片 too, which no stage drops |
| 库存合成: 仅在有对应加成干员时加工 (`bonus_only`, the user's choice of 2026-12-28, patch 4) | new, on by default and for the tasks from before it: an item is crafted only while its page shows a byproduct bonus for the stationed operator (the green number after the 10% of 副产品产出概率), which the game shows only when the operator's skill applies to the item. With none, MaaCore chooses one other operator for the item; with still none the item ends and its group (精英材料, or 技巧概要) is closed for the run. Off: any operator with full morale crafts, as before. A library of ours below level 4 (9.2), which is before patch 4 of v6.23.5, would refuse the key, so the worker leaves it out for one and the log says so |
| A popup left open before a task (the user's choice of 2026-12-28, patch 5) | new, in a run of the list only (Link Start! or a timer; a single run, the 自动战斗 page, the 牛杂 page and the tools are started by hand and have none): before each task that finds its own way in from the main screen, one look at the screen: with a back arrow nothing is done, without one the X of a popup is tapped (MaaCore's `CloseAnno` templates), three at most. MAA's GUI has nothing like it: a task that begins on an announcement or on an event's reward popup, which 领取奖励 can leave open, does nothing there. No 开始唤醒 is put in for it: that would start the game, log in again after a disconnect, which MAA's tasks no longer do, and restart the game from a screen it does not know. Not before 开始唤醒, 关闭游戏, 自动肉鸽, 生息演算, 卫戍协议, and a 自定任务 or 自动战斗 of an older list. Nothing of it shows in the log but a line when it closed something (`clears_before`, `close_popups`) |
| 库存合成, 合成数量, 双芯片 and their operator rules | on every system with the patched MaaCore. With MAA's own library a list run leaves 库存合成 out with a warning, and a single run of it and 合成数量 are refused with the reason; 更新设置 says that they are not available (section 9). The page does not grey them |
| Screenshot, taps, swipes, 返回键, 仅查看, 暂停任务 / 继续任务 | unchanged on adb devices; tap only on PlayCover and the Windows client (5.4) |
| Log, 清空, event stream | unchanged; the lines are written from callbacks |
| Files that cannot be used, and the timers (2026-12-28) | a `state.json` that cannot be read is set aside and said so in the log, as `config.json` and `queue.json` are, and the timer switch is off after it (what it was is not known). A list that is set aside is replaced by the default list, which is not the user's: the timer switch goes off with it. In both cases the user switches it on again. A removed user's entries in `server.json` (order, the user listed first, the default container) go with the user |
| 限制单次运行时长 (2026-12-28) | the limit is for the list's tasks: once they have all ended it is over, so the script after the run and 完成后 follow as after any list. A worker that is ended by force has no exit code on any system (Windows gave it 1), so 完成后 does not follow it |
| What a scan leaves on record (the user's choices of 2026-12-28) | the depot scan that 库存合成 begins with is stored as the stock, as one of 仓库识别 is, and the run's crafts then move it (before, only 仓库识别 was stored). A finished 干员识别 that found fewer owned operators than the record has is not taken, with a warning in the log: the game takes no operator away, so such a scan has missed some |
| MAA v6.24.0-beta.1, one of MAA's pre-releases (the user's choice, 2026-12-29, from 0.1.18) | the program is made for it (`core-patch/base`): its page, its task settings and the patch to MaaCore follow that release, and 更新 MaaCore installs it while MAA's stable release is older (4.4). The four rows below, the switches of the scripts, the touch modes (5.2), the OCR test (3.4) and the PC client's resource of the overseas servers (3.1) came with it, and the row after them with MAA's work after it. MAA's tutorial levels (牛币) are not built (the user's choice, 2026-12-29) |
| 理智作战: the stages as MaaCore finds them since v6.24.0-beta.1 (`server/options.rs`, `server/today.rs`, `stages_by_kind` in `server/store.rs`) | a resource stage by its kind alone (`CE`, `LS`, `CA`, `AP`, `SK`: the highest that is open and can be auto-deployed) or by its full code (exactly that stage), and every normal stage of an event's first part through the event's entry in the resource, also one that MAA's activity data does not name. The stage list offers the five kinds in place of CE-6, LS-6, CA-5, AP-5 and SK-5; a list saved before (`queue.json` version 1) has those five names moved to their kinds once, as MAA's GUI moves its own settings (version 2). A resource stage with a number follows its kind's days. With a MaaCore from before that release a kind alone goes as its highest stage, with a line in the log, and an event's stage needs a task of its own name (`docs/logic/params.md`, P11, P38, P39) |
| 领取奖励: the monthly exchange in 凭证交易所, new in MAA v6.24.0-beta.1 (`server/today.rs`, `Award.json`) | 绿票商店 (第一层全部购买; 第二层寻访凭证 and 第二层招聘许可 only with the first floor), 黄票商店 (寻访凭证, 模组数据块; its tick asks first with MAA's warning) and 红票商店 (模组数据块). When MaaCore reports a shop complete for the month, `state.json` notes it per task of the list with what was ticked (`award_exchanged`); the shop is then left out for the rest of the game month while the same boxes are ticked, as in MAA's GUI. Not enough certificates, or a number that could not be read, is a warning in the log (P40, P41) |
| 牛杂: 黄票商店 and 红票商店, new in MAA v6.24.0-beta.1 (`server/niuza.rs`) | 黄票商店 is one entry with two boxes, 寻访凭证 (on at first) and 模组数据块; each ticked one is a `Custom` task of its own, the 寻访凭证 first. MAA's GUI hands both to one `Custom` task with its new field `sequential`, which is not used here (the user's choice, 2026-12-29): two tasks one after the other do the same. 红票商店 buys 模组数据块 only. The 模组数据块 steps need MAA's resource of that release: without it the box is refused and 红票商店 is not usable (`docs/logic/stock.md`, K41) |
| 合成玉 per sanity of an event's stage, new in MAA's activity data with v6.24.0-beta.1 (`OrundumEfficiency`; `server/options.rs`, `web/src/lib/stages.ts`) | the line under the stage field gives it in MAA's words (`0.7 合成玉/理智`) in place of the event's text, whatever else the data names as the stage's drop, beside the stock of what 合成玉 is made from (`docs/logic/battle.md`, B36) |
| MAA's later fixes of its task files (the user's choice, 2026-12-29; 0.1.18-beta.1 only) | gone with 0.1.18: three fixes that MAA made after v6.24.0-beta.1 (生息演算's 丰饶灌木林, MAA #19836; 自动肉鸽's 指点迷津 in 界园; 坎诺特 on the Korean client, MAA #19832) were carried in the run's own layer as `fixes.json` until MAA's package had them. v6.24.0 has all three, so the program writes none of them and removes the file a beta left (`generated::write`) |
| The stock under 理智作战's CE and LS, new in MAA's GUI with v6.24.0 (`catalog/stages.json`, `server/options.rs`, `web/src/lib/stages.ts`) | the line under the stage field and the suggestion row give what the stage is fought for in the depot: CE the 龙门币, LS the 经验 of the four 作战记录 (200, 400, 1000, 2000 each), over the records the depot knows; large numbers shortened as in MAA's GUI (`3.5M`, `12.3k`). No number before the first 仓库识别 |
| MAA's swipes along the support list of 借助战 (the user's choice, 2026-12-31; `support_swipes` in `server/generated.rs`, written as `swipes.json`) | new: MAA swipes along the list at row 680 of 720; on a device with a hidden navigation bar in that strip (a redroid container) the bar slides in over the game and MaaCore recognises no support unit. The three swipes go into the run's own layer with both ends at row 420, each only while MAA's task still swipes from row 600 down |
| Depot stock, drops, 招聘许可, next base plan, longer waits | unchanged for the user; simpler inside (3.3) |
| 账号切换, client types, GPU OCR | unchanged |
| MAA updates, daily automatic update, the web UI's own update with its label | same page; other machinery (4.4, 12) |
| Profile list, names, 主题, 语言 | unchanged; profiles are managed in the app |
| Docker and Waydroid start and stop, 退出容器 | unchanged, plus the devices of 5.3 |
| `scripts/install.sh`, six systemd units, `local.env` | replaced by packages and one server; headless Linux keeps a script and one unit |

## 9. The patch to MaaCore

### 9.1 What it is for

合成数量, 库存合成 (with 双芯片), taking the workshop operator out at the end, never crafting without an operator or over the limit, and not skipping rested operators are not settings of MaaCore. In maa-webui a preloaded C library replaces seven of MaaCore's internal functions while it runs. That works on Linux only, and it cannot notice when a function changes under the same name. Here the same behaviour is written into MaaCore's own source and compiled with it, for every system. A changed function then stops the build instead of a run.

### 9.2 Its shape

Kept in a folder of this repository, `core-patch/`, not as a fork:

| Part | Content |
|---|---|
| `core-patch/files/` | our own source files, copied into `src/MaaCore/Task/MaaCPFS/`. MaaCore's build takes up new files by itself. All of our code is here |
| `core-patch/patches/maacore.patch` | the lines added in MAA's files: 49, in three of them (`CustomTask.cpp`, `InfrastAbstractTask.cpp`, `DepotImageAnalyzer`) |
| `core-patch/base` | the MAA release the patch was last written against; it may be one of MAA's pre-releases (v6.24.0-beta.1 since 2026-12-29), which the program then installs while MAA's stable release is older (4.4) |
| `core-patch/apply.sh` | puts both on an MAA source folder; a change that does not apply stops it before anything is built |

The changed lines:

- `CustomTask.cpp`: the entry `MiniGame@MaterialSynthesis@Begin` of a `Custom` task whose params carry `maacpfs` goes to our plugin instead of MAA's (5 lines and an include). Without `maacpfs` MAA's own plugin runs as before; `maacpfs` that does not fit refuses the task. That is the pattern MAA uses itself for 自动提升潜能 and the event shop.
- `InfrastAbstractTask.cpp`: the label reading above an operator card passes through our filter, which empties a reading that is no room of the base while one of our crafts runs (1 line and an include).
- `DepotImageAnalyzer`: an item that was recognised but whose number could not be read is kept in a list of its own (`get_unread_item_ids`, 5 lines, since patch 2). MaaCore only leaves it out of its result, where it cannot be told from an item the account has none of. Nothing else reads the list.
- `DepotImageAnalyzer` again (since patch 3): the boxes in which a page's numbers are read are compared (`DepotLabels.cpp`). The label under a number has the same top, bottom and right edge in every slot of the table. A box with an edge outside Q1 - 2.5 IQR to Q3 + 2.5 IQR of its page, the IQR counted as at least 4 px, is looked for again within the usual strip, and the number read there is taken; a page with fewer than 5 boxes is compared with the usual place. This changes MAA's own 仓库识别 as well. The case it was made for: one wrong spot on RMA70-24 made its box three times as large, and the item's highlights spoiled the reading (MuMu, 60 not read). On four saved pages with 87 numbers it reads that one and leaves the others as they were; on a second device all 98 counts are the same with and without it.

MAA's crafting plugin is not changed: ours is a separate plugin, `CraftPlugin`, which carries MAA's `synthesize_material` (v6.23.5) with the changes of maa-webui's hook written in. MAA's plugin is `final` with private members, so nothing of it can be reused but by copy. No new task type is added to `Assistant.cpp`: MAA adds its own at the same place, and that was the only conflict seen (9.3).

`params.maacpfs` is one of `{"count": N}` (合成数量, 1 to 999, the opened material), `{"stock": {"items", "wants", "bonus_only", "dry", "factory_waits"}}` (库存合成: every item the wants reach with its kind and recipe, the targets in the order to craft; `dry` and `factory_waits` for checks and tests only) `{"clear": true}` (patch 5: the look before a task, which crafts nothing) and `{"shop": {"skip", "dry"}}` (level 6: 紫票商店, the purchases in 情报凭证区 of 凭证交易所 but for the items whose name holds one of the words of `skip`; `dry` for checks only). The library checks it strictly (`MaaCPFS.cpp`).

The tasks our code needs (page readings, navigation, the factory) are built into the library and added to MaaCore's task data when one of our runs starts (`TaskData::lazy_parse`, which MAA's own roguelike code uses the same way), with one task per planned item that finds its row in the workshop's list by its name in the client's `item_index.json`. They use MaaCore's own template images only, so the library needs no files of its own.

Our own files also export two C functions. `AsstMaaCPFSPatch` gives the number of the patch; its absence tells the worker that this is MAA's own library. `AsstMaaCPFSLevel`, since the libraries for v6.24.0-beta.1, gives what the library can do: a number that only grows and does not start again with a new MAA release (`FeatureLevel` in `MaaCPFS.h`, 5 in patch 1 of that release), raised with every change the program has to know about. The worker decides by it what it may ask for (`for_level`: `bonus_only` and the kind `elite` from 4, the look before a task from 5); for our libraries of v6.23.5, which have no such function, the level is their patch number. Up to 0.1.17 the program decided by the patch number.

### 9.3 Does it hold across releases

Tried in December 2026 with a stand-in of 15 to 16 lines at these places, merged three-way into every later stable release:

| Written on | Clean on |
|---|---|
| v6.17.2 (September), without the room label, which MAA added in v6.20.0 | 19 of 19 later releases, up to v6.23.5 |
| v6.20.0 (October), all places | 13 of 13 |

MAA made 229 commits to MaaCore between v6.17.2 and v6.23.5. MAA's crafting plugin has existed since 2026-09-05, and its source has had two later commits (formatting, and longer waits). The trial shows that the text merges. It was not compiled and not run.

The patch as written in M2 is narrower than the stand-in: 10 lines in two of these files, none in MAA's crafting plugin (patch 2 adds 5 lines in the depot's image analyzer). It was written on v6.23.5, the latest stable release then, and builds there with MAA's own compiler settings, which treat every warning as an error.

Moved to v6.24.0-beta.1 (2026-12-29): `maacore.patch` holds the same 49 lines at new positions. Our own files needed one change: MAA removed the helper with which our depot scan swiped to the next page while it read the one before. The swipe is now a step made on the thread of our scan and only run on the other one, as MAA's own scan does since that release; made on the other thread, both threads would read and write the task at the same time (`Stock.cpp`).

### 9.4 From an MAA release to the user

1. A scheduled job in this repository sees a new stable MAA release, puts the patch on it and builds MaaCore (`.github/workflows/core.yml`) with MAA's own build presets and ready-made dependencies for all five packages. MAA's own jobs take about 10 to 30 minutes a system.
2. Checks: the library loads, reports the version and the patch number, takes the installed resource, and does a crafting run against an adb stand-in that shows real screens.
3. Only the library is published (11 MB without debug data, 3 MB compressed with xz, measured on the patched Linux library of v6.23.5), with its digest and the source it was built from. Everything else comes from MAA's own package of the same version. Checked in M2: a library built here needs the same libraries and exports the same 77 C functions as MAA's own (plus ours), and runs beside MAA's other libraries of that release.
4. If the patch does not apply, or a check fails, nothing is published and an issue is opened.

**The name.** With our library MaaCore is called `v6.23.5-patch3`, MAA's own `v6.23.5`, on the page and in the log. The library itself always reports `v6.23.5`: that text goes into the drop reports, and by the rules of versions `-patch3` would be older than the plain one. The number is in the names of the published files (`MaaCore-v6.23.5-patch3-maacpfs-linux-x86_64.gz`; the same file without a number is for the programs up to 0.1.12), in the library (`AsstMaaCPFSPatch`) and, noted by the updater and by every run, in `core/<version>/maacpfs-patch`. It starts at 1 again with every MAA version (the user's choice, 2026-12-25): the program compares it only among the libraries of one MAA version, where it must go up with every change; across versions it only tells our library (1 or more) from MAA's own (0). What a library can do is its level (9.2), by which the program decides since 0.1.18; a program up to 0.1.17 read that from the patch number as well. `core.yml` publishes only for the release in `core-patch/base`, and no number lower than one that is there (`core-patch/may-publish.sh`): the updater takes the highest, so a library published for a new MAA version before the number was set back would hide every one after it.

**On the user's machine** (since 0.1.13; the user's choice, 2026-12-25):

- The MAA version to have is MAA's stable release, or `core-patch/base` while that is newer, as it is while the base is a pre-release (since 0.1.18; the user's choice, 2026-12-29, for v6.24.0-beta.1). Later pre-releases are not followed: the program stays on its base until a stable release reaches it.
- A newer patch of the version in use is taken by 更新 MaaCore and by the automatic update. It is a bonus: when GitHub does not answer, or its file does not arrive whole, that is a warning only, and the next update tries again.
- A version of MAA without our library is not installed while ours is in use, however old it gets, and nothing of it is downloaded (`core/waiting` notes it). The top row and 更新设置 say so. A button there takes MAA's own after saying what does not work without the patch (target `core-vanilla`). Until 0.1.12 the update waited a day and then went ahead with MAA's own.
- With MAA's own library in use, updates go on as usual, and ours is added when it appears.

**A new MAA release** is looked for once a day (`.github/workflows/upstream.yml`): when it has no library of ours, the patch is tried on it, `core.yml` builds it for every system without publishing, and one issue says how far it is. It is published by hand, after tests on a device.

The crafting functions are available at once with every new version: crafting turns materials into others, nothing is lost. A clean build does not prove that the game still behaves as the code expects, so the rules of DESIGN 7.1 and 7.2 are what protects a run: never without an operator or over the limit, never more than asked, and the run ends when a page is not recognised.

### 9.5 What becomes simpler

- **No plan handshake.** Today the library asks by a printed line and the web UI answers with a file, because the stock comes from the depot scan and the library cannot see it. Compiled into MaaCore, our task runs MAA's depot scan (`DepotRecognitionTask`, whose result a derived class may read) and works out the need itself. The server gives it the targets, the order and the recipes before the run.
- **What counts as 0** (patch 2). The game's depot does not list what the account has none of, so an item the scan did not find is taken as 0 and crafted up to its target. Two things made that wrong on real devices, and both spent materials: a swipe the game did not take, which MaaCore's scan reads as the end of the list (26 of 97 kinds, reported as completed; 1 of about 60 scans), and an item whose number could not be read (RMA70-24 on MuMu, in three scans of three). Our scan therefore goes through the pages itself and ends only after three looks in a row that show nothing further (about 3 s more), and an item seen without a number is skipped with a warning; a 双芯片 whose 芯片组 or 芯片助剂 has no number is not made.
- **The way into the depot** (patch 4). MaaCore's own chain (`DepotBegin`) taps the depot's entry on the main screen and taps it again when its next look still shows the main screen; on a slow device the depot has opened by then, and the second tap hits the depot's 保险库 button, which lies where the entry was, and opens that page. Our step runner for the chain had no retries (it copied the plugin's 0, where MaaCore's depot task has 20) and its result was not looked at, so the scan read that page, found nothing and the task ended with nothing crafted (seen on a device, 2026-12-28). Now each step is looked for up to 11 times and the chain is run up to 3 times until it ends on the depot's page; run again it leaves that page by the back button, which is among its first steps (checked on a device). After 3 tries the scan runs anyway, as MaaCore's own task does.
- **One try where two cost little** (patch 4). A depot scan that read nothing is followed by one more, after the game has gone back to the main screen, so the way in and the list start anew. The recipe on the page is looked at up to 3 times, 0.4 seconds apart, before it counts as not recognised or as another item, when an item is opened, before every batch and after an ingredient: the match of a recipe's icon is not far above its threshold (0.62 to 0.64 for 固源岩 on a device), and one miss ended the item for the run. The press of 开始加工 and a dual chip's confirm stay at one: a second press could craft twice.
- **An ingredient without a label** (patch 4). An ingredient that is short carries 可加工 or 去查看, and the crafting goes by these. One that has run out and has no recipe of its own (源岩 for 固源岩, which only 自定义材料 asks for) carries neither: the page shows 加工份数 0 and a greyed-out 开始加工, which the button's template still matches, so the press waited 26 seconds for a result and the item ended as a page that was not recognised (seen on a device, 2026-12-28). Now 加工份数 is read before the operator is looked at; 0, read twice, ends the item as short of ingredients, and nothing is pressed.
- **A popup over the main screen** (patch 5). MaaCore's ways into its tasks (`DepotBegin` and the like) look for the page itself, the back arrow and a few notices, not for a popup: started on an event's reward popup that 领取奖励 had left open, the way into the depot found nothing in its three tries (seen on a PC, 2026-12-28). `close_popups` looks once: a back arrow means a page that is left as it is; without one, the X that MaaCore's 开始唤醒 closes (`CloseAnno`, `CloseAnnoTexas`, `CloseAnnoSpecialAccess`, with their own templates and regions) is tapped, up to three in a row. It is a mode of its own (`{"clear": true}`), which the worker puts before the daily tasks of a list run (`Plan::looks`, section 8's table). 库存合成 does not call it by itself (the user's choice, 2026-12-28): one place closes popups, and a single run started on one fails as it does in MAA. On a device: 0.2 s when there is nothing to close, the X of the game's announcement window matched with 0.94 and the main screen's round + buttons not at all (2026-12-28).
- **Whose skill fits** (patch 4, `bonus_only`). MaaCore chooses the workshop's operator by a score of its own, and takes the first of the list when no skill scores; its score also counts a 精英材料 skill for 技巧概要, where the game gives nothing for it. The game itself says whether the stationed operator's skill applies to the recipe on the page: 副产品产出概率 reads 0% with the slot empty, 10% with an operator whose skill does not apply, and 10% followed by a green bonus with one whose skill does (seen on a device: 年 gives 10% for 技巧概要·卷2 and 10% +10% for D32钢, 莱伊 10% +8%). With `bonus_only` the library looks for that green before every press of 加工 (230 to 270 pixels of it on a device, none without a bonus; 40 are asked for) and crafts nothing without it: an operator kept from the recipe before is replaced once by MaaCore's choice for this recipe, and with still no bonus the item ends and its group is closed for the run (`docs/logic/stock.md`, K35 to K37). No list of skills or operators is kept, so nothing needs a change when the game adds one.
- Results come as MaaCore callbacks, not as printed lines: `SubTaskExtraInfo` with `what` `MaaCPFSLine` and `details` `{level, text}`, the text worded as maa-webui's lines; a line of a craft also has `crafted` (`item`, `units`, and `depth` in the workshop or `used` in a factory), for the depot's stock (DESIGN 9.4).
- No `LD_PRELOAD`, no environment variables, no mangled names.

The rules of DESIGN 7.1 and 7.2 stay as they are, dry mode included.

### 9.6 Towards MAA

The pieces are offered to MAA one by one: the room label first (a plain fix), then the count, then 库存合成. What MAA takes leaves the patch. The patch never carries anything that is not needed for section 8.

## 10. Code taken from MAA

| From | Files | Used for | Licence |
|---|---|---|---|
| maa-cli | `run/callback/mod.rs`, `run/callback/summary.rs` | the wording of the log and of the summary (ported) | AGPL-3.0 |
| | `run/mod.rs`, `config/asst.rs`, `config/task/mod.rs` | the order of the calls, the resource folders, the params that depend on the client type (read for how they work) | AGPL-3.0 |
| MAA main repository | `src/MaaCore` | the patched library (section 9) | AGPL-3.0 |
| | `src/Python/asst/updater.py`, `downloader.py`, `emulator.py` | version check, download with mirrors, BlueStacks Hyper-V port (rewritten from Python) | AGPL-3.0 |
| | `src/MaaWpfGui/Helper/WinAdapter.cs`, `MuMuArmConnection.cs`, `EmulatorHelper.cs` | finding and stopping Windows emulators (rewritten from C#) | AGPL-3.0 |
| | `src/MaaWpfGui/ViewModels/UserControl/Settings/ConnectSettingsUserControlModel.cs` | configs, usual ports, MuMu and LDPlayer extras, window options (rewritten from C#) | AGPL-3.0 |
| MaaMacGui | `MAAViewModel.swift`, `Maa.swift`, `MaaToolsClient.swift`, `ConnectionSettingsView.swift`, `OTAFetcher.swift` | Mac configs, PlayCover start and stop, the iOS resource layer, changed tasks (rewritten from Swift) | none stated in that repository |

- The new project is AGPL-3.0 as maa-webui is, so code from maa-cli, the main repository and maa-webui itself fits.
- The binding to MaaCore is our own (`crates/maacpfs-core`): maa-cli's crates `maa-sys` and `maa-core` are not published, and they cannot look for the extra function of our patch (9.2).
- GitHub reports no licence file for MaaMacGui; its README calls it a submodule of the main repository. Its Swift code cannot be copied into this project anyway and is read for how it works; MAA's maintainers are asked before the macOS release.
- The patched library is a changed MaaCore: AGPL-3.0 asks for its source, so every release names the MAA commit and the state of `core-patch/` it was built from. MAA's terms (2.2, 2.3) keep the MAA logo out of the licence and forbid claiming to work with the MAA team without their permission: own name, own icon, and a line saying this is not made by MAA.
- Credit: a header in each file naming the source file and commit, a `CREDITS.md`, and a section in both READMEs.

## 11. Language and tools

**Rust, with Tauri for the app.** maa-cli is written in Rust too, and Tauri brings the window, the tray icon, the installers and updates in one. Whatever the language, MaaCore is reached through its public C functions.

Two programs from one workspace:

| Program | Holds | Needs on Linux |
|---|---|---|
| `maacpfs` | server, worker, the OCR test's process (3.4) and command line | nothing beyond the C library, so it runs headless |
| `maacpfs-app` | the Tauri window and tray icon, which starts `maacpfs` when it is not running | WebKitGTK, and an AppIndicator library for the tray icon |

- Some Linux desktops show no tray icons (GNOME without an extension). Everything the tray offers is therefore also in the window.
- The patch to MaaCore is C++, as MaaCore is. It is built by its own job and does not enter the Rust build.
- Linux is where it is developed and where M1 to M4 are finished before Windows begins. The parts that differ by system (process trees, folders, finding and starting devices) sit behind one interface from the start, and the build for Windows and macOS runs from the first day, so that nothing Linux-only gets into the common code unnoticed.

**The page is written again, in Svelte.** Decided on 2026-12-22, so that MAA's side can take the page up: Svelte 5 with TypeScript, built by Vite into static files that `maacpfs` carries inside itself and serves to the app's window and to browsers alike, so a headless install needs nothing more. Node is needed to build the page, never to run it. It has the screens, fields and behaviour of maa-webui's page (about 8,000 lines of plain JavaScript and its style); DESIGN.md is the contract, and the cases of maa-webui's front-end tests (`tests/js/`) are written again for it.

Carried over from maa-webui as files: the catalog (task fields, labels, 牛杂 entries) and DESIGN.md. The recognition tasks of the crafting code went into the patched library (9.2).

Written again: of the backend's 12,100 lines of Python about 9,000, in Rust (the other 3,100 are the installer, the systemd handling, the gateway, the locks and the update by git, which this design replaces); and the preload library's 3,000 lines of C, as C++ inside MaaCore, where a good part of it falls away (9.5).

**How "same functions" is proven.** The Python tests cannot run against a Rust server, so the old program serves as the reference: both servers get copies of the same data folder, and a test compares (a) the answers of every path of DESIGN section 8, (b) the tasks and parameters each would hand to MaaCore for the same list, weekday and settings, (c) the generated task files. Every difference is either fixed or written down as intended. The crafting code is compared by dry runs of both on the same device and by the cases that `tests/fake_maacore.c` describes today. The test is `tools/compare.py`, run with maa-webui's interpreter: maa-webui in-process with its stand-ins for maa and adb (and an installation lock of its own, so it never holds up running instances), MaaCrossPlatform on a `migrate`d copy with the stand-in MaaCore; for (b) maa-webui's rendered maa-cli files go through `maacpfs run` (M1's importer) to the same stand-in, and the calls are compared with params as parsed JSON. Its list `INTENDED` names each difference that is meant, with the reason.

## 12. Packages and the program's own updates

| System | Package | Note |
|---|---|---|
| Windows x64, arm64 | `MaaCPFS-X.Y.Z-windows-<arch>-setup.exe`, Tauri's NSIS installer for the current user (no administrator; WebView2 fetched when missing), and `MaaCPFS-X.Y.Z-windows-<arch>.zip`, portable: `MaaCPFS.exe`, a `data` folder, `.maacpfs-install` saying `portable` | unsigned programs get a SmartScreen warning; the app's program also takes the CLI's commands, its output into the console it was started from |
| macOS 13.3 or later, universal | `MaaCPFS-X.Y.Z-macos-universal.dmg` with `MaaCPFS.app`, a link to Applications and a README; `…-macos-universal.app.tar.gz` for its own update | without an Apple Developer ID (99 USD a year) the user must allow it by hand; signed for the machine only (ad hoc), and without the hardened runtime, which would refuse MaaCore's library |
| Linux x86-64, aarch64 | AppImage and `.deb` with the app, both made by Tauri; `tar.gz` with `maacpfs` alone, an install script and a systemd unit for headless use | the first packages to be made |

- MaaCore is not inside the package; the first run downloads MAA's package and our patched library.
- Inside the AppImage the program keeps the pipe of the image's runtime to itself (`platform::keep_image_to_ourselves`, first thing at its start; since 0.1.14). The runtime keeps the image mounted until nothing holds that pipe, and every program started from the app took it along: the worker, the window's own processes, an adb server, and the new program after an update, which then kept the old image mounted, its runtime running and its replaced file on the disk, one more of each with every update. A program that is not part of the image is also started in the user's home folder, not in the image (`platform::leave_appimage`).
- On Windows the update of the portable zip replaces `MaaCPFS.exe` in place (a running program may be renamed there), the old one kept as `MaaCPFS.old.exe`. An installed app (`uninstall.exe` beside it) downloads the new installer into `cache/download/`, ends, and has it run without questions (`/S /UPDATE /R`, with `/ARGS --hidden` when no window was shown): it ends what is left of the app, replaces the program, keeps the shortcuts and the entry under Apps, and starts the app again.
- On a Mac the update replaces `MaaCPFS.app` as a whole, once the new program has answered `--version` (which also proves its signature), keeps the old one as `MaaCPFS.app.old`, and opens the new one through `open`, so that macOS counts it as the app and not as a child of the old one. Refused inside the `.dmg` and in the read-only copy macOS makes of an app opened where the browser put it (App Translocation).
- Own updates: the server looks for a newer release once a day from its start, whether or not MaaCore updates by itself (before 2026-12-22 only beside the automatic MaaCore update, so with that off it never looked). Installed from this project's GitHub releases, on a click, never by itself, digest checked, the old version kept for going back. A run in progress is a warning, not a refusal (the user's choice, 2026-12-23): 409 `runs_active` with the users' `names`, and with `"stop_runs": true` the update goes on and stops them once the new program is in place. Timers do not hold it up; one that falls into the restart is missed. This replaces the update by `git`.
- Releases: a tag `vX.Y.Z` naming the workspace's version starts `.github/workflows/release.yml`, which builds the page and the program for x86-64 and aarch64 and puts `maacpfs-X.Y.Z-linux-<arch>.tar.gz` (the program, `install.sh`, `maacpfs.service`, `README.txt`, the licence), the app's `MaaCPFS-X.Y.Z-linux-<arch>.AppImage` and its `.deb` into the release of that tag. They are built on Ubuntu 22.04, so they run on systems as old as it. Started by hand, the workflow builds them without a release. `install.sh` puts the program into `~/.local/bin`, marks it as such an install (`.maacpfs-install`), and enables the systemd user unit `maacpfs.service` (`--no-service`, `--uninstall`, which keeps the data).
- The update itself, for such an install (`POST /api/webui/update` `{"version"}`, the newer release the page showed): the release's package for this machine, its SHA-256 checked against GitHub's digest, the new program checked to say `maacpfs X.Y.Z`, the old one kept as `maacpfs.old` (for the AppImage: `MaaCPFS-X.Y.Z-linux-<arch>.AppImage` in place of the running one, the old kept as `<name>.old`; it is not started to check it, which would need FUSE), then the server ends gracefully and the new program takes the same process with the same arguments. Its steps (`download`, `check`, `replace`, `restart`) are in `cache/webui_update.json` as maa-webui's page reads them, its lines in `cache/webui_update.log` (`GET /api/webui/log`); the new program marks it done when it serves. The AppImage's app runs the server, which updates it the same way, and the new app starts in the old one's place once that has ended, with the user's environment and not the old image's (`platform::leave_appimage`, as every program of the system the server runs): up to 0.1.7 it did not come back on a system whose `/usr/bin/env` needs a newer libsystemd than the image has (Ubuntu 26.04). A `.deb` is updated by the package manager and a build from the source by git and cargo: `eligible` says so.

## 13. maa-webui and the move

- maa-webui stays its own project: Linux, on maa-cli. While this one is being written it gets fixes only.
- The page is written again from maa-webui's page at a named commit. Later fixes to the page there are carried over by hand until the move.
- The two never run on the same device at the same time.
- `maacpfs migrate <checkout>` turns `data/` and `instances/<name>/` into profiles with the same slugs, names, lists, timers and switches; reads ports and options from `local.env` and `gateway.env` into `server.json`; and names the systemd units to remove. All timers arrive switched off. It copies: the old checkout stays usable, nothing is deleted.
  It copies per instance `config.json`, `queue.json`, `state.json` (timers off, no planned container stop), `depot.json`, `permits.json`, the plan files of 自定义基建配置 (`maa/infrast/`), the 作业 and the run log of the last three days; MaaCore's own folder (caches, debug log) stays behind. Slugs and names as the gateway shows them, the main instance first, then by port. Into `server.json`: the gateway's address and allowed hosts, the main slug, each instance's container, and the activity, 作业, stage table and docker settings. A data folder already in use is refused.
- MaaCore as maa-cli installed it can be adopted in place: `--adopt-core` (Linux and macOS) makes `core/<version>/` of links to maa-cli's `lib/` and `resource/`, and `hot/` a link to its MaaResource; the next update adds the patched library beside them.
- Committed files carry no personal names, addresses, host paths or container names; machine settings stay out of git; README in Chinese with an English version.

## 14. Milestones

| | Milestone | Contains | State |
|---|---|---|---|
| M1 | Engine, Linux | worker and protocol, tasks handed to MaaCore, callbacks, log lines, stop and pause, with MAA's own library; comparison runs | done |
| M2 | Patched MaaCore, Linux | our crafting code as C++, the few changed lines, the patch number, the build job for x86-64, dry runs, then real crafting | done |
| M3 | Server and page, Linux | every path of the API, store, scheduler, profiles, 牛杂, 自动战斗, updates of both libraries, the page written again in Svelte, the comparison test, `migrate`  | done |
| M4 | App and packages, Linux | Tauri window and tray, first run, remote access and password, own updates, AppImage, `.deb`, headless install  done |
| M5 | Windows | process control and paths, emulator configs, extras, find it for me, start and stop per emulator, the Windows client, the patched library | |
| M6 | macOS | PlayCover, Mac emulators, the app bundle and its permissions, the patched library | built; test builds since `v0.1.5`, not yet tried with the game |

M1 was checked on a device with MaaCore v6.23.5 (Official client, Redroid): a whole daily list (开始唤醒, two 理智作战, 仓库识别, 基建换班, 自动公招, 信用收支, 领取奖励) of 820 callbacks. maa-cli's own code, given the same callbacks, writes the same log lines (`crates/maacpfs/examples/replay.rs`), and MaaCore's log shows the same options and params as with maa-cli, except for the `server` of the drop reports (3.3). Pause, continue, stop, stop while paused, a picture during the run, a killed server and an address without a device were tried there too. The recruitment permits (DESIGN 9.7) come as a callback, `ProcessTask` with the text of the generated task, so MaaCore's log file is not read any more.

M2 was checked on the same device with the patched MaaCore v6.23.5, built here with MAA's own build kit (about 6 minutes for all of MaaCore, 1 minute after a change to our files):
- **dry run** of the account's whole 库存合成 plan (37 wants): the depot scanned in 12 s, all 29 workshop items found, opened and recognised (8.3 s an item, as with maa-webui's hook), the factory's product read (赤金) and all 8 dual chips found in its chip list; nothing crafted or changed;
- **库存合成** of one 技巧概要·卷3: crafted, the stock followed, the operator taken out of the workshop afterwards;
- **合成数量 2** on the opened recipe: both units in one batch, the number raised, read back and checked against the morale cost;
- **ingredients on the way**: one 提纯源岩 with its ingredient at 0, so four 固源岩组 crafted one level down first, each time back to the parent recipe;
- **双芯片**: 2 医疗双芯片 and 2 辅助双芯片 made in a factory (two classes in a row, the number 2 raised and read back), the line set back to 赤金 and checked; the two classes the plan wanted but whose 芯片组 were short were skipped with the reason;
- the first real try stopped before 开始加工 and crafted nothing: a task with a base task does not inherit the base's template name (9.2), now named.

Not seen yet: 合成数量 or 库存合成 over several operators, a grey 去查看 label, other clients.

M3 was checked against maa-webui, in a browser and partly live:
- **The comparison test** (`tools/compare.py`, section 11) on copies of all five instances of a real maa-webui checkout: the answers of every path, the documents and revisions after changes, the refusals and the calls that reach MaaCore for each instance's list on the same day are the same, but for the differences its list `INTENDED` names with their reasons (`capabilities`, the program's own version, texts and links, timers off after `migrate`, no maa-cli, the depot scan inside the patched 库存合成, the folder of the plan files, another HTTP library's wording). It found two faults, both fixed: a list of 关闭游戏 alone was refused, and `last_auto_update` had another shape.
- **The page** in a headless browser against `maacpfs serve`, in both languages, every view and its actions, with stand-ins for MaaCore, adb, docker and every server outside: three faults of the page and two of the server fixed (among them an open event stream that held up the shutdown).
- **`migrate`** of that checkout into a scratch folder: five profiles, every list and every setting equal to the original, no file set aside.
- **Live**: on the device, 开始唤醒, 领取奖励 and 关闭游戏 with the patched MaaCore, the connection test and a screenshot. The updater against the real servers into an empty data folder: MAA's v6.23.5 package for Linux (230 MiB) checked against GitHub's digest, unpacked and loaded; the six changed-task files; MaaResource. A second update found everything current (versions and ETags). After `core.yml` had published the release `maacore-v6.23.5`, an update added the patched library (4 MB, SHA-256 checked), which loads with patch 1.
- CI by hand on Linux, Windows and macOS.

Not seen yet in M3: an automatic update and a timed run started by the scheduler for real, and Waydroid or a docker container started and stopped for real (stand-ins only).

M4 was checked on this machine, on its GNOME desktop and in GitHub Actions:
- **Password and remote access**: HTTP tests as another device (another Host): the redirect to the login, a wrong password, the hold after five, the session cookie, log out, the local settings refused; listening on every address with this machine's LAN addresses accepted. The login page, the local settings (every section, the restart) and the first run in a headless browser, both languages.
- **Own update**: a copy of the program marked as a `tar.gz` install and a stand-in release with its digest: downloaded, checked, the old program kept, the new one started in its place with the same arguments.
- **The app** on a private X display (Xvnc): the window on its own server, the server's restart, the page that says why the server did not start, a second start handing over to the first, the local settings in their own window. On the GNOME desktop (Ubuntu's AppIndicator extension), the tray's menu driven over D-Bus: a profile's line, switching off all timers, the start with the system on and off, the settings window, Quit ending the app, its server and its icon.
- **Packages**: the release workflow, started by hand, built the `tar.gz`, the AppImage and the `.deb` for x86-64 and aarch64 on Ubuntu 22.04. The x86-64 `tar.gz` installed into a scratch home (its program needs glibc 2.34); the first AppImage ended at its start because the tray's library did not load against its own GLib, which Tauri's bundler now bundles (the tray is declared in `tauri.conf.json`, section 6); the AppImage built since runs on this newer desktop, with its tray, and quits from it.
- CI by hand on Linux, Windows and macOS.

After M4, `v0.1.0` was published by the release workflow (six packages, each with GitHub's digest), and the `tar.gz` install's own update was checked against it: a program built as 0.0.9 and installed into a scratch home found the release, downloaded and checked the package, kept itself as `maacpfs.old`, and the same process went on serving as 0.1.0, in about two seconds.

`v0.1.1` (2026-12-22) closes the Linux side: M1 to M4 with what testing 0.1.0 showed (touch input always on; 设置 → 界面 for the machine's own screens; 多用户模式, off by default, with one user and `/` straight to 一键长草; one LAN address, no QR codes; a UTF-8 character set for the app; 更新 MaaCore bringing the resources at the first install; 牛杂 asking again after an update; a daily release check). Windows (M5) comes next.

`v0.1.2` (2026-12-22) carries the first Windows packages, as test builds, so that they can be tried on a real Windows PC (M5's plan, steps 2 to 5). The patched MaaCore for Windows x64 and arm64 was published the same evening, into `maacore-v6.23.5`; its crafting functions have not been tried on Windows yet.

First test on a real PC (2026-12-22, Windows 10 x64, MuMuPlayer 6.8.24 with Android 15): the first start with MAA's package, the resources and Google's adb, 检测模拟器, the connection test, the screenshot panel with taps, swipes and 返回, runs with 暂停 and 停止 (adb still answers after it), MuMu's 截图增强模式 (5 ms a picture against 170 to 200 ms by adb) and 退出模拟器 work. Corrected after it: the start of MuMu's instance, 运行结束后关闭模拟器 (never planned), the settings form after 检测模拟器, one instance offered twice, a log stream gone silent (now a `ping` every 15 s, and the page opens a stream anew after 40 s of silence), and a click on 停止 just after a run's end, which started the next one (the button rests for 1.5 s).

The same day on the same PC: adb over the network works from the connection test to a run that starts and closes the game (0.1.2). The CN Windows client was attached and played only with `MaaWin32ControlUnit.dll` copied beside the program and with ScreenDC (5.2); both are corrected after it and to be tried again. With 0.1.3 the program's own update on Windows works (from 0.1.2, 6 s, back with the administrator rights it had), and so do the patched MaaCore, the start of MuMu's instance and 退出 模拟器. 领取奖励 did not recognise the client's task page (`Award` failed after 20 looks): not looked into, perhaps MAA's resources for that layout.

With 0.1.3 the PC client attached without the copied library and 开始唤醒 ran through; 理智作战 did not find its way to 1-7 there (MaaCore's recognition of the PC layout; the same task worked in MuMu). 0.1.4: WGC by default for that client, 以管理员身份重启, the log in Chinese; tried on the same PC the same evening: the update from 0.1.3, the restart as administrator (a no changes nothing, a yes takes 5 s, one process, the settings kept), a run's log without an English line, one entry in 自动检测连接, and 开始唤醒 on the PC client by WGC.

Not tried on Windows yet: the installer (`-setup.exe`) and its own update, arm64, the crafting of the patched MaaCore, LDPlayer, BlueStacks, Nox and MEmu. Not built: the screenshot panel for the PC client (5.4).

Not seen yet in M4: the AppImage's own update from a real release (it needs a release newer than 0.1.0), the aarch64 packages running, the tray on desktops other than GNOME, a phone scanning the QR codes. Not built: the first run does not show MaaCore's size before its download, and does not find or download adb (with M5, where MAA's own package brings adb).

M5's plan (2026-12-22), in this order, each step checked on GitHub's Windows runners and, from step 2 on, on a Windows PC:
1. **The patched MaaCore for Windows** x64 and arm64 in `core.yml`, with MAA's own runner, presets and dependencies.
2. **Packages and the program's own update on Windows:** the app (WebView2) as a per-user NSIS installer and as a portable zip (section 12; one program, which also takes the CLI's commands, instead of a second console program); the update replaces the program in place (a running `.exe` may be renamed), the old one kept; the data folder `%LOCALAPPDATA%\MaaCPFS`, or `data` beside a portable program.
3. **adb:** found beside a running emulator or on the PATH, else downloaded (Google's platform-tools) at the first start; the server starts the adb server itself before a run, so that it is not in the worker's Job Object (section 15).
4. **Emulators:** the connection configs and extras MAA's GUI offers, find it for me, start and stop per emulator (5.2, 5.3), with the page's connection form per kind.
5. **The game's Windows client:** its window found and attached (`AsstAsyncAttachWindow`), the screenshot and input methods, tap-only touch from the page (5.4).

As built for M6 (2026-12-22), before anyone has tried it with the game:
- **The app:** closing its window leaves it in the menu bar and the Dock; a click on either shows it again. Its menu bar carries 编辑, without which ⌘C and ⌘V do nothing in the window, and its own 退出 for ⌘Q, which ends a run properly. It asks macOS not to put it to sleep (App Nap), and `caffeinate` keeps the Mac and its screen awake during a run (运行任务时阻止休眠, on by default on a Mac).
- **PlayCover:** the preset has the address of the game's title bar and the screenshot mode. 优化加速模式 is the default here, not 系统屏幕捕捉 as in the Mac GUI, because it needs no permission. A missing permission is a warning in the log, not a refusal: macOS may tell a program of a new permission only after a restart.
- **MaaCore's package for macOS** keeps everything in a folder of its own name and holds two links between libraries; both are unpacked, a link only to a plain name beside it.
- **`packaging/macos/check.sh`** (in `release.yml`) opens the app from the `.dmg` on GitHub's Mac, installs MaaCore through it, loads it, starts a run that finds no device, and lets MaaCore read its test pictures (the OCR test of 3.4, which must pass where the installed MaaCore has it). It passes on the Intel machine and, since `v0.1.6`, on an Apple Silicon one (macOS 15), which GitHub seldom has free.
- **The patched MaaCore** for macOS (one file for both processors) is in `maacore-v6.23.5`; `core.yml` loads it among MAA's libraries before it may be published, on the Intel machine. Its crafting has not been tried on a Mac.
- **退出 模拟器** ends a stand-in app after the whole list and not after a single run (a server test on GitHub's Mac).
- **Not tried on a Mac:** PlayCover, a real emulator, the app's own update, the screen recording permission.

The move to MAA v6.24.0-beta.1 (the user's choice of 2026-12-29, for 0.1.18): `core-patch/base` names that pre-release, and 更新 MaaCore installs it while MAA's stable release is older (4.4). Built for it: our library's patch 1 for that release, at level 5 and published at level 6 with 紫票商店 (9.2, `docs/maa-patches.en.md`); 理智作战's resource stages by their kind and the event stages that MaaCore finds its own way, with the five old names of a saved list moved once; 领取奖励's monthly exchange in 凭证交易所; 黄票商店's two boxes and 红票商店 in 牛杂; a switch for each script; MaaFwAdb gone, and MAA's warnings about the touch modes (section 8, 5.2); 测试 OCR 兼容性 (3.4); the PC client's resource of the overseas servers (3.1); 合成玉 per sanity under an event's stage field; and three of MAA's later fixes of its task files, carried until MAA's resource has them (the user's choice, section 8). Not built, by the user's choice of the same day: MAA's tutorial levels (牛币); and the `sequential` field of a `Custom` task is not used (section 8).

The move to MAA's stable v6.24.0 (2026-12-31, 0.1.18; 0.1.18-beta.1 was the build on the pre-release): `core-patch/base` names it. MAA wrote `CustomTask` anew for `sequential` between the two, so the patch's hook for our crafting sits in `CustomTask::register_task_plugins` now, and a crafting whose settings make no sense is refused through a task name no resource has (`RefusedTask`); the library for v6.24.0 starts at patch 1 again, at level 6 as before, and asks of a borrowed support unit what the 作业 asks (9.2). From MAA's GUI: the stock under CE and LS (section 8). MAA's package has the three later fixes, so they are no longer carried. Nothing else in MAA's changes between the two needed work here: the monthly exchange, the two shops of 牛杂, the stages, the scripts' switches, the touch modes, the OCR test and the PC client's overseas resource were built for the pre-release already; 悖论模拟 finds its operator by the game's own table inside MaaCore; the rest is MAA's GUI, its WSA and Android parts, and its bindings.

The code is built and tested on Linux, Windows and macOS, with a stand-in for MaaCore (`crates/fake-maacore`). GitHub Actions runs this when started by hand, once a milestone is done, not on every push; in between, the tests, `cargo fmt` and clippy run on Linux before each commit. Windows and macOS with the real game need testers: a Windows PC with MuMu, LDPlayer, BlueStacks or the game's Windows client, and an Apple Silicon Mac with PlayCover.

## 15. Open questions

- **adb location:** today it can be typed in the page (on Windows only on the machine itself, 5.3). Planned: only in the app's local settings, with the other paths.
- **Windows:** an adb server that MaaCore starts would belong to the worker's job object, and be frozen and ended with it. Planned: the server starts adb itself, before the run.
- **PlayCover:** whether MaaTools takes a second connection beside MaaCore's (5.4); whether the permission to record the screen, given to the app, covers the worker it starts; whether macOS lets the ad hoc signed app replace itself in Applications.
- **MaaMacGui's licence** (section 10).

## 16. Risks

- **MaaCore's internals change.** The patch and the generated task files depend on them. A conflict or a build error is seen before anything is published. A change in how a step behaves is not; it shows as a crafting run that ends early, and is fixed then. If MAA rewrites its crafting plugin, our part has to be written again.
- **The patch grows.** Every further change to MAA's lines makes the next release harder. The rule: new behaviour goes into our own files, and into MAA's lines only where there is no other way.
- **Two sources for one MaaCore.** The patched library is published by this project, so its build job and releases must be guarded like the program itself.
- **A rewrite loses details.** maa-webui's behaviour is in 9,000 lines that were corrected by real runs. The comparison test (section 11) and DESIGN.md are the guard against that; what neither covers shows only in use.
- **Windows:** freezing a process tree is less common there than on Linux and needs care; emulators change their consoles between versions (MAA's code carries several fallbacks for that reason).
- **macOS:** permissions and signing decide whether the app is usable at all for other people; PlayCover support is called experimental by MAA itself.
- **Sleep:** desktops and laptops sleep. A timer that falls into sleep is missed, as when the server is off today.
- **Memory:** every running profile holds its own MaaCore, a few hundred MB each.
