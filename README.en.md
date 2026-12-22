[简体中文](README.md) | English

# MaaCPFS

MaaCPFS (MAA Cross-Platform Full Stack) is a cross-platform program around [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights): a local server, a desktop app and a web page that other devices can open. The aim is every function of [maa-webui](https://github.com/gypsyzz/maa-webui) on Linux, Windows and macOS, without maa-cli.

> [!WARNING]
> Early development, not ready for daily use. So far there are the engine and the patched MaaCore (see below). For a working web page, use maa-webui (Linux only).

**This project is not made by the MAA team and does not work with it.** The use of MaaCore is subject to [MAA's terms](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md).

## Parts

- **Server**: keeps the settings, timers and log, updates MaaCore, serves the page and its interface.
- **Worker**: one per run. It loads MaaCore itself and ends with the run; a crash of MaaCore leaves the server alone.
- **App** (Tauri): a window, a tray icon, and the settings that must not be changed over the network.
- **Page**: written again in Svelte, with the functions of maa-webui's page.

Functions MaaCore does not have, such as a craft count and stock crafting, come from a very small patch that is put on each MAA release and built automatically. MaaCore as MAA publishes it works too, without those functions.

The design is in [docs/SPEC.md](docs/SPEC.md).

## Progress

| | Contains | State |
|---|---|---|
| M1 | Engine (Linux) | done |
| M2 | Patched MaaCore (Linux) | done |
| M3 | Server and page (Linux) | done |
| M4 | App and packages (Linux) | |
| M5 | Windows | |
| M6 | macOS | |

All three systems are built and tested on GitHub Actions from the start, with a stand-in for MaaCore; it is started by hand when a milestone is done, not on every push.

## Build and test

Needs Rust 1.88 or later, and Node.js to build the page, which then goes into the program (without it the program builds too, and its pages say the page is missing).

```sh
(cd web && npm ci && npm run build)
cargo build --release
cargo test --workspace
(cd web && npm test && npm run check)
```

`maacpfs serve` serves every profile at `http://127.0.0.1:6001/` (`--host` and `--port`, or `server.json` in the data folder); its data folder is `~/.local/share/maacpfs` (`--data` for another). On a first start nothing is installed yet: an update under 设置 → 软件更新 installs MaaCore (MAA's package for this system and our patched library) and the resources.

Moving from maa-webui: `maacpfs migrate <maa-webui checkout>` copies its instances into profiles, with every timer switched off, puts its gateway's address into `server.json` and names the systemd units to stop; nothing in the checkout is changed. With `--adopt-core` MaaCore as maa-cli installed it is used in place instead of downloaded.

What can be run today is a task list as maa-webui writes it, without maa-cli:

```sh
target/release/maacpfs run --maa-config <maa-webui>/data/maa --maa-data ~/.local/share/maa --maa-cache ~/.cache/maa --state <folder for logs and caches>
```

While it runs, `pause`, `resume`, `stop` and `screencap <file>` can be typed on the standard input.

The crafting functions (合成数量, 库存合成) need MaaCore with our patch: see [core-patch/README.md](core-patch/README.md) for building it. With MAA's own MaaCore a task that uses them is refused.

## Licence

[AGPL-3.0](LICENSE). Code of several MAA projects is used, see [CREDITS.md](CREDITS.md).
