# The device around a run

Written from the code as of 2026-12-28 (what has changed since the first version: `README.md`). Code in `crates/maacpfs/src/server/`: `start` and `finish` in `run.rs`; `container.rs`;
`prepare`, `stop` and `prepare_client` in `emulator.rs`; `waydroid.rs`; `playcover.rs`; `power.rs`; `after` and
`queue_tasks` in `render.rs`; and the end of `run` in `crates/maacpfs/src/worker.rs`.

Words: a **list run** is the whole list, started by Link Start! or by a timer. **完成后**, **任务出错时跳过** and the
computer's 睡眠 / 关机 are on 一键长草; the rest is under 设置.

## Which device a user has

- **D1.** In this order (`container::device_of`):
  1. the preset Waydroid: Waydroid;
  2. a container chosen under 设置 → 容器 (Linux only): that container;
  3. on Windows and macOS with the preset ADB: an emulator of this computer, known by its connection config or its
     program, at an address of this computer;
  4. otherwise none. For a phone, or adb over the network, the program starts and stops nothing.
- **D2.** The game's Windows client and the game under PlayCover are not devices in this sense. They have D9 and D10.

## Before a run

- **D3.** Only two kinds of run start the device: a list run, and a single run of 开始唤醒 that opens the game itself.
  Every other single task, 牛杂, 自动战斗 and 识别 go straight to MaaCore: they begin at a place in the game that the
  player has opened. **(chosen)**
- **D4.** Container, with 运行前启动容器 ticked: running and Android booted, the run goes on. Not running: it is started.
  Then the run waits for Android, at most 180 seconds, and 10 seconds more when the container was started here. Stopped
  by someone during the wait, it is started again. (`container::prepare`)
- **D5.** Container, without that tick: nothing is looked at or started. MaaCore tries to connect, and fails if the
  container is off.
- **D6.** Emulator, with ADB 连接失败时尝试启动模拟器 ticked and a program set: answering and booted, the run goes on.
  Otherwise the program is started with its arguments and the run waits for Android, at most the set seconds (120 by
  default). Without the tick or the program: as D5. (`emulator::prepare`)
- **D7.** Waydroid has no tick: for the runs of D3 its session is always started when it is not running. At most 180
  seconds for its address, adb and Android together, and 10 seconds more when it was started here. All users with the
  preset Waydroid share the one session: one start or stop at a time. (`Waydroid::prepare`)
- **D8.** The device does not come up in time: the run ends with the reason, and MaaCore is not started. 停止 ends the
  wait at once.
- **D9.** The game's Windows client, for the runs of D3: when its window is not open, and PC 客户端连接失败时尝试启动客户端
  is ticked with a program set, and the program has administrator rights, the client is started and its window waited
  for, at most the set seconds (60 by default) and 5 more. Any run without the window ends before MaaCore starts.
- **D10.** The game under PlayCover: every run asks whether the game answers. If it does not, a run that holds a
  开始唤醒 set to start the game opens it and waits at most 90 seconds; any other run, a list without such a task
  included, ends with the reason. A list that a timer starts with 强制定时启动 closes the game first and opens it again.
- **D11.** A device that is being stopped (D17) is waited for, then started again.

## After a run: 完成后

- **D12.** 完成后 follows a list run only. Never a single task, 牛杂, 自动战斗 or 识别. **(chosen)**
- **D13.** And only when the list ended by itself, however it went, also when MaaCore never got a connection; or by the
  time limit with 停止后执行「完成后」中的动作 ticked (D27). Not after 停止, not after a timer with 强制定时启动 stopped
  it, and not when the run ended before MaaCore was started (D8). (`finish`)
- **D14.** 任务出错时跳过, when ticked: after a list that did not end cleanly (a task failed, or MaaCore ended with an
  error such as no connection), all of 完成后 is left out, 睡眠 and 关机 included. A list ended by the time limit does not
  count as an error.
- **D15.** 返回主屏幕: MaaCore goes back to the device's home screen (Android's, with the game left open behind it) after
  the list. Not for the Windows client or PlayCover, which have none.
- **D16.** 退出 明日方舟: the game is closed as the list's last step.
- **D17.** 退出 容器 / 模拟器: the device of D1 is stopped as soon as the list has ended: `adb disconnect`, then
  `docker stop`, `waydroid session stop`, or for an emulator its own console, else its window, else the process on its
  port (on a Mac the emulator's app is asked to quit). With no device of D1, the run says so at its start and closes the game instead (D16). (`container::close`)
- **D18.** The device is left on when a timer of this user is waiting for an update (T19), and when another run of this
  user that uses the device has started meanwhile.
- **D19.** Only this user's own runs are looked at. Another user who is playing on the same container, or on the shared
  Waydroid, is not seen and loses the device. **(chosen:** nothing keeps two users on one device apart**)**
- **D20.** A container stopped while 运行前启动容器 is not ticked: a warning that no run will start it again.
- **D21.** Nothing else ever stops a device. One that a run has started stays on until a list with 退出 容器 has ended, or
  somebody stops it.

## The computer: 睡眠 and 关机

- **D22.** They come after the rest of 完成后, when the device has been stopped, under the same conditions (D12 to
  D14), also when the action of 完成后 itself is 无动作. (`power::after_list`)
- **D23.** Only if at that moment no other user has a run or a waiting timer. Otherwise the computer stays on, and it is
  not tried again later.
- **D24.** Then 60 seconds in which it can be cancelled, shown to every user: by 取消, or by any run that starts. If
  somebody is busy when the 60 seconds are over, it is dropped as well.
- **D25.** Timers that are due later are not looked at. A computer that sleeps or is off misses them (T6).
- **D26.** One countdown at a time: a second list that ends during it adds nothing.

## The time limit

- **D27.** 限制单次运行时长 is for a list run only, counted from MaaCore's connection, so not from the start of the
  device. When it is reached the run is stopped. 完成后 follows only with its tick (D13), and the script after the run
  only when that is ticked for stops. The limit is for the list's tasks: once MaaCore has said that they have all
  ended, it is over, and the script after the run and 完成后 follow as after any list that ended by itself, however
  long they take. (Before 2026-12-28 it could still strike then, and the list counted as ended by the limit.)
