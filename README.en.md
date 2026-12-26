[简体中文](README.md) | English

# MaaCrossPlatform

MaaCrossPlatform is a cross-platform program around [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights): a local server, a desktop app and a web page that other devices can open. The aim is every function of the original MAA on Linux, Windows and macOS. The repository, the program and its files are still named MaaCPFS (`maacpfs`).

> [!WARNING]
> Early development, ~~bugs in surplus~~ [please help us](https://github.com/gypsyzz/MaaCPFS/issues)

**This project is not made by the MAA team and does not work with it.** The use of MaaCore is subject to [MAA's terms](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md).

## Screenshots

The user list, 一键长草 during a 1-7 battle (Chinese in dark, English in light), and the page on a phone.

<p align="center">
  <img src="docs/screenshots/users.webp" width="100%" alt="The user list">
</p>
<p align="center">
  <img src="docs/screenshots/farm-zh-dark.webp" width="100%" alt="一键长草 in Chinese, dark: task list, task settings, log and the battle on screen">
</p>
<p align="center">
  <img src="docs/screenshots/farm-en-light.webp" width="100%" alt="The same page in English, light">
</p>
<p align="center">
  <img src="docs/screenshots/phone-dark.webp" width="32%" alt="The log and the screen on a phone, dark">
</p>

## Parts

- **Server**: keeps the settings, timers and log, updates MaaCore, serves the page and its interface.
- **Worker**: one per run. It loads MaaCore itself and ends with the run; a crash of MaaCore leaves the server alone.
- **App** (Tauri): a window, a tray icon, and the settings that must not be changed over the network.
- **Page**: written in Svelte, laid out like MAA's desktop program.

Functions MaaCore does not have, such as a craft count and stock crafting, come from a very small patch that is put on each MAA release and built automatically. MaaCore as MAA publishes it works too, without those functions.

The design is in [docs/SPEC.md](docs/SPEC.md).

## Progress

| | Contains | State |
|---|---|---|
| M1 | Engine (Linux) | done |
| M2 | Patched MaaCore (Linux) | done |
| M3 | Server and page (Linux) | done |
| M4 | App and packages (Linux) | done: the Linux side is complete with 0.1.1 |
| M5 | Windows | MuMu and adb over the network work on a real PC, the game's PC client in part |
| M6 | macOS | in testing: PlayCover, Mac emulators, one app for Apple Silicon and Intel |

Linux, Windows and macOS are built and tested on GitHub Actions. I have no ARM Mac; on the others I test the whole flow of the game locally as far as I can.

## Install (Linux)

Each release has, for x86-64 and for aarch64:

- `MaaCPFS-<version>-windows-<arch>.zip`: unpack it anywhere and start `MaaCPFS.exe`; everything it keeps is in the `data` folder beside it. `MaaCPFS-<version>-windows-<arch>-setup.exe` installs it for the current user instead. The programs are not signed, so Windows shows a SmartScreen warning.
- `MaaCPFS-<version>-linux-<arch>.AppImage`: the app with its server inside. Nothing to install: make it executable and start it. It updates itself from 设置 → 更新设置.
- a `.deb` of the same app, for Debian and Ubuntu; the package manager updates it.
- `maacpfs-<version>-linux-<arch>.tar.gz`: the server without the app, for a machine without a screen. `./install.sh` puts it into `~/.local/bin` and starts the systemd user unit `maacpfs.service` (`--uninstall` takes both away; the data stays). It updates itself from the page too.

On a first start nothing else is installed yet: an update under 设置 → 更新设置 installs MaaCore (MAA's package for this system and our patched library) and the resources. The app's tray opens Settings (设置): the language and theme, letting other devices open the page, a password for them, the port, 多用户模式 and the users. Without the app the same settings are `maacpfs config show`, `maacpfs config set <key> <value>` and `maacpfs config password`.

## Opening it from other devices

> [!IMPORTANT]
> **The page is plain HTTP without encryption, meant for this computer and your local network only. Do not forward or expose it to the public internet. To reach it from outside, use a VPN such as WireGuard, or SSH.**

- **VPN**: once connected to your WireGuard at home, open it as on the local network.
- **SSH**: `ssh -L 6001:127.0.0.1:6001 <user>@<computer>`, then open `http://127.0.0.1:6001/`. This counts as opening it on the computer itself: no password, and scripts and program paths can be changed.
  - Through another device of your network (`ssh -L 6001:<computer>:6001 <user>@<other device>`) it counts as another device: other devices must be allowed to open the page, a password is asked for if one is set, and scripts and program paths cannot be changed.
  - **Do not use `ssh -R` to forward it to a public server**: everyone who can reach that port would count as this computer.
- **A reverse proxy** (also only inside your network or VPN): on the same computer, MaaCPFS knows it by the headers it adds, such as `X-Forwarded-For`, and treats the visitor as another device. nginx adds none by default, so its visitors would count as this computer and skip the password: it must have `proxy_set_header Host $http_host;`, and the address in the browser (`maa.lan`, or `maa.lan:8080` when the port is not 80) goes into `allowed_hosts` in `server.json`.

## Build and test

Needs Rust 1.88 or later (1.94 for the app), and Node.js to build the page, which then goes into the program (without it the program builds too, and its pages say the page is missing).

```sh
(cd web && npm ci && npm run build)
cargo build --release
cargo test --workspace
(cd web && npm test && npm run check)
```

`maacpfs serve` serves every profile at `http://127.0.0.1:6001/` (`--host` and `--port`, or `server.json` in the data folder); its data folder is `~/.local/share/maacpfs` (`--data` for another).

The app (`crates/maacpfs-app`, Tauri 2) needs the development files of WebKitGTK 4.1, libayatana-appindicator3 and librsvg (on Debian and Ubuntu: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`). `cargo build -p maacpfs-app` builds the program; `npx @tauri-apps/cli@2 build` in `crates/maacpfs-app` builds the AppImage and the `.deb`.

A task list in maa-cli's format (`profiles/default.json` and `tasks/run.json` in a config folder) can also be run without the server, with the MaaCore that maa-cli installed but without maa-cli itself:

```sh
target/release/maacpfs run --maa-config <config folder> --maa-data ~/.local/share/maa --maa-cache ~/.cache/maa --state <folder for logs and caches>
```

While it runs, `pause`, `resume`, `stop` and `screencap <file>` can be typed on the standard input.

The crafting functions (合成数量, 库存合成) need MaaCore with our patch: see [core-patch/README.md](core-patch/README.md) for building it. With MAA's own MaaCore a task that uses them is refused.

## Licence

[AGPL-3.0](LICENSE). Code of several MAA projects is used, see [CREDITS.md](CREDITS.md).
