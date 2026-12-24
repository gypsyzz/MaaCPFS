MaaCrossPlatform for Mac（测试版 / test build）
============================================

程序和文件名为 MaaCPFS。需要 macOS 13.3 或更新版本，Apple 芯片和 Intel 都可以；PlayCover 只能在 Apple 芯片上使用。

安装
1. 把 MaaCPFS.app 拖到「应用程序」文件夹，再从那里打开。不要直接在这个窗口里打开。
2. 本程序没有 Apple 的开发者签名，第一次打开会被系统拦下。点「完成」（不要点「移到废纸篓」），
   然后打开「系统设置」>「隐私与安全性」，在下方找到 MaaCPFS，点「仍要打开」。
   或者在「终端」里运行：
       xattr -dr com.apple.quarantine /Applications/MaaCPFS.app
3. 第一次使用：设置 > 更新设置 > 更新 MaaCore（约 200 MB），再在「连接设置」里选择连接方式。

使用 PlayCover 时，还需要 https://github.com/hguandl/PlayCover/releases 的 PlayCover，
并在其中这个游戏的设置里开启 MaaTools。连接地址写在游戏窗口标题栏末尾的方括号里。

网页使用不加密的 HTTP，只供本机和局域网使用。不要把它转发或开放到公网；在外面访问请使用 VPN（如 WireGuard）或 SSH。

系统可能询问是否允许访问「本地网络」：连接其他设备上的模拟器时需要，否则可以拒绝。

更新在 设置 > 更新设置 里进行。被替换的旧版本保留为「应用程序」里的 MaaCPFS.app.old，可以删除。
更新后，系统可能要求重新允许「屏幕录制」权限。

设置、日志和 MaaCore 都在：~/Library/Application Support/MaaCPFS
卸载：删除 MaaCPFS.app 和上面这个文件夹。


MaaCrossPlatform (the program and its files are named MaaCPFS) needs macOS 13.3 or later, on Apple Silicon or Intel; PlayCover works on Apple Silicon only.

Install
1. Drag MaaCPFS.app into the Applications folder and open it from there, not in this window.
2. The program has no Apple developer signature, so macOS stops it the first time. Click Done (not Move to
   Trash), then open System Settings > Privacy & Security, find MaaCPFS near the end and click Open Anyway.
   Or run in Terminal:
       xattr -dr com.apple.quarantine /Applications/MaaCPFS.app
3. First use: 设置 (Settings) > 更新设置 (Update) > 更新 MaaCore (about 200 MB), then choose the connection
   under 连接设置 (Connection).

PlayCover must be the one of https://github.com/hguandl/PlayCover/releases, with MaaTools switched on in the
game's settings there. The address is in brackets at the end of the game's title bar.

The page is plain HTTP, meant for this computer and your local network only. Do not forward or expose it to the
public internet; from outside, use a VPN such as WireGuard, or SSH.

macOS may ask about devices on the local network: needed for an emulator on another device, else say no.

Updates are under 设置 > 更新设置. The version before is kept as MaaCPFS.app.old in Applications and may be
deleted. After an update macOS may ask for the screen recording permission again.

Settings, logs and MaaCore are in ~/Library/Application Support/MaaCPFS. To remove MaaCPFS, delete the app and
that folder.

This project is not made by the MAA team and does not work with it. The use of MaaCore is subject to MAA's terms:
https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md
