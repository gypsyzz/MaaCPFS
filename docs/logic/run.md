# Starting and stopping a run

Written from the code as of 2026-12-29 (what has changed since the first version: `README.md`). Code: `start`, `drive`,
`finish`, `stop` and `pause` in `crates/maacpfs/src/server/run.rs`; `crates/maacpfs/src/engine.rs`; `work` in
`crates/maacpfs/src/worker.rs`; `crates/maacpfs/src/server/script.rs`; `run_request`, `start_queue_with`, `start_task`
and `start_niuza` in `crates/maacpfs/src/server/app.rs`; `plan_queue` in `render.rs`; `InstallLock` in `install.rs`;
`mends` in `device.rs`.

Words: a **user** is one profile (one game account). The **worker** is the process that loads MaaCore for one run and
ends with it. The **code** is the run's exit code, which the page shows as 上次运行的退出码. 开始前脚本 and 结束后脚本, each
with its switch, the two ticks below them, and 运行任务时阻止休眠, are under 设置 → 运行设置. The timers have their own
sheet (T), the device and 完成后 theirs (D); how a task's settings become what MaaCore gets is on the P sheet.

## The kinds of run

- **R1.** There are five kinds: the list (Link Start! or a timer); 单次运行, one task of the list; one entry of 牛杂 or of
  自动战斗; one 识别 (公招识别, 干员识别 or 仓库识别); and an update of MaaCore or the resources. The first four use the device,
  an update does not. (`run_request`, `DEVICE_KINDS`)
- **R2.** 单次运行 runs its task whatever its tick and its 周计划 say. It has no 完成后 (D12) and no scripts (R30).
  (`start_task`)
- **R3.** An entry of 牛杂 that shares its task with the list (自动肉鸽) runs that task of the list, as 单次运行 does, when
  the list has one. Every other entry runs a task of its own (黄票商店 one or two, K41), and its options are saved
  before it starts. (`start_niuza`)

## What may start while something is going on

- **R4.** One run per user at a time, of any kind. From its start until it has ended completely, also while it is being
  stopped, every other start for that user is refused: "a run is already active". Nothing is put in a queue. What a
  timer does then is T14 to T16. (`start`)
- **R5.** Users run side by side, each with a worker and a MaaCore of their own. Nothing looks at which device another
  user's run is using (T23, D19).
- **R6.** All users share one installation of MaaCore and its resources. Any number of runs use it together; an update
  needs it alone. So an update is refused while a run of any user is active, and every start of any user is refused
  while an update is going on. A timer waits instead (T18). An OCR test (R43) holds the installation in the same way
  as a run. (`InstallLock`)
- **R7.** Without an installed MaaCore no run starts; the refusal names 设置 → 更新设置.
- **R43.** 测试 OCR 兼容性 (设置 → 性能设置, as in MAA's GUI since v6.24.0-beta.1) is no run: it needs no idle user, and it
  goes also while that user or another has a run, as in MAA. MaaCore reads the test pictures of its resource in a
  process of its own (`maacpfs ocr-test`), because a graphics card or its driver may hang or crash there; the process
  gets 60 seconds and is then ended with everything it started. It uses the user's saved settings: 使用 GPU 加速推理 and
  推理后端, and 客户端类型 for which pictures count (those for every client and those for that one). One test at a time
  for the whole program: another is refused while one goes on, whichever user asks. It holds the installation as a run
  does (R6): it is refused while an update goes on, and no update starts while it runs. Without an installed MaaCore it
  is refused (R7). A MaaCore whose resource has no test pictures (`ocr_compat/cases.json`, which MAA's resource has
  since v6.24.0-beta.1), or that has no such check, gives the answer that the test is not available. The pictures are
  taken from the last resource folder that holds MaaCore's models for reading text as well (`PaddleOCR`), because
  MaaCore takes both from one folder: the folder of MAA's package, not one of a later update that brings pictures
  alone. The test's process ends as a run's does (on macOS without MaaCore's own clean-up, which would end it with a
  failure). Nothing of it goes into the run log, and it changes no setting. (`ocr::test`, `ocrtest::child`,
  `worker::leave`)
- **R44.** The answer is judged as MAA's GUI judges it, in this order. Timed out: no end within the 60 seconds. Not
  available: R43. Crashed: the process ended before it said it was done, or ended otherwise than it said; but when it
  could not begin (the GPU could not be set, MaaCore could not be loaded), when the process could not be started, or
  when the list of pictures cannot be read or has none for the client type, the answer is that the test could not start,
  with the reason. Fallen back to the CPU: a GPU was asked for and MaaCore computed on the CPU, or with 推理后端 DirectML or
  WebGPU on another backend than that one. Recognition failed: a picture was not read, or not as it stands in it: every
  line in order, blanks not counted, each with at least the picture's score (0.8 unless MAA's list says otherwise); when
  MaaCore read no picture at all, the test could not start, with the errors of MaaCore's log. Otherwise passed, with the
  number of pictures and the backend that was used. (`ocrtest::report`)

## What a start refuses or leaves out

- **R8.** Link Start! takes the ticked tasks that are scheduled for the game's day (T9, T10). A task type without 周计划 is
  scheduled every day. No task ticked: refused. Tasks ticked, but none scheduled for that day: refused, with the day.
  (`plan_queue`, `QueuePlan::refusal`)
- **R9.** Ticked tasks that are not scheduled for that day are skipped, with one line that names them; the others run.
- **R10.** A task that would run nothing is left out with a line: a 自定任务 without a task name, a 干员培养 without plans.
  Others are left out for this run by the rules of the P sheet (a stage that is not open, a 库存合成 that cannot run). If
  no task is left that would do something, the start is refused: "nothing left to run". A list that only closes the
  game runs. (`start_queue_with`)
- **R11.** 单次运行 refuses where the list leaves out: a task that would run nothing, a stage that is not open today, a
  库存合成 that cannot run. (`start_task`)
- **R12.** An entry of 牛杂 or 自动战斗 that the page marks as not usable is refused with its reason. 合成数量 above 0 is
  refused when MaaCore has no MaaCPFS patch. 黄票商店 is refused with nothing ticked, and with 模组数据块 ticked when
  the installed resource does not have MAA's steps for it (K41).
- **R13.** A refused start starts nothing: no script runs, no device is started, the user stays idle. The page shows
  the reason; a timer writes it to the log (T11). An entry of 牛杂 may have had its options saved by then (R3).

## The steps of a start

- **R14.** In this order: 开始前脚本, if this run has scripts (R30, R31); the device (D3 to D11); the tasks that MAA's
  server changes between releases, fetched when the last fetch is older than 10 minutes; the worker; MaaCore, which is
  loaded, given the tasks and then connected to the device (R17, R18); the tasks. (`start`, `drive`, `work`)
- **R15.** That fetch does not hold a run up for long: a server that does not answer is given up after about 20
  seconds. When it fails, a warning says so and the tasks fetched before are used.
- **R16.** The run shows as 正在启动…… until the worker is started, so during the script and the wait for the device. It
  shows as 正在运行中…… from then on, which is before MaaCore has a connection.
- **R17.** The worker must answer within 15 seconds of its start; otherwise it is ended, and the run with it. MaaCore
  gets all tasks before it connects: if it refuses one, the run ends with code 3 before the device is touched.
- **R41.** In a run of the list (Link Start! or a timer), before a daily task, MaaCore takes one look at the screen
  for us. With a back arrow on it nothing is done: such a page is one the task leaves by itself, or the one it is
  meant to start on (当前/上次). Without one, the X of a popup that was left open is tapped (an announcement, an
  event's rewards after 领取奖励) and the look repeated, three taps at most. MAA's way into a task knows the back
  arrow, not a popup, and a task that began on one did nothing (seen on a PC, 2026-12-28). The look starts no game,
  logs in nowhere and confirms no notice: after the game has lost its connection the rest of the list is left alone,
  as MAA's own tasks leave it since MAA took the reconnecting out of them; only 开始唤醒 logs in again.
  It goes before 理智作战, 基建换班, 公开招募, 信用收支, 领取奖励, 仓库识别, 干员识别, 干员培养 and 库存合成, and before
  nothing else: not before 开始唤醒, which closes popups itself, 关闭游戏, 自动肉鸽, 生息演算 and 卫戍协议, which go on
  with a game of their own, and a 自定任务 or 自动战斗 of an older list.
  A run started by hand for one thing has no look at all: 单次运行 of a task, the 自动战斗 page, the 牛杂 page and the
  tools. There the user has the screen in front of them, and an X may belong to the page they opened. Nothing else
  closes a popup either, 库存合成's own way into the depot included (K7).
  The look is no task of the list: nothing of it is in the log or the summary, but one line when it closed something.
  It needs our library from level 5 on (U36): patch 5 for MAA v6.23.5, and every patch since; with an older one, or
  with MAA's own, there is no look.
  (`clears_before` in `worker.rs`, `close_popups` in the library) **(chosen)**
- **R18.** The connection is tried once. Each try that fails is followed by one step, and that by one more try, in this
  order and only where it applies: for an address of the form host:port, `adb disconnect` and a new connection; with
  连接失败后尝试重启 ADB Server ticked, the adb server is restarted; with 连接失败后尝试关闭并重启 ADB 进程 ticked, adb is
  ended by force and started again. So four tries at most. The two restarts are not done while another user has a run
  on a device; the try after them still follows. The game's Windows client and PlayCover get one try. A device whose
  resolution MaaCore does not take gets no further try. Without a connection the run ends with code 2. (`mends`,
  `mend`, `work`)
- **R19.** With 运行任务时阻止休眠 ticked the computer is kept awake from the start of a run to its end, the wait for the
  script and the device included; not during an update. If it cannot be kept awake, a warning follows the connection.
- **R45.** What MaaCore and its libraries print while a run goes on is a line of the log each, without colours. Lines
  that repeat themselves with other numbers (the library of MuMu writes two for every touch) come three times, then
  once more with the note that more of their kind are left out. Left out altogether are the two lines in which the
  inference library says, for each of MaaCore's two models at every start with 使用 GPU 加速推理 on, that a few steps of
  the model stay on the CPU (`VerifyEachNodeIsAssignedToAnEp`): they tell the user nothing. Its other warnings and
  its errors stay. (`read_output`, `Repeats`, `idle_note`) **(chosen)**

## 暂停 and 继续

- **R20.** 暂停 works only while the worker is running. It is refused, with the reason, for an update, while the run is
  starting (the script, the device, a worker that has not answered yet) and while it is being stopped. (`pause`)
- **R21.** 暂停 freezes the worker and everything it started, at once, in the middle of whatever MaaCore was doing. The
  game is not paused: what is going on in it goes on.
- **R22.** A pause lasts at most 5 minutes; then the run continues by itself, with a warning. 暂停 on a paused run does
  not move that end. 继续 on a run that is not paused changes nothing.
- **R23.** A paused run is still a run: R4 holds, a timer finds the user busy (T14, T15), and the time limit goes on
  counting and ends it (D27). 停止 lets a paused run continue first, then stops it.

## 停止

- **R24.** 停止 on the page is a stop by hand. A second one while the run is being stopped, or one without a run, changes
  nothing. Two things stop a run that are not by hand: a timer with 强制定时启动 (T15), and the program's own update
  when the user has agreed that it stops the runs. (`stop`)
- **R25.** Stopped before the worker is started: a wait for 开始前脚本 or for the device ends at once (D8), and the run
  ends there, without a code; the script itself goes on. At any other moment before the worker, the worker is still
  started, is told to stop at once and ends with code 4 without loading MaaCore.
- **R26.** Stopped while running: MaaCore is asked to stop, which it does when the step under way has ended. If the
  worker has not ended 20 seconds later, it is ended by force with everything it started. The same 20 seconds are
  given to a worker that says it is done and does not exit.
- **R27.** The program stops a run itself in one case: the connection config is ARPS and MaaCore says ARPS is not in
  effect. That is not counted as 停止. The run ends with code 4, and after a list the device is stopped and the
  computer put to sleep as 完成后 says, unless 任务出错时跳过 is ticked (D13, D14, D17, D22); what MaaCore does of 完成后
  (D15, D16) is left out.
- **R28.** The worker does not outlive the program. When the program is gone, the worker stops MaaCore and ends itself
  within 20 seconds.

## The scripts

- **R29.** How a script went never changes the run. One that cannot be started is a warning; one that ends with a code
  other than 0 is a warning with the last line it printed. (`script::run`)
- **R30.** Scripts belong to the list, always, and to 自动战斗 with 自动战斗时启用上述脚本 ticked. No other run has them:
  not 单次运行, not the entries of 牛杂, not 识别, not an update.
- **R42.** 开始前脚本 and 结束后脚本 each have a switch before their line, as MAA's GUI has since v6.24.0-beta.1. A script
  runs only while its switch is on and its line holds something; switched off, its line stays in the settings and the
  run goes as if it were empty, also for the rules below. Both switches are off for a new user; settings from before
  the switches get each one on when its line is filled in (S21). (`script::line`)
- **R31.** 开始前脚本 runs first, before the device is started, and is waited for without a limit of time. Only 停止 ends
  the wait (R25).
- **R32.** 结束后脚本 runs when the tasks have ended, however they went. It is waited for without a limit of time, and the
  run shows as running meanwhile. 停止 during it ends the run, not the script.
- **R33.** What of 完成后 comes before it and what after: 返回主屏幕 (D15) and the stop of the device (D17) come after
  it. 退出 明日方舟 (D16) comes before it, because the game is closed as the list's last task; with 任务出错时跳过 or
  限制单次运行时长 ticked the game is closed after the list instead, and then after the script. (`queue_tasks`, `after`,
  `work`)
- **R34.** It does not run when the run broke off before its tasks ended: the device did not come up (D8), no
  connection (R18), MaaCore could not be set up (R17), the worker was ended. 开始前脚本 has run by then.
- **R35.** After 停止 by hand it runs only with 手动停止时启用上述脚本 ticked, and then wherever the run was stopped: also
  before MaaCore was started, and also while 开始前脚本 is still going on. It starts when the run has ended and is not
  waited for: the user is idle and can start another run while it goes on. It does not run after a stop that was not
  by hand (R24, R27). (`finish`)
- **R36.** At the time limit the script follows the same tick (D27), and then keeps the order of R33. If MaaCore has not
  ended its tasks 60 seconds after the limit, the run ends with code 1; the script and what MaaCore does of 完成后
  (D15, D16) are left out, and the rest of 完成后 still follows where its tick says so (D13).

## How a run ends

- **R37.** A run has ended when its worker has ended; from then the user is idle (R4). The code stays on the page until
  the next run: 0, all tasks ended; 1, a task had an error; 2, no connection; 3, MaaCore could not be set up or
  refused a task; 4, stopped; 5, the worker could not reach the program; none, when the run ended before its worker
  was started or the worker was ended by force (on every system; before 2026-12-28 Windows showed code 1 there, and
  完成后 followed).
- **R38.** The last line of the run says the same in words. It is a warning when the run was being stopped, otherwise an
  error; with code 0 it is an ordinary line.
- **R39.** A task that fails does not make the program stop the list. What runs after it is MaaCore's doing; the run
  then ends with code 1. A list ended by its time limit ends with the code it would have had otherwise (D27).
- **R40.** What follows the end of a list is 完成后 (D12 to D26). An update that has ended makes every user's page read
  the versions again.
