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
    "2 of 5 items below their target: 固源岩组 3/10, 糖组 0/5": "5 种材料中有 2 种未达到目标: 固源岩组 3/10, 糖组 0/5",
    "固源岩组 [30013]: 3 of 10, crafting 7": "固源岩组 [30013]: 现有 3 / 10，需要合成 7 个",
    "固源岩组 [30013]: reached 10 (crafted 7)": "固源岩组 [30013]: 已达到 10（合成 7 个）",
    "糖组 [30023]: crafted 1 of 5; insufficient ingredients or a processing limit (recipe depth or a recipe cycle); on to the next item": "糖组 [30023]: 已合成 1 / 5；原料不足或已达到处理上限，继续下一种",
    "stopped: 1 of 2 items below their target reached it; no workshop operator with full morale is left": "材料合成停止: 2 种未达到目标的材料中，已达到 1 种；没有可用的满心情加工站干员",
    "nothing to craft: all 5 items are at or above their target": "无需合成: 全部 5 种材料均已达到目标",
    "先锋双芯片 [3213]: 0 of 2, making 2": "先锋双芯片 [3213]: 现有 0 / 2，制造 2 个",
    "update (core): done": "更新 MaaCore: 完成",
  };
  for (const [line, text] of Object.entries(log)) assert.equal(zh(line), text, line);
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
