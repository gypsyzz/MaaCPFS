MaaCrossPlatform for Windows, portable
======================================

The program and its files are named MaaCPFS.

MaaCPFS.exe is the app: it shows MaaCPFS in a window and puts an icon in the
notification area, and it runs the server that other devices may open.

Its page is plain HTTP, meant for this computer and your local network only. Do
not forward or expose it to the public internet; from outside, use a VPN such
as WireGuard, or SSH.

Everything it keeps (settings, users, MaaCore, logs) is in the data folder
beside it. Move the whole folder to move MaaCPFS; delete it to remove MaaCPFS.

On a first start, open 设置 (Settings) → 更新设置 and click 更新 MaaCore: it
installs MAA's package, the patched library and the resources.

MaaCPFS updates itself from its own page (设置 → 更新设置 → MaaCPFS); the
program it replaces is kept as MaaCPFS.old.exe.

From a terminal the same program takes the commands of the Linux package, for
example:

    .\MaaCPFS.exe config show | Out-Host

(PowerShell waits for it only when its output goes on, as with | Out-Host.)

The installer (MaaCPFS-<version>-windows-<arch>-setup.exe) puts the program in
%LOCALAPPDATA%\MaaCPFS and its data in %LOCALAPPDATA%\MaaCPFS\data instead.

This project is not made by the MAA team and does not work with it. The use of
MaaCore is subject to MAA's terms:
https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/dev-v2/terms-of-service.md
