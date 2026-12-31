[简体中文](maa-patches.md) | English

# The patches to MaaCore

MaaCrossPlatform runs MAA's own MaaCore with a small addition of ours compiled into it. The addition is kept in
`core-patch/`, built for each MAA release by `.github/workflows/core.yml`, and published in this repository's release
`maacore-<MAA version>`. This page says what the addition is, what each published patch number brought, and what the
level of a library is.

How to build it: `core-patch/README.md`. Why it has this shape: `docs/SPEC.md`, section 9. What the program decides with
it: `docs/logic/stock.md` (库存合成, 紫票商店), `docs/logic/battle.md` (B40, 借助战), `docs/logic/run.md` (R41) and
`docs/logic/updates.md` (U36, the level).

## What is added and what is changed

- **Our own files** go to `src/MaaCore/Task/MaaCPFS/` of MAA's source (`core-patch/files/`): the crafting
  (`Craft.cpp`), 库存合成 (`Stock.cpp`), 双芯片 (`DualChip.cpp`), the steps they use (`Tasks.cpp`), the reading of the
  depot's numbers (`DepotLabels.cpp`), the room labels (`Rooms.cpp`), 紫票商店 (`Shop.cpp`), what a borrowed support
  unit is asked (`Support.cpp`) and what the library is asked for (`MaaCPFS.cpp`).
- **MAA's own files** change in four places, 67 added lines in all (`core-patch/patches/maacore.patch`):
  - `CustomTask.cpp`: a `Custom` task with `MiniGame@MaterialSynthesis@Begin` whose params carry `maacpfs` goes to our
    code. Without `maacpfs`, MAA's own crafting runs as before.
  - `InfrastAbstractTask.cpp`: the room label above an operator card passes through our filter while one of our crafts
    runs.
  - `DepotImageAnalyzer`: it keeps the items it recognised but could not read the number of, and reads a number again
    whose box is out of line with the others of its page.
  - `BattleFormationTask.cpp`: the support unit that 自动编队 borrows is asked what the 作业 asks of the operator, and
    the search says what it looks for and how it ended.
- **MAA's resource is not changed.** Our steps are added to MaaCore's task data when one of our runs starts, and they use
  MAA's own template pictures.
- **MAA's own tasks behave as in MAA**, with two exceptions: since patch 3 for v6.23.5 仓库识别 reads some numbers that
  MAA's library misses (see that release's patch 3), and since the library for v6.24.0 自动编队 does not borrow a
  support unit that is below what the 作业 asks (see that release's patch 1).

But for these two, our code runs only when the program asks for it, through `params.maacpfs` of that `Custom` task. The column "Since"
gives the level (below); for MAA v6.23.5 that is the patch number.

| Asked for | Since | What it is |
|---|---|---|
| `{"count": N}` | level 1 | 合成数量: N units of the opened material |
| `{"stock": {...}}` | level 1 | 库存合成, with 双芯片; `bonus_only` and the kind `elite` from level 4 |
| `{"clear": true}` | level 5 | the look before a task: a popup left open is closed |
| `{"shop": {...}}` | level 6 | 紫票商店: the purchases in 情报凭证区 of 凭证交易所 |

## The patch number and the level

The library exports its patch number; MAA's own library has none. Since 0.1.13 the program shows it with MaaCore's
version: the first line of a run reads `MaaCore v6.23.5-patch5` or `MaaCore v6.24.0-patch1`, and 设置 shows the
same. `maacpfs core <library file>` prints it for a file.

The patch number starts at 1 again with every MAA release, so it does not say what a library can do. That is the
**level**: a number that only grows and never starts again, raised with every change that the program has to know
about (`FeatureLevel` in `core-patch/files/MaaCPFS.h`). The libraries export it since the one for MAA v6.24.0-beta.1
(`AsstMaaCPFSLevel`). The libraries for MAA v6.23.5 have no such function; for them the level is their patch number,
1 to 5. MAA's own library has 0. Since 0.1.18 the program decides by the level what it may ask a library for; up to
0.1.17 it decided by the patch number. The level is not shown on the page or in the log.

With MAA's own library a list run leaves 库存合成 out with a warning, a single run of 库存合成 or 合成数量 is refused
with the reason, there is no look before a task, and 紫票商店 is marked as not usable.

## The patches for MAA v6.23.5

The date is that of the commit that set the number.

| Patch | Date | First program version with it | What it brought |
|---|---|---|---|
| 1 | 2026-12-22 | 0.1.0 | 合成数量, 库存合成 with 双芯片, the rules for the workshop's operator |
| 2 | 2026-12-24 | 0.1.12 | an item whose number cannot be read is no longer taken for one the depot does not have |
| 3 | 2026-12-25 | 0.1.13 | the depot's numbers are read again where their box is out of line |
| 4 | 2026-12-28 | 0.1.16 | 仅在有对应加成干员时加工, lower tiers for 自定义材料, the way into the depot, an ingredient that has run out |
| 5 | 2026-12-28 | 0.1.17 | the look before a task that closes a popup left open |

### Patch 1

- **合成数量**: crafts a number of the opened material whatever the game's 需加工 number says, with missing ingredients
  crafted on the way. It is MaaCore's own crafting (`synthesize_material`) with the batch size read back from the page.
- **库存合成**: scans the depot, then crafts each wanted item up to its target in the workshop, in the order the program
  gives; 双芯片 are made in a factory, and the line is set back to what it made before.
- **The workshop's operator**: never a unit with the slot empty or with 超负荷加工; the operator is taken out at the
  end.
- **Rested operators are not passed over**: MaaCore reads a label above each operator card to see whether the operator
  is stationed somewhere, and an operator without a room has only artwork there, which often reads as a few digits.
  While one of our crafts runs, a reading that is no room of the base counts as no room.

### Patch 2

- **What counts as 0.** The game's depot does not list what the account has none of, so an item the scan did not find
  is 0. An item the scan found but could not read the number of was left out by MaaCore in the same way and so also
  counted as 0. It is now kept apart: as a wanted item it is skipped with a warning instead of being crafted from 0.

### Patch 3

- **The depot's numbers.** MaaCore finds the dark label under an item's number and reads what is bright inside one box
  around it. One wrong spot makes the box too large and the reading fails (RMA70-24 on one emulator was never read).
  The depot is a table, so every label has the same top, bottom and right edge. A box with an edge outside
  Q1 - 2.5 IQR to Q3 + 2.5 IQR of its page, the IQR counted as at least 4 px, is looked for again where the others are.
  This is the one change that MAA's own 仓库识别 also gets.

### Patch 4

- **仅在有对应加成干员时加工** (`bonus_only`): a unit is crafted only while the recipe page shows the green byproduct
  bonus for the stationed operator. Without it another operator is chosen once; with still none the item ends, and the
  rest of its group (精英材料, or 技巧概要) is not tried in that run.
- **The kind `elite`**: a 精英材料 below purple, which only 自定义材料 asks for.
- **The way into the depot**: each step of MAA's way in waits for its page, and the way is gone up to three times. On a
  slow device MAA's second tap on the depot's entry opened 保险库, and the scan read that page.
- **A second scan**: a scan that read nothing is done once more, after going back to the main screen.
- **The recipe on the page** is looked at up to three times before it counts as not recognised.
- **An ingredient that has run out and has no recipe of its own** (源岩 for 固源岩): the page then has no label and
  加工份数 reads 0. The item ends as short of ingredients; before, the greyed-out 开始加工 was pressed and waited on.

### Patch 5

- **The look before a task** (`clear`): one look at the screen. A page with a back button is left as it is; without one,
  the close button of a popup is tapped, the ones MAA's 开始唤醒 closes (`CloseAnno`, `CloseAnnoTexas`,
  `CloseAnnoSpecialAccess`), up to three times in a row. It starts nothing and logs in nowhere. The program asks for it
  before each daily task of a list run, and never in a run started by hand.

## The patches for MAA v6.24.0-beta.1

One of MAA's pre-releases: the test version 0.1.18-beta.1 was made for it (the user's choice, 2026-12-29), and
installed it while MAA's stable release was older (`docs/logic/updates.md`, U4).

| Patch | Level | Date | First program version with it | What it brought |
|---|---|---|---|---|
| 1 | 6 | 2026-12-30 | 0.1.18-beta.1 | what patch 5 for v6.23.5 does, on this release; the level; 紫票商店 |

A patch 2 was built on it and tried on a device on 2026-12-31 (a borrowed support unit must meet the 作业). It was
never published: MAA's stable v6.24.0 came out the same day, and the change is in patch 1 for that release.

### Patch 1

- **The same functions** as patch 5 for v6.23.5. `maacore.patch` holds the same 49 lines at new positions.
- **The depot scan's swipe**: MAA removed the helper with which our scan swiped to the next page while it read the one
  before. The swipe is now a step made on the thread of our scan and only run on the other one, as MAA's own scan
  does since this release.
- **The level** is new: `AsstMaaCPFSLevel` gives 6.
- **紫票商店** (`shop`): in 情报凭证区 of 凭证交易所 everything in stock is bought, the most of each, but the items whose
  name holds one of the words given (`skip`). Its steps are those of MAA's own shops: the way in of 绿票商店 and
  黄票商店, the choice of the item and the blacklist of 活动商店, 最多 and 购买物品, the end of the purchases when 最多
  leaves 0. The page is read as text (each card's name and 剩余N), so no picture of an item is needed and an item the
  game adds later is bought like the others. The zone's name and the word on a sold-out card are written into the library for every client (tried on the Chinese
  and the Japanese one; the English, Korean and Taiwanese words are from the game's text table and not yet tried on a
  device), the other words are MAA's own. `dry` opens and reads
  everything and buys nothing, for checks on a device.

## The patches for MAA v6.24.0

| Patch | Level | Date | First program version with it | What it brought |
|---|---|---|---|---|
| 1 | 6 | 2026-12-31 | 0.1.18 | what patch 1 for v6.24.0-beta.1 does, on this release; a borrowed support unit must meet the 作业; 双芯片 waits for the product change's dialog to go |

### Patch 1

- **The same functions** as patch 1 for v6.24.0-beta.1.
- **The `Custom` task**: MAA wrote `CustomTask` anew for its field `sequential` (several tasks of one `Custom` task run
  one after the other). The place where a task with `params.maacpfs` goes to our code is now
  `CustomTask::register_task_plugins`, which gives no answer back. Settings in `params.maacpfs` that make no sense are
  therefore refused through a task name no resource has (`MaaCPFS-Refused`), on which MAA's own check fails; the task
  is refused as before, never run as MAA's own crafting. The program does not use `sequential`.
- **双芯片, the change of the factory's product**: after the confirmation, the dialog gets about 10 seconds to go (eight
  looks, a second apart) before the change counts as not taken. It stays on screen until the game's server has
  answered, and the one look right after the confirmation found it still there on a fast device (MuMu on a PC): the
  line was changed to the dual chip, the step said "the change was not taken", nothing was made and the line was set
  back. The libraries before this one have that fault.
- **A borrowed support unit must meet the 作业.** With 借助战 set and one group left without an operator, MaaCore
  borrows a friend's unit for it. It compares a unit's 精英 stage, level, skill level and module with what it is given
  to ask, but MAA gives it the operator's name and skill alone, so a unit of any stage and level is taken (MAA's open
  request #16468). Now it is given the 作业's requirement of that operator: the 精英 stage, the level, the level of the
  skill and the module; with 忽略干员属性要求 the 精英 stage alone, as for the player's own operators.
- **The search itself is MAA's**: the whole list of the operator's class is read, and when no unit fits it is refreshed
  and read again, up to five times, for each of the first three operators of the group. Of several units of one
  operator the first that has the stage and the level is opened; when its skill level or module falls short, the next
  look comes after a refresh.
- **Two lines in the log**: what is looked for (`support unit: looking for 银灰 精2 Lv.90`), then the unit borrowed, or
  that none was found also after the refreshes.
- The level stays 6: the program asks for nothing new.

## An older program with a newer library, and the other way round

- **A newer library with an older program** works as that program expects: what a later patch brought is either asked
  for by the program, or makes a step more patient or a reading more careful. A program up to 0.1.17 decides by the
  patch number, though: with a library of a later MAA release, numbered from 1 again, it leaves out what came with
  patches 4 and 5 for v6.23.5 (`bonus_only`, the kind `elite`, the look before a task) while that release's number is
  below 4 or 5, although the library can do it. Such a program installs only MAA's stable releases, so it does not
  get the libraries for v6.24.0-beta.1. It does get the library for v6.24.0, and leaves those three out with it until
  the program is updated to 0.1.18.
- **A newer program with an older library** leaves out what that library does not know, by its level: `bonus_only`
  and the kind `elite` below level 4 (the item is then sent as `purple`, which that library treats the same), the look
  before a task below level 5. The log says so where a setting is not carried out. 紫票商店 is not usable below level 6, and
  says so on the page.
- **Numbers only go up** within one MAA release, and since 0.1.13 the program takes the highest one published for its
  MAA version with 更新 MaaCore. Since 0.1.18 that version is MAA's stable release, or the release the program is made
  for (`core-patch/base`) while the stable one is older; later pre-releases of MAA are not followed. For a new MAA
  release the count starts at 1 again; the level goes on. Until a patch for it is published the program keeps the
  patched library it has, says that a newer MaaCore is waiting, and offers MAA's own library, without our functions,
  to those who want it at once.
