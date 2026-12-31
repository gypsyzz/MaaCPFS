# Logic sheets

What the program decides, written as plain rules, one sheet per area. The rules are taken from the code as it is, not
from the design in [`../SPEC.md`](../SPEC.md): where the two differ, a sheet says what the program does.

They are for checking the logic without reading code. Read a rule and ask whether that is what should happen; then look
for the case that no rule covers. Every rule has a number (T7, D12) and names the function it comes from. If one looks
wrong, or a case is missing, open an issue with the number.

- **(chosen)** marks a rule that was decided on purpose, against an obvious alternative.
- Each sheet says the day its rules were last checked against the code. A change to the logic changes its sheet in the
  same commit, and is named in the list at the end of this page.
- The letter after a sheet's name is the one its rules begin with; the sheets refer to each other's rules by number.

| Sheet | Area |
|---|---|
| [timers.md](timers.md) (T) | when a timer fires, what it starts, what happens when something is already running |
| [device.md](device.md) (D) | the device before a run, 完成后, sleep and shutdown, the time limit |
| [run.md](run.md) (R) | the kinds of run, what may start beside what, the steps of a start, 暂停, 停止, the scripts, how a run ends, the OCR test |
| [params.md](params.md) (P) | from the settings to what MaaCore gets: the tasks of the day, the stage of the day, 信用收支, 领取奖励's monthly exchange, what a run adds, resources and options |
| [updates.md](updates.md) (U) | MaaCore and our library, the resources, the automatic update, the program's own update |
| [saved.md](saved.md) (S) | what is kept and where, a save from the page, broken and older files, users, import and take-over, the logs' limits |
| [stock.md](stock.md) (K) | 库存合成: its plan, the depot scan, what is crafted and bought; the entries of 牛杂 and where they come from |
| [battle.md](battle.md) (B) | 自动战斗: where a 作业 comes from, the rows of an entry, starting a battle; 公招识别, 干员识别 and 仓库识别 |
| [access.md](access.md) (A) | where the server listens, what a request must carry, the password, the computer itself, users, the app, administrator rights on Windows |
| [page.md](page.md) (W) | what the page decides by itself: saving, changes made elsewhere, forms, buttons around a run, the log, the screenshot panel, notices |

## What has changed since the first version

The sheets were first written on 2026-12-27. Reading them led to these changes of the program; the rules named are the
ones that say something else now, or are new.

**2026-12-27**

- Timers: every user is looked at on their own, so one user's long or failed look holds up no other (T4, T16, T27). The
  next timer is shown with the zone of the computer's clock (T1, T26).

**2026-12-28**

- 理智作战's stage rows: a chip stage shows only the stock of what it drops (B32).
- 库存合成's way into the depot is tried up to three times, and each step of it waits for its page: one slow moment
  of the device no longer ends the task with nothing crafted (K7). A scan that read nothing is done once more (K8),
  the recipe on the page is looked at up to three times (K12), and an ingredient that has run out without a label
  ends its item as short of ingredients (K13).
- 库存合成: 仅在有对应加成干员时加工, a new box that is on unless it is switched off: nothing is crafted while the game's
  page shows no byproduct bonus for the stationed operator (K35 to K37, with K1, K15, K16, K22 and P37). Its own depot
  scan is stored as the stock (K7, K24, B28).
- 库存合成: 自定义材料, a box with a line of entries `item@number` separated by `;` (`D32钢@20;RMA70-24@5`). Any item
  the workshop crafts can be named, the green and blue materials too; they are crafted last, in the order typed (K38
  to K40, with K1, K4, K6, K36 and P37).
- 干员识别: a finished scan that found fewer operators than the result before is not taken (B25, B26).
- 限制单次运行时长 ends with the list's tasks: the script after the run and 完成后 are no longer cut short by it (D27).
- A worker that is ended by force has no exit code on any system, so 完成后 does not follow it on Windows either (R37).
- 候选关卡: an `SSReopen-XX` that MAA's data lists no more counts as over, and the candidates have their turn (P11).
- A list of which nothing is left for MaaCore starts no run, also when the last of it is a 库存合成 that finds none of
  its items (P37).
- Files that cannot be used: a broken state file is set aside and said so, with the timer switch off (S24); a list
  that is set aside switches the timer switch off (S23, T3); local settings that cannot be read are set aside before
  a save and not written over (S26).
- A removed user's place in the order, place as the user listed first and default container go with them (S31).
- One update of the program at a time, from the click on (U30).
- A 牛杂 entry of an event that asks for a later MaaCore than the installed one is not usable (K31).
- A log that a logged-in browser follows ends with its login (A15).
- A 作业 row that was missing shows the 作业 again after a start has fetched its file (B7).
- In a run of the list, before a daily task, a popup left open is closed: one look, and the X is tapped when the page
  has no back arrow (R41, new, with K7). Nothing is started or logged in for it, and a run started by hand has no
  such look.
- Reworded only, the program is as it was: K5, K15 (who crafts in the workshop), D15. Corrected, the program is as it
  was: K22 said that a 库存合成 whose scan or crafting failed counts as a failed task; MaaCore takes no result from
  our part of it, so it ends as 完成 and only its error line tells.

**2026-12-29**

The program moves to MAA's pre-release v6.24.0-beta.1, by the user's choice; most of what follows came with that
release.

- MaaCore: the update installs MAA's stable release, or the release the program is made for while the stable one is
  older, as it is while that release is a pre-release. Later pre-releases are not followed. While no library of ours
  is published for that release, it waits like any new version (U4, U9). 更新设置 notes a MaaCore that is older than
  that release (U35, P39).
- Our library has a level, what it can do, which does not start again with a new MAA release as the patch number
  does. The program decides by it (U36, new, with K6, K37 and R41).
- 理智作战: MaaCore takes a resource stage by its kind alone (CE, LS, CA, AP, SK: the highest that is open and can be
  auto-deployed) or by its full code (exactly that stage), and finds every normal stage of an event through the
  event's entry (P38, new). The stage list offers the five kinds in place of CE-6, LS-6, CA-5, AP-5 and SK-5 (P11,
  W17). A resource stage with a number follows its kind's days, and a code such as CE-7 counts as a stage of an event
  that is over (P11). A stage of a running event that MAA's data does not name, and the event's `SSReopen-XX`, follow
  that event (P11, P12, W17); the `SSReopen-XX` of an event that keeps a way to its stages of its own is refused by
  MaaCore and counts as not usable (P38). With a MaaCore from before, a kind alone goes as its highest stage, with a line in the
  log (P39, new, with P9). A list saved before has those five names moved to their kinds, once (S38, new, with S33).
- 领取奖励 buys in 绿票商店, 黄票商店 and 红票商店 of 凭证交易所 once a month; a shop that MaaCore reported complete is
  left out for the rest of the game month while the same boxes are ticked (P40 and P41, new, with P3, P7, W16, S2 and
  S37, new).
- 牛杂: 黄票商店 has two boxes, 寻访凭证 and 模组数据块, each a task of its own, and 红票商店 is new (K41, new, with
  K28, K31, K32, K34, R3 and R12). The field `sequential` that MAA's GUI uses for the two steps of 黄票商店 is not used,
  and MAA's tutorial levels (牛币) are not built, both by the user's choice (K41, K28).
- 开始前脚本 and 结束后脚本 each have a switch; a script runs only while it is on, and settings from before get it on
  for a line that is filled in (R42, new, with S9 and S21).
- 触控模式: MaaFwAdb is gone, and a stored one becomes MaaTouch (P32, S21). The page shows MAA's warnings for ADB
  Input and for MaaTouch with 雷电模拟器, and choosing 雷电模拟器 with MaaTouch set asks whether to switch to Minitouch
  (W42, new).
- 设置 → 性能设置: 测试 OCR 兼容性, as in MAA's GUI. MaaCore reads its test pictures with the saved GPU settings in a
  process of its own, beside any run, one test at a time, and the page shows MAA's verdict and advice (R43, R44 and
  W43, new, with R6, U1 and W5). The pictures come from the resource folder that also holds MaaCore's models (R43).
- The game's Windows client of a client other than 官服 and B服 also loads that client's own folder in MAA's resource
  for the PC client, as MAA's Windows GUI does since MAA #19825 (P28).
- Three fixes that MAA made to its task files after v6.24.0-beta.1 (生息演算's 丰饶灌木林, 自动肉鸽's 指点迷津 in 界园,
  and 坎诺特 on the Korean client) go into the run's own task files, each only while the installed task lacks it; by
  the user's choice (P30).
- The run log leaves out the inference library's notes that a few steps of a model stay on the CPU, four lines at
  every start of a run with 使用 GPU 加速推理 on; by the user's choice (R45, new, which also says what the log does with
  the other lines MaaCore's libraries print).
- The line under a stage field gives MAA's 合成玉 per sanity where MAA's data has it, in place of the event's text
  and of the drop item that the data names (B36, new, with W17).
- 紫票商店, new on 牛杂: everything in stock in 情报凭证区 is bought, but what is ticked or typed (K42 to K44, with K28,
  K31, K32 and K34). It needs level 6 of our library; tried on the Chinese and the Japanese client, the others' words are in but untried.

**2026-12-31**

- 自动战斗: a 理智作业 and a 保全派驻 run from a copy in which every operator's required 精英 stage is completed from the
  skill, the skill level, the module and the level, because MaaCore compares a level only beside a stage and refuses a
  作业 whose stage is too low (B37 and B38, new, with B16 and S36). The log names an operator that 自动编队 passed over
  and the groups left without one (B39, new).
- 自动战斗: a support unit that 自动编队 borrows must meet what the 作业 asks of the operator; before, MaaCore took any
  unit of the name. This is in our library from the one for MAA v6.24.0 on; the refreshes of the support list are
  MaaCore's own (B40, new).
- 借助战 on a device with a hidden navigation bar, such as a redroid container: MAA's swipes along the support list
  made the bar slide in over the game, and MaaCore then recognised no unit and borrowed nobody. The run's own task
  files move those swipes up from the screen's lower edge; by the user's choice (P30).
- The program moves from MAA's pre-release to its stable v6.24.0 (U4). The three fixes of MAA's task files that were
  carried since 2026-12-29 are gone, because MAA's package has them; a file in the run's own task folder that the run
  does not write is removed, as the one a test version left with them (P30).
- 理智作战: under CE and LS the line says how much 龙门币, or how much 经验 in 作战记录, is in the depot, as MAA's GUI does
  since v6.24.0 (B41, new).
- 双芯片: after the change of the factory's product is confirmed, its dialog gets about 10 seconds to go before the
  change counts as not taken. One look right after the confirmation was too early on a fast device: the line was
  changed to the dual chip, nothing was made, and the line was set back (K20).
