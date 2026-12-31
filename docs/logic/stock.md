# 库存合成 and 牛杂

Written from the code as of 2026-12-29 (what has changed since the first version: `README.md`); K35 to K37 came with
patch 4 of our library, and stand after K16 because they belong there; K38 to K40 (自定义材料) stand after K6 for the
same reason, and K41 after K34; K42 to K44 (紫票商店) came with level 6 of our library, on 2026-12-29. Code in
`crates/maacpfs/src/server/`: `stock.rs`; `niuza.rs`; `Depot` in `facts.rs`; `item_table` in `resource.rs`;
`prepare_stock`, `start_niuza` and `niuza_listing` in `app.rs`. Also `needs_patch` and `for_level` in
`crates/maacpfs/src/worker.rs`,
the forms `catalog/tasks/StockCraft.json` and `catalog/minigames.json`, and the patch to MaaCore: `core-patch/files/`
(`MaaCPFS.cpp`, `Stock.cpp`, `Craft.cpp`, `DualChip.cpp`, `Rooms.cpp`, `DepotLabels.cpp`, `Shop.cpp`) with
`core-patch/patches/maacore.patch`.

Words: **our library** is the patched MaaCore (the U sheet); the crafting of this sheet is code inside it. The
**workshop** is the base's 加工站, a **factory** a 制造站. The **stored stock** is the user's depot as the program keeps it
(S1). An **entry** is one line of 牛杂 or 自动战斗 that can be started. Updates and the installation of our library are in
`updates.md`, what is saved in `saved.md`, runs in `run.md`, the list's other tasks in `params.md`.

## 库存合成: what is asked for

- **K1.** 库存合成 is a task type of the list that MAA does not have. It has five boxes, each with a 目标数量: 全部金色, 全部紫色,
  技巧概要·卷3, 技巧概要·卷2 and 双芯片. A target is a whole number from 1 to 9999; the form starts at 10, for 双芯片 at 4. Only a
  ticked box counts. A ticked box whose target is not such a number is left out with a warning, and the other boxes
  still count. A sixth box, 自定义材料, has no target of its own but a line of items, each with its target: K38. A
  seventh, 仅在有对应加成干员时加工, is a setting and names no items: K35. (`selection`)
- **K2.** A target says how many of an item the depot should hold, not how many to craft. Every item of a box has the
  box's target.
- **K3.** What a box stands for is read from the item table of the installed resource when the run starts. 全部金色 is every
  material with a five-digit number beginning with 30 or 31 that is gold and has a recipe; 全部紫色 the same for purple;
  each 技巧概要 box is that one item; 双芯片 is the eight dual chips. So a material that the game adds is taken up as soon as
  the resource lists it with a recipe: nothing is chosen item by item. For a client other than 官服 and B服 the table is
  the client's own list filled up from the common one, so a material that only the common list has is taken up as well.
  (`group_items`, `item_table`)
- **K4.** The order of crafting is fixed, whatever the order on the form: the gold materials, then the purple ones (each
  group in the order of the game's list), 技巧概要·卷3, 技巧概要·卷2, then the typed items of 自定义材料 (K40), and the dual
  chips last, the box's before the typed ones. So gold takes its purple ingredients before the purple targets are
  looked at, and 卷3 takes its 卷2. (`wants`, `render`)
- **K5.** An item whose stock is at or above its target is not crafted (K11). The stock is read by the task's own depot
  scan (K7), so the task always starts and scans; when no item is below its target, it ends after the scan with nothing
  crafted, and that is not a failure. (`run_plan`)
- **K6.** MaaCore gets one task: the wanted items in that order with their targets, and every item their recipes reach
  with its recipe (P37). Our library checks all of it and refuses the task when anything does not fit: more than 64
  wanted items, more than 160 items in all, a recipe of more than 4 ingredients or an amount above 99, a dual chip whose
  recipe is not its 芯片组 and 芯片助剂. A refused task ends the whole run before the device is touched (P27, R17).
  Each item goes with its kind, which says where the game lists and makes it: a gold, a purple or a lower 精英材料, a
  技巧概要, a dual chip, or none of these (an ingredient that nothing here makes). Only the first five can be wanted.
  The kind of a lower 精英材料 is new with patch 4, so with level 4 (U36); for our library before it the worker gives
  such an item the kind of the purple ones, which that library treats the same way, so it finds and crafts the item
  too. (`stock_params`, `kind_of`, `read_stock`, `for_level`)
- **K38.** 自定义材料 **(chosen)**, which neither MAA nor maa-webui has: a box, and under it one line, 材料@数量. The
  entries of the line are separated by `;`; the full-width `；` and a line break count as well, and blanks do not
  matter. An entry is `item@number`: the name of an item in the language of the game's client, or the item's number,
  then `@` (the full-width `＠` too), then its target, a whole number from 1 to 9999: `D32钢@20;RMA70-24@5`. Every
  entry has its own target; the box has none. `@` because no item name holds it on any server, where a dash stands in
  several names (`RMA70-24`, the English `Skill Summary - 3`), and because the game writes `#` in a player's name.
  Names are compared without blanks, without the middle dot and without regard to capitals, so `技巧概要卷3` and
  `d32 钢` are found. The first 64 entries are read. (`custom_read`, `named`)
- **K39.** What an entry may name: anything the workshop of this sheet crafts or its factory makes. That is every
  精英材料 with a recipe, of any tier (the gold and purple ones of K3, and the green and blue ones, which no box
  holds), 技巧概要·卷3 and 卷2, and the eight dual chips. An entry is left out with a warning in the log, and the
  others still count, when it is not written as `item@number` (no `@`, no number from 1 to 9999 after it, nothing
  before it); when it is an item's name alone, which the warning says with how to write it; when it names nothing
  the resource knows (a typing mistake, or a name in another language than the client's); when the item is not made
  there (源岩, a 芯片组, 龙门币); or when the item was typed before (the first counts). The box ticked with nothing
  typed is left out like a box with a bad target (K1). A task of which nothing else is ticked, or of whose line
  nothing can be crafted, is left out of a list run, and a single run of it is refused with the reason (P37).
  (`custom_wants`, `selection_error`)
- **K40.** The typed items are crafted last **(chosen)**, in the order typed: in the workshop after the items of every
  ticked box (K4), and among the dual chips after the box's. An item that a ticked box holds too leaves that box's
  turn: it is crafted with the typed ones, at the typed target, also when that is lower than the box's. Coming last,
  they are outside K4's order: what a typed item uses up of an item crafted before it is not refilled in this run (a
  typed gold material takes purple ones that were just brought to their target), and a typed ingredient is crafted
  after the item that needs it, which crafts what it lacks on the way in any case (K13). In everything else a typed
  item is like any other: K5, K11 to K16. With 仅在有对应加成干员时加工 a typed 精英材料 belongs to the group of the
  精英材料 and a typed 技巧概要 to the other (K36), so a group that was closed before their turn is not tried for them.
  (`render`, `run_workshop`)

## 库存合成: the depot scan

- **K7.** Every run of the task begins with a scan of its own: MaaCore goes to the depot and reads it. The stored stock
  (K24) is never used to decide anything, however new it is; the scan itself, once finished, is stored as the new
  stock (K24). The way into the depot is MAA's own, from wherever the game is. Each of its steps is looked for up to
  11 times, and when the way does not end on the depot's page it is gone again, up to three times in all, with a
  warning in the log each time. That covers a page that is slow to show, and MAA's second tap on the depot's entry,
  which on a slow device hits the depot's 保险库 button instead and opens that page: going the way again leaves it by
  its back button. A popup that lies open is not closed here: in a run of the list the look before the task has done
  that (R41); in a single run the way in fails on it, and K8 decides. After three tries the scan runs on what is
  shown, and K8 decides. (`scan_depot`)
- **K8.** The scan swipes on until three looks in a row show nothing further. MAA's own scan ends at the first such
  look, which a swipe that the game did not take also produces. A scan that read nothing was not looking at the
  depot's list: the game goes back to the main screen by its back arrow, up to four times, the way in is gone again
  (K7) and the depot is scanned once more. When that scan does not complete either, nothing is crafted, and the log has an error line (K22).
  (`DepotScan`, `scan_depot`)
- **K9.** An item that the scan did not find counts as 0: the game's depot does not list what the account has none of.
  An item that was found, but whose number could not be read, counts as not known: as a wanted item it is skipped with a
  warning (for 双芯片 see K19). (`unread`)
- **K10.** One line then says how many of the wanted items are below their target, each with its number and its target.

## 库存合成: in the workshop

- **K11.** Each wanted item of the workshop has its turn in the order of K4. What is crafted is its target less the
  stock at that moment, at most 999 in one run; an item at or above its target is passed over. The stock is the scan's,
  followed through every craft of this run: the crafted item up, each ingredient down by what its recipe takes.
  (`run_workshop`, `follow_stock`)
- **K12.** The item's recipe is opened from the workshop's list, where the item is found by its name in the language of
  the game's client. Nothing is crafted unless the page then shows that very item: the page is looked at when it
  opens and again before every batch, each time up to three times before it counts as not recognised or as another
  item. (`open_item`, `recognize_material`)
- **K13.** Short ingredients are crafted on the way. Before each press of 加工, an ingredient that is short and labelled
  可加工 is entered, one batch of it is crafted and the page goes back, until none is short: at most 9 batches of one
  ingredient before one press of its parent, and at most 8 recipes deep, the item's own included. An ingredient that is
  short and labelled 去查看 ends the crafting of this item: nothing is bought, and the label is not followed. So does an
  ingredient that has run out and carries no label at all, which is the case of one without a recipe of its own (源岩
  for 固源岩): the page then shows 0 for 加工份数, read twice, and nothing is pressed. Nothing is held back of an
  ingredient: lower materials are used for as long as the game offers 可加工.
  (`prepare_ingredients`, `no_unit_possible`)
- **K14.** One press of 加工 crafts a batch: the smaller of the units still wanted and what the operator's morale covers
  (the morale left, divided by the morale that one unit costs), both read from the page. The number is raised with +,
  read back, and taken only when the cost shown is the cost of one unit times that number; fewer than asked is normal
  when the ingredients cover fewer. A reading that does not fit goes back to one unit. After two failed readings the
  rest of this item is crafted one unit a press. When not even one unit reads back, the item ends (K16). (`start_craft`,
  `raise_count`)
- **K15.** Who crafts. The choosing is MaaCore's own code for the workshop, called by ours:
  - *The candidates* are read once a run from the workshop's operator list, page by page, up to the first page that
    shows no operator with a workshop skill (the game lists those first). Everyone on these pages who has full morale
    and is not working in another room is a candidate; a dormitory, or no room at all, does not rule out. So these are
    nearly all operators with a workshop skill, whatever that skill is for, and the few without one who are on the last
    pages read.
  - *The choice* is the candidate with the highest score for the item on the page at that moment. A skill counts when
    it fits the item: one for 技巧概要 only for 卷2 and 卷3, a DIY skill only for its own materials, one for any material
    always, and MaaCore counts one for 精英材料 for every item as well. 九色鹿's 因果 and 业报 and 凯尔希's 未知技术 / 技术阐明 are
    not counted. A skill puts an operator first; it is not a condition: when no candidate's skill fits, the first of
    the list is taken all the same.
  - *When*: at the first craft of the run, and again only when the slot is empty or 超负荷加工 shows, or when K36 asks
    for another. Not when the next item begins: who was chosen for the first item goes on with the following ones for
    as long as their morale lasts (and, with K35, the page shows a bonus).
    Each one chosen leaves the candidates, and the list is read again only when a chosen one cannot be found in it;
    with none left, the workshop part ends (K16).
  - *Our one difference*: a rested operator who is in no room is no longer passed over.
  - A unit is never crafted with the slot empty or with 超负荷加工 showing.

  (`select_operator`, `room_label`; MaaCore's `InfrastProcessingTask::select_operator`, `processing_score`)
- **K16.** How an item ends, and what follows. Its target reached: the next item. Ingredients short (K13), or 64 steps
  without a finished unit: a warning, then the next item. No operator left who can craft one unit without 超负荷加工 (the log
  says: no workshop operator with full morale is left): the workshop part ends here, as planned; the items after it are
  not tried, and 双芯片 still follows. The item not found in the list, its page not recognised, another item shown, or a
  number that cannot be read back (K14): a warning, and the next item starts again from the base's overview; two such
  items in a row end the workshop part as failed. No operator with a byproduct bonus (K36): the item ends and its group
  is closed for this run, as planned; the other group still has its turn.
- **K35.** 仅在有对应加成干员时加工 **(chosen)**: ticked for a new task, and taken as ticked for a task stored without it, so
  for every task from before the box. With it no unit is crafted while the recipe's page shows no byproduct bonus for
  the stationed operator, at any depth, so for ingredients crafted on the way too. The game is the judge, not a list
  of skills: 副产品产出概率 on the page reads 0% with the slot empty, 10% with an operator whose skill does not apply to
  the recipe, and 10% followed by a green bonus (+8% for a skill of 80%) with one whose skill does. Only that green is
  looked for, where it stands, up to three looks 0.4 seconds apart. So a skill MaaCore does not know counts, and one
  that MaaCore scores for an item it does not apply to (a 精英材料 skill for 技巧概要) does not. (`bonus_shown`)
- **K36.** When the page shows no bonus. The operator was kept from the recipe before: one other is chosen, MaaCore's
  best for this recipe (K15), with a line in the log, and the page is looked at again. The operator was just chosen
  for this recipe, or the second one shows no bonus either: the item ends with what it has crafted so far, and the
  other items of its group are not tried in this run. There are two groups: the 精英材料 (the gold and purple items,
  and typed ones of a lower tier, K39) and the two 技巧概要. The item's line says: no workshop operator with a byproduct bonus for it has full
  morale. So a group costs at most one change of operator that leads to nothing. The price: an operator whose skill
  applies to one material alone (the DIY skills) is not tried for that material once its group is closed. And that
  line says more than is known: only MaaCore's one best choice was looked at, and its rating knows a part of the
  byproduct skills only (K15). An operator whose byproduct skill it rates as nothing (专注·α and 工效模范·α for any
  material, 大匠之心, DIY·异铁, DIY·聚酸酯, DIY·酮凝集, 指尖的光 for 手性屈光体) is chosen only when first in the list,
  so the item can end while such an operator has full morale. **(chosen: left so, 2026-12-28)**
- **K37.** With the box unticked, the page's bonus is never looked at and K15 alone decides. 双芯片 is not affected: it is
  made in a factory. Our library before level 4 (U36), which is before patch 4 for MAA v6.23.5, does not know the box
  and would refuse the whole task for it: for such a library the worker leaves the box out, 库存合成 crafts as without
  it, and the log has a warning that names the library's patch and says to update MaaCore. (`for_level`,
  `bonus_not_checked`)
- **K17.** After the workshop part, unless 停止 ended it and unless no item was below its target, the operator is taken
  out of the workshop (清空), whatever their morale, so that the next 基建换班 can send them to a dormitory. Three tries; when
  it does not work, a warning says so and nothing else changes. (`vacate_workshop`)

## 库存合成: 双芯片

- **K18.** 双芯片 comes after the workshop part, also when that ended for lack of an operator. Not after it failed (K16),
  and not after 停止. (`run_plan`)
- **K19.** For each class, in the order 先锋, 近卫, 重装, 狙击, 术师, 医疗, 辅助, 特种, the number to make is the smallest of four: the
  target less the stock; that class's 芯片组 divided by 2; the 芯片助剂 left after the classes before it; and 10, the most for
  one class in one run. A class whose 芯片组 or 芯片助剂 has no readable number (K9) is not made. Nothing is bought or
  converted for it. A class that is not made, or made in a smaller number, says why in an ordinary line. When no class
  can be made, no factory is entered. (`chip_units`)
- **K20.** They are made in a factory: the first 制造站 found in the base's overview. What its line makes is noted first
  (赤金, 作战记录, 源石碎片 or chips); when that is not recognised, nothing is changed, and this is not a failure. For each class
  the dual chip is chosen from the chip list, the number raised and read back, the change confirmed; then a wait of one
  second a chip and three more, then 收取. A class that the game does not take (an ingredient is short after all), or
  whose number does not read back as planned, is cancelled and skipped. So is a change whose dialog is still on the
  screen about 10 seconds after it was confirmed. The dialog stays until the game's server has answered, so it is
  looked for up to eight times, a second apart: one look right after the confirmation took a change for not taken on
  a fast device, although the game had taken it (MuMu on a PC, 2026-12-31; from our library for MAA v6.24.0 on).
  (`make_chip_class`)
- **K21.** Afterwards the line is set back to what it made before, with the number at its most, in up to three tries,
  each checked on the page. A line that made chips before is left on dual chips. When it cannot be set back, an error
  line names the product and the task has failed. After 停止 while the line was changed, a warning says that it has to be
  set back by hand. (`restore_product`)

## 库存合成: result, log and stock

- **K22.** For the run the task always counts as completed: the summary says 完成 and the run ends without an error,
  whatever happened. MaaCore takes no result from the part of the task that is ours, so nothing we find can make the
  task fail in its eyes, and 完成后 follows as after any task (seen on a device, 2026-12-28: a scan that did not
  complete, and 完成 in the summary). How it went is in its lines alone. Planned ends are information or a warning:
  everything at its target, items short of ingredients, no operator left, a group closed for lack of a byproduct
  bonus (K36), chip classes skipped. Failed ends are an error line: the scan did not complete (K8), the workshop
  part failed (K16), no factory was reached or its pages were lost, the line was not set back (K21).
- **K23.** Every step is a line of the run log that begins with 库存合成 (stock crafting, in English): the scan, the items
  below their target, each item with what there is and what is crafted, each batch, and the reason of every end.
- **K24.** The stored stock (S1; the page shows it under 仓库识别) follows each craft as its line arrives: the item up by
  the units, its ingredients down by what they took, never below 0. That needs a stored stock to begin with, which only
  a finished scan makes; battle drops are added to it in the same way. The scan of K7 is stored **(chosen)**: when it
  has finished with at least one item it replaces the stored stock whole, with the time, exactly as a 仓库识别 does
  (B28), and the crafts of the run then move it. A scan that was stopped, or that MaaCore did not report as finished,
  is not stored. After
  库存合成 the stored stock is therefore that run's own scan with its crafts. (`Depot::message`)

## 合成数量

- **K25.** 缺口材料合成 on 牛杂 starts on the workshop's page of a material, which the player opens by hand. With 合成数量 at 0 it
  is MAA's own crafting: what the game says is missing. With 1 to 999 it is the crafting of this sheet: that many units
  of the opened material, whatever the game says is missing, by K13 to K15. That needs our library; without it the start
  is refused (R12). (`build_task`, `run_count`)
- **K26.** It ends with the number crafted: done; stopped, with the reason (an ingredient is short and the game does not
  offer to craft it, no operator is left, the page's numbers cannot be read, or the workshop's page is not recognised,
  which is also what a start from another page gives); or cancelled by 停止. Stopped means that the task has failed, so
  the run ends with code 1. There is no depot scan, and the operator stays in the workshop. The stored stock follows the
  crafts (K24).

## What our library changes otherwise

- **K27.** The crafting of K7 to K26 runs only for a task that asks for it. Everything else MaaCore does as MAA's own
  library would, MAA's own crafting included (合成数量 at 0, the crafting of 干员培养), with one difference: where the numbers
  of the depot are read, which also holds for 仓库识别 (the B sheet). The rule for rested operators (K15) holds only while
  our crafting runs. A task that asks for our crafting never reaches MAA's own library: such a run ends with code 3
  before it connects (P37). Which library is installed, and what happens when a new MAA version has none: U6 to U13.
  (`claims_crafting`, `needs_patch`)

## 牛杂: the entries

- **K28.** An entry is one thing that MaaCore does from a place in the game that the player has opened; starting it
  starts no device (D3). 牛杂 lists three groups: 当期活动, from MAA's activity list (K29); 常驻功能 (活动商店, 绿票商店, 黄票商店, 红票商店,
  紫票商店, 生息演算商店, 自动提升潜能, 缺口材料合成, 刷傀影维多利亚皇冠) and 常驻活动 (隐秘战线), which come with the program. An entry that names
  its clients is listed for those only (`for_client`); none does at present. 紫票商店 needs the zone's name as the client
  writes it, which MAA's resource does not have: the names of all clients are in our library, those of 官服, B服 and 日服
  seen on a device, the others (EN, KR, TW) taken from the game's text table and not yet tried, which its tip says. 自动战斗 lists entries of the
  same kind: 作业, and under 玩法 自动肉鸽, 生息演算 and 卫戍协议 (K33). 识别 on 牛杂 and 作业 are on the B sheet. MAA's
  tutorial levels (牛币) are not here. **(chosen)**
- **K29.** 当期活动 holds the entries that MAA's activity list has for the game's client (B服 uses 官服's) and that are open
  now: after their start and before their expiry. An entry without an expiry never shows. An entry that the program
  knows too keeps the program's texts and options and is listed here, once, with its expiry. One that the program does
  not know runs as a plain task of that name, with the label and the tip of MAA's list. (`open_entries`, `merge`)
- **K30.** The activity list is the one of P15, shared by all users: asked for when the page opens and at every start of
  an entry, and fetched anew when the copy is older than 6 hours. 刷新活动列表 fetches it at once. The page says where the
  list came from (刚刚获取, 缓存 or 无) and why a fetch failed.
- **K31.** An entry of 牛杂 is marked as not usable, with the reason, when the task it starts (for 红票商店 a step of it, K41)
  is not named in the task files of the installed resource (the release's, the hot update's or the changed tasks'; a
  name of three parts also counts without its first), or when nothing is installed. Also when the installed MaaCore is
  older than the version that MAA's list asks for (最低需求), as a stage of such an event is not (P11.4); when either
  version cannot be read as one, only the resource decides. An entry of our own code in MaaCore names the level of our
  library that it needs (紫票商店: 6, U36): with MAA's own library, or with ours from before it, it is not usable and
  the reason says to update MaaCore. While the level is not known yet (no run has loaded the library since it was
  installed), the entry can be started and the run ends before it connects, with the same reason. (`annotate`,
  `Installed::level`, `is_shop` in `worker.rs`)
- **K32.** A start is refused while the user has a run (R4), for an entry that is not listed any more (its expiry passed
  while the page stayed open) and for one that is not usable (R12). Otherwise the entry and its options are stored (S13)
  and it runs as one task, 黄票商店 as one or two (K41): without scripts (R30), without 完成后 (D12), without the time
  limit (D27). The entries that spend something in the game (the six shops, 自动提升潜能, 缺口材料合成) start like the
  others: nothing asks first.
  (`start_niuza`)
- **K33.** 自动肉鸽, 生息演算 and 卫戍协议 share their settings with the list. While the list holds a task of that type, the entry
  shows and changes the first such task, and starting the entry is 单次运行 of that task (R2, R3), whatever its tick and its
  周计划. While the list holds none, the entry has settings of its own (S12) and runs a task of its own with them; with
  none stored, with the form's defaults.
- **K34.** The options of the other entries. 活动商店 does not buy the ticked items, named in the language of the game's
  client, nor those typed under 其他自定义商品 (separated by `;`). 紫票商店 has the same two (K43). 自动提升潜能 has 中坚信物不足时使用普通信物. 隐秘战线 has 结局 (A unless chosen) and
  优先系列事件. 缺口材料合成 has 合成数量 (K25). 黄票商店 has its two boxes (K41). The others have none. An option that is not set
  counts as its form's default. (`build_task`)
- **K41.** 黄票商店 has two boxes, as in MAA's GUI since v6.24.0-beta.1: 寻访凭证, on unless unticked, and 模组数据块, off
  unless ticked. Each ticked one is a task of its own for MaaCore, a `Custom` task with one of MAA's steps, and they
  run one after the other: `YellowTicket@Store@Begin` for the 寻访凭证 first, then `YellowTicketModuleDataBlock@Store@Begin`
  for the 模组数据块. A start with neither ticked is refused. One with 模组数据块 ticked is refused when the installed
  resource does not have MAA's steps for it (`YellowTicketModuleDataBlock@Store@ChooseTicketType`): an older resource
  would make a step of that name from the shops' common `Store@Begin`, without knowing what to buy. MAA's GUI hands
  both steps to one `Custom` task with its field `sequential`; that field is not used here, since two tasks one after
  the other do the same. **(chosen)** 红票商店 buys 模组数据块 only and has no options. It is usable only when the
  installed resource has MAA's steps for it (`Monthly@RedTicket@Store@ChooseTicketType`, K31).
  (`build_tasks`, `YELLOW_BLOCKS`, `annotate`)

## 紫票商店

- **K42.** 紫票商店 buys in 情报凭证区 of 凭证交易所, with the purple certificates (情报凭证). MAA has no task for that
  zone, so it is our own code in MaaCore, as 库存合成 is, and each of its steps is the one MAA's own shops take
  **(chosen, 2026-12-29: the same as the other certificate shops)**:
  - *The way in*: MaaCore's own, as 绿票商店 and 黄票商店 (`Store@Begin`: from the main screen, 采购中心, or any page with
    the quick menu), then the zone by its name (情报凭证区, on 日服 情報資格証; 情報憑證區, Intelligence Certification and 정보증명서 from the game's text table, not yet tried on a device). Of its own: the list of zones is moved up first, because 情报凭证区 is
    below what it shows, and 关于情报凭证区 at the lower left confirms the zone. Then the cards are moved to their
    beginning, as 黄票商店 goes back (`SlowlySwipeToTheLeft` six times): the page stays where it was left, also when
    the shop is entered again.
  - *Which item*: as 活动商店 with a blacklist (`EventShopTaskPlugin`): of the cards on the page, the upper row from the
    left and then the lower one, the first whose name holds no word of the blacklist (K43). MAA's certificate shops
    know their few items by picture; a shop that is bought whole cannot, so the name is read, and with it 剩余N,
    because a sold-out card stays on the page.
  - *The purchase*: the card is tapped, 最多, 购买物品, and 获得物资 is closed by a tap at its lower edge
    (`CreditShop-Bought`). Then the page is read again. 最多 and 购买物品 are 绿票商店's own steps, so they are found by
    the words MAA's resource has for the client (Max, 購入).
  - *Too few certificates*: 最多 leaves 0 (`Store@UnderfundedOCR`). The window is closed by a tap beside it and the
    purchases end there, as in MAA's monthly exchange; items after it are not tried.
  - *The next cards*: `SlowlySwipeToTheRight`, 10 times at most, as 活动商店. At most 100 purchases a run, as there.
  - *The end*: the game stays in the shop, as after MAA's shops.
  (`run_shop`, `buy_card`, `read_cards` in `Shop.cpp`)
- **K43.** The blacklist **(chosen)**: an item is not bought when its name holds a ticked word (龙门币, 作战记录, 技巧概要)
  or a part typed under 其他自定义商品 (separated by `;`), compared as 活动商店 compares them. So 技巧概要 leaves out
  技巧概要·卷3, and 作战记录 leaves out 高级作战记录. A ticked box stands for the word of the game's client (日服: 龍門幣,
  作戦記録, アーツ学), as 活动商店's boxes do; what is typed is in the client's language. Nothing is ticked at first, so everything is bought. Up to 32 words of
  up to 60 bytes; a ticked word that is none of the form's is dropped. What was left out is named at the end.
  (`build_task`, `shop_skips`)
- **K44.** Where it ends. What is in stock comes first in the shop, so a page that shows a sold-out card (售罄, or
  剩余0) has nothing behind it: with nothing more to buy on it, the run is done. MAA's monthly exchange ends on a
  sold-out card too. Without such a card the next cards are looked at (K42). It ends early, with a warning and
  without another tap, when the page cannot be read, when the purchase window does not open, and when no 获得物资
  shows after 购买物品. A card whose 剩余 cannot be read is left alone. Every step is a line of the log that begins with
  紫票商店 (certificate shop, in English); the last one says how many purchases were made, what they cost and what is
  left, or that there was nothing to buy; the certificates and the number bought are read for these lines only. 停止
  ends it at once and leaves the screen as it is, a purchase window included **(chosen, 2026-12-29)**: nothing looks
  for such a window at the next start. For the run the task counts as completed, as 库存合成 does (K22). Tried on two
  accounts on 2026-12-29: a shop bought whole, and one with 20 cards in stock, three of them on the blacklist, where
  the certificates ran out after 13 purchases and the run ended as K42 says.
