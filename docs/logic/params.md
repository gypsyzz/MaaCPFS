# From the settings to what MaaCore gets

Written from the code as of 2026-12-28 (what has changed since the first version: `README.md`). Code in
`crates/maacpfs/src/server/`: `plan_queue`, `sent_params`, `queue_tasks`, `after` and `plan` in `render.rs`; `today.rs`;
`mall.rs`; `stage_options` in `options.rs`; `fit.rs`; `generated.rs`; `next_plan` and `reached_goal` in `facts.rs`;
`start_queue_with` and `start_task` in `app.rs`; `message` in `run.rs`. Also `crates/maacpfs/src/prepare.rs`, `work` in
`crates/maacpfs/src/worker.rs`, and the forms in `crates/maacpfs/catalog/tasks/`.

Words: a **list run** is the whole list, started by Link Start! or by a timer; a **single run** is 单次运行 of one task.
The **game day** is the one of T10. **Left out** means: not given to MaaCore in this run; the list stays as it is saved,
unless a rule says otherwise. The device around a run is in `device.md`, the timers in `timers.md`.

## Which tasks of the list run

- **P1.** A list run takes the ticked tasks in the order of the list. Five types have a 周计划: 理智作战, 基建换班, 库存合成,
  仓库识别 and 干员识别. A task of these runs only when the weekday of the game day (T10) is ticked for it; with no day
  ticked it never runs in a list run. Every other type runs on every day. The log names the tasks that are not scheduled
  today. (`plan_queue`)
- **P2.** No task is ticked, or none of the ticked ones is scheduled today: Link Start! is refused with that reason and
  nothing starts. For a timer see T11.
- **P3.** A single run takes its one task whatever its tick and its 周计划. The rules of the day (P9 to P17) hold for it
  too. Nothing is put before or after it: no closing of the game first, no 完成后 (D12). (`start_task`)
- **P4.** A task that would do nothing is left out with a warning: a 自定任务 without a 任务名, a 干员培养 whose 培养计划 is
  empty. A single run of such a task is refused. (`nothing_to_do`)
- **P5.** When every task of the day is left out (P4, P10, P37), the list run is refused with the reasons. A list that
  holds only 退出 明日方舟 runs.

## What a form sends

Apart from the rules of this sheet, a run changes nothing about a form's values: 使用药剂, 使用源石, 指定次数, 代理倍率 and
指定材料, and the forms of 领取奖励, 自动肉鸽, 生息演算 and the others reach MaaCore as they are set.

- **P6.** A task goes to MaaCore with its type and the values of its form, by these rules. A field that the form hides
  because of another field is not sent, also when a value is saved for it (自定义基建配置文件 unless 基建模式 is
  自定义基建配置; 优先购买 and 黑名单 unless 信用交易所自动购物 is ticked). An optional field that is empty is not sent. Some
  fields are not sent while they have their usual value (指定次数 at 0), so MaaCore's own default holds. A value saved
  with the task that the form does not know is sent as it is. (`sent_params`)
- **P7.** Six fields are for the program itself and never reach MaaCore: 候选关卡, 活动结束前 48H 吃当周过期理智药,
  允许使用源石保存状态 and 过期活动关卡重置为 of 理智作战, and the two 一日只执行一次 of 信用收支.
- **P8.** 自动公招: the star levels whose tags MaaCore selects are not a choice of their own. They are the levels 4, 5 and
  6 that are ticked under 自动确认的 Tag 星级; the tick for 3 星 only confirms. (`with_derived`)

## 理智作战: the stage of the day

- **P9.** 关卡指定 without 候选关卡 goes to MaaCore as it is, also when that stage is not open today. An empty one means
  当前/上次. The one exception is P12.
- **P10.** With 候选关卡 the order is 关卡指定, then the 候选关卡 as they are listed. The first one that is open (P11) is
  fought; an empty 关卡指定 counts as open. The log says so when it is not the first. When none is open, the task is left
  out of a list run with a warning that names the stages, and a single run of it is refused. (`fight`)
- **P11.** What counts as open (`is_open`, `stage_options`):
  1. a stage of the program's list with opening days (CE-6, AP-5, CA-5, SK-5, the PR stages): on those weekdays of the
     game day, and on every day while MAA's activity data says that all resource stages are open;
  2. a stage of that list without opening days (1-7, LS-6, OF-1 and the like): always;
  3. a stage of the same series as a listed one (CE-5 beside CE-6): as the listed one;
  4. a stage of an event in MAA's activity data: from the event's start to its end, and only when the installed MaaCore
     is not older than the event asks for and its resource knows the stage;
  5. a code that looks like an event's (two letters, a dash, a number, such as AD-7), or an `SSReopen-XX`, that is in
     neither list: its event or rerun is over, so it is not open. Without activity data for this client nobody can
     tell, and it counts as open;
  6. anything else that neither list knows: open.
  An ending `-HARD` or `-NORMAL` is not looked at.
- **P12.** 过期活动关卡重置为 当前/上次: a task without 候选关卡 whose 关卡指定 belongs to an event that is over (a code as
  in P11.5, or an `SSReopen-XX`, that MAA's data no longer lists) fights 当前/上次 in this run, with a line in the log.
  The stage saved in the list stays: it is decided anew at each run. With 不切换 the stage goes to MaaCore as it is
  (P9). A new task has 当前/上次; a task from before this setting existed acts as 不切换. Without activity data nothing
  is reset. (`resets`) **(chosen)**
- **P13.** 活动结束前 48H 吃当周过期理智药, when ticked: if an event that is running ends in less than 48 hours, 无限吃 N
  天内过期的理智药 is raised for this run to the days left of the game's week (7 on Monday, 1 on Sunday), unless it is
  that high already. The event is the one of the stage that is fought; when that stage belongs to none, the first
  running event of MAA's data. The log says so.
- **P14.** 使用源石 counts for one run: as soon as a list run or a single run has started with a 理智作战 whose 使用源石 is
  above 0, the number in the list goes back to 0, unless 允许使用源石保存状态 is ticked. This happens at the start, so
  also when the run then fails or is stopped before it fights. A number that was changed in the list meanwhile stays.
  (`stone_once`) **(chosen)**
- **P15.** MAA's activity data is asked for only when a task of the run needs it (候选关卡, the 48H tick, 过期活动关卡重置为
  当前/上次, or P17). A copy is kept for 6 hours; an older one is fetched anew, and after a failed fetch the next try is
  10 minutes later. When the fetch fails, the copy from before is used however old it is.

## 信用收支

- **P16.** 访问好友一日只执行一次 (off unless ticked) and OF-1 一日只执行一次 (on unless unticked): once MaaCore has said in a
  run of this user that it is done, that part is left out of this task for the rest of the game day, with a line in the
  log. Done means: for the visits, MaaCore's step `VisitLimited` or `VisitNextBlack` (today's visits are used up, or no
  friend is left to visit); for OF-1, its step `StageDrops-Stars-3` (a clear with three stars). The mark is kept per
  task of the list. (`mall`, `mall_step`)
- **P17.** OF-1 is also left out as long as a 理智作战 of the list fights 当前/上次 (an empty 关卡指定, or one that P12
  resets): MaaCore's current stage would be OF-1 from then on. That 理智作战 has to be ticked and to have at least one
  day in its 周计划; whether it runs today is not looked at. (`fights_current`) **(chosen)**
- **P18.** The names under 优先购买 and 黑名单 that the form offers (招聘许可, 龙门币, 碳, 家具, 加急许可) are turned into the
  language of the game's client, by 客户端类型. A name that was typed and is not one of them stays as typed. While
  信用交易所自动购物 is ticked, the three operators the store sells (讯使, 嘉维尔, 坚雷) are always added to the 黑名单: they
  are never bought. (`mall::localise`)

## 基建换班, 干员培养, 开始唤醒

- **P19.** 自定义基建配置文件: a plan that comes with MaaCore is taken from the installed resource (the downloaded one when
  it brings plans, else the release's). A relative name is looked for among the user's own plan files; when no such
  file is there, the name goes on as typed. An absolute path goes on as it is. The file of any other task is looked for
  in the same way among the user's files of that task type. (`plan_file`, `prepare::complete`)
- **P20.** When a 基建换班 task with 自定义基建配置 has completed in a run, 基建计划 in the list moves to the next plan of
  the file, and after the last one back to the first, with a line in the log. Not after a task that failed or was
  stopped; not when the file has one plan or the number is beyond its plans; not when the task's file or number was
  changed, or the task deleted, during the run. A file that cannot be read: a warning, and the number stays.
  (`next_plan`)
- **P21.** 干员培养: each goal that MaaCore reports as reached leaves the 培养计划 of the list at once, and an operator
  with their last goal. So a run that is stopped later leaves no reached goal behind. (`reached_goal`) **(chosen)**
- **P22.** 开始唤醒 with the game's Windows client: 是否启动客户端 always goes to MaaCore as off, because MaaCore cannot
  start that client. The program starts it itself (D9).

## What a run adds

- **P23.** 客户端类型 goes to MaaCore as an option, and into every 开始唤醒, 理智作战 and 退出 明日方舟. 理智作战 and 自动公招
  always get the server name for the drop and recruitment reports from it (CN, US, JP or KR; none for txwy); one that
  is saved with the task is dropped. (`prepare::complete`)
- **P24.** A list that a timer starts with 强制定时启动 gets a task that closes the game as its first (T17). Under
  PlayCover the program closes and opens the game itself instead (D10).
- **P25.** 完成后 退出 明日方舟, and 退出 容器 / 模拟器 when there is no device to stop (D17): a task that closes the game is
  put at the end of the list, unless the list ends with 退出 明日方舟 already. With 任务出错时跳过 or 限制单次运行时长
  ticked it is not a task of the list: it follows once the list has ended, so that it can be skipped after an error
  (D14) and still comes after the time limit (D27). (`queue_tasks`, `after`)
- **P26.** 完成后 返回主屏幕: the device's home screen, once the list has ended (D15). Not for the Windows client or
  PlayCover.
- **P27.** All tasks of a run are given to MaaCore before it connects. A task that MaaCore refuses ends the run there,
  with a line that names the task and its values. (`work`)

## Resources, connection and options

- **P28.** MaaCore loads its resource in this order, the later over the earlier: the one MaaCore was released with, the
  hot update, the tasks MAA's server changes between releases; for a client other than 官服 and B服, the folder of that
  client in each of the three; for the Windows client or PlayCover, the folder of that platform in each; last the
  program's own task files (P30). A folder that does not exist is left out. (`Installation::layers`)
- **P29.** The changed tasks are fetched before a run when the last fetch is more than 10 minutes old. Each file gets 10
  seconds, twice at most. When that fails the run starts with the ones from before, and a warning.
- **P30.** The program's own task files are written anew for every run from the resource installed at that moment:
  longer waits, about 30 seconds instead of about 14, for steps that change the account on the game's server (visiting
  friends, buying in the stores, confirming in 干员培养, claiming activity rewards); the closing of the 获得物资 window of
  the mail; and, in a list run or single run that holds 自动公招, the reading of the number of recruitment permits. When
  the resource cannot be read: a warning, and the run goes on without them. (`generated::write`)
- **P31.** The connection is the one of the settings. ADB 路径 when it is set; when empty, the `adb` of the system's
  search path, else the one the program downloaded. MaaCore 连接配置 when empty: `Waydroid` for the preset Waydroid,
  otherwise `General` on Windows, `CompatMac` on macOS, `CompatPOSIXShell` on Linux. The Windows client is reached by
  its window, with the screenshot, mouse and keyboard methods of the settings; PlayCover by its address.
- **P32.** 触控模式 goes on as set, with three exceptions: MuMu with 启用 MuMu 截图增强 and 启用 MuMu 触控增强 both ticked
  gets MuMu's own; the 连接配置 ARPS with MaaFwAdb gets MaaTouch; PlayCover always gets its own. 使用 ADB Lite, 退出时结束
  ADB 进程 and 划火柴模式 go on as set. 使用 GPU 加速推理: the number of the GPU, with DirectML or WebGPU named when
  chosen; otherwise the text is read on the CPU. (`plan`, `emulator::touch_mode`)

## Settings of the game that MaaCore cannot work with

- **P33.** The resolution, on every connection: MaaCore decides when it connects. When it refuses the size (not 16:9,
  or smaller than 1280x720), the run ends there without another try to connect, with a line in the log and a popup
  (P35) that names the size found, what to set and where. A size that MaaCore takes is left alone, without a warning.
  **(chosen)**
- **P34.** UI 缩放 of the game's Windows client, for the client of every region: read from the settings the game has
  saved, once its window is found and before MaaCore starts. Not exactly 100%: a warning in the log and the popup; the
  run goes on, though most tasks will fail. When it cannot be read: a line in the log that it has to be 100%, no
  popup, and the run goes on. (`Check::client`) **(chosen)**
- **P35.** The popup comes once per run, with everything that was found: when MaaCore has connected, or when the run has
  ended without a connection. It is a window of the app on the computer (offered for one minute) and a dialog on the
  open pages of that user. It changes nothing about the run. (`Check::tell`)

## Where the other sheets begin

- **P36.** 牛杂, 自动战斗 and 识别 build their tasks in their own way (their own sheets). Of this sheet P23 and P27 to P35
  hold for them too.
- **P37.** 库存合成 in the list becomes one task for the patched MaaCore, made from its ticked boxes, the line of
  自定义材料 and the resource's item table (its own sheet). It is left out with a warning when no box with a usable target is ticked, when the
  installed MaaCore has no patch, or when the resource names none of the ticked items; a single run of it is refused in
  these cases. A list run of which nothing else is left is refused in all three (P5): what P24 and P25 add around the
  list is no run by itself. A task for the patch never goes to a MaaCore without it: such a run ends before it
  connects. Its box 仅在有对应加成干员时加工 goes along as on unless it is stored as off, and is left out for a library of
  ours that is too old for it (K35, K37). (`prepare_stock`, `stock::render`, `needs_patch`)
