# What is saved

Written from the code as of 2026-12-29 (what has changed since the first version: `README.md`). Code in
`crates/maacpfs/src/server/`: `store.rs` (settings and list); `ProfileState` and `Profile` in `profile.rs`; `doc.rs`;
`log.rs`; `Depot` and `Permits` in `facts.rs`, `OperBox` in `toolbox.rs`; `names.rs`; `local.rs` and `ServerSettings`
in `app.rs` (the local settings); the config, queue and instances endpoints in `app.rs`; `today.rs`; `migrate.rs`.

Words: a **user** is one profile (one game account). The **data folder** is the one folder in which the program keeps
everything; each user has a **user's folder** in it. A user's **address name** is the part of the page's address that
stands for them (`zhangsan` for 张三); their folder has the same name. The **settings** are what 设置 holds, with 完成后,
the eight timers and the choices on 牛杂 and 自动战斗. The **list** is the task list of 一键长草. The **local settings**
are the program's own, set on the computer itself.

## Where things are kept

- **S1.** Per user, in the user's folder, each in a file of its own: the settings; the list; the state (S2); the display
  name with the time the user was added; the depot stock; the operators of the last 干员识别; the number of 招聘许可. And
  as folders: the 作业 files, the plan files of 基建换班 that the user has given, the run log, the task files the program
  makes for a run, and MaaCore's own folder with its log and caches.
- **S2.** The state is what the program notes by itself, apart from the settings: the timer switch (T3), the timer
  times that have fired (the last 64, T5), when the automatic update last ran and how it went, whether the hint for a
  new user still shows (S19), the once-a-day marks of 信用收支 (S18), and the marks of 领取奖励's monthly exchange
  (S37).
- **S3.** For the whole program, in the data folder: the local settings (the address and port to listen on, the host
  names that are allowed, 多用户模式, the users' order and the user listed first, the language and theme of the program's
  own screens, the password's hash, the programs for containers and Waydroid, where lists and updates are fetched from,
  a default container per user); the token of the local settings; the browsers that are logged in; MaaCore and the
  resources; lists that were fetched; and the folders of removed users (S31).
- **S4.** A file is always written whole and then put in the old one's place: a reader, or a crash, finds the old file
  or the new one, never a part of one. (`write_atomic`)
- **S5.** The files are read when the program starts (a new user's when the user is added) and kept in memory from then
  on. A file that is changed by hand while the program runs is not noticed, and the next save overwrites it. Two
  exceptions are read from the file every time: 多用户模式, and the language and theme of the program's own screens. Kept
  in memory only, and gone when the program ends: the result of 公招识别, a timer that waits for an update (T19), the
  notice before a timer (T25), and the lines the page's log shows (S34).

## A save from the page

- **S6.** The settings and the list each have a revision: a fingerprint of their content, not a counter, so the same
  content always has the same revision. A save must name the revision the page last saw. Without one it is refused.
  With another one than the current it is refused as changed elsewhere: nothing of it is saved, the server merges
  nothing, and the page has to load again. Two pages that save at the same moment are taken one after the other, so
  the second is refused when the first changed anything. (`check_rev`, `doc::rev`)
- **S7.** A save of the settings may hold only a part. In a section, the keys that are given replace the stored ones
  and the others stay. A list is replaced whole: the eight timers always come together. The options of the entries of
  牛杂 are kept per entry: an entry that is given replaces that entry's options, and one given as empty (null) is
  removed. (`merge_config`)
- **S8.** The result is checked whole before anything is written. Every key must be one that this version knows, and
  every value of its kind and in its range: a timer's time as HH:MM, 提前时间 1 to 1439 minutes, the interval of the
  automatic update 1 to 168 hours, the time limit of a run 1 to 11451 minutes, the wait for an emulator or the Windows
  client 10 to 900 seconds, the screenshot interval 1 to 60 seconds, and so on. The first thing that is wrong refuses
  the save and is named by its field; nothing is saved. A save that changes nothing writes nothing, and the revision
  stays. (`validate_config`)
- **S9.** Programs, their arguments, the folders programs are loaded from and the scripts around a run can be changed
  only from the computer the program runs on: adb's path, the emulator's and the Windows client's program and
  arguments, the folders of MuMu and LDPlayer, 开始前脚本 and 结束后脚本. From another device a save that changes one of
  them is refused as a whole and names that setting. The switch before each script (R42) is not among them: it can be
  set from any device, and switched on it runs the line that was set on the computer. (`owner_change`)
- **S10.** The container under 设置 → 容器 cannot be changed while the user has a run, or while the container is being
  started or stopped. A new name must be an Android container that Docker lists at that moment; when Docker cannot be
  asked, the change is refused. Nothing else waits for a run: the settings and the list can be saved while one goes on.
  (`container::check_change`)
- **S11.** The list is always saved whole. A task may hold only its id, type, name, tick, weekdays and its own
  settings. The type must be one this version knows. An id has 1 to 32 letters, digits, `-` or `_`, and no two tasks
  may share one; a task without an id gets a new one. Weekdays are the numbers 1 (Monday) to 7, kept in order and each
  once. Left out, the name is empty, the task is ticked and set for every weekday. A task's own settings are not
  checked here: any set of values is stored as it comes. (`validate_tasks`)
- **S12.** 自动肉鸽, 生息演算 and 卫戍协议 on 牛杂 show the settings of the list's first task of their type. When a save or
  an import takes the last task of such a type out of the list, that task's settings become the entry's own under 牛杂.
  They are written before the list, so that they are in one place or the other whatever happens in between.
  (`kept_settings`)
- **S13.** Starting an entry of 牛杂 or 自动战斗 stores in the settings which entry it was and the options it was started
  with. This needs no revision, and it changes the settings' revision: a page that still holds the older one is refused
  at its next save (S6). Nothing is stored when the user already has a run or the entry cannot be used. Otherwise they
  are stored before the run itself starts, and stay when it then fails to start. An entry of S12 that runs the list's
  task stores nothing.
- **S14.** The local settings are saved from the computer itself only, key by key, without a revision: the last save
  wins. Each key is checked (the port 1024 to 65535, the address one of this computer's, the users' order naming
  existing users each once); a key given as empty goes back to its default; an unknown key refuses the save, and
  nothing of it is written. The language, the theme, 多用户模式 and the users' order apply at once, the rest when the
  program starts the next time. (`save_settings`)

## What the program changes by itself

- **S15.** After each of the changes S16 and S17 the list has a new revision, and the pages that are open are told to
  load it again.
- **S16.** 使用源石 of a 理智作战 task goes back to 0 in the list as soon as a run has started with it, a list run or a
  single run, unless 允许使用源石保存状态 is ticked for that task. Only while the list still holds the number the run
  started with: another number typed in the meantime stays. (`stone_once`)
- **S17.** 基建换班 with a plan file: when a run has completed the task's shift, the list moves on to the file's next
  plan, after the last one to the first, unless the task was deleted or its plan was changed during the run.
  干员培养: a goal that a run reports as reached leaves the list, and an operator with their last goal. **(chosen)**
  (`next_plan`, `plans_left`)
- **S18.** For 访问好友 and 借助战打 OF-1 赚信用 of 信用收支 the state notes, per task of the list by its id, the game day
  (T10) on which the step was last done. With 一日只执行一次 set for the step, later runs of that day leave it out. Marks
  of days gone by are dropped when a new one is written. A task with a new id (deleted and added again, or imported)
  has no marks. (`mall_done`)
- **S37.** For each shop of 领取奖励's monthly exchange (P41) the state notes, per task of the list by its id, the game
  day on which MaaCore said that the shop's exchange was complete, and what was ticked for that shop then. Marks of
  months gone by are dropped when a new one is written. A task with a new id has no marks. (`award_exchanged`)
- **S19.** The hint for a new user shows until someone closes it, or until a run that uses the device (list, single
  task, 牛杂, 自动战斗 or 识别) has ended without an error. Then it is off for good. (`end_setup_hint`)

## At the start: missing, older and broken files

- **S20.** No settings file: the default settings are written (S28). No list file: the default list is written (S28).
- **S21.** A settings file of an older version is filled up and written again: a key that is missing gets its default,
  and a list of fewer than eight timers gets the missing ones, unticked. Settings that are gone are dropped, and a
  choice that is gone goes back to the default. Two things are converted. The old switch that stopped the device after
  a run, when it was on for a user with a container or an emulator's program (not with the preset Waydroid), becomes
  完成后 → 退出 容器 / 模拟器, whatever 完成后 was set to. And the first defaults for the game's Windows client are replaced
  by today's for a user whose preset is not that client. Since MAA v6.24.0-beta.1 two more: 开始前脚本 and 结束后脚本
  have a switch each (R42), which a file from before gets on for a line that is filled in and off for an empty one,
  so that what ran goes on running; and 触控模式 MaaFwAdb, a choice that MAA took out, becomes the default, MaaTouch.
  (`fill_config`, `LEGACY_VALUES`)
- **S38.** A list file of an older version (1, or none) names a resource stage as the stage list offered it then, by
  its highest stage (CE-6, LS-6, CA-5, AP-5, SK-5), which MaaCore took for the highest stage it could auto-deploy.
  Since MAA v6.24.0-beta.1 that is the kind alone (CE), and CE-6 is that one stage (P38). At load, in 关卡指定 and
  候选关卡 of every 理智作战, exactly these five names become their kinds, as MAA's GUI converts its own settings. Other
  spellings (ca-5) and the tasks of other types stay as they are. It happens once: the list is written again as
  version 2, also when nothing in it changed, and from then on a name means what it reads. An import (S32) is not
  converted. (`stages_by_kind`, `Store::load`)
- **S22.** A settings file that cannot be read, or that fails the check of S8 after S21, is moved aside under a name
  with the time, in the same folder. The user gets the default settings, and their log says so. A key that this
  version does not know is such a failure. So a settings file that a newer version of the program wrote with a setting
  this version lacks is set aside as a whole: the connection goes back to the default address and every timer is
  unticked. (`Store::load`)
- **S23.** The same for the list: one that cannot be read, or holds a task that fails S11 (a type this version does not
  know, for example), is moved aside as a whole and replaced by the default list. The settings are not touched by
  that, so the timers stay ticked; the default list is not the user's, though, so the user's timer switch (T3) is
  switched off with it, with a line in the log, and no timer starts that list until the user switches it on again.
- **S24.** The state. A missing file is a new user's: it is written anew with the timer switch on, no timer time fired,
  no once-a-day marks, the automatic update counted from now, and the hint of S19 showing unless the user's folder
  already holds a run log. A file that cannot be read, or holds something else than the state, is moved aside like the
  settings and the list (S22), with a line in the log, and written anew in the same way but with the timer switch
  off: what the user had set is not known, and no run that they had switched off should start by itself. A part that
  is missing in a file that can be read gets its default: a file of an older version without the timer switch means
  timers on. Anything in it that this version does not know is dropped. (`ProfileState::load`)
- **S25.** The depot, the operators and the 招聘许可: a missing file means none yet. A file that cannot be read or is not
  valid means none either, with a warning in the user's log; the file stays where it is until a later run writes a new
  one. A user whose name file is missing or broken has no name (the user list shows the address name) and is listed as
  the earliest added, without a warning.
- **S26.** Local settings that cannot be read count as empty, without a warning: every one at its default (this
  computer only, port 6001, no password, one user). The next save of S14, or of the password, does not write over that
  file: it is moved aside first under a name with the time, and a new file is written with only what that save holds,
  so the port, the password and the users' order can still be taken from the copy. In the folder of the users, anything that is not a folder with a valid address name is ignored.

## Users

- **S27.** Without 多用户模式, which is off at first, the program shows one user: the address without a name opens the
  first user of S30 at once, and nobody can be added. If there is no user at all, one is made, named 默认 (Default when
  the program's own screens are in English) with the address name `default`. Switching the mode off removes nobody:
  the other users keep their folders, their timers go on, and their pages stay reachable by their addresses.
  (`single_profile`)
- **S28.** Adding a user, with 多用户模式 only: a name of 1 to 40 characters without control characters, not the name of
  another user in any letter case; at most 32 users. The address name is made from the name and never changes
  afterwards: Chinese characters as pinyin without tones, in lower case, `-` in place of spaces and other characters,
  at most 32 characters. When it is taken (also by a folder that is no user's) or is a word of the program's own
  addresses, the smallest number from 2 is added; a name that leaves nothing gives `user<N>`. The new user starts with
  the default settings (connection ADB at `127.0.0.1:5555`, 官服, 完成后 nothing, eight timers unticked at 00:00, 03:00
  to 21:00, no automatic update, no time limit, Chinese), the default list (开始唤醒, 理智作战, 自动公招, 基建换班, 信用收支
  and 领取奖励 ticked, 自动肉鸽 and 生息演算 unticked, each with its form's default values, on every weekday), the timer
  switch on and the hint of S19. (`add_profile_as`, `choose_slug`)
- **S29.** Renaming, from the computer itself only, changes the display name alone, by the same rules for a name. The
  address name and the folder stay.
- **S30.** The users' order is the one set in the local settings; users it does not name come after, in the order they
  were added. With no order set: the user that the local settings list first (a take-over sets this, S33), then the
  others in the order they were added. (`App::listed`)
- **S31.** Removing a user, from the computer itself only, is refused while that user has a run. The user's folder is
  moved whole into a folder of removed users in the data folder, with the time in its name. The program never deletes
  it, and has no way to bring it back. What the local settings hold under the user's address name goes with the user:
  the place in the order, the place of the user listed first, and the default container. A user who is added later and
  gets the same address name starts with none of them, also before the program is started again. A local settings
  file that cannot be read is left as it is. (`remove`, `forget`)

## Import and take-over

- **S32.** 导入任务 takes a maa-cli task file as JSON: a list of tasks, or an object with `tasks`. Every task needs a type
  that MaaCore knows (库存合成, the program's own, cannot be imported). Its name and its base settings are taken;
  `variants`, `strategy` and any other key are left out, each with a warning in the log and in the answer. Imported
  tasks are ticked, set for every weekday and get new ids. They go to the end of the list or take its place, as chosen.
  No revision is asked for. One task that is wrong refuses the whole import. (`parse_task_file`, `import_tasks`)
- **S33.** `maacpfs migrate` takes over a maa-webui checkout, only into a data folder without local settings and
  without users. It copies, and changes nothing in the checkout. Per instance: the settings, the list, the state, the
  depot, the 招聘许可, the plan files, the 作业 files and the three newest days of the run log; MaaCore's own folder stays
  behind. Names and address names stay as they were, the main instance is listed first and the others by their port,
  and 多用户模式 is on when there are several. The gateway's address, port and allowed host names and each instance's
  container go into the local settings. Every timer switch arrives off. The copied files then go through S21 to S24
  and S38 like any others. An instance without a settings file, with an address name the program does not take, or
  that is there twice is left out, with a line in the report. (`migrate`)

## What grows, and its limits

- **S34.** The run log: every line gets a number counted from the program's start and goes to the open pages, into
  memory (the last 5000 lines per user) and into a file per day, by the computer's date. After a restart the page's
  log starts empty: the files are not read back. (`RunLog::push`)
- **S35.** Of those files three days are kept, today and the two before, and at most 128 MB per user in all, the oldest
  days removed first. When today's file alone reaches 128 MB, one line says so and nothing more is written to it that
  day; the page's log goes on. The limits are applied when a line is written, so a user without new lines keeps older
  files until the next one. Other files in that folder are left alone. (`prune`)
- **S36.** MaaCore's own log and caches in the user's folder are MaaCore's affair: this program sets no limit on them
  and removes nothing there. 作业 files: when a user has more than 200, loading a 作业 removes those that are older than
  an hour and that neither the list, the options under 牛杂 and 自动战斗, nor the load itself refers to; the copy a run
  reads (B37), in `ready` inside that folder, goes with its 作业. (`Copilots::prune`)
