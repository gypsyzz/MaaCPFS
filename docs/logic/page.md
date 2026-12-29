# The page

Written from the code as of 2026-12-29 (what has changed since the first version: `README.md`). Code in `web/src/`: `Saver`,
the list, the settings and the run's state in `state/store.svelte.ts`; `components/App.svelte`; `FarmView.svelte`,
`NiuzaView.svelte` and `SettingsView.svelte` in `components/views/`; `components/ShotPanel.svelte` and
`LogPanel.svelte`; `components/form/`; `components/selector/`; and in `lib/`: `rebase.ts`, `log.ts`, `logtext.ts`,
`touch.ts`, `shot.ts`, `schema.ts`, `stages.ts`, `device.ts`, `webui.ts`, `instances.ts` and `i18n.svelte.ts`. The
language a page starts in: `crates/maacpfs/src/server/page.rs`.

Words: the **page** is one user's page, in a browser or in the app's window, with the views 一键长草, 自动战斗, 牛杂 and
设置. This sheet holds what the page decides by itself; what the server does with a request is on the other sheets, and
who may open or change what is on the A sheet. The **list** and the **settings** are those of `saved.md`. The **stream**
is the one connection on which the server sends a page the run's state, the lines of the log and its other news. A
**toast** is a short message that shows for some seconds. **On the computer itself** is said of a page by its address
(W40).

## Saving

- **W1.** There is no button to save. A change shows on the page at once and is sent 0.45 seconds after the last change:
  the list whole, the settings only with what changed (S7). One save of the list and one of the settings at a time; a
  change made while a save is under way goes with the next one. The top row says 正在保存……, then 已保存 for 2.5
  seconds, or 保存失败. (`Saver`)
- **W2.** A text is saved as it is typed. A number is saved whenever what stands in its field is a number in its range.
  Anything else is marked (in a task's form its error also shows when the field is left), and nothing is sent for it:
  the last valid number stays saved. (`parseFieldText`, `wholeInput`)
- **W3.** When the server cannot be reached, or answers with a fault of its own, the page keeps the changes and sends
  them again every 5 seconds until it works. A toast says so the first time only. (`networkFailure`)
- **W4.** When the server refuses a save for what is in it (S8 to S11), a toast gives the reason. The page then gives up
  every change of that document that is not saved yet, also one that had nothing to do with the refusal, and shows the
  server's again. In 设置 every control is built anew from the server's settings, and the reason also stands at the
  control it names. (`save`, `showError`)
- **W5.** Before the page starts something that reads what is saved, it sends what is not saved yet and starts only when
  that worked: Link Start!, 单次运行, a start under 牛杂 or 自动战斗, 测试连接, 测试 OCR 兼容性 (W43), 导入 and
  以管理员身份重启. Each picture
  of the screenshot panel waits for the settings' save as well, and is then asked for whatever came of it.
- **W6.** When the page is hidden or closed, what is not saved yet is sent at once. A save of more than about 60 KB may
  not outlive a page that is being closed. (`flushAll`)

## Changed elsewhere

- **W7.** The list. When the server says that the list has changed (another page saved it, or the server changed it by
  itself, S15), the page first sends what it has not saved, then takes the server's list. Three values that the server
  changes by itself are fitted in without a conflict: 基建计划 moved on (P20), 使用源石 back to 0 (P14), and the goals
  of 干员培养 that were reached (P21). The page takes these, keeps its own unsaved changes and sends them again; where
  the page has changed the same value itself, the page's value wins. Of an open form only that field changes, and a
  field that is being typed in keeps its text. (`sync`, `rebase`, `serverChanges`, `refreshField`)
- **W8.** Anything else that another page has saved is a conflict for a page with unsaved changes of its own: its save
  is refused (S6), a toast says 数据已在别处被修改，你的更改未生效，已重新加载。, its changes are gone and the server's
  list shows. So of two pages the one whose save reaches the server first wins, and nothing is merged. A page without
  unsaved changes takes the other's list at once; the task that was selected stays selected when it is still there, else
  the first one is.
- **W9.** The settings have no such news. A page learns that another page has changed them only when it saves a change
  of its own, which is then refused and lost as in W8, or when it is loaded again; until then it shows the older
  settings. In two cases the page takes the server's settings by itself, keeping its changes that are not sent yet:
  after it has started an entry of 牛杂 or 自动战斗 (S13), and when the list has lost the task that an entry shares
  (S12). (`refresh`, `pickUp`)
- **W10.** Over the stream, and so at once, every open page of a user follows: the run's state, the timer switch (also
  when it was switched in the user list), the hint for a new user (S19), the countdown to 睡眠 or 关机 (D24), a new
  result of 识别, the depot's numbers under the stage fields, the number of 招聘许可, a new notice for the top row (W33)
  and the versions after an update.

## The list

- **W11.** 添加新任务 offers the task types that can be added. A type that the installed MaaCore does not know is shown
  and cannot be chosen. The new task goes to the end of the list, ticked, set for every weekday, with its form's usual
  values, and is selected. The first task of a type that an entry of 牛杂 or 自动战斗 shares starts with the settings
  that the entry kept (S12). (`addTask`, `newTaskParams`)
- **W12.** 重命名 with an empty name gives the task its type's name again. 复制 puts the copy right behind the task,
  with a new id, so without the once-a-day marks of S18. 删除 asks first. The order changes by dragging, by the arrows,
  or with Alt and ↑ or ↓. 全选, 清空 and 反选 change every tick at once. All of it is saved by W1. And all of it, like
  every form, can be done while a run is going on: the page locks nothing of the list for a run.
- **W13.** 周计划 shows only for the task types that have one (P1). With no day ticked, a line says that Link Start! and
  the timers never run the task. The list does not mark a task that is not scheduled today: the run's log names the ones
  it skipped (R9), and when Link Start! is refused because nothing is scheduled (R8), a toast says so with the weekday
  of the game day.
- **W14.** A task whose type the installed MaaCore does not know carries a warning mark. A task of a type that can no
  longer be added shows its saved values as plain text and cannot be changed there; renaming, the tick, the order,
  copying and deleting work as for any task. (`ReadOnlyTask`)
- **W15.** 导入: the page sends its unsaved list first; then the server imports (S32), and the page takes the server's
  list whole and selects the first imported task. The warnings of the import stay on the page until they are closed.

## Forms and 设置

- **W16.** A field of a form shows or hides by the values of other fields of the same form, looked at after every
  change. A hidden field keeps what is saved for it (P6). A field whose form says so is taken out of the task's saved
  values while it is empty or at its usual value. A tick that asks first (每日免费单抽, 每月兑换黄票商店 and the like) is set
  only after a confirmation, with 取消 as the safe answer. (`fieldVisible`, `writeField`, `askBefore`)
- **W17.** 关卡指定 and 候选关卡 take any text. Their suggestions come from the server (P11): the stages of the
  program's list, with the five kinds of resource stages in place of their highest stages (P38), and the stages of the
  events that have not ended. With 下拉框中隐藏当日不开放关卡 ticked, as it is at first, the ones that are not open now are
  left out. That tick is a setting of the user, not of the task. Under a value that will not work today stands a note:
  not open on this game day, with its days; an event that has not started, with its start; a stage that the installed
  MaaCore cannot run; an event that is over. A value is judged by the same entry of the list as on the server (P11): a
  resource stage with a number by its kind (CE-5 by CE), another code of two letters and a number by a stage of the
  list with the same letters, a stage of an event that the list does not name by that event's stages where MaaCore
  finds the stages its own way, and an `SSReopen-XX` by its event's stages; an `SSReopen-XX` that MaaCore refuses
  (P38) is noted as one the installed MaaCore cannot run. An `SSReopen-XX` whose event is not listed gets no note, and without MAA's activity data there is no note for an event that is over. A note never stops a save
  or a run. The line with a stage's drops and their stock, under the field, is B32 and B36. (`visibleStages`,
  `stageNote`, `entryOf`)
- **W18.** Suggestions and notes are asked from the server again when a stage field gets the focus and the last answer
  is more than 5 minutes old; and at once when 客户端类型 was saved, the depot's numbers changed, the stage table
  arrived or the stream came back. A form that stays open over 04:00 without any of that shows the marks of the day
  before. (`optionsDoc`)
- **W19.** 连接设置 shows the rows of the chosen 连接配置 (the preset): for the game's Windows client its ways of
  capturing, of the mouse and of the keyboard; for PlayCover the address and the way of capturing; otherwise the
  address, ADB 路径, MaaCore 连接配置, 触控模式 and the ticks below them, with the extras of MuMu or LDPlayer on Windows
  and the rows of ARPS for that config. Offered are ADB and Waydroid on Linux, ADB and the Windows client on Windows,
  PlayCover and ADB on a Mac, and the configs and ways of that system. A saved choice that is not among them stays
  offered. 触控模式 is hidden while MuMu's own touch is in effect (P32). (`presetChoices`, `connectionConfigs`)
- **W42.** 触控模式 offers ADB Input, Minitouch and MaaTouch (MaaFwAdb is gone, P32). The page shows MAA's warnings as
  its GUI does since v6.24.0-beta.1: choosing ADB Input, that it is not recommended; choosing MaaTouch while the
  连接配置 is 雷电模拟器 (LDPlayer), that swipes there take far longer than set. The choice stays as made. Choosing
  雷电模拟器 in the list of 连接配置 while MaaTouch is set shows that warning and asks whether to switch to Minitouch:
  是 switches, and the list of 触控模式 shows Minitouch at once; any other answer leaves MaaTouch. A dialog's button
  does not take a press of the keyboard in the first quarter of a second after the dialog opened: Enter on a list of
  choices opens the warning and would press its button in the same stroke. (`touchWarningKey`, `asksToLeaveMaaTouch`,
  `touchChosen`, `configChosen`, `isOpeningKeystroke`)
- **W43.** 测试 OCR 兼容性 under 设置 → 性能设置 sends what is not saved first (W5), then has the server test with the
  saved settings (R43) and waits for its answer; meanwhile 正在测试 OCR 兼容性… shows and the button is off on this page.
  It is not off during a run. The answer is one line (R44), and after a failed test MAA's advice: with the CPU, to check
  that the program's files and resources are whole; with a GPU, to choose another 推理后端, update the driver or untick
  使用 GPU 加速推理. 查看详情 has the backend asked for and the one used, why MaaCore fell back, what the process said, and
  each picture with what stands in it and what was read; for a MaaCore from before the test there is nothing to show.
  The answer stands only while 使用 GPU 加速推理, 推理后端 and 客户端类型 are as they were tested, and it is not kept: a
  page loaded again shows none. A refusal (another test, an update, no MaaCore) shows as its reason. (`testOcr`,
  `verdictLine`, `suggestionKey`, `detailFacts`)
- **W20.** 设置 → 容器 is there on Linux only, and only when a container is in effect or Docker is there to choose one.
  **(chosen)** 启动设置 is there on Windows, and on a Mac for an emulator. 运行前启动容器 is greyed without a chosen
  container, ADB 连接失败时尝试启动模拟器 without the emulator's program. Under 完成后, 退出 容器 / 模拟器 is offered
  only when there is a device to stop (D17), and 返回主屏幕 only for Android; a saved choice stays offered also when it
  no longer fits. 任务出错时跳过 shows only while one of the two choices of 完成后 is set. (`hasContainerSection`,
  `postActions`)

## Around a run

- **W21.** Link Start! and 停止 are one button, on 一键长草 and for the entries of 牛杂 and 自动战斗. It is Link Start!
  (开始识别 for 识别) while the user is idle and 停止 while any run of the user is going on, whichever view started it,
  an update included (U25). It is off while the run is being stopped, while a start is being asked for, and for 1.5
  seconds after a run has ended, so that a click meant for 停止 does not start the next run. (`startOrStop`,
  `justEnded`)
- **W22.** 单次运行 needs an idle user and a selected task. Under 牛杂 and 自动战斗 the button is also off for an entry
  that cannot be used (R12), and for one that runs 作业 while none is loaded. The buttons of 更新设置 are off while the
  user has a run (U2, U30). A start that the server refuses shows its reason as a toast; two refusals have the page's
  own words: nothing scheduled today (W13) and no stage open today (P10).
- **W23.** 暂停任务 / 继续任务 stands in the head of the screenshot panel, also while the panel is closed: only while a
  run other than an update is running, not while it is starting or being stopped (R20). The time left of a pause is
  counted on the page's own clock, from the seconds that the server gave. The top row then says 已暂停.

## Following the server

- **W24.** While the stream is connected, the run's state comes from it alone, in the order the server sent it; the
  answer to a click (a start, 停止, 暂停) is not used for it. Without the stream the page uses those answers, and asks
  for the state once when the stream breaks. In either case it asks for the state every 60 seconds, which also brings
  the next timer, the notice of the top row and the server's version. (`fromResponse`, `apply`)
- **W25.** A stream that breaks is opened again after 1 second, then after 2, 4 and so on, up to 30 seconds between the
  tries. A stream on which nothing came for 40 seconds counts as broken (the server sends a sign of life every 15; this
  is looked at every 5 seconds and when the page is shown again). Meanwhile the head of the log says
  连接中断，正在重连……. The log goes on behind the last line the page has, so no line is missing or there twice. When
  the stream is back, the page asks again for the state, the list (W7), the stage suggestions, the operators and items,
  招聘许可 and the results of 识别. (`connect`, `check`)
- **W26.** A server that was started anew: the page's log is emptied and filled from the new server's first line (S34).
  When the server's version is another than the one the page was loaded with (U34), the page sends what is not saved and
  loads itself again, once; from 设置 it comes back at 更新设置. When the server asks for the password, the page goes to
  the login and comes back to the same address afterwards (see the A sheet). (`hello`, `followServer`, `followLogin`)

## The log

- **W27.** The page keeps the last 3000 lines (the server 5000, S34). 清空 empties the panel of this page alone. The
  panel follows the newest line while its end is in view. The time before a line is the one the server stamped it with,
  on the computer's clock, not the browser's. 设置 has no log panel; 更新设置 shows the lines of an update in a panel of
  its own.
- **W28.** The server writes every line once, in English. A page in Chinese shows each line in Chinese by a table of
  rules, with the server's own line as its tooltip; a line that no rule fits is shown as the server wrote it. A page in
  English shows the lines as they are. So the same log reads right in either language, older lines included. (`chinese`)

## The screenshot panel

- **W29.** The panel is closed at first, and 仅查看 is ticked. Both are kept in the browser, apart for each user:
  another browser or device starts closed and with 仅查看 again. The panel is on 一键长草, 自动战斗 and 牛杂, not on
  设置.
- **W30.** Pictures are asked for only while the panel is open, a view with the panel is shown and the browser's tab is
  visible; one at a time, the next one 截图刷新间隔 seconds (1 to 60, 3 unless set) after the one before has arrived or
  failed. **(chosen)** When the three hold again and the last picture is older than that, one is taken at once. For the
  game's Windows client the panel asks for nothing and says that it has no picture there. A device that is off shows as
  a black screen with 设备未运行. Under PlayCover there is no picture during a run. Any other refusal shows as its own
  text. (`running`, `schedule`, `shotIntervalMs`)
- **W31.** With 仅查看 ticked the picture is only a picture. Unticked, a press of less than half a second that moves
  less than 8 pixels is a tap; a longer one a long press; one that moves is a swipe of its real duration, between 0.05
  and 3 seconds; and 返回键 sends the back key (not offered under PlayCover). The server always allows touch: 仅查看 is
  the only switch, and it is this page's own. **(chosen)** (`gestureAction`)
- **W32.** Nothing goes to the device while this user has a run that uses it (any run but an update, from its start to
  its end), unless the run is paused (R21): a hint says why. Another user's run is not looked at (T23). Nothing goes
  onto a picture that is older than 10 seconds, or after a refresh that failed: that click only takes a new picture and
  asks to click again; 返回键 needs no fresh picture. One action at a time; after each, new pictures follow 0.4 and 1
  second later. What the server refuses shows in the head of the panel. (`blockReason`, `act`)

## Notices

- **W33.** The top row has one place for a notice, in the order of U28; it leads to 更新设置. The notice before a timer
  (T25) is a toast of 30 seconds on that user's open pages. A warning about the game's settings (P35) is a dialog on
  that user's open pages, one at a time: one that comes while another is open is not shown. Inside the app's window the
  page shows none, since the app opens a window of its own. The countdown to 睡眠 or 关机 (D24) is a bar under the top
  row with 取消, on every user's page.
- **W34.** At most five toasts at once, the oldest making room. One stays 3.5 seconds, a warning 7, an error 9; only the
  warnings of an import stay until they are closed.

## Language, theme and times

- **W35.** A user's 语言 and 主题 (设置 → 界面设置) are settings of that user, kept on the server: the same in every
  browser and on every device, and no other user's. They apply at once. The user list, the login and the program's own
  settings follow the local settings instead (S3); with no language set there, the first of Chinese and English that the
  browser asks for, else Chinese. (`page.rs`)
- **W36.** `?lang=zh` or `?lang=en` in the address shows the page in that language for as long as it stands there,
  whatever is saved, and saves nothing. It stays in the address from view to view, and the boxes of the user list pass
  it on. Choosing 语言 in 设置 takes it out of the address.
- **W37.** Two times are written as the computer's clock has them: the next timer, with its zone (T26), and the times of
  the log. All others are turned into the browser's own time zone: 下次自动更新, 上次自动更新, when an event's stage
  opens, until when an entry of 牛杂 lasts, the time of a result of 识别, the dates of releases. How long a run has been
  going is counted by the browser's clock from the server's start time, so a browser whose clock is wrong shows it
  wrong. The game day behind the notes of the stage fields is the server's (P11).

## The user list

- **W38.** One box per user, a link to that user's 一键长草: the name, the run's state without the names of the tasks,
  and the next timer (as in T26) or 定时已停用. The server is asked every 5 seconds while the page is visible; when that
  fails, the last states stay. Each box has the user's timer switch (T3), usable once the user's state is known; a
  switch changed here is not undone by an answer that was asked for before the change. (`poll`, `statusLine`)
- **W39.** 添加用户 asks for a name alone (S28); afterwards the list stays open and shows the new user. While there is
  no user, a welcome takes the place of the boxes, with the choice of language (W36) and the same form. On a user's page
  the name in the top row leads back to the list; without 多用户模式 (S27) there is no name there and no way to the
  list.

## On the computer itself, and in the app

- **W40.** The page takes itself to be on the computer itself by its address alone: `localhost`, `127.x.x.x` or `[::1]`.
  A page opened on that computer by its network address counts as elsewhere. Elsewhere the fields of S9 are greyed, with
  a line saying that they can be changed only on the computer that runs the program, and 自动检测连接, 以管理员身份重启
  and the button that lets macOS record the screen are not offered. This only greys: what is allowed is the server's
  decision (S9, the A sheet). (`onThisMachine`)
- **W41.** Inside the app's window the top row leaves out the program's icon and name, and the app shows the notice
  before a timer and the warning of W33 by itself as well. The program's own settings (S14) are a screen of their own
  that needs the app's token (the A sheet): each field there is sent as soon as it is changed, and what takes effect
  only at the next start offers 立即重启.
