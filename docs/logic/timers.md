# Timers

Written from the code as of 2026-12-28 (what has changed since the first version: `README.md`). Code:
`crates/maacpfs/src/server/scheduler.rs`; `start_queue_with` in `app.rs`; `plan_queue` and `game_day` in `render.rs`.

Words: a **user** is one profile (one game account). The **timer switch** is the switch in the top row (定时已启用 /
定时已停用): one per user, for all of that user's timers together (T3). **强制定时启动** and **定时执行前发送系统通知** are under
设置.

## What a timer is

- **T1.** Each user has eight timers: a time of day (HH:MM) and a tick. The time is read on the clock of the computer
  that runs the program, as in MAA. It is not converted to the time zone of the game's server: a player whose computer
  is in another zone than the server sets the times in their own clock. **(chosen)**
- **T2.** Two ticked timers with the same time count as one. (`enabled_times`)
- **T3.** The timer switch switches all of a user's timers on and off together, and it comes before their ticks: while
  it is off, no timer of that user starts anything, whichever are ticked (T12, T22). Each user has their own switch;
  another user's timers go on. It is kept across restarts. The program switches it off itself in two cases, each with
  a line in the log: the user's list was set aside (S23), or the file that keeps the switch could not be read (S24).

## When one fires

- **T4.** The program looks at the clock every 20 seconds. Each time it starts one look per user, all with the same
  reading of the clock and each on its own: no user waits for another. A user whose look before has not ended yet (T16)
  is left out until it has. (`run`, `start_looks`) **(chosen)**
- **T5.** A timer fires when the clock's hour and minute equal its time. A time fires at most once per calendar day; the
  last 64 are remembered, also across restarts. (`tick_timer`)
- **T6.** Nothing is caught up. If the program was not running in that minute, the computer was asleep or off, or no
  look fell into that minute (T4, T16), the timer is missed for that day.
- **T7.** A timer whose time is set to the current minute fires within about 20 seconds, unless that time has fired
  today already.
- **T8.** On the day the clocks go forward, a time in the hour that is skipped does not fire. On the day they go back, a
  time in the hour that comes twice fires once.

## What it starts

- **T9.** A timer starts the whole list, as Link Start! does: the ticked tasks that are scheduled for today's weekday.
  (`fire`, `start_queue_with`)
- **T10.** "Today" is the game's day, not the computer's: it changes at 04:00 in the time zone of the game's server (by
  the client type). A timer before that hour runs the weekday plan of the day before. (`game_day`)
- **T11.** No task is ticked: an error line, nothing starts. Tasks are ticked but none is scheduled for today: a warning,
  nothing starts. In both cases the time counts as fired.
- **T12.** The timer switch is off when the time comes: nothing starts, and the time counts as fired. Switching on a
  moment later does not start it.

## When something is going on already

- **T13.** The user is idle and no update is running anywhere: the list starts.
- **T14.** The same user has a run (list, single task, 牛杂, 自动战斗, 识别) and 强制定时启动 is off: the timer is skipped
  with a warning. It is not kept for later.
- **T15.** The same user has a run and 强制定时启动 is on: the run is stopped, the timer waits up to 60 seconds for it to
  end, then the list starts. That stop does not count as one by hand: no script after it, no 完成后.
- **T16.** If the run has not ended after those 60 seconds, the list does not start (error line: a run is already
  active) and the timer is lost. While that wait lasts, the same user's other timers, notice and automatic update are
  not looked at (T4): a timer of theirs whose minute passes entirely in that time is missed (T6). Other users are not
  affected.
- **T17.** With 强制定时启动 on, every list a timer starts begins by closing the game, also when nothing was running.
- **T18.** An update is running, the user's own or another user's (it holds MaaCore's installation): the timer waits for
  it. 强制定时启动 does not interrupt an update.
- **T19.** A waiting timer starts the list once the update has ended (looked at with every look, T4). It waits at most 30
  minutes from its time; then it is dropped with a warning.
- **T20.** One timer waits per user. A second one that comes due meanwhile takes the first one's place.
- **T21.** If another run of that user has started while the timer waited, T14 to T16 apply as to a timer that has just
  come due.
- **T22.** Switching the timer switch off drops a waiting timer. A run that a timer has started goes on.
- **T23.** Only the user's own run counts. Another user's run never holds a timer up, also when both use the same
  device: nothing keeps two users on one device apart. **(chosen)**

## Around it

- **T24.** The automatic update starts only while the user is idle and no timer of theirs is waiting. A timer that comes
  due during it waits (T18).
- **T25.** With 定时执行前发送系统通知, a notice comes the set number of minutes before a ticked timer, once. Only if the
  timer would start then: the user is idle or 强制定时启动 is on, the timer switch is on, and that time has not fired
  today. It is tied to its exact minute as a timer is (T6). (`Notice::due`, `tick_notice`)
- **T26.** "Next timer" on the page is the next ticked time that has not fired, by the clock alone: it does not say
  whether anything is scheduled for that day (T11) or whether a run will be in its way (T14). Nothing is shown while the
  timer switch is off. It is written as the computer's clock has it, followed by that clock's zone
  (`2026-12-28 04:02 UTC+8`), also when the page is open in another time zone.
- **T27.** A look at one user that fails (a fault in the program) ends that look alone: the looks at the other users
  and the later looks at the same user go on.
