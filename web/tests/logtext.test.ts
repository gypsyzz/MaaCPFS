// The log in Chinese (lib/logtext.ts): MAA's words, and no line of the server forgotten.

import {test} from "vitest";

import {RULES, chinese} from "../src/lib/logtext";
import assert from "./assert";

const NAMES = {StartUp: "开始唤醒", Fight: "理智作战", Recruit: "自动公招", Infrast: "基建换班", Mall: "信用收支", Award: "领取奖励", StockCraft: "库存合成"};
const zh = (line: string) => chinese(line, (type) => NAMES[type] ?? null);

test("a run as MAA's GUI words it", () => {
  const log = {
    "run (queue): StartUp, Fight, 剿灭": "开始运行任务列表: 开始唤醒, 理智作战, 剿灭",
    "Connected": "连接成功",
    "FastestWayToScreencap MumuExtras 5": "最快截图耗时: 5ms (MumuExtras)",
    "StartUp Start": "开始任务: 开始唤醒",
    "StartUp Completed": "完成任务: 开始唤醒",
    "Fight Error": "任务出错: 理智作战",
    "Current sanity: 100/135": "理智: 100/135",
    "Mission started (6 times, use 36 sanity)": "开始行动 6 次, -36理智",
    "Use 2 expiring medicine": "药: 2(临期)",
    "Drops: 龙门币 × 72, 固源岩 × 1": "掉落统计: 龙门币 × 72, 固源岩 × 1",
    "Drops: none": "掉落统计: 无",
    "EnterFacility Mfg #0": "当前设施: 制造站 01",
    "ProductOfFacility: PureGold": "当前产物: 赤金",
    "RecruitResult: ★★★ 近战位, 防护": "公招识别结果: ★★★ 近战位, 防护",
    "FailedToReportToPenguinStats, NotThreeStars": "非三星结算，放弃上传企鹅物流",
    "AllTasksCompleted": "任务已全部完成！",
    "the run has ended": "运行结束",
    "no connection to the device": "无法连接设备",
    "MaaCore refused the task 剿灭 with the params {}": "MaaCore 不接受任务 剿灭，参数: {}",
    "MaaCore refused the task Fight with the params {\"x\":1}": "MaaCore 不接受任务 理智作战，参数: {\"x\":1}",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
});

test("the device and the timers around it", () => {
  const log = {
    "emulator: not answering; starting C:\\MuMu\\nx_main\\MuMuNxMain.exe -v 0": "模拟器: 没有响应，正在尝试启动模拟器: C:\\MuMu\\nx_main\\MuMuNxMain.exe -v 0",
    "emulator: Android did not finish booting within 120 s; MaaCore was not started": "模拟器: Android 在 120 秒内没有启动完成；MaaCore 没有启动",
    "emulator: stopping it now (完成后: 退出 模拟器)": "模拟器: 正在关闭（完成后: 退出 模拟器）",
    "instance 1 of MuMu is not running, and another one has its address now; MaaCore was not started": "MuMu 的 1 号模拟器没有运行，它的地址现在属于另一个模拟器；MaaCore 没有启动",
    "the newer patch could not be installed; v6.23.5-patch3 stays in use: MaaCore-v6.23.5-patch4-maacpfs-win-x64.gz: HTTP 503": "新的补丁未能安装，继续使用 v6.23.5-patch3: MaaCore-v6.23.5-patch4-maacpfs-win-x64.gz: HTTP 503",
    "script before the run: started": "开始前脚本: 开始执行",
    "script after the run: ended with code 3: no such file": "结束后脚本: 执行结束，返回代码 3: no such file",
    "the run has reached its time limit (240 min), stopping": "已达到运行时长上限（240 分钟），停止任务",
    "no connection; restarting the adb server": "连接失败，正在尝试重启 ADB Server",
    "container: stopped (adb disconnect, docker stop)": "容器: 已停止",
    "container: docker start failed: Error response; MaaCore was not started": "容器: docker start 失败: Error response；MaaCore 没有启动",
    "PlayCover: the game does not answer at localhost:1717 within 90 s (Connection refused); MaaCore was not started": "PlayCover: 游戏在 90 秒内没有响应 localhost:1717（Connection refused）；请检查 PlayCover 中的 MaaTools 是否开启，连接地址是否与游戏标题栏一致；MaaCore 没有启动",
    "the game's window \"明日方舟\" is not open; MaaCore was not started": "未找到窗口 \"明日方舟\"，请确保游戏已启动；MaaCore 没有启动",
    "timer 04:02: the update has ended; closing the game, then starting the task queue": "定时 04:02: 更新已结束，关闭游戏，然后开始运行任务列表",
    "timer 04:02: an update is running; the task queue starts when it ends (waiting at most 30 min)": "定时 04:02: 正在更新，结束后开始运行任务列表（最多等待 30 分钟）",
    "not scheduled for Tuesday (game day 2026-12-22), skipped: 剿灭": "周二（游戏日 2026-12-22）未安排，已跳过: 剿灭",
    "run stopped while waiting for the emulator; MaaCore was not started": "等待模拟器时已停止，MaaCore 没有启动",
    "PC client: the game's UI scale is not 100%, so most tasks will fail; set it in the game under 设置 → 游戏 → UI 缩放": "PC 客户端: 游戏的 UI 缩放不是 100%，大部分任务会失败；请在游戏的 设置 → 游戏 → UI 缩放 中修改",
    "PC client: the game's UI scale could not be read; it has to be 100%, else most tasks will fail (in the game under 设置 → 游戏 → UI 缩放)": "PC 客户端: 无法读取游戏的 UI 缩放；请确认它是 100%，否则大部分任务会失败（游戏的 设置 → 游戏 → UI 缩放）",
    "UnsupportedResolution 1600x1000": "分辨率 1600x1000 不支持，请设置为 720p 或更高，且为 16:9 比例，推荐使用 1280x720 或 1920x1080",
    "base plan: 早班 (plan 0) is in place; the next base shift uses plan 1": "自定义基建配置: 早班（第 0 班）已换班；下次换班使用第 1 班",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
});

test("干员培养", () => {
  const log = {
    "Operator progression: 陈: Success, Elite 2": "干员培养: 陈 成功，精英化 2",
    "Operator progression: 陈: Success (AlreadySatisfied), skill level 7": "干员培养: 陈 成功（已达到目标），技能等级 7",
    "Operator progression: 陈: Success (PrerequisiteTraining), skill 3 mastery 2": "干员培养: 陈 成功（正在训练前置专精），技能 3 专精 2",
    "Operator progression: 陈: Failed (ResourceInsufficient)": "干员培养: 陈 失败（材料不足）",
    "Operator progression: 陈: Skipped (TrainingRoomBusy)": "干员培养: 陈 跳过（训练室已被占用）",
    "Operator progression finished: 3 completed, 1 failed, 0 skipped": "干员培养完成：成功 3，失败 1，跳过 0",
    "Operator progression: a reached goal stays in the list: queue.json could not be written: disk full": "干员培养: 已达成的目标未能从列表中移除: queue.json could not be written: disk full",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
});

test("库存合成", () => {
  const log = {
    "scanning the depot": "正在识别仓库",
    "2 of 5 items below their target: 固源岩组 3/10, 糖组 0/5": "5 种材料中有 2 种未达到目标: 固源岩组 3/10, 糖组 0/5",
    "RMA70-24 [30104] is in the depot, but its number could not be read; it is skipped": "RMA70-24 [30104]: 仓库中有该材料，但无法识别数量，已跳过",
    "2 of 36 other items below their target: 近卫双芯片 1/4": "其余 36 种材料中有 2 种未达到目标: 近卫双芯片 1/4",
    "nothing to craft in the workshop: all 28 other items are at or above their target": "加工站无需合成: 其余 28 种材料均已达到目标",
    "固源岩组 [30013]: 3 of 10, crafting 7": "固源岩组 [30013]: 现有 3 / 10，需要合成 7 个",
    "crafted 4 [30013] (4/7)": "已合成 4 个 [30013]（4/7）",
    "crafted 8 [30012] of the lower right ingredient (depth 1)": "已合成 8 个 [30012]，用作右下方的下级材料",
    "固源岩组 [30013]: reached 10 (crafted 7)": "固源岩组 [30013]: 已达到 10（合成 7 个）",
    "糖组 [30023]: crafted 1 of 5; insufficient ingredients or a processing limit (recipe depth or a recipe cycle); on to the next item": "糖组 [30023]: 已合成 1 / 5；原料不足或已达到处理上限，继续下一种",
    "糖组 [30023]: crafted 0 of 5; the workshop page was not recognised; the next item starts from the base": "糖组 [30023]: 已合成 0 / 5；页面识别或操作失败，下一种从基建重新开始",
    "depth 1 (1 level below the opened material): the top ingredient is short and the game offers 去查看 (View) for it, not 可加工 (Craftable); stopped without crafting more at this depth": "第 1 层下级材料: 上方的材料不足，游戏显示的是「去查看」而不是「可加工」，不再合成",
    "stopped: 1 of 2 items below their target reached it; no workshop operator with full morale is left": "材料合成停止: 2 种未达到目标的材料中，已达到 1 种；没有可用的满心情加工站干员",
    "stopped: 0 of 2 items below their target reached it; the workshop's pages were not recognised twice in a row": "材料合成停止: 2 种未达到目标的材料中，已达到 0 种；连续两次无法识别加工站页面",
    "nothing to craft: all 5 items are at or above their target": "无需合成: 全部 5 种材料均已达到目标",
    "固源岩 [30012]: crafted 325 of 549; an ingredient has run out and cannot be crafted; on to the next item": "固源岩 [30012]: 已合成 325 / 549；下级材料已用完且无法合成，继续下一种",
    "depth 0 (the opened material): 加工份数 reads 0, so an ingredient has run out and the game offers nothing for it; stopped without crafting more at this depth": "当前材料: 加工份数为 0：有下级材料已用完，游戏没有给出合成入口，不再合成",
    "the depot's page did not show; trying again": "没有进入仓库页面，重试",
    "the depot's page did not show in 3 tries": "3 次尝试后仍未进入仓库页面",
    "the depot scan read nothing; back to the main screen and once more": "仓库识别没有识别到物品，返回主界面后再识别一次",
    "the stationed operator gives no byproduct bonus for [3303]; another one is chosen": "进驻干员对 [3303] 没有副产品加成，更换干员",
    "技巧概要·卷3 [3303]: crafted 0 of 5; no workshop operator with a byproduct bonus for it has full morale; the other 技巧概要 items are not tried": "技巧概要·卷3 [3303]: 已合成 0 / 5；没有对它有副产品加成的满心情加工站干员，其余技巧概要本次不再尝试",
    "D32钢 [30135]: crafted 2 of 5; no workshop operator with a byproduct bonus for it has full morale; the other 精英材料 items are not tried": "D32钢 [30135]: 已合成 2 / 5；没有对它有副产品加成的满心情加工站干员，其余精英材料本次不再尝试",
    "库存合成 (库存合成): 自定义材料: \"D33钢\" is not an item the resource names (a name in the client's language, or the item's number); left out": "库存合成 (库存合成): 自定义材料: 资源中没有「D33钢」这种材料（请填写客户端语言的名称或材料编号），已忽略",
    "库存合成 (库存合成): 自定义材料: \"D32钢-5\" is not written as item@number (as in D32钢@20, with a target from 1 to 9999); left out": "库存合成 (库存合成): 自定义材料: 「D32钢-5」不是“材料@数量”的写法（如 D32钢@20，数量为 1 到 9999），已忽略",
    "库存合成 (库存合成): 自定义材料: RMA70-24 [31024] has no target after it (as in RMA70-24@10); left out": "库存合成 (库存合成): 自定义材料: RMA70-24 [31024] 后面没有目标数量（应写成 RMA70-24@10），已忽略",
    "库存合成 (周末): 自定义材料: 固源岩 [30012] is not made in the workshop or as a dual chip; left out": "库存合成 (周末): 自定义材料: 固源岩 [30012] 不在加工站合成，也不是双芯片，已忽略",
    "库存合成 (库存合成): 自定义材料: 固源岩组 [30013] is typed more than once; the first counts": "库存合成 (库存合成): 自定义材料: 固源岩组 [30013] 重复填写，以第一次为准",
    "库存合成 (库存合成): 自定义材料: no item is typed; left out": "库存合成 (库存合成): 自定义材料: 没有填写材料，已忽略",
    "库存合成 (库存合成): 自定义材料: more than 64 entries; those after the first 64 are left out": "库存合成 (库存合成): 自定义材料: 超过 64 项，只取前 64 项",
    "先锋双芯片 [3213]: 0 of 2, making 2": "先锋双芯片 [3213]: 现有 0 / 2，制造 2 个",
    "近卫双芯片 [3223]: 1 of 4; not made: fewer than 2 近卫芯片组 [3222] (1)": "近卫双芯片 [3223]: 现有 1 / 4，没有制造: 近卫芯片组 [3222] 不足 2 个（现有 1）",
    "近卫双芯片 [3223]: 1 of 4; not made: the number of 近卫芯片组 [3222] in the depot could not be read": "近卫双芯片 [3223]: 现有 1 / 4，没有制造: 无法识别仓库中 近卫芯片组 [3222] 的数量",
    "先锋双芯片 [3213]: 0 of 4, making 1 (2 先锋芯片组 [3212] are enough for 1)": "先锋双芯片 [3213]: 现有 0 / 4，制造 1 个（2 个 先锋芯片组 [3212] 只够制造 1 个）",
    "dual chips: nothing to make": "双芯片: 无需制造",
    "dual chips: 2 made in 1 of 1 classes; the line makes its product again": "双芯片: 共制造 2 个（1 / 1 种）；产线已改回原来的产物",
  };
  // MaaCore's side begins each with what it does.
  for (const [line, text] of Object.entries(log)) assert.equal(zh(`stock crafting: ${line}`), `库存合成: ${text}`, line);
  assert.equal(zh("synthesis count: done: crafted 3/3"), "合成数量: 材料合成完成: 3/3");
  assert.equal(zh("before the task: closed a popup that was left open"), "任务开始前: 关闭了一个没有关掉的弹窗");
  assert.equal(zh("before the task: closed 2 popups that were left open"), "任务开始前: 关闭了 2 个没有关掉的弹窗");
  assert.equal(zh("update (core): done"), "更新 MaaCore: 完成");
});

test("紫票商店", () => {
  const log = {
    "8270 certificates": "情报凭证: 8270",
    "bought 技巧概要·卷3 ×80": "已购买 技巧概要·卷3 ×80",
    "bought RMA70-24 ×4": "已购买 RMA70-24 ×4",
    "bought 合成玉": "已购买 合成玉",
    "left in the shop as set: 高级作战记录, 龙门币": "按黑名单没有购买: 高级作战记录, 龙门币",
    "not enough certificates for 晶体电路; the purchases end here": "情报凭证不足，无法购买 晶体电路，购买到此结束",
    "the stock of 合成玉 could not be read; it is left alone": "无法识别 合成玉 的剩余数量，已跳过",
    "ended early: the purchase window of 合成玉 did not open": "提前结束: 合成玉 的购买窗口没有打开",
    "ended early: after 购买物品 for 合成玉 no 获得物资 showed; look at the shop": "提前结束: 点击 合成玉 的「购买物品」后没有出现「获得物资」，请查看商店",
    "ended early: 100 purchases are the most of a run": "提前结束: 一次运行最多购买 100 次",
    "nothing to buy; certificates left: 2010": "没有可购买的商品，剩余情报凭证 2010",
    "nothing to buy": "没有可购买的商品",
    "finished: 9 purchases for 6260 certificates, 2010 left": "购买完成: 共 9 种，花费情报凭证 6260，剩余 2010",
    "finished: purchases made: 1": "购买完成: 共 1 种",
    "cancelled; purchases made: 2": "已取消，已购买 2 种",
    "情报凭证区 of 凭证交易所 could not be opened; nothing is bought": "无法进入凭证交易所的情报凭证区，没有购买",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(`certificate shop: ${line}`), `紫票商店: ${text}`, line);
  // The crafting's own endings keep their words.
  assert.equal(zh("synthesis count: done: crafted 3/3"), "合成数量: 材料合成完成: 3/3");
  assert.equal(
    zh("the task Custom needs a newer patched MaaCore than the installed one (紫票商店); update MaaCore"),
    "任务 Custom 需要更新的带补丁 MaaCore（紫票商店）；请更新 MaaCore",
  );
});

test("the summary at the end", () => {
  const log = {
    "[StartUp] 21:29:00 - 21:30:18 (1m 18s) Completed": "[开始唤醒] 21:29:00 - 21:30:18 (用时 1 分 18 秒) 完成",
    "[剿灭] Unstarted": "[剿灭] 未开始",
    "[Fight] 21:29:00 - Unfinished": "[理智作战] 21:29:00 - 未完成",
    "Fight 1-7 3 times, used 2 medicine (1 expiring), used 1 stone, drops:": "1-7 3 次，药: 2,1(临期)，石: 1，掉落统计:",
    "Mfg(PureGold) with operators: 清流, 温蒂": "制造站（赤金） 干员: 清流, 温蒂",
    "1. Passed, invest 3 originium ingotes, gained 5 exp;": "1. 通关，投资 3 源石锭，获得 5 经验",
    "Passed 2, Failed 1": "通关 2, 失败 1",
    "1. 固源岩 × 1": "1. 固源岩 × 1",
    "2. ★★★★ 支援机械, 近战位, Refreshed": "2. ★★★★ 支援机械, 近战位，已刷新",
    "----------------------------------------": "----------------------------------------",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
});

test("a library of ours from before the byproduct check is named", () => {
  // The server's line as run.rs writes it (bonus_not_checked), with the numbers of a real case.
  assert.equal(
    zh("MaaCore's patch 3 cannot look for the byproduct bonus (patch 4 can): 库存合成 crafts with any operator who has full morale; update MaaCore"),
    "MaaCore 的补丁 3 不能检查副产品加成（补丁 4 起支持）：库存合成会用任意满心情的干员加工；请更新 MaaCore",
  );
});

test("a scan of operators that found fewer than the record", () => {
  // The server's line as toolbox.rs writes it (OperBox::message).
  assert.equal(zh("干员识别 found 12 operators, fewer than the 441 on record, so it has missed some; the record stays as it is"), "干员识别只识别到 12 名干员，少于已记录的 441 名，说明有遗漏；保留原有结果");
});

test("the timer switch that the program switched off", () => {
  // As profile.rs writes them (Profile::open, ProfileState::load).
  assert.equal(zh("the list was replaced by the default one, so the timer switch is off until it is switched on again"), "任务列表无法使用，已换成默认列表，因此定时已关闭，需要手动重新开启");
  const state = zh("state.json was invalid (expected value at line 1 column 1); moved to state.json.invalid-20261228-150000; using defaults; the timer switch is off until it is switched on again");
  assert.ok(state.endsWith("；定时已关闭，需要手动重新开启"), state);
});

test("自动编队: an operator that does not meet the 作业, and a squad that cannot be made", () => {
  const log = {
    "BattleFormation 维什戴尔, 输出": "开始编队 维什戴尔, 输出",
    "BattleFormationSelected 陈": "选择干员: 陈",
    "OperUnavailable 维什戴尔: Level": "干员不可用: 维什戴尔, 原因: 等级不足",
    "OperUnavailable 维什戴尔: Elite": "干员不可用: 维什戴尔, 原因: 精英化不足",
    "OperUnavailable 陈: SkillLevel": "干员不可用: 陈, 原因: 技能等级不足",
    "OperUnavailable 陈: Module": "干员不可用: 陈, 原因: 所需模组未解锁",
    "MissingOperators 维什戴尔, 输出 (陈 / 银灰)": "以下干员组内的干员均未拥有（每组只需其一）或未达到作业要求: 维什戴尔, 输出 (陈 / 银灰)",
    "作业 113189: the 精英 stage is completed from the other requirements: 维什戴尔 精2, 乌尔比安 精2": "作业 113189: 已按其他属性要求补全精英等级: 维什戴尔 精2, 乌尔比安 精2",
    "support unit: looking for 银灰 精2 Lv.90 / 陈": "助战: 正在寻找 银灰 精2 Lv.90 / 陈",
    "support unit: 银灰 borrowed": "助战: 已借用 银灰",
    "support unit: none that meets the 作业 was found, also after refreshing the list": "助战: 多次刷新后仍未找到符合作业要求的助战干员",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
});

test("what no rule knows stays as it is", () => {
  for (const line of ["something new happened", "Mission Error", "", "{", "  \"address\": \"127.0.0.1:5555\""]) assert.equal(zh(line), line);
});

test("every place of a rule's Chinese is one of its line", () => {
  for (const [line, text] of RULES) {
    const places = [...line.matchAll(/\{(\w+)/g)].map((match) => match[1]);
    for (const [, name] of text.matchAll(/\{(\w+)\}/g)) assert.ok(places.includes(name), `${line} → ${text}`);
  }
});

// The lines as the server's source writes them, each place filled in with a number.
const SOURCES = (import.meta as any).glob(["../../crates/maacpfs/src/{lines,engine,report}.rs", "../../crates/maacpfs/src/server/{run,container,emulator,playcover,scheduler,waydroid}.rs", "../../crates/maacpfs/src/worker.rs"], {query: "?raw", import: "default", eager: true}) as Record<string, string>;
const CALL = /(?:why: |Failure::Failed\(|self\.(?:info|warn|error)|Line::(?:info|warn|error)|profile\.say\(\s*Level::\w+,)\(?\s*&?(?:format!\()?\s*"((?:[^"\\]|\\.)*)"/g;
// Shown as they are: lines whose words all come from elsewhere, and the automatic update's own.
const LEFT = ["{}: {}", "{}: {error}", "{device}: {done}", "automatic update: waiting, {reason}", "update ({target})"]; // the last: a rule for each target

test("every line of the server has its Chinese", () => {
  const missing: string[] = [];
  let seen = 0;
  assert.equal(Object.keys(SOURCES).length, 10);
  for (const [file, text] of Object.entries(SOURCES)) {
    const source = text.split("#[cfg(test)]\nmod tests")[0];
    for (const [, literal] of source.matchAll(CALL)) {
      if (LEFT.includes(literal)) continue;
      seen += 1;
      const line = literal.replace(/\\"/g, '"').replace(/^\{chain\}/, "Fight").replace(/^\{what\}/, "docker stop").replace(/^\{\}: (?=\{reason\}|MaaCore)/, "emulator: ").replace(/^\{device\}/, "emulator").replace(/\{[^}]*\}/g, "7");
      if (zh(line) === line) missing.push(`${file}: ${literal}`);
    }
  }
  assert.ok(seen > 100, `only ${seen} lines were found: does the pattern still fit the source?`);
  assert.deepEqual(missing, []);
});

// Why an entry of 牛杂 cannot be used: the server's words for it are shown under the entry, so each has its Chinese too.
const NIUZA = (import.meta as any).glob("../../crates/maacpfs/src/server/niuza.rs", {query: "?raw", import: "default", eager: true}) as Record<string, string>;

test("every reason under an entry of 牛杂 has its Chinese", () => {
  const source = Object.values(NIUZA)[0].split("pub fn annotate(")[1].split('entry["usable"]')[0];
  const reasons = [...source.matchAll(/=> (?:format!\()?"((?:[^"\\]|\\.)*)"/g)].map((match) => match[1].replace(/\{[^}]*\}/g, "v7"));
  assert.equal(reasons.length, 6);
  assert.deepEqual(reasons.filter((reason) => zh(reason) === reason || /[a-z]{3,} [a-z]{2,}/.test(zh(reason))), []);
  assert.equal(zh("MaaCore v6.24.0 or later is needed; v6.23.5 is installed"), "需要 MaaCore v6.24.0 或更高版本，当前安装的是 v6.23.5");
  assert.equal(zh("MaaCPFS's patched MaaCore is needed; MaaCore v6.23.5 is MAA's own"), "需要带补丁的 MaaCore，当前的 MaaCore v6.23.5 是 MAA 原版");
  assert.equal(zh("a newer patched MaaCore than the installed one is needed; update MaaCore"), "需要更新的带补丁 MaaCore；请更新 MaaCore");
  assert.equal(zh("no MAA resource found"), "未找到 MAA 资源");
  assert.equal(zh("task 'BlackFlowTemporary@Begin' is not in the installed resource"), "已安装的资源中没有任务 BlackFlowTemporary@Begin");
  assert.equal(zh("this MaaCore does not know task type 'Nope'"), "当前 MaaCore 不支持任务类型 Nope");
  // The log's own lines about an installed MaaCore are still theirs.
  assert.equal(zh("MaaCore v6.24.0-beta.1-patch1 is installed"), "MaaCore v6.24.0-beta.1-patch1 已安装");
});

// The same for the crafting inside MaaCore, whose lines are put together with +: what is no text is a number, or stands
// for a part that has its own rules.
const PATCH = (import.meta as any).glob("../../core-patch/files/*.cpp", {query: "?raw", import: "default", eager: true}) as Record<string, string>;
const PARTS: Record<string, string> = {counted: "7 of 7 items below their target reached it", made: "crafted 7 of 7", where: "depth 7 (7 levels below the opened material)", reason: "an unknown result", why: "its name is not known", line: "the line was not changed", position: "top", "m_craft.stop_detail": "still short after 7 batches of it were crafted for one unit of its parent"};

test("every line of the crafting has its Chinese", () => {
  const missing: string[] = [];
  let seen = 0;
  for (const [file, text] of Object.entries(PATCH)) {
    const source = text.replace(/^\s*\/\/.*$/gm, "");
    for (const [, call] of source.matchAll(/\bsay\(\s*((?:"(?:[^"\\]|\\.)*"|[^;"])*)\);/g)) {
      // The arguments, cut at commas and plus signs outside brackets; a choice (? :) gives its first text.
      const pieces: string[][] = [[""]];
      let depth = 0;
      for (const [token] of call.matchAll(/"(?:[^"\\]|\\.)*"|[\s\S]/g)) {
        if ("([{".includes(token)) depth += 1;
        if (")]}".includes(token)) depth -= 1;
        if (depth === 0 && token === ",") pieces.push([""]);
        else if (depth === 0 && token === "+") pieces[pieces.length - 1].push("");
        else pieces[pieces.length - 1][pieces[pieces.length - 1].length - 1] += token;
      }
      if (pieces.length < 2) continue; // the function itself
      const line = pieces[1].map((piece) => {
        const part = piece.trim();
        if (part.startsWith('"')) return [...part.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((match) => match[1]).join("");
        if (part.startsWith("items_text")) return "7 items";
        if (part.startsWith("(lost")) return "";
        if (part.startsWith("(why.empty()")) return " (its name is not known)";
        if (part.startsWith("(units == 1")) return "s";
        return PARTS[part] ?? "7";
      }).join("").replace(/^7(?=; not made|, making)/, "7: 7 of 7"); // a class of dual chips with what is there
      if (line.startsWith("dry run: ") || line === "7") continue; // a check on a device only; a line put together before
      seen += 1;
      // Some English words left mean a part without a rule.
      if (/[a-z]{3,} [a-z]{2,}/.test(zh(line))) missing.push(`${file}: ${line} → ${zh(line)}`);
    }
  }
  assert.ok(seen > 40, `only ${seen} lines were found: does the pattern still fit the source?`);
  assert.deepEqual(missing, []);
});
