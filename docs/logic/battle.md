# 自动战斗 and 识别

Written from the code as of 2026-12-31 (what has changed since the first version: `README.md`); B36 and B41 stand
after B32 and B37 to B40 after B16 because they belong there. Code in `crates/maacpfs/src/server/`: `copilot.rs`;
`requirements.rs`; `toolbox.rs`; `Depot` in `facts.rs`; `message` in `run.rs`; `run_request`, `start_niuza` and
`toolbox_get` in `app.rs`; `stage_options` in `options.rs`; and `crates/maacpfs/src/lines.rs` for the log of a battle. In
`web/src/`: `lib/copilot.ts`, `lib/toolbox.ts`, `lib/stages.ts`, `components/views/CopilotJobs.svelte` and
`ToolPanel.svelte`. For the patched depot scan:
`core-patch/files/DepotLabels.cpp` and the lines for `DepotImageAnalyzer` in `core-patch/patches/maacore.patch`.

Words: a **作业** is a battle plan from prts.plus. The three **作业 entries** are 理智作业, 保全派驻 and 悖论模拟 on the page
自动战斗. A **row** is one 作业 in an entry's list. The three **scans** are 公招识别, 干员识别 and 仓库识别, the group 识别 at the
top of 牛杂. The **stock** is the number of each item in the depot as the program has it. The other entries of 自动战斗
(自动肉鸽 and the like) and of 牛杂, and 库存合成, are on the K sheet.

## Where a 作业 comes from

- **B1.** From prts.plus only, by its code. There is no reading of a file from the computer and no pasting of a 作业's
  text. The box takes `prts://12345`, `maa://12345` or the bare number for one 作业, and `prts://s12345`, `s12345` or the
  older `maa://12345s` for a set (作业集), in any letter case. Anything else is refused before prts.plus is asked.
  (`parse_code`)
- **B2.** prts.plus is asked at the address of the local settings (`copilot_url`; the public prts.plus when none is
  set; with an empty one every load is refused). An answer has 20 seconds, may be 2 MiB at most and is not followed to
  another address. (`Copilots::get`)
- **B3.** What prts.plus answers is not trusted. A 作业 must be a JSON object that names a stage and, unless it is for
  保全派驻, holds a list of actions; its operators and groups must be lists and its description an object. Anything else
  is refused as not usable. Of its texts the page gets plain text of limited length: the title 120 characters, the
  description 600, a name 40; 24 operators, 12 groups. (`check_content`, `summary`)
- **B4.** A set: its 作业 are fetched four at a time, and a number the set names twice counts once. A 作业 that prts.plus
  no longer has is skipped, and the page says how many were. Any other failure (no answer, a 作业 that is not usable)
  refuses the whole load. Refused too: an empty set, a set of more than 50 作业, a set of which nothing is left, and
  any set for 保全派驻. (`Copilots::load`)
- **B5.** Which entry a 作业 is for is told from the 作业 itself: 保全派驻 when its type says SSS; 悖论模拟 when the id of its
  stage begins with `mem_` (the id from the installed resource's file for that stage, else the stage's name as the 作业
  gives it); otherwise 理智作业. A load takes only 作业 of the entry it was made from: one of another kind is refused with
  the name of the right entry, and a set that mixes kinds is refused whole. (`kind_of`, `check_kind`)
- **B6.** Nothing else is checked at a load. A stage that the installed resource does not know is no refusal: the row
  says so and advises to update the resources. The operators a 作业 needs are shown as text: they are not compared with
  the operators of the last 干员识别.
- **B7.** The files are written only when the whole load has passed: a refused load keeps nothing. They lie in the
  user's 作业 folder by their number; a later load of the same number replaces the file; how long they stay is S36. A
  file that is gone or no longer usable shows as such on its row and is fetched again when a run starts (B16); the row
  shows the 作业 again once that start has gone through.
- **B8.** The program sends nothing back to prts.plus: no rating, and no word on how a battle went.

## The rows of an entry

- **B9.** A load adds its rows below the ones that are there, a set's in the set's order. 悖论模拟: one row per 作业.
  理智作业, a single 作业: one row, with 突袭 ticked when the 作业 says it is for 突袭 only. 理智作业, a 作业 of a set: a normal
  row unless it is for 突袭 only, and a 突袭 row when it is for 突袭 or for both; so one that is for both gives two rows.
  保全派驻 holds one 作业: a new one takes the old one's place. The same 作业 may be in a list more than once.
  (`Copilots::load`, `addRows`)
- **B10.** A list holds at most 50 rows. A set that would give more is refused; so is a load that would take the list
  beyond 50, and it adds nothing. Rows can be moved, removed one by one or all at once, and 突袭 can be ticked on each
  row of 理智作业. Every such change is saved with the entry's options (S7).
- **B11.** How the rows go to MaaCore: one row without 突袭 as a single 作业; two rows or more, or one row with 突袭, as
  a list in the order of the rows. For 悖论模拟 a list begins at two rows. Under the rows the page says which of the two
  it is, and from which screen of the game to start. (`task_params`, `sendMode`)
- **B12.** 循环次数 (1 to 9999) counts for a single 作业 only. With a list it is not sent: so also not for one 作业 with
  突袭 ticked, which goes as a list (B11). 保全派驻 always gets it. 理智不足时使用理智药 is sent as set.
- **B13.** 自动编队: when a load turns a single 理智作业 into a list, the page ticks 自动编队 and says so, because a list
  needs it. Nothing else holds the two together: ticking 突袭 on a single row makes a list without ticking it, it can be
  unticked at any time, and a start sends what is set. 使用编队, 借助战, 指定助战干员, 补充低信赖干员, 忽略干员属性要求 and
  追加自定干员 are sent only while 自动编队 is ticked, and 指定助战干员 only with 借助战 set to 补漏，无缺失时使用指定助战
  (P6).

## Starting a battle

- **B14.** The start button works only when the entry has a row; without one the page says 先读取一个作业. The server
  refuses the same: no row, more than 50 rows, a row that is not a 作业 number with or without 突袭, or more than one
  row for 保全派驻. (`jobs_of`)
- **B15.** A battle run is the run of one entry (R1), with one task that holds all its rows. The user must be idle (R4).
  It starts no device and opens no game (D3): it begins where the player has put the game, and the program does not
  check that. The page names the screen: a single 理智作业 at the stage's screen with 开始行动; a list where the name of the
  stage can be seen; 保全派驻 at the screen with 开始部署, the squad made by hand before; 悖论模拟 at the screen with 开始模拟,
  and a list of them from the operator list under 等级/稀有度. With the game's Windows client and with PlayCover, D9 and
  D10 hold.
- **B16.** The order at a start: the entry and its options are stored in the settings, and stay when the start is then
  refused (S13); the rows are checked (B14); each 作业's file is read, and one that is gone or not usable is fetched from
  prts.plus again; every 作业 must still be of the entry's kind, which follows the installed resource (B5); then the
  run starts by the R rules, with the full paths of the files it reads (B37). A file that cannot be fetched, or a 作业
  of another kind, refuses the start. (`copilot::start`, `Copilots::files`)
- **B37.** (chosen) 理智作业 and 保全派驻 run from a copy of the 作业 in which every operator's required 精英 stage is
  completed (B38). The reason is in MaaCore: it compares the level on an operator's card only when the 作业 also names
  the 精英 stage, so with "level 90" alone an operator of any level is taken; and it refuses a whole 作业 whose written
  stage is lower than the skill needs. The copy is written at every start, so it follows the installed resource; the
  作业 as prts.plus gave it stays as it is. 悖论模拟 makes no squad and runs from the 作业 itself, and a task that an
  import put into the list (B19) runs from the file it names, as that file is. (`Copilots::files`,
  `requirements::complete`)
- **B38.** The stage an operator's row needs is the highest of four. The skill: skill 2 needs 精英 1, skill 3 精英 2; a
  skill the operator's rarity cannot have counts for nothing, as MaaCore drops it (skill 3 below six stars, but for
  阿米娅; skill 2 below four stars; skill 1 below three). The required skill level: 5 to 7 need 精英 1, 8 to 10 精英 2. A
  required module: 精英 2. The required level, by the highest levels of the rarity (six stars 50 and 80 at 精英 0 and 1,
  five stars 50 and 70, four stars 45 and 60, three stars 40): above that of 精英 1 it is 精英 2, above that of 精英 0
  精英 1. For an operator the installed resource does not know, level 81 and up is 精英 2 and 51 and up 精英 1, which
  holds for every rarity, and the skill counts as written. A written stage is raised to what the row needs, never
  lowered; where none is written it is filled in. The first three are what MAA's GUI does with a 作业 from prts.plus;
  the level is this program's own. The log gets one line for each 作业 with the operators whose stage was raised from a
  written one or filled in beside a level; a stage that only repeats the skill gets no line. (`requirements::needed`,
  `complete_row`)
- **B39.** The log of a battle names an operator that 自动编队 passed over, with MaaCore's reason (精英化不足, 等级不足,
  技能等级不足, 所需模组未解锁), and, when the squad cannot be made, the groups that are left without an operator.
  MaaCore gives a reason only for a card it has looked at: it goes through the operator list from the highest level
  down and stops where no card can meet what is still asked, so an operator further down is named among the missing
  alone. (`Reader::extra_info`, `Reader::sub_task_error`)
- **B40.** Borrowing is MaaCore's doing: with 借助战 set and exactly one group left without an operator, it looks for a
  friend's unit of one of that group's operators, the first three of them. It reads the whole support list of the
  operator's class, and when no unit fits it refreshes the list and reads it again, up to five times for each operator,
  before the squad counts as not made (B39). What a unit is asked depends on the library: MAA's own library, and ours
  up to the one for v6.24.0-beta.1, take any unit of the name, whatever its 精英 stage and level; ours from the one for
  v6.24.0 on asks of it what the 作业 asks of the operator, as B38 has completed it: the 精英 stage, the level,
  the level of the skill and the module, and with 忽略干员属性要求 the 精英 stage alone. That library also says in the
  log what it looks for, and then the unit it borrowed or that none was found. So that the list can be read on a
  device with a hidden navigation bar, the program moves MAA's swipes along it (P30). (`core-patch/files/Support.cpp`,
  `docs/maa-patches.en.md`)
- **B17.** The program does not look at the single battles of a list. In what way MaaCore goes from one to the next and
  what a failed battle does to the rest is MaaCore's doing; the page's note says that a list stops when 理智 runs out,
  a battle fails or does not end with three stars. The run ends by R37 to R39.
- **B18.** 开始前脚本 and 结束后脚本 run around a run of the three 作业 entries only with 自动战斗时启用上述脚本 ticked (R30
  to R35). A battle run has no 完成后 (D12) and no time limit (D27). 暂停 and 停止 work as for any run (R20 to R26).
- **B19.** Tasks of the types 自动战斗, 保全派驻, 悖论模拟 and 视频识别 cannot be added to the list of 一键长草. One that came
  in by an import (S32) shows as plain text instead of a form and runs in a list run like any other task, with the file
  it names (P19): the codes and rows of this sheet are not used for it. A 作业 file that such a task names by its path
  in the 作业 folder is kept (S36). 自动战斗 has no entry for 视频识别.

## The three scans

- **B20.** Each scan is a run of its own kind with one task (R1). The button works whenever the user is idle; beyond
  what holds for every run (R4, R7) there is no check. It starts no device (D3) and has no scripts (R30) and no 完成后
  (D12): the player opens the game first, and for 公招识别 the screen with the recruitment tags. With the game's Windows
  client the page warns for 干员识别 and 仓库识别 that MaaCore cannot read these screens there; the scan still starts.
  (`run_request`, `toolbox::task`)
- **B21.** 干员识别 and 仓库识别 are also task types of the list, each with a 周计划 (P1). Whichever run does the scan,
  the entry of 牛杂, a list run or a 单次运行, its result goes to the same place and takes the place of the one before
  (B25, B28). 公招识别 is not a task of the list: 自动公招 is another thing and leaves no result here.

## 公招识别

- **B22.** MaaCore is told: read the tags and work out the combinations; select the tags of a combination whose level is
  ticked under 自动选择 Tags (3 to 6 星, all four at first); with 自动设置时间 ticked, set the time (3 星 and 4 星 as set
  under their 招募时限, 1:00 to 9:00 in steps of 10 minutes, 9:00 at first; 5 and 6 星 always 9:00). And never: confirm
  a recruitment, refresh the tags, use 加急许可, or report to anyone. (`toolbox::task`)
- **B23.** The result is the tags, taken when MaaCore reports them (the result before is dropped at that moment), then
  the combinations. A scan that reads no tags leaves the result before. It is kept in memory only: gone when the
  program ends (S5). The number of 招聘许可 is not read by this scan; that is 自动公招 in a list run or 单次运行 (P30).
  (`recruit_message`)
- **B24.** The page shows the time, the tags, and each combination with its level and its operators, these from the
  highest stars down. With 显示干员潜能 ticked and a 干员识别 on record, the operators of combinations of 4 星 and more, and
  every 1 星 operator, are marked 未拥有, 满潜 or with their potential; among equal stars those not owned come first, then
  the lowest potential. Without a 干员识别 nothing is marked. (`recruitRows`)

## 干员识别

- **B25.** A scan counts when MaaCore reports it as finished with at least one owned operator, and with no fewer than
  the result before has (B26). Then the result before is replaced whole, with the time: for each owned operator the name, stars, 精英化, level and potential; and as not owned
  every other operator of MaaCore's list that an account can own (those the game only lends, such as 预备干员, are left
  out). An operator with a second form counts as owned under either. (`OperBox::message`)
- **B26.** A scan that is stopped, fails, or reports no owned operator leaves the result before as it is. So does a
  finished scan that found fewer owned operators than the result before has **(chosen)**: the game takes no operator
  away, so such a scan has missed some. The log then has a warning with both numbers. The usual cause, which the page's
  tip names: a second scan right after one starts at the end of the game's operator list and reads only the last few,
  so the game has to be back at its main screen first. Only the numbers are compared, not who is owned. A user that is
  pointed at another account with fewer operators therefore keeps the old result until `operbox.json` is removed from
  that user's folder.
- **B27.** The result is used by the page of 干员识别 and by 公招识别 for the potentials (B24). By nothing else: neither
  the load of a 作业 (B6) nor 干员培养 reads it. The log has one line per finished scan: how many operators are owned, of
  how many.

## 仓库识别

- **B28.** A scan counts when MaaCore reports it as finished with at least one item; the scan that 库存合成 begins with
  counts in the same way **(chosen)** (K24). Then the stock is replaced whole by
  what the scan read, with the time: an item the scan did not read is in the stock no more. A scan that is stopped,
  fails or reads nothing leaves the stock as it is. (`Depot::scanned`)
- **B29.** An item that MaaCore sees but whose number it cannot read is left out of the scan's result. The stock then
  has no entry for it, which is not the same as 0.
- **B30.** With our library (U6) the scan also checks where it read each number. A number's box that is out of line
  with the others of its page is read again at the usual place, and that reading counts when it gives a number. Out of
  line means: beyond 2.5 times the spread of the page's boxes (by quartiles, the spread taken as 4 px at least); on a
  page with fewer than five items, more than 10 px from the places measured beforehand. MAA's own library has no such
  check. (`depot_label_strips`)
- **B31.** Between scans the stock follows what runs report. Every drop of a battle is added, except 家具零件, the three 碳
  items, EXP and whatever has no item number (a piece of furniture); an item the stock does not hold starts at the
  dropped number (so one of B29 at far too little). A craft of our crafting code adds what was made and takes off what
  it used, never below 0 (K sheet). Only a stock that has been scanned is moved: without one, drops and crafts are not
  counted. (`Depot::dropped`, `Depot::crafted`)
- **B32.** The stock never gets too old to be used: the time shown stays that of the last scan, however many drops
  and crafts have moved the numbers since. It is used by the page of 仓库识别 and by the stage suggestions of 理智作战,
  which show how many of a stage's drops are in stock. A chip stage shows the stock of what it drops and nothing else
  **(chosen)**: PR-A-1 its two classes' 芯片, PR-A-2 their 芯片组, neither the other's nor 双芯片 (MAA's GUI gives both
  one line with all three). 库存合成 does not use the stock: it scans the depot itself in its own run, and that scan
  becomes the stock (K sheet). The log has one line per finished scan: how many kinds of items were read.
- **B36.** The line under a stage field of 理智作战 says what the stage drops, with the stock. For a stage of an event
  whose 合成玉 per sanity MAA's activity data gives (`OrundumEfficiency`, since MAA v6.24.0-beta.1; a number above 0),
  the line says that in MAA's words, `0.7 合成玉/理智`, in place of the event's text for its drop, and the drop item
  that the data names for the stage is not shown: the stage is fought for 合成玉. Then the stage table's items of the
  stage follow, those that 合成玉 is made from (固源岩, 装置) first, the 合成玉 per sanity in the first one's bracket
  with its stock: `UR-5: 固源岩 (库存 540，0.7 合成玉/理智) / 糖 (库存 2885)`; when neither of those is among them, the
  合成玉 per sanity stands at the end. Without stage table items the line is `UR-5: 0.7 合成玉/理智`. (`positive`,
  `efficiencyOf`, `eventText`, `dropParts`)
- **B41.** Under CE and LS the line also says how much of what the stage is fought for is in the depot, as MAA's GUI
  does since v6.24.0: CE the 龙门币, `CE: 龙门币 (库存 3.5M)`; LS the 经验 that the 作战记录 in the depot are worth
  together, 200 for a 基础, 400 for a 初级, 1000 for a 中级 and 2000 for a 高级, `LS: 经验 (库存 1.2M)`. A record the depot
  does not list counts nothing; while the depot knows none of the items (before the first 仓库识别) there is no bracket.
  From 10000 on the number is shortened as in MAA's GUI, to one decimal at most: `12.3k`, `3.5M`, `1.2B`. The
  suggestion row of the stage ends with the same number. The other three kinds (AP, CA, SK) are as before: CA has the
  three 技巧概要 (B32), AP and SK no number. A stage typed with its number (`CE-5`) keeps its own line, the main drop
  with its plain stock. (`stock` in `catalog/stages.json`, `countedStock`, `shortNumber`)

## On the page

- **B33.** 干员识别 shows the owned and the not owned operators with their numbers, by stars from the highest, the owned
  ones by 精英化, level and potential. 仓库识别 shows the items in the order of the game's depot with their numbers. Before
  the first scan: 还没有识别结果. An open page reads a result again when a run has changed it.
- **B34.** The time of a scan is written by the clock of the browser, without a zone; not as the next timer is (T26).
- **B35.** Both results can be copied or downloaded: the stock for 企鹅物流刷图规划, for 明日方舟工具箱, as Markdown or as
  CSV; the operators as JSON, Markdown or CSV. (`exported`)
