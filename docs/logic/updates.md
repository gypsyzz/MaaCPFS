# Updates

Written from the code as of 2026-12-29 (what has changed since the first version: `README.md`). Code in
`crates/maacpfs/src/server/`: `update.rs`; `install.rs`; `tick_update`, `update_ended`, `updates_switched`,
`next_update` and `maa_update_failed` in `scheduler.rs`; `start_update` and the start of a run in `run.rs`;
`release.rs`; `selfupdate.rs`; `webui_update` and `check_release` in `app.rs`; `versions.rs`; `topNotice` in
`web/src/lib/webui.ts`. For the patch numbers: `core-patch/README.md` and `core-patch/may-publish.sh`; for the level,
`Library::level` in `crates/maacpfs-core/src/lib.rs` and `for_level` in `crates/maacpfs/src/worker.rs`.

Words: three things update. **MaaCore** is MAA's package for this system. **Our library** is the patched MaaCore that
lies beside MAA's own in that package; a run loads ours when it is there, and 库存合成 and the crafting of 牛杂 need it. **The
resources** are MaaResource and the **changed tasks**, six task files that MAA's server changes between releases. **The
program** is MaaCPFS itself. MaaCore and the resources together are the **installation**. 资源更新, 更新 MaaCore, 自动更新 and
检查更新 are under 设置 → 更新设置.

## One installation for everyone

- **U1.** MaaCore and the resources are installed once, for all users. A run of any user uses the installation; an
  update needs it alone. So an update starts only while no user has a run and no other update is going on, and while it
  goes on no run of any user starts: a start by hand is refused with the reason, a timer waits (T18, T19). An OCR test
  (R43) holds the installation as a run does. (`InstallLock`)
- **U2.** An update is a run of the user who starts it: that user must be idle, and starts nothing else until it has
  ended. It cannot be paused. By hand there are two: 资源更新 does the resources (U17, U19), and 更新 MaaCore does MaaCore (U4
  to U16), with the resources when none are installed yet. Both buttons are off while this user has a run; while another
  user has one, the click is refused with the reason. (`start_update`, `core_target`)
- **U3.** Each thing has one source and no second one to fall back on: MAA's server for the name of the stable version
  and for the changed tasks; MAA's releases on GitHub for the package; this project's releases on GitHub for our library
  and for the program; MaaResource's own place on GitHub; Google for adb. `update_sources` in `server.json` can name
  others. (`Sources`)

## MaaCore

- **U4.** The version to have is the one that MAA's server names as its stable release, or the release the program is
  made for (`core-patch/base`) while the stable one is older than that. It is older while that release is one of MAA's
  pre-releases: 0.1.18-beta.1 was made for v6.24.0-beta.1 **(chosen)**; 0.1.18 is made for the stable v6.24.0, so for
  it the two are the same. Later pre-releases of MAA are not
  followed: the program stays on its own release until a stable one reaches it. When the update goes for the
  program's release instead of the stable one, the log says so: "MAA's stable release is {stable}; this MaaCPFS is
  made for {version} and looks for that one". Whenever the version to have is not the installed version, the update
  goes for it: the two are compared for being the same, not for which is the newer. That release is a new version like
  any other: while our library is in use and none of ours is published for it, the version in use stays, with the
  warning, and the release is noted as waiting (U11, U12). (`core`, `wanted`)
- **U5.** MAA's package is installed only when its SHA-256 is the one GitHub reports for it; when GitHub reports none,
  it is not installed. It may hold files and folders only (and, in MAA's package for macOS, links to a file that lies
  beside them): a path outside its folder, or any other link, ends the update. It is unpacked into a folder of its own
  and the installation is switched to it last, so a run finds either the old version or the whole new one. (`download`,
  `unpack_package`)
- **U6.** Our library comes from this project's release `maacore-<MAA version>`: the file for this system with the
  highest patch number (a file without a number counts only when there is no numbered one), checked by its SHA-256 in
  the same way. (`published`, `patched_library`)
- **U7.** MaaCore is called `v6.23.5-patch3` with our library and `v6.23.5` with MAA's own; `v6.23.5-patch` while ours
  is there and its number is not known yet. The number is noted when the library is downloaded, and again, as the
  library itself gives it, by every run that loads it. (`full_version`, `note_patch`)
- **U8.** Patch numbers start at 1 again with every MAA version, and the program compares them only among the libraries
  of one MAA version. A library is published only for the MAA release named in `core-patch/base`, and never with a lower
  number than one that is published already. **(chosen)** (`may-publish.sh`)
- **U36.** What the program asks of our library goes by the library's level, not by its patch number: what it can do,
  as a number that only grows and does not start again with a new MAA release (`AsstMaaCPFSLevel`; 5 for patch 1 of
  v6.24.0-beta.1). Our libraries for v6.23.5 have no level of their own, and theirs is their patch number, 1 to 5;
  MAA's own library has 0. 仅在有对应加成干员时加工 and the kind `elite` need level 4 (K37, K6), the look before a task
  level 5 (R41). Up to 0.1.17 the program decided by the patch number. The level is shown nowhere: the page and the
  log name the patch number (U7). (`Library::level`, `for_level`)
- **U9.** The installed version is the one to have (U4): the update only looks at our library for that version. It is
  fetched when it is missing, when a higher number is published than the one noted here, or when a numbered one is
  published and no number is noted here. Otherwise nothing changes. So MAA's own library gets ours beside it as soon as
  one is published for the installed version. (`newer_patch`)
- **U10.** That look is a bonus. When the list of our libraries cannot be read, or the file does not arrive whole, it is
  a warning line: the library in use stays, the update goes on and does not count as failed, and the next update tries
  again. **(chosen)**
- **U11.** A new MAA version, our library in use, and no library of ours for the new version: nothing of the new version
  is downloaded or installed, however old the version in use gets. The new version is noted as waiting, a warning line
  says so, and the update counts as one that went well. The version in use still gets a newer patch (U9, U10).
  **(chosen)**
- **U12.** While a version waits, the top row says MaaCore … 待适配, and 更新设置 shows a warning with the button 改用 MAA 原版.
  The button asks first, naming what stops working (库存合成 with 双芯片, 合成数量 in 牛杂, the correction of some numbers in 仓库识别),
  then installs the new version as MAA publishes it. The version counts as waiting only while our library is in use and
  that version is newer than the installed one. **(chosen)** (`waiting`, target `core-vanilla`)
- **U13.** With MAA's own library in use (after U12, or because there was none of ours at the first installation)
  nothing waits: every new MAA version is installed as it comes, with our library when there is one and without it
  otherwise, and no question is asked. 更新设置 then says that 库存合成 and the crafting of 牛杂 are not available. Ours comes
  back by U9. **(chosen)**
- **U14.** A new MAA version that has a library of ours: the package, then the library, then the switch. Here the
  MaaCore update fails when the list of our libraries cannot be read or the library cannot be fetched or checked, and
  the version in use stays. A package that is unpacked by then is kept, so the next update fetches only the library. (In
  U10 the same is a warning, because MaaCore of that version is in use already.)
- **U15.** On Windows and macOS, 更新 MaaCore and the automatic update also fetch Google's adb, once: when there is no adb
  on the PATH and none was fetched before. If that fails it is a warning. (`adb_tools`)
- **U16.** Kept on disk: the version in use and one more, the version it replaced (when nothing was replaced, the newest
  other complete version). Every other version, and the folders that an update which was cut short left behind, are
  removed at the end of a MaaCore update that did not fail and was not stopped. The page has no button for going back to
  the kept version. (`prune`)

## The resources

- **U17.** 资源更新 does the changed tasks first, then MaaResource. Each of the six files of the changed tasks is fetched
  only when MAA's server says that it has changed since the last time, and kept only when it is a task file. A file that
  cannot be fetched is a warning: the others are still tried, MaaResource follows, and the update does not fail by it.
  (`hot_update`, `fetch_changed`)
- **U18.** The changed tasks are also fetched in every run, before MaaCore starts, unless they were looked for in the
  last 10 minutes (by any user's run or update, with or without success). A run does not wait long for them: 10 seconds
  for a file and one more try, and the first file that gets no answer ends the fetch. Then one warning line, and the run
  goes on with the files from before. **(chosen)** (`changed_tasks_quick`)
- **U19.** MaaResource is replaced when the date of the published one (`last_updated` in its `version.json`) is later
  than that of the installed one, the two compared as text, or when none is installed. It is downloaded whole and
  unpacked beside the old one, and must hold a `version.json`; then the two change places, and the old one comes back
  when the new one cannot be put there. No digest is published for it, nor for adb: both are taken as they come over
  HTTPS. (`maa_resource`)

## The automatic update

- **U20.** 自动更新 (off at first) and 更新间隔 (1 to 168 hours, 24 at first) are each user's own settings, although the
  installation is one for all. Every user who has it on gets an automatic update of their own at their own times; one
  that comes after another's finds nothing left to do.
- **U21.** It is counted from an anchor: the moment 自动更新 was switched on, then the end of each automatic update, however
  it ended. It is due once the interval has passed since the anchor; 下次自动更新 shows that moment. Switching it off forgets
  the anchor; changing the interval keeps it; an update by hand does not move it. If the program was not running at that
  moment, the update is due at the first look after its start. (`updates_switched`, `update_ended`, `next_update`)
- **U22.** It is looked at with every look at the user (T4), after their timers. It starts when it is due, the user is
  idle and no timer of theirs is waiting (T24). It does MaaCore and then the resources, by the rules above; the
  resources also when the MaaCore part has failed, and then the whole update counts as failed. By itself it never goes
  from our library to MAA's own (U11). (`tick_update`, `all`)
- **U23.** While another user's run or update has the installation (U1) it waits: one line says so, and every look tries
  again, with no limit to the wait. While the user's own run is going on it waits without a line. What a timer does that
  comes due during an update: T18 to T22.
- **U24.** Its result is kept. 上次自动更新 shows when it started and whether it went well, with 查看日志 for its lines until the
  program is restarted. After one that failed or was stopped, the top row says MAA 更新失败 until an update of the same
  user, automatic or by hand, has gone well. (`maa_update_failed`)

## Stopping an update, and what counts as failed

- **U25.** 停止 ends an update at its next step: between two pieces of a download, between two files of a package. What
  was not finished is left as it was: the version in use stays, because the switch comes last, and the unfinished
  download and folder are deleted. An update that was stopped has no exit code; an automatic one counts as failed (U24).
- **U26.** An update ends as failed when MAA's stable version, its package (U5), our library for a new version (U14) or
  MaaResource (U19) cannot be fetched or checked. A newer patch (U10), the changed tasks (U17) and adb (U15) are
  warnings only. A version that waits is neither (U11).

## The program itself

- **U27.** The program looks for a newer release of itself on GitHub at three times: at its start and every hour after
  it, asking only when the last look is more than 24 hours old; beside an automatic update that is due (U22), asking
  only when the last look is older than that user's interval; and at once by 检查更新. Only full releases with a tag like
  `v0.1.15` count: no drafts, no pre-releases, and not the releases that hold our libraries. A look that fails keeps the
  release known before and shows the reason. (`check`)
- **U28.** A newer release is never installed by itself. It is shown in the top row (有新版本) and in 更新设置, with its notes
  and the button 更新到. The top row has one place for a notice: a new version comes first, then a failed automatic update
  (U24), then a waiting MaaCore (U12). (`topNotice`)
- **U29.** The program replaces itself only where it can: installed from the `tar.gz` package, as the AppImage, from the
  Windows portable zip or as the Mac's app, each in a folder that the user may write (the Mac's app not opened from its
  disk image), or put in place by the Windows installer. A `.deb` is left to the package manager and a build from the
  source to git and cargo: the page gives the reason, and the button is off. Only the version that the page showed is
  installed, and only while it is still the newest one known; and one such update at a time. (`kind`, `eligible`,
  `webui_update`)
- **U30.** When any user has a run (an update counts as one), the click is answered with a warning that names those
  users, and 仍然更新 goes on. The button is off while the user who clicks has a run of their own. **(chosen)** One
  update of the program at a time, from the click on: a second click while one is at work, from this page or another,
  is refused. After one that failed, another can be tried.
- **U31.** The runs are not stopped at the click. First the new program is downloaded and checked and, except with the
  Windows installer, put in place. Then every run that is going on at that moment is stopped, also one that began after
  the click (by a timer, say) and without another question; each gets up to 60 seconds to end. Then the program
  restarts. The stopped runs do not start again, and the stop is not one by hand: no script after it and no 完成后 (as
  T15). (`webui_update`)
- **U32.** Before anything is replaced: the file's SHA-256 must be the one GitHub reports for it, and when GitHub
  reports none it is not installed. The new program from the `tar.gz`, the portable zip and the Mac's app is also
  started once and must name the new version. The AppImage and the installer must be program files; they are not started
  for the check. When the download or a check fails, nothing is replaced, no run is stopped and nothing restarts; 更新设置
  shows the step and the reason. (`install`)
- **U33.** The old program is kept beside the new one as `<name>.old`, one only. If the new one cannot be put in its
  place, the old one is put back and nothing restarts. With the Windows installer nothing is kept: the installer
  replaces the program once it has ended, asking nothing, and starts it again. The page has no button for going back.
- **U34.** The restart: the server ends and the new program takes its place. A timer whose minute falls into it is
  missed (T6). **(chosen)** The update is done when the program that starts is the new version, and failed when it is
  another. A program that ended in the middle of such an update, before the restart, finds it failed at its next start,
  so that another one can be begun. (`after_start`)

## On the page

- **U35.** 设置 → 更新设置 has three parts. 通用设置: 自动更新, 更新间隔, 下次自动更新 and 上次自动更新 (U20 to U24). MAA: the installed MaaCore by
  its name (U7), the date of the newest resources and the event they name; what is missing (no MaaCore yet, or none of
  our library, U13); a MaaCore older than the release the program is made for, with what is new in that release not
  working until MaaCore is updated (U4, P39); a version that waits (U12); the two buttons (U2), and below them the lines
  of the last update. MaaCPFS: this version, the newest release and when it was last looked for; a look that failed; the
  notes and the button (U28, U29); the steps and the lines of the last update of the program.
