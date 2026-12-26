简体中文 | [English](README.en.md)

# MaaCrossPlatform

MaaCrossPlatform 是围绕 [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) 的跨平台程序：本地服务 + 桌面应用 + 可从其他设备打开的网页。目标是在 Linux、Windows 和 macOS 上提供原版 MAA 的全部功能。仓库、程序和文件名仍为 MaaCPFS（`maacpfs`）。

> [!WARNING]
> 开发初期，~~bug滞销~~[请帮帮我们](https://github.com/gypsyzz/MaaCPFS/issues)

**本项目不是 MAA 团队的作品，与 MAA 团队没有合作关系。** 使用 MaaCore 须遵守 [MAA 用户协议](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md)。

## 截图

选择用户的页面，正在打 1-7 时的一键长草（中文深色、英文浅色），以及手机上打开的页面。

<p align="center">
  <img src="docs/screenshots/users.webp" width="100%" alt="选择用户的页面">
</p>
<p align="center">
  <img src="docs/screenshots/farm-zh-dark.webp" width="100%" alt="一键长草（中文，深色）：任务列表、任务设置、日志和正在进行的作战画面">
</p>
<p align="center">
  <img src="docs/screenshots/farm-en-light.webp" width="100%" alt="一键长草（英文，浅色）">
</p>
<p align="center">
  <img src="docs/screenshots/phone-dark.webp" width="32%" alt="手机上的日志和画面（深色）">
</p>

## 结构

- **服务**：保存设置、定时、日志，管理 MaaCore 的更新，提供网页和接口。
- **工作进程**：每次运行启动一个，直接加载 MaaCore，运行结束即退出；MaaCore 崩溃不影响服务。
- **应用**（Tauri）：窗口和托盘图标，以及不应该从网络上修改的设置。
- **网页**：用 Svelte 编写，布局参照 MAA 的桌面版。

合成数量、库存合成等 MaaCore 本身没有的功能，由一个很小的补丁加入 MaaCore，每个 MAA 版本自动重新打补丁并编译。也可以使用 MAA 官方的 MaaCore，只是没有这些功能。

设计见 [docs/SPEC.md](docs/SPEC.md)（英文）。

## 进度

| | 内容 | 状态 |
|---|---|---|
| M1 | 运行引擎（Linux） | 完成 |
| M2 | MaaCore 补丁（Linux） | 完成 |
| M3 | 服务和网页（Linux） | 完成 |
| M4 | 应用和安装包（Linux） | 完成：0.1.1 起 Linux 部分完成 |
| M5 | Windows | MuMu 和网络 ADB 已在真实电脑上可用，PC 端部分可用 |
| M6 | macOS | 测试中：PlayCover、Mac 模拟器、通用 App（Apple 芯片和 Intel） |

Linux、Windows 和 macOS 的编译和测试在 GitHub Actions 上进行。本人没有 ARM macOS，其余尽量在本地测试完整游戏流程。

## 安装（Linux）

每个版本为 x86-64 和 aarch64 各提供：

- `MaaCPFS-<版本>-windows-<架构>.zip`：解压到任意位置，启动 `MaaCPFS.exe`；所有数据都在旁边的 `data` 文件夹中。也可用 `MaaCPFS-<版本>-windows-<架构>-setup.exe` 为当前用户安装。程序没有签名，Windows 会显示 SmartScreen 警告。
- `MaaCPFS-<版本>-linux-<架构>.AppImage`：应用，服务包含在内。无需安装：设为可执行后直接启动。可在 设置 → 更新设置 中自行更新。
- 同一应用的 `.deb`，用于 Debian 和 Ubuntu；由包管理器更新。
- `maacpfs-<版本>-linux-<架构>.tar.gz`：不含应用的服务，用于没有屏幕的机器。`./install.sh` 把它装进 `~/.local/bin` 并启动 systemd 用户单元 `maacpfs.service`（`--uninstall` 移除两者，数据保留）。同样可在网页中自行更新。

首次启动时其他东西都还没有安装：在 设置 → 更新设置 中更新，即可安装 MaaCore（本系统的 MAA 安装包和我们的补丁库）及资源。应用的托盘菜单可打开设置：语言和主题、允许其他设备打开网页、为它们设置的密码、端口、多用户模式和用户。没有应用时，同样的设置可用 `maacpfs config show`、`maacpfs config set <键> <值>` 和 `maacpfs config password` 修改。

## 从其他设备打开

> [!IMPORTANT]
> **网页使用不加密的 HTTP，只供本机和局域网使用。不要把它转发或开放到公网。需要在外面访问时，请使用 VPN（如 WireGuard）或 SSH。**

- **VPN**：连上家里的 WireGuard 后，和在局域网中一样打开。
- **SSH**：`ssh -L 6001:127.0.0.1:6001 <用户>@<电脑>`，然后打开 `http://127.0.0.1:6001/`。这样打开等同于在本机上打开：不需要密码，也可以修改脚本和程序路径。
  - 通过局域网中的另一台设备转发（`ssh -L 6001:<电脑>:6001 <用户>@<另一台设备>`）则算作其他设备：需要先允许其他设备打开网页，设置了密码时要输入密码，也不能修改脚本和程序路径。
  - **不要用 `ssh -R` 把它转发到公网服务器**：能访问那个端口的人都会被当作本机。
- **反向代理**（同样只限局域网或 VPN 内）：与 MaaCPFS 在同一台电脑上时，MaaCPFS 靠代理添加的请求头（如 `X-Forwarded-For`）认出它，把访问者当作其他设备。nginx 默认不添加，访问者会被当作本机，跳过密码；必须加上 `proxy_set_header Host $http_host;`，并把浏览器中的地址（如 `maa.lan`，不是 80 端口时写成 `maa.lan:8080`）加入 `server.json` 的 `allowed_hosts`。

## 编译和测试

需要 Rust 1.88 或更新的版本（应用需要 1.94）；编译网页需要 Node.js，编译好的网页会打包进程序（没有它程序也能编译，只是网页会提示尚未编译）。

```sh
(cd web && npm ci && npm run build)
cargo build --release
cargo test --workspace
(cd web && npm test && npm run check)
```

`maacpfs serve` 在 `http://127.0.0.1:6001/` 提供所有用户的网页（地址和端口可用 `--host`、`--port` 或数据目录中的 `server.json` 设定）；数据目录为 `~/.local/share/maacpfs`（可用 `--data` 指定）。

应用（`crates/maacpfs-app`，Tauri 2）需要 WebKitGTK 4.1、libayatana-appindicator3 和 librsvg 的开发文件（Debian 和 Ubuntu 上为 `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`）。`cargo build -p maacpfs-app` 编译程序；在 `crates/maacpfs-app` 中运行 `npx @tauri-apps/cli@2 build` 生成 AppImage 和 `.deb`。

也可以不启动服务，直接运行 maa-cli 格式的任务列表（配置目录中的 `profiles/default.json` 和 `tasks/run.json`），使用 maa-cli 安装的 MaaCore，但不经过 maa-cli：

```sh
target/release/maacpfs run --maa-config <配置目录> --maa-data ~/.local/share/maa --maa-cache ~/.cache/maa --state <日志和缓存目录>
```

运行时可以在标准输入中输入 `pause`、`resume`、`stop`、`screencap <文件>`。

合成数量、库存合成需要打过补丁的 MaaCore，编译方法见 [core-patch/README.md](core-patch/README.md)。使用 MAA 官方的 MaaCore 时，用到这些功能的任务会被拒绝。

## 许可证

[AGPL-3.0](LICENSE)。使用了 MAA 各项目的代码，见 [CREDITS.md](CREDITS.md)。
