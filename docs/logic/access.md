# Access: who may open and change what

Written from the code as of 2026-12-28 (what has changed since the first version: `README.md`). Code in
`crates/maacpfs/src/server/`: `serve` in `mod.rs`; `guards.rs`; `auth.rs`; `local.rs`; `config_cli.rs`; `page.rs`;
`router`, `login_layer`, `login`, `save_config`, `add_instance`, `restart_elevated` and `screen_recording` in `app.rs`.
The app: `main.rs` and `tray.rs` in `crates/maacpfs-app/src/`. The page: `login.ts`, `local.ts`, `device.ts` and
`appwindow.ts` in `web/src/lib/`, and `web/src/components/local/`.

Words: the **computer itself** is the one the program runs on; **another device** is anything else that reaches it. The
**server** is the part of the program that serves the page and runs the timers and the runs. The **app** is the program
with its window and its tray icon. The **local settings** are the app's own 设置 window (界面, 远程访问, 密码, 用户, 设备命令
and 高级), not a user's 设置 on the page. A **user** is one profile (one game account).

## Where the server listens

- **A1.** At first the server listens on the computer itself only (`127.0.0.1`), on port 6001: no other device reaches
  it. `maacpfs serve --host` and `--port` take the place of the saved address and port for that start.
  (`ServerSettings`, `serve`)
- **A2.** 远程访问 → 让其他设备打开此页面 in the local settings makes it listen on every address of the computer; switched
  off, on `127.0.0.1` again. This and a new port (1024 to 65535) are taken when the server starts the next time (S14):
  a bar offers 立即重启, and until then the settings say which of the two still holds. For that restart the app starts
  its server again in the same process, and its window follows to a new port; a server from the command line starts
  itself again with the same arguments. (`save_settings`, `serve_here`)
- **A3.** Switched on while no password is set, the switch first offers to set one; the fields may be left empty.
  Without a password a warning stays under the switch for as long as it is on (A25).
- **A4.** While it is on, the settings show the address that other devices open, as text and without a QR code: the
  computer's address on its main network route when that is a private one, otherwise its private IPv4 addresses.
  **(chosen)** (`shown_addresses`)
- **A5.** `maacpfs config set host` can name one of the computer's network addresses instead. The server then does not
  listen on `127.0.0.1` any more: the app's window and the browsers on the computer open it by that address, and count
  as another device (A17). (`check`, `base_of`)
- **A6.** A port that is taken: the server does not start, and no other port is tried. `maacpfs serve` ends with the
  system's reason; the app shows it in its window, and its tray says that the server does not answer. The local
  settings are a page of the server, so they cannot be opened then: the port is changed with `maacpfs config set port`,
  or the other program is ended. When what answers on that port is a MaaCPFS server, the app shows that one (A27).

## What every request must carry

- **A7.** The `Host` of a request must be a name the server goes by: the address and port it listens on; `localhost`,
  `127.0.0.1` and `[::1]` with that port; the names under 高级 → 允许的主机名, written as `name:port`; and, while it
  listens on every address, the computer's private addresses with that port (not those of virtual interfaces such as
  Docker's). Any other name is refused (421), and the message names the setting. The list is made when the server
  starts: an address the computer gets later is not on it until the next start. (`accepted_hosts`, `router`)
- **A8.** A request that a page of another site makes is refused (403): its `Origin` is none of those names, or the
  browser marks it as coming from another site. One thing passes from elsewhere: a link that opens the user list, the
  login page or a user's page. (`Guard::check`, `is_page`)
- **A9.** The API has two methods: GET reads, POST is everything else; any other method is refused (405). **(chosen)**
  Every POST must carry the header `X-MAA-WebUI: 1` (403 without it), and a body must be JSON (415 otherwise) of at
  most 2 MiB.
- **A10.** Every page is sent with a policy for the browser: it loads only the server's own files, runs no script that
  is written into the page, and is not shown inside a frame. (`PAGE_CSP`, `security_headers`)

## The password

- **A11.** There is one password for the whole program, or none; none at first. It is set, changed and removed in the
  local settings (密码) or by `maacpfs config password`, has 4 to 256 characters, and only its hash is kept. A change
  applies at once (from the command line while no server runs: at the next start), and every browser has to log in
  again. (`set_password`, `auth::hash`)
- **A12.** Without a password nothing asks who is there: whoever reaches the server (A1, A2, A7) uses every page as a
  browser on the computer itself does, but for A18 to A20.
- **A13.** With a password, a request from another device needs a login for everything but the login page, the page's
  files (scripts, styles, the icon) and the question whether a password is set and this browser is logged in. A page
  is sent to the login page, which goes on to where the browser wanted to go, always an address of this server. Any
  other request is refused (401), and the page that made it goes to the login page. (`login_layer`, `safe_next`)
- **A14.** The computer itself never needs the password (A17). The password guards the program as a whole: it does not
  tell one user from another (A22).
- **A15.** A login gives the browser a cookie for a year, which scripts cannot read and which the browser does not send
  along with requests that come from other sites. The server keeps a fingerprint of it, also across restarts, for 200
  logins: one more pushes out the oldest. The browser stays logged in until 退出登录, which ends the login of that
  browser alone, or until the password is changed or removed. A log that such a browser is following ends with its
  login, at that moment. 退出登录 shows only in a browser that had to log in: a password is set, and it is not on the
  computer itself. (`Sessions`, `logoutShown`, `log_stream`)
- **A16.** Five wrong passwords from one address within 15 minutes, counted from the first: every further try from that
  address is refused until those 15 minutes are over, the right password too, and the login page says how many minutes
  are left. A right password before the fifth wrong one clears the count. The count is not kept across a restart.
  (`held_off`, `Sessions::login`)

## The computer itself

- **A17.** A request counts as coming from the computer itself when three things hold: it comes from a loopback
  address, it asks for `localhost` or a loopback address, and it carries none of the headers that a proxy adds to what
  it passes on. So the page opened on the computer by its network address counts as another device. A reverse proxy on
  the same computer is told from the computer by those headers or by the visitor's host name; the README says how a
  proxy has to be set for that. (`is_local`)
- **A18.** Kept to the computer itself, with or without a password and whoever is logged in: the local settings (A19,
  A20); a user's settings that name programs, their arguments, folders and scripts (S9); 以管理员身份重启 (A34); and the
  button that asks macOS for the right to record the screen. The page greys those settings elsewhere, with 只能在运行
  MaaCPFS 的电脑上修改, and offers the two buttons and 自动检测连接 (Windows) only there. The page goes by its own address
  for that (`localhost` or a loopback address); what is refused is the server's decision, by A17. (`owner_change`,
  `onThisMachine`)
- **A19.** The local settings need two things: a request from the computer itself (A17), and the program's token, a
  random value that is made at the first start and kept in a file of the data folder (on Linux and macOS readable by
  that account only). The app puts the token into the address when it opens 设置…, in the part of an address that a
  browser never sends, and the page keeps it for that tab only. A browser on the computer without the token is told to
  open the settings from the tray, or to add the token from that file. (`only_local`, `token`, `takeToken`)
- **A20.** Behind them: 界面 of the program's own screens; the port and 远程访问; the password; 多用户模式, and renaming,
  removing and ordering users (S29 to S31); the programs for containers and Waydroid and each user's default
  container; the allowed host names and the addresses that lists are fetched from (S3); and ending or restarting the
  server. None of it can be done from another device, with or without the password. `maacpfs config` on the computer
  does the same without the app: through the running server, with the token, when one answers on `127.0.0.1`;
  otherwise into the settings file, with the same checks, for the next start. (`local::routes`, `config_cli.rs`)

## Users

- **A21.** 多用户模式 is off at first: one user and no list (S27). **(chosen)** Switched on, which only the local settings
  can do, the address without a name lists the users, and 添加用户 there adds one, from any device that may open the page
  (S28). With one user only, that address opens the user at once; with `?list` it shows the list.
- **A22.** There are no accounts per user. Whoever may open the page (A12, A13) sees every user in the list, with the
  name, what is running, the next timer and the timer switch; opens every user's page by its address, also the pages of
  the other users while 多用户模式 is off (S27); and does there whatever the page offers: change the settings and the
  list, start and stop runs, switch the timers, update MaaCore and the program. Only A18 and A20 are kept back.
- **A23.** The same holds for the screenshot panel: its taps and swipes are on for everyone who may open the page. 仅查看
  turns them off for that one page. **(chosen)**

## What is not protected

- **A24.** The server speaks plain HTTP: nothing is encrypted, the password and the login cookie included. It is meant
  for the computer itself and the local network, and must not be forwarded or opened to the internet; from outside, a
  VPN or SSH brings a device into the network first. **(chosen)**
- **A25.** With 让其他设备打开此页面 on and no password, everyone in the same network can open the page and do all of
  A22. The local settings say so while it is the case (A3), and before the password is removed.

## The app

- **A26.** One program is both: started without arguments, or as the start with the system starts it, it is the app;
  with any other argument it is the command line (`maacpfs serve`, `config` and the others). One app at a time: a
  second start shows the window of the first. (`start_of`)
- **A27.** The app first asks whether a MaaCPFS server answers at the address of its data folder's settings. If one
  does (a service, say), the app is a window and a tray icon for that server and starts none. Otherwise it runs the
  server itself, in its own process. (`run`, `answers`)
- **A28.** Closing the window hides it: the app stays in the tray, and the server and its timers go on. Only 退出 ends
  the app. A server of its own is asked to end first, and its runs end with it (R28): the item reads 退出（停止运行中的任务）
  while one is going on. A server that a service runs keeps running: 退出（服务继续运行）. (`quit`)
- **A29.** The tray: 打开 MaaCPFS, which a click on the icon does too; 在浏览器中打开; 设置…; a line per user with what is
  running, else that the timers are off, else the next timer; 关闭所有定时; 开机时启动; 退出. 关闭所有定时 switches off the timer
  switch of every user (T3); nothing in the tray switches them on again. 开机时启动 starts the app with the system, in
  the tray, without its window. The tray also shows the notice before a timer (T25) and the popup of P35. Keeping the
  computer awake during a run is R19. (`tray.rs`)
- **A30.** The app's window opens only its server's pages and addresses of the computer itself. A link that leads
  elsewhere, or that asks for a new window, opens in the system's browser. (`inside`, `on_server`)

## Administrator rights on Windows

- **A31.** One thing needs them: the game's Windows client. Without them the program cannot attach to the game's window:
  a run for such a user ends before MaaCore starts and does not start the client either (D9), and 连接测试 fails at its
  first step. Everything else works without them. (`game_window`, `window_test`)
- **A32.** The server is in one of three states: it has the rights; it can ask for them, which is the app on Windows
  running its own server (A27); or it cannot, which is a server started from the command line or by a service: that one
  has to be started as administrator by hand. On other systems there is no such state. Nothing remembers the rights:
  they belong to one start of the program. When the user starts the app again, or the system does (开机时启动), it is an
  ordinary start, and the question has to be answered again. (`elevation`)
- **A33.** For a user of the Windows client without the rights, 一键长草 and 设置 say that the client cannot be connected.
  Where the server can ask, the page on the computer itself offers 以管理员身份重启. A page on another device says to do it
  at the computer, because Windows' question shows there. (`adminNoteKey`)
- **A34.** 以管理员身份重启 is refused from another device, when the program has the rights already, when it cannot ask, and
  while any user has a run; the button is off during this user's own run. Then Windows asks. A no changes nothing.
  After a yes the server ends and the program starts again with the rights, on the same data folder, in the tray
  without its window when the window was hidden; it waits up to 30 seconds for the old one to end. (`restart_elevated`,
  `offer_elevation`)
- **A35.** The mark: with the rights, the app's title bar reads MaaCPFS (管理员) when the server is the app's own;
  otherwise the page's top row carries the tag 管理员. Without the rights nothing is marked. In the app's window the
  top row leaves out the icon and the name, which the title bar shows. **(chosen)** (`title`, `adminTagShown`)
