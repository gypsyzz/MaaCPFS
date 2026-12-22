简体中文 | [English](README.en.md)

# MaaCPFS

MaaCPFS（MAA Cross-Platform Full Stack）是围绕 [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) 的跨平台程序：本地服务 + 桌面应用 + 可从其他设备打开的网页。目标是在 Linux、Windows 和 macOS 上提供 [maa-webui](https://github.com/gypsyzz/maa-webui) 的全部功能，不依赖 maa-cli。

> [!WARNING]
> 开发初期，还不能日常使用。目前有运行引擎和打过补丁的 MaaCore（见下）。需要现成的网页界面，请用 maa-webui（仅 Linux）。

**本项目不是 MAA 团队的作品，与 MAA 团队没有合作关系。** 使用 MaaCore 须遵守 [MAA 用户协议](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md)。

## 结构

- **服务**：保存设置、定时、日志，管理 MaaCore 的更新，提供网页和接口。
- **工作进程**：每次运行启动一个，直接加载 MaaCore，运行结束即退出；MaaCore 崩溃不影响服务。
- **应用**（Tauri）：窗口和托盘图标，以及不应该从网络上修改的设置。
- **网页**：用 Svelte 重写，功能与 maa-webui 的网页相同。

合成数量、库存合成等 MaaCore 本身没有的功能，由一个很小的补丁加入 MaaCore，每个 MAA 版本自动重新打补丁并编译。也可以使用 MAA 官方的 MaaCore，只是没有这些功能。

设计见 [docs/SPEC.md](docs/SPEC.md)（英文）。

## 进度

| | 内容 | 状态 |
|---|---|---|
| M1 | 运行引擎（Linux） | 完成 |
| M2 | MaaCore 补丁（Linux） | 完成 |
| M3 | 服务和网页（Linux） | 完成 |
| M4 | 应用和安装包（Linux） | |
| M5 | Windows | |
| M6 | macOS | |

三个系统的编译和测试从一开始就在 GitHub Actions 上进行，测试使用一个假的 MaaCore；每个里程碑完成时手动运行一次，而不是每次推送都运行。

## 编译和测试

需要 Rust 1.88 或更新的版本；编译网页需要 Node.js，编译好的网页会打包进程序（没有它程序也能编译，只是网页会提示尚未编译）。

```sh
(cd web && npm ci && npm run build)
cargo build --release
cargo test --workspace
(cd web && npm test && npm run check)
```

`maacpfs serve` 在 `http://127.0.0.1:6001/` 提供所有用户的网页（地址和端口可用 `--host`、`--port` 或数据目录中的 `server.json` 设定）；数据目录为 `~/.local/share/maacpfs`（可用 `--data` 指定）。首次启动时尚未安装任何东西：在 设置 → 软件更新 中更新，即可安装 MaaCore（本系统的 MAA 安装包和我们的补丁库）及资源。

从 maa-webui 迁移：`maacpfs migrate <maa-webui 目录>` 把各实例复制为用户（所有定时器关闭），把网关地址写入 `server.json`，并列出需要停用的 systemd 单元；不改动原目录。加 `--adopt-core` 则直接使用 maa-cli 安装的 MaaCore，不再下载。

目前可以直接运行 maa-webui 生成的任务列表（不经过 maa-cli）：

```sh
target/release/maacpfs run --maa-config <maa-webui>/data/maa --maa-data ~/.local/share/maa --maa-cache ~/.cache/maa --state <日志和缓存目录>
```

运行时可以在标准输入中输入 `pause`、`resume`、`stop`、`screencap <文件>`。

合成数量、库存合成需要打过补丁的 MaaCore，编译方法见 [core-patch/README.md](core-patch/README.md)。使用 MAA 官方的 MaaCore 时，用到这些功能的任务会被拒绝。

## 许可证

[AGPL-3.0](LICENSE)。使用了 MAA 各项目的代码，见 [CREDITS.md](CREDITS.md)。
