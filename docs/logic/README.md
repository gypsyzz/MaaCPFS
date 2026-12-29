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
| [run.md](run.md) (R) | the kinds of run, what may start beside what, the steps of a start, 暂停, 停止, the scripts, how a run ends |
| [params.md](params.md) (P) | from the settings to what MaaCore gets: the tasks of the day, the stage of the day, 信用收支, what a run adds, resources and options |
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

**2026-12-29**

- 紫票商店, new on 牛杂: everything in stock in 情报凭证区 is bought, but what is ticked or typed (K42 to K44, with K28,
  K31, K32 and K34). It needs patch 6 of our library and is listed for the Chinese client only.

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
