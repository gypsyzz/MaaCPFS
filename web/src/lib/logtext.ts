// The log in Chinese. The server writes its lines in English, once, into the log and the day files; the page shows them in
// its language, so older lines and another reader's page are right as well. The words are MAA's own (src/MaaWpfGui/Res/
// Localizations/zh-cn.xaml, v6.23.5) wherever its GUI has a line for the same thing; the rest follows its manner.
//
// A rule is a line with places `{name}` and its Chinese. A place may say what stands there: `{x:line}` another line or
// part of one, translated in its turn; `{x:task}`, `{x:tasks}` task types; `{x:facility}`, `{x:product}`, `{x:position}`,
// `{x:room}` (its number, counted from 1 as in MAA), `{x:span}` a time span, `{x:none}` a list, "none" when it is empty. A
// line without a rule stays as it is. tests/logtext.test.ts reads the server's source and core-patch/ and names a line
// that was forgotten here.

const FACILITIES = {Control: "控制中枢", Mfg: "制造站", Trade: "贸易站", Power: "发电站", Office: "办公室", Reception: "会客室", Dorm: "宿舍", Processing: "加工站", Training: "训练室", Unknown: "未知设施"};
const PRODUCTS = {Money: "龙门币", LMD: "龙门币", SyntheticJade: "合成玉", Orundum: "合成玉", CombatRecord: "作战记录", PureGold: "赤金", OriginStone: "源石碎片", Chip: "芯片"};
// Where an ingredient stands on the workshop's page.
const POSITIONS = {top: "上方", "lower left": "左下方", "lower right": "右下方"};
const REASONS = {Completed: "完成", Stopped: "已停止", Error: "出错", Unfinished: "未完成", Unstarted: "未开始", Passed: "通关", Failed: "失败", Abandoned: "已放弃", Unknown: "未知"};
// How a goal of 干员培养 ended (MaaCore's ResultDetail).
const OUTCOMES = {AlreadySatisfied: "已达到目标", PrerequisiteTraining: "正在训练前置专精", ResourceInsufficient: "材料不足", OperatorNotFound: "未找到该干员", PrerequisiteNotMet: "前置条件不满足", ChipNotCraftable: "芯片无法合成", FormulaLocked: "材料配方未解锁", Unsupported: "不支持", RecognitionFailed: "识别或操作失败", TrainingRoomBusy: "训练室已被占用", Interrupt: "任务中断"};
const DAYS = {Monday: "周一", Tuesday: "周二", Wednesday: "周三", Thursday: "周四", Friday: "周五", Saturday: "周六", Sunday: "周日"};

export const RULES: [string, string][] = [
  // A run, from its start to its end.
  ["run (queue): {tasks:tasks}", "开始运行任务列表: {tasks}"],
  ["run (task): {tasks:tasks}", "单次运行: {tasks}"],
  ["run (niuza): {tasks:tasks}", "开始运行: {tasks}"],
  ["run (tool): Recruit", "开始公招识别"],
  ["run ({kind}): {tasks:tasks}", "开始运行: {tasks}"],
  ["{task:task} Start", "开始任务: {task}"],
  ["{task:task} Completed", "完成任务: {task}"],
  ["{task:task} Stopped", "任务已停止: {task}"],
  ["{task:task} Error", "任务出错: {task}"],
  ["AllTasksCompleted", "任务已全部完成！"],
  ["MaaCore {version}, patch {patch}", "MaaCore {version}，补丁 {patch}"],
  ["stopping", "正在停止……"],
  ["stopping (it was paused)", "正在停止……（已从暂停中恢复）"],
  ["stopped before the worker started", "已在 MaaCore 启动前停止"],
  ["paused; the task continues by itself at {at} at the latest", "已暂停；最迟在 {at} 自动继续"],
  ["continued", "已继续"],
  ["continued by itself: a pause lasts at most {limit}", "已自动继续：暂停最长 {limit}"],
  ["the run has ended", "运行结束"],
  ["the run has ended; a task had an error", "运行结束，有任务出错"],
  ["the run has ended: no connection to the device", "运行结束：无法连接设备"],
  ["the run has ended: MaaCore could not be set up", "运行结束：MaaCore 初始化失败"],
  ["no connection to the device", "无法连接设备"],
  ["the task {task:tasks} needs MaaCPFS's patched MaaCore (合成数量, 库存合成); this MaaCore is MAA's own", "任务 {task} 需要带补丁的 MaaCore（合成数量、库存合成），当前是 MAA 原版"],
  ["the task {task:tasks} needs a newer patched MaaCore than the installed one (紫票商店); update MaaCore", "任务 {task} 需要更新的带补丁 MaaCore（紫票商店）；请更新 MaaCore"],
  ["MaaCore refused the task {task:tasks} with the params {params}", "MaaCore 不接受任务 {task}，参数: {params}"],
  // Why an entry of 牛杂 cannot be used (server/niuza.rs, annotate): shown under the entry, not in the log.
  ["MaaCore {minimum} or later is needed; {core} is installed", "需要 MaaCore {minimum} 或更高版本，当前安装的是 {core}"],
  ["MaaCPFS's patched MaaCore is needed; MaaCore {core} is MAA's own", "需要带补丁的 MaaCore，当前的 MaaCore {core} 是 MAA 原版"],
  ["a newer patched MaaCore than the installed one is needed; update MaaCore", "需要更新的带补丁 MaaCore；请更新 MaaCore"],
  ["no MAA resource found", "未找到 MAA 资源"],
  ["task '{name}' is not in the installed resource", "已安装的资源中没有任务 {name}"],
  ["this MaaCore does not know task type '{kind}'", "当前 MaaCore 不支持任务类型 {kind}"],
  ["{why:line}; the timer switch is off until it is switched on again", "{why}；定时已关闭，需要手动重新开启"],
  ["the list was replaced by the default one, so the timer switch is off until it is switched on again", "任务列表无法使用，已换成默认列表，因此定时已关闭，需要手动重新开启"],
  ["干员识别 found {n} operators, fewer than the {before} on record, so it has missed some; the record stays as it is", "干员识别只识别到 {n} 名干员，少于已记录的 {before} 名，说明有遗漏；保留原有结果"],
  // 库存合成's 自定义材料, as the server read the line.
  ["{task}: 自定义材料: \"{name}\" is not an item the resource names (a name in the client's language, or the item's number); left out", "{task}: 自定义材料: 资源中没有「{name}」这种材料（请填写客户端语言的名称或材料编号），已忽略"],
  ["{task}: 自定义材料: \"{entry}\" is not written as item@number (as in D32钢@20, with a target from {low} to {high}); left out", "{task}: 自定义材料: 「{entry}」不是“材料@数量”的写法（如 D32钢@20，数量为 {low} 到 {high}），已忽略"],
  ["{task}: 自定义材料: {item} has no target after it (as in {example}); left out", "{task}: 自定义材料: {item} 后面没有目标数量（应写成 {example}），已忽略"],
  ["{task}: 自定义材料: {item} is not made in the workshop or as a dual chip; left out", "{task}: 自定义材料: {item} 不在加工站合成，也不是双芯片，已忽略"],
  ["{task}: 自定义材料: {item} is typed more than once; the first counts", "{task}: 自定义材料: {item} 重复填写，以第一次为准"],
  ["{task}: 自定义材料: no item is typed; left out", "{task}: 自定义材料: 没有填写材料，已忽略"],
  ["{task}: 自定义材料: more than {n} entries; those after the first {max} are left out", "{task}: 自定义材料: 超过 {n} 项，只取前 {max} 项"],
  ["MaaCore's patch {n} cannot look for the byproduct bonus (patch {since} can): 库存合成 crafts with any operator who has full morale; update MaaCore", "MaaCore 的补丁 {n} 不能检查副产品加成（补丁 {since} 起支持）：库存合成会用任意满心情的干员加工；请更新 MaaCore"],
  ["the run was stopped", "已停止"],
  ["MaaCPFS restarts for its update", "MaaCPFS 即将重启以完成更新"],
  ["the worker ended with code {code}", "运行进程异常结束，代码 {code}"],
  ["the worker was ended", "运行进程已被结束"],
  ["more output of this kind is left out: {text}", "同类输出不再显示: {text}"],
  ["the worker did not answer within {n} s", "运行进程在 {n} 秒内没有响应"],
  ["the worker did not end within {n} s; ending it by force", "运行进程在 {n} 秒内没有结束，正在强制结束"],
  ["cannot start the worker: {why}", "无法启动运行进程: {why}"],
  ["cannot make MaaCore's folder {folder}: {why}", "无法创建 MaaCore 的文件夹 {folder}: {why}"],
  ["run stopped while waiting for {what:line}; MaaCore was not started", "等待{what}时已停止，MaaCore 没有启动"],
  ["{what:line}; MaaCore was not started", "{what}；MaaCore 没有启动"],
  ["not scheduled for {day} (game day {date}), skipped: {tasks:tasks}", "{day}（游戏日 {date}）未安排，已跳过: {tasks}"],
  ["{task}: no task name, nothing to run; left out of this run", "{task}: 没有填写任务名，本次不运行"],
  ["{task:tasks}: no plans, nothing to run; left out of this run", "{task}: 没有培养计划，本次不运行"],
  ["{task:tasks}: {stage} is not open today; {chosen} instead", "{task}: {stage} 今天未开放，改打 {chosen}"],
  ["{task:tasks}: none of its stages is open today ({stages}); left out of this run", "{task}: 关卡今天都未开放（{stages}），本次不运行"],
  ["{task:tasks}: {event} ends in less than 48 hours; 理智药 that expires within {n} days is used", "{task}: 「{event}」剩余不足 48 小时，使用 {n} 天内过期的理智药"],
  ["{task:tasks}: the event of {stage} is over; the current or last stage instead", "{task}: {stage} 的活动已结束，改打当前/上次关卡"],
  ["{task:tasks}: {fight:tasks} fights the current or last stage; OF-1 left out", "{task}: 「{fight}」的关卡为当前/上次，不再借助战打 OF-1"],
  ["{task:tasks}: up to {n} 源石 for this run only; the list is back at 0", "{task}: 本次最多使用源石 {n} 个；仅生效一次，列表中已恢复为 0"],
  ["{task:tasks}: 使用源石 could not be set back to 0: {why}", "{task}: 使用源石无法恢复为 0: {why}"],
  ["{task:tasks}: friends have been visited already today; left out", "{task}: 今天已访问过好友，本次跳过"],
  ["{task:tasks}: OF-1 has been fought already today; left out", "{task}: 今天已打过 OF-1，本次跳过"],
  ["{task:tasks}: the installed MaaCore is older than {version} and does not know {kind}; {stage} instead (更新 MaaCore)", "{task}: 已安装的 MaaCore 早于 {version}，不认识 {kind}，改打 {stage}（请更新 MaaCore）"],
  ["{task:tasks}: {shop} is exchanged for this month; left out", "{task}: {shop}本月已兑换完成，跳过"],
  ["{shop}: the exchange for this month is complete", "{shop}：本月兑换完成"],
  ["{shop}: not enough certificates; the next run goes on with the exchange", "{shop}：凭证不足，下次运行时继续兑换"],
  ["{shop}: the number of certificates could not be read; nothing is exchanged this time", "{shop}：未识别到凭证数量，本次不兑换"],
  ["完成后: skipped, the run had an error", "任务出错，已跳过完成后动作"],
  ["完成后: back to the home screen", "完成后: 返回主屏幕"],
  ["the computer goes to sleep in {n} s", "电脑将在 {n} 秒后睡眠"],
  ["the computer shuts down in {n} s", "电脑将在 {n} 秒后关机"],
  ["cancelled: the computer stays on", "已取消，电脑保持开启"],
  ["the computer stays on, others are running: {names}", "其他用户正在运行任务（{names}），电脑保持开启"],
  ["the computer stays on: {why}", "无法睡眠或关机: {why}"],
  ["script {when:line} the run: started", "{when}脚本: 开始执行"],
  ["script {when:line} the run: ended", "{when}脚本: 执行完成"],
  ["script {when:line} the run: ended with code {code}: {said}", "{when}脚本: 执行结束，返回代码 {code}: {said}"],
  ["script {when:line} the run: ended with code {code}", "{when}脚本: 执行结束，返回代码 {code}"],
  ["script {when:line} the run: cannot be started: {why}", "{when}脚本: 无法启动: {why}"],
  ["script {when:line} the run: still going on; the run was stopped without waiting for it", "{when}脚本: 仍在执行；任务已停止，不再等待"],
  ["before", "开始前"],
  ["after", "结束后"],
  ["the run has reached its time limit ({n} min), stopping", "已达到运行时长上限（{n} 分钟），停止任务"],
  ["MaaCore did not end its tasks within {n} s", "MaaCore 在 {n} 秒内没有结束任务"],
  ["this computer cannot be kept awake", "无法阻止这台电脑休眠"],
  ["the changed tasks could not be fetched ({why}); the ones from before are used", "无法获取最新的任务资源（{why}），使用之前的版本"],

  // Connection.
  ["InitializationError", "初始化错误"],
  ["Connected", "连接成功"],
  ["Disconnected", "重连失败，连接断开！"],
  ["Reconnect {n} times", "模拟器断开，正在尝试重连 ({n})"],
  ["ReconnectSuccess", "重连成功，继续任务"],
  ["no connection; trying to reconnect", "连接失败，正在尝试重连"],
  ["no connection; restarting the adb server", "连接失败，正在尝试重启 ADB Server"],
  ["no connection; ending adb by force and starting it again", "连接失败，正在尝试关闭并重启 ADB 进程"],
  ["no connection; adb is not restarted, another account's run uses it", "连接失败；其他用户正在运行任务，不重启 ADB"],
  ["ARPS is not in effect", "ARPS 截图后端未生效，请确认设备为 Android 12 及以上的实体机，并检查 USB 调试连接"],
  ["MuMu's screenshot enhancement is not in effect", "MuMu 截图增强未生效，请在 ｢设置 - 连接设置｣ 检查截图增强设置"],
  ["LDPlayer's screenshot enhancement is not in effect", "雷电截图增强未生效，请在 ｢设置 - 连接设置｣ 检查截图增强设置"],
  ["MuMu's touch enhancement is in effect", "MuMu 触控增强已生效"],
  ["MuMu's touch enhancement is not in effect", "MuMu 触控增强未生效，已改用 Minitouch"],
  ["ScreencapFailed", "截图失败，如反复出现请尝试重启或更换模拟器！"],
  ["FastestWayToScreencap {method} {cost}", "最快截图耗时: {cost}ms ({method})"],
  ["TouchModeNotAvailable", "触控模式不可用。请进入 ｢设置 - 连接设置｣ 切换其他触控模式。"],
  ["UnsupportedResolution {size}", "分辨率 {size} 不支持，请设置为 720p 或更高，且为 16:9 比例，推荐使用 1280x720 或 1920x1080"],
  ["UnsupportedResolution", "模拟器分辨率不支持，请设置为 720p 或更高，且为 16:9 比例，推荐使用 1280x720 或 1920x1080"],
  ["ResolutionAcquisitionFailure", "模拟器分辨率获取失败，建议重启模拟器与 ADB 或重启电脑，或更换模拟器后再次尝试"],
  ["Failed to connect to android device, {why}, Please check your connect configuration: {rest}", "连接失败: {why}。请 ｢检查连接设置｣ → ｢尝试重启模拟器与 ADB｣ → ｢重启电脑｣ {rest}"],
  ["adb start-server: {why}", "ADB 服务启动失败: {why}"],
  ["the game's Windows client works only on Windows", "PC 端只能在 Windows 上使用"],
  ["attaching to the game's window needs MaaCPFS to run as administrator, as MAA's GUI does", "PC 端连接需要管理员权限，请以管理员身份运行 MaaCPFS"],
  ["the game's window \"{title}\" is not open", "未找到窗口 \"{title}\"，请确保游戏已启动"],

  // The game's Windows client, opened by us.
  ["PC client: not open; starting {program}", "PC 客户端: 未打开，正在尝试启动: {program}"],
  ["PC client: open", "PC 客户端: 已打开"],
  ["PC client: the game's UI scale is not 100%, so most tasks will fail; set it in the game under 设置 → 游戏 → UI 缩放", "PC 客户端: 游戏的 UI 缩放不是 100%，大部分任务会失败；请在游戏的 设置 → 游戏 → UI 缩放 中修改"],
  ["PC client: the game's UI scale could not be read; it has to be 100%, else most tasks will fail (in the game under 设置 → 游戏 → UI 缩放)", "PC 客户端: 无法读取游戏的 UI 缩放；请确认它是 100%，否则大部分任务会失败（游戏的 设置 → 游戏 → UI 缩放）"],
  ["PC client: {what:line}", "PC 客户端: {what}"],
  ["its window did not open within {n} s", "游戏窗口在 {n} 秒内没有打开"],
  ["the PC client", " PC 客户端"],

  // The game under PlayCover.
  ["PlayCover: {what:line}", "PlayCover: {what}"],
  ["the game", "游戏"],
  ["the game is open", "游戏已打开"],
  ["opening the game", "正在打开游戏"],
  ["closing the game first", "先关闭游戏"],
  ["the game under PlayCover works only on a Mac", "PlayCover 只能在 Mac 上使用"],
  ["the game does not answer at {address} ({why}), and this run does not start it", "无法连接 {address}（{why}），且本次任务不会启动游戏；请先打开游戏，并在 PlayCover 中开启 MaaTools"],
  ["the game does not answer at {address} within {n} s ({why})", "游戏在 {n} 秒内没有响应 {address}（{why}）；请检查 PlayCover 中的 MaaTools 是否开启，连接地址是否与游戏标题栏一致"],
  ["PlayCover has no {app} installed", "PlayCover 中没有安装 {app}；请检查客户端类型"],
  ["cannot open the game: {why}", "无法打开游戏: {why}"],
  ["macOS may not let MaaCPFS record the screen, which 系统屏幕捕捉 needs: allow it in 系统设置, then open MaaCPFS again", "未开启屏幕录制权限，系统屏幕捕捉需要它：请在“系统设置”>“隐私与安全性”>“录屏与系统录音”中允许 MaaCPFS，然后重新打开 MaaCPFS"],

  // 理智作战.
  ["Current sanity: {now}/{most}", "理智: {now}/{most}"],
  ["Mission started ({times} times, use {sanity} sanity)", "开始行动 {times} 次, -{sanity}理智"],
  ["Mission started", "已开始行动"],
  ["MissionStart", "已开始行动"],
  ["MissionCompleted", "战斗完成"],
  ["MissionFailed", "战斗失败"],
  ["Use {n} stones", "已使用源石 {n} 次"],
  ["Use {n} expiring medicine", "药: {n}(临期)"],
  ["Use {n} medicine", "药: {n}"],
  ["Drops: {items:none}", "掉落统计: {items}"],
  ["PRTS error", "代理指挥失误"],
  ["TheEX", "无奖励关卡，已停止"],
  ["FailedToRecognizeDrops", "掉落识别错误"],
  ["FailedToReportToPenguinStats, {why:line}", "{why}，放弃上传企鹅物流"],
  ["UnknownStage", "未识别关卡"],
  ["NotThreeStars", "非三星结算"],
  ["UnknownTimes", "未识别关卡次数"],
  ["UnknownDropType", "未识别掉落类型"],
  ["UnknownDrops", "未识别掉落物"],
  ["Successfully {what:line}", "{what}成功"],
  ["Failed to {what:line}: {why}", "{what}失败: {why}"],
  ["ReportToPenguinStats: {url}", "上传企鹅物流: {url}"],
  ["ReportToPenguinStats", "上传企鹅物流"],
  ["ReportToYituliu: {url}", "上传一图流: {url}"],
  ["ReportToYituliu", "上传一图流"],
  ["FailedToStartGame", "打开客户端失败，请检查配置文件"],
  ["GameOffline", "游戏掉线"],

  // 自动公招.
  ["Refresh Tags", "已刷新标签"],
  ["Recruit", "已确认招募"],
  ["RecruitingTips: {tag}", "公招提示: {tag}"],
  ["RecruitResult: {stars} {tags:none}", "公招识别结果: {stars} {tags}"],
  ["RecruitTagsSelected: {tags:none}", "选择 Tags: {tags}"],
  ["RecruitTagsRefreshed: {n} times", "当前槽位已刷新{n}次"],
  ["{why} HasReturned", "{why}，已返回"],

  // 基建换班.
  ["EnterFacility {facility:facility} #{index:room}", "当前设施: {facility} {index}"],
  ["ProductIncorrect", "产物与配置不相符。"],
  ["ProductUnknown", "无法识别的产物"],
  ["ProductChanged", "产物已切换"],
  ["ProductOfFacility: {product:product}", "当前产物: {product}"],
  ["NotEnoughStaff", "可用干员不足"],
  ["CustomInfrastRoomOperators: {names:none}", "首选干员: {names}"],
  ["InfrastDormDoubleConfirmed", "检测到干员已进驻其他设施，已自动确认将其调动"],
  ["base plan: {used:line} is in place; the next base shift uses {next:line}", "自定义基建配置: {used}已换班；下次换班使用{next}"],
  ["base plan: cannot read {file} ({why}); plan_index stays at {n}", "自定义基建配置: 无法读取 {file}（{why}），班次保持在第 {n} 班"],
  ["base plan: {why}", "自定义基建配置: {why}"],
  ["{name} (plan {n})", "{name}（第 {n} 班）"],
  ["plan {n}", "第 {n} 班"],

  // 自动肉鸽, 自动战斗 and the others.
  ["Start exploration {n} times", "已开始探索 {n} 次"],
  ["Exploration Abandoned", "已放弃本次探索"],
  ["ExplorationConfirmed", "已结束本次探索"],
  ["StageTraderEnter", "节点: 诡意行商"],
  ["StageSafeHouseEnter", "节点: 安全的角落"],
  ["StageCombatOpsEnter", "关卡: 普通作战"],
  ["EmergencyOpsEnter", "关卡: 紧急作战"],
  ["DreadfulFoe", "关卡: 险路恶敌"],
  ["TraderInvestSystemFull", "投资达到上限"],
  ["RoguelikeGamePass", "肉鸽通关啦！"],
  ["RoguelikeSpecialItemBought", "购买了特殊商品！"],
  ["Deposit {count} / {total} / {deposit} originium ingots", "已投资 {total}(+{count}), 存款: {deposit}"],
  ["Gain {exp} exp during this exploration", "本次探索获得 {exp} 经验"],
  ["StartCombat {stage}", "开始战斗: {stage}"],
  ["StageInfoError", "关卡识别错误"],
  ["BattleFormation {names:none}", "开始编队 {names}"],
  ["BattleFormationSelected {name}", "选择干员: {name}"],
  ["OperUnavailable {name}: Elite", "干员不可用: {name}, 原因: 精英化不足"],
  ["OperUnavailable {name}: Level", "干员不可用: {name}, 原因: 等级不足"],
  ["OperUnavailable {name}: SkillLevel", "干员不可用: {name}, 原因: 技能等级不足"],
  ["OperUnavailable {name}: Module", "干员不可用: {name}, 原因: 所需模组未解锁"],
  ["MissingOperators {groups:none}", "以下干员组内的干员均未拥有（每组只需其一）或未达到作业要求: {groups}"],
  // 自动编队 borrowing a support unit, from our code in MaaCore (core-patch/files/Support.cpp).
  ["support unit: looking for {names}", "助战: 正在寻找 {names}"],
  ["support unit: none that meets the 作业 was found, also after refreshing the list", "助战: 多次刷新后仍未找到符合作业要求的助战干员"],
  ["support unit: {name} borrowed", "助战: 已借用 {name}"],
  // 自动战斗 completed an operator's requirement before the run (server/copilot.rs, Copilots::files).
  ["作业 {id}: the 精英 stage is completed from the other requirements: {opers}", "作业 {id}: 已按其他属性要求补全精英等级: {opers}"],
  ["CurrentSteps {action} {target}", "当前步骤: {action} {target}"],
  ["CurrentStage {stage}", "当前关卡: {stage}"],
  ["SSSSettlement {why}", "保全派驻结算: {why}"],
  ["SSSGamePass", "保全通关啦！"],
  ["UnsupportedLevel", "不支持的关卡，请检查关卡名或更新资源后重试"],
  ["Strategy {name}: passed {n}/{target}", "{name}：通过 {n}/{target}"],
  ["Run cleared, cleared {n}/{total}", "本局通关，已通关 {n}/{total}"],
  ["Run failed, cleared {n}/{total}", "本局失败，已通关 {n}/{total}"],
  ["{result:line}, cleared {n}/{total}", "{result}，已通关 {n}/{total}"],
  ["Every strategy has been passed {n} times", "所有策略均已通过 {n} 次"],
  ["Operator progression: {name}: {result:line}, {goal:line}", "干员培养: {name} {result}，{goal}"],
  ["Operator progression: a reached goal stays in the list: {why}", "干员培养: 已达成的目标未能从列表中移除: {why}"],
  ["Operator progression: {name}: {result:line}", "干员培养: {name} {result}"],
  ["Operator progression finished: {n} completed, {failed} failed, {skipped} skipped", "干员培养完成：成功 {n}，失败 {failed}，跳过 {skipped}"],
  ["Success", "成功"],
  ["Success ({why:outcome})", "成功（{why}）"],
  ["Failed ({why:outcome})", "失败（{why}）"],
  ["Skipped ({why:outcome})", "跳过（{why}）"],
  ["Elite {n}", "精英化 {n}"],
  ["skill level {n}", "技能等级 {n}"],
  ["skill {n} mastery {level}", "技能 {n} 专精 {level}"],
  ["Depot: {n} kinds of items recognised", "仓库识别: 识别到 {n} 种物品"],
  ["OperBox: {own} of {all} operators owned", "干员识别: 已拥有 {own} / {all} 位干员"],

  // The device: started, waited for, closed.
  ["Waydroid", "Waydroid"],
  ["the device's container", "容器"],
  ["the emulator", "模拟器"],
  ["emulator: {rest:line}", "模拟器: {rest}"],
  ["container: {rest:line}", "容器: {rest}"],
  ["docker {what} timed out", "docker {what} 超时"],
  ["docker {what} failed: {why}", "docker {what} 失败: {why}"],
  ["docker {what} failed", "docker {what} 失败"],
  ["docker not found or not runnable ({program}); set \"docker\" in server.json", "未找到 docker 或无法运行（{program}）；请在 server.json 中设置 \"docker\""],
  ["waydroid not found or not runnable ({program})", "未找到 waydroid 或无法运行（{program}）"],
  ["cannot write {file}: {why}", "无法写入 {file}: {why}"],
  ["cannot run {program}: {why}", "无法运行 {program}: {why}"],
  ["the emulator's program is not set", "没有设置模拟器路径"],
  ["waydroid: {rest:line}", "Waydroid: {rest}"],
  ["running and booted", "正在运行"],
  ["running and booted ({address})", "正在运行（{address}）"],
  ["not answering; starting {program}", "没有响应，正在尝试启动模拟器: {program}"],
  ["not running; starting it", "没有运行，正在启动"],
  ["waiting for Android to boot (at most {n} s)", "等待 Android 启动（最多 {n} 秒）"],
  ["Android did not finish booting within {n} s", "Android 在 {n} 秒内没有启动完成"],
  ["booted; waiting another {n} s", "已启动，再等待 {n} 秒"],
  ["ready", "已就绪"],
  ["ready ({address})", "已就绪（{address}）"],
  ["waiting for the container stop in progress", "等待正在进行的停止完成"],
  ["it was stopped meanwhile; starting it again", "期间被停止，正在重新启动"],
  ["waiting for the Waydroid start or stop in progress", "等待正在进行的 Waydroid 启动或停止"],
  ["its session is being started already ({unit}); waiting for it", "会话正在启动（{unit}），等待其完成"],
  ["no user unit ({why}); starting it as a process of this server, its output in {file}", "无法使用用户服务（{why}），改为由本程序启动，输出在 {file}"],
  ["cannot start {program}: {why}", "未能成功启动 {program}: {why}"],
  ["adb not found; set the connection's adb path", "找不到 ADB，请在连接设置中填写 ADB 路径"],
  ["the device address {address} may hold only letters, digits and . _ - : [ ] %", "设备地址 {address} 只能包含字母、数字和 . _ - : [ ] %"],
  ["no container is chosen", "没有选择容器"],
  ["{device:line}: left on, a timer's run is waiting", "{device}: 有定时任务在等待，保持运行"],
  ["left on, a timer's run is waiting", "有定时任务在等待，保持运行"],
  ["stopping it now ({why})", "正在关闭（{why}）"],
  ["stop skipped, a run has started", "已有新的任务开始，不再关闭"],
  ["stop failed: {why:line}", "关闭失败: {why}"],
  ["stopped (adb disconnect, docker stop)", "已停止"],
  ["stopped ({command})", "已关闭（{command}）"],
  ["its window was asked to close (process {pid})", "已关闭其窗口（进程 {pid}）"],
  ["the process listening on port {port} ({pid}) was ended", "已结束监听端口 {port} 的进程（{pid}）"],
  ["the emulator could not be stopped: {why:line}", "模拟器关闭失败: {why}"],
  ["{name} could not be stopped: {why:line}", "{name} 关闭失败: {why}"],
  ["no console, window or process on port {port} found", "找不到它的控制台、窗口或端口 {port} 上的进程"],
  ["no window or process on port {port} found", "找不到它的窗口或端口 {port} 上的进程"],
  ["{address} is not an address of this machine", "{address} 不是本机的地址"],
  ["the emulator's address is now {address}", "模拟器现在的地址是 {address}"],
  ["instance {n} of MuMu is not running, and another one has its address now", "MuMu 的 {n} 号模拟器没有运行，它的地址现在属于另一个模拟器"],
  ["运行前启动容器 is off, so a run does not start it again; start it by hand or switch that on under Settings → Container", "｢运行前启动容器｣ 没有勾选，下次运行不会自动启动它；请手动启动，或在 ｢设置 - 容器｣ 中勾选"],
  ["the container setting was changed; now {what}", "容器设置已更改"],

  // Timers.
  ["timers switched on", "定时已启用"],
  ["timers switched off: timed runs do not start; starting by hand works as before", "定时已停用：定时任务不会开始，手动运行不受影响"],
  ["timer {at}: {rest:line}", "定时 {at}: {rest}"],
  ["starts in {n} min", "{n} 分钟后开始"],
  ["dropped, timers are switched off", "已取消，定时已停用"],
  ["skipped, timers are switched off", "已跳过，定时已停用"],
  ["skipped, a run is active", "已跳过，有任务正在运行"],
  ["stopping the current run to start the task queue", "正在停止当前任务，以开始运行任务列表"],
  ["the update has ended; {rest:line}", "更新已结束，{rest}"],
  ["starting the task queue", "开始运行任务列表"],
  ["closing the game, then starting the task queue", "关闭游戏，然后开始运行任务列表"],
  ["{what:line}; the task queue starts when it ends (waiting at most {n} min)", "{what}，结束后开始运行任务列表（最多等待 {n} 分钟）"],
  ["an update is running", "正在更新"],
  ["the MaaCore installation is being updated", "MaaCore 正在更新"],
  ["dropped, the update is still running after {n} min", "已取消，{n} 分钟后更新仍未结束"],
  ["no enabled task is scheduled for {day} (game day {date}); nothing was started", "{day}（游戏日 {date}）没有安排任务，没有开始"],

  // Updates, as far as they show beside a run.
  ["update (core)", "更新 MaaCore"],
  ["update (hot-update)", "更新资源"],
  ["update (all)", "全部更新"],
  ["update (core-vanilla)", "更新 MaaCore（MAA 原版）"],
  ["MaaCore {version} is the newest", "MaaCore {version} 已是最新"],
  ["MAA's stable release is {stable}; this MaaCPFS is made for {version} and looks for that one", "MAA 稳定版为 {stable}；本版 MaaCPFS 基于 {version} 制作，查找的是 {version}"],
  ["MaaCore {version} is out, but MaaCPFS's patch is not ready for it; {current} stays in use", "MaaCore {version} 已发布，但 MaaCPFS 的补丁尚未适配，继续使用 {current}"],
  ["MaaCore {version} is installed as MAA publishes it: 库存合成 and the crafting of 牛杂 are not available until MaaCPFS's patch is ready for it", "MaaCore {version} 已安装（MAA 原版）: 补丁适配之前，库存合成和牛杂中的合成不可用"],
  ["MaaCore {version} is installed", "MaaCore {version} 已安装"],
  ["MaaCPFS's library {version} is in place (SHA-256 checked)", "MaaCPFS 的补丁库 {version} 已安装（SHA-256 已核对）"],
  ["whether there is a newer patch could not be checked: {why}", "无法检查是否有新的补丁: {why}"],
  ["the newer patch could not be installed; {current} stays in use: {why}", "新的补丁未能安装，继续使用 {current}: {why}"],
  ["the patched MaaCore of this version is missing; 库存合成 and the crafting of 牛杂 are not available", "当前是 MAA 原版 MaaCore，没有 MaaCPFS 的补丁: 库存合成和牛杂中的合成不可用；补丁适配后会自动安装"],
  ["MaaCore is not installed; runs cannot start until an update installs it", "MaaCore 尚未安装，更新后才能开始任务"],
  ["MaaCore {version} is older than the one this MaaCPFS is made for ({base}); what is new with that one does not work until MaaCore is updated", "已安装的 MaaCore {version} 早于本版 MaaCPFS 所基于的 {base}；更新 MaaCore 之前，新功能无法使用"],
  ["{what:line}: done", "{what}: 完成"],
  ["update stopped; what was not finished is left as it was", "更新已停止，未完成的部分保持原样"],
  ["update failed: {why:line}", "更新失败: {why}"],
  ["the updater ended abnormally", "更新程序异常结束"],
  ["stopping the update", "正在停止更新"],

  // 库存合成 and the crafting (core-patch/), each line with one of these beginnings.
  ["stock crafting: {rest:line}", "库存合成: {rest}"],
  ["synthesis count: {rest:line}", "合成数量: {rest}"],
  // The look before a task, which says something only when it closed a popup.
  ["before the task: {rest:line}", "任务开始前: {rest}"],
  ["closed a popup that was left open", "关闭了一个没有关掉的弹窗"],
  ["closed {n} popups that were left open", "关闭了 {n} 个没有关掉的弹窗"],
  ["MaaCore refused MaaCPFS's tasks (see its log); nothing is crafted", "MaaCore 不接受 MaaCPFS 的任务（见 MaaCore 的日志），没有合成"],
  // 紫票商店 (core-patch/files/Shop.cpp): the purchases in 情报凭证区.
  ["certificate shop: {rest:line}", "紫票商店: {rest}"],
  ["MaaCore refused MaaCPFS's tasks (see its log); nothing is bought", "MaaCore 不接受 MaaCPFS 的任务（见 MaaCore 的日志），没有购买"],
  ["情报凭证区 of 凭证交易所 could not be opened; nothing is bought", "无法进入凭证交易所的情报凭证区，没有购买"],
  ["{n} certificates", "情报凭证: {n}"],
  ["bought {item} ×{n}", "已购买 {item} ×{n}"],
  ["bought {item}", "已购买 {item}"],
  ["the stock of {item} could not be read; it is left alone", "无法识别 {item} 的剩余数量，已跳过"],
  ["ended early: the page of the shop could not be read", "提前结束: 无法识别商店页面"],
  ["ended early: {n} purchases are the most of a run", "提前结束: 一次运行最多购买 {n} 次"],
  ["ended early: the purchase window of {item} did not open", "提前结束: {item} 的购买窗口没有打开"],
  ["ended early: after 购买物品 for {item} no 获得物资 showed; look at the shop", "提前结束: 点击 {item} 的「购买物品」后没有出现「获得物资」，请查看商店"],
  ["left in the shop as set: {items}", "按黑名单没有购买: {items}"],
  ["not enough certificates for {item}; the purchases end here", "情报凭证不足，无法购买 {item}，购买到此结束"],
  ["cancelled; purchases made: {n}", "已取消，已购买 {n} 种"],
  ["nothing to buy; certificates left: {n}", "没有可购买的商品，剩余情报凭证 {n}"],
  ["nothing to buy", "没有可购买的商品"],
  ["finished: {n} purchases for {spent} certificates, {left} left", "购买完成: 共 {n} 种，花费情报凭证 {spent}，剩余 {left}"],
  ["finished: purchases made: {n}", "购买完成: 共 {n} 种"],
  ["scanning the depot", "正在识别仓库"],
  ["the depot's page did not show; trying again", "没有进入仓库页面，重试"],
  ["the depot's page did not show in {n} tries", "{n} 次尝试后仍未进入仓库页面"],
  ["the depot scan read nothing; back to the main screen and once more", "仓库识别没有识别到物品，返回主界面后再识别一次"],
  ["the depot scan did not complete; nothing is crafted", "仓库识别未完成，没有合成"],
  ["all {n} other items are at or above their target", "其余 {n} 种材料均已达到目标"],
  ["all {n} items are at or above their target", "全部 {n} 种材料均已达到目标"],
  ["{item} is in the depot, but its number could not be read; it is skipped", "{item}: 仓库中有该材料，但无法识别数量，已跳过"],
  ["{n} of {total} other items below their target: {items}", "其余 {total} 种材料中有 {n} 种未达到目标: {items}"],
  ["{n} of {total} items below their target: {items}", "{total} 种材料中有 {n} 种未达到目标: {items}"],
  ["{n} of {total} items below their target reached it", "{total} 种未达到目标的材料中，已达到 {n} 种"],
  ["nothing to craft: {rest:line}", "无需合成: {rest}"],
  ["nothing to craft in the workshop: {rest:line}", "加工站无需合成: {rest}"],
  ["crafting {n} of the opened material, in batches read back from the page", "开始合成当前材料，共 {n} 个"],
  ["done: crafted {n}", "材料合成完成: {n}"],
  ["done: {rest:line}", "材料合成完成: {rest}"],
  ["stopped: {rest:line}; {why:line}", "材料合成停止: {rest}；{why}"],
  ["cancelled after {n}", "已取消，已合成 {n}"],
  ["crafted {n} [{item}] ({done}/{target})", "已合成 {n} 个 [{item}]（{done}/{target}）"],
  ["crafted {n} [{item}] of the {position:position} ingredient (depth {depth})", "已合成 {n} 个 [{item}]，用作{position}的下级材料"],
  ["crafted {n} [{item}] ingredient (depth {depth})", "已合成 {n} 个下级材料 [{item}]"],
  ["crafted {n} [{item}] ingredients (depth {depth})", "已合成 {n} 个下级材料 [{item}]"],
  ["crafted {n} [{item}], which the plan does not list; its stock is not followed", "已合成 {n} 个 [{item}]，但它不在计划中，不计入库存"],
  ["cancelled: {rest:line}", "已取消: {rest}"],
  ["stopped after {n}: {why:line}", "材料合成停止，已合成 {n}: {why}"],
  ["{item}: reached {target} (crafted {n})", "{item}: 已达到 {target}（合成 {n} 个）"],
  ["{item}: {have} of {target}, crafting {n}", "{item}: 现有 {have} / {target}，需要合成 {n} 个"],
  ["{item}: crafted {n} of {need}; {why:line}", "{item}: 已合成 {n} / {need}；{why}"],
  ["{why:line}; on to the next item", "{why}，继续下一种"],
  ["{why:line}; the other 精英材料 items are not tried", "{why}，其余精英材料本次不再尝试"],
  ["{why:line}; the other 技巧概要 items are not tried", "{why}，其余技巧概要本次不再尝试"],
  ["the stationed operator gives no byproduct bonus for [{item}]; another one is chosen", "进驻干员对 [{item}] 没有副产品加成，更换干员"],
  ["{why:line}; the next item starts from the base", "{why}，下一种从基建重新开始"],
  ["{item}: {why:line}; nothing crafted, the next item starts from the base", "{item}: {why}，没有合成，下一种从基建重新开始"],
  ["{item}: cancelled after {n} of {need}", "{item}: 已取消，已合成 {n} / {need}"],
  ["the workshop page was not recognised", "页面识别或操作失败"],
  ["no workshop operator with full morale is left", "没有可用的满心情加工站干员"],
  ["no workshop operator with a byproduct bonus for it has full morale", "没有对它有副产品加成的满心情加工站干员"],
  ["no workshop operator with full morale is left ({detail})", "没有可用的满心情加工站干员"],
  ["insufficient ingredients or a processing limit (recipe depth or a recipe cycle)", "原料不足或已达到处理上限"],
  ["unsupported (material or page not recognised)", "无法识别当前材料或配方数据"],
  ["an ingredient is short and the game does not offer to craft it", "下级材料不足且无法合成"],
  ["an ingredient stayed short", "下级材料仍然不足"],
  ["an ingredient has run out and cannot be crafted", "下级材料已用完且无法合成"],
  ["could not return to the parent recipe", "无法返回上级配方"],
  ["the number on the page could not be read", "无法识别页面上的数量"],
  ["refused a step that would craft more than asked", "已拒绝会超出目标数量的操作"],
  ["operation limit ({n} steps without finishing a unit of the opened material)", "已达到操作次数上限（{n} 步内没有完成一个当前材料）"],
  ["refused to press 加工 at depth {depth}: more than {n} in all", "已拒绝点击「加工」: 总数会超过 {n} 个"],
  ["the opened recipe is {item}, not the planned {other}; nothing is crafted here", "打开的配方是 {item}，不是计划中的 {other}，没有合成"],
  ["the page's numbers could not be read {n} times; one unit per press of 加工 from now on", "已有 {n} 次无法识别页面上的数量，之后每次只加工 1 个"],
  ["the number on the page did not read back as expected; back to one unit (depth {depth})", "页面上的数量与预期不符，改为加工 1 个"],
  ["depth 0 (the opened material): {why:line}", "当前材料: {why}"],
  ["depth {n} ({what}): {why:line}", "第 {n} 层下级材料: {why}"],
  ["the {position:position} ingredient is short and the game offers 去查看 (View) for it, not 可加工 (Craftable); stopped without crafting more at this depth", "{position}的材料不足，游戏显示的是「去查看」而不是「可加工」，不再合成"],
  ["加工份数 reads 0, so an ingredient has run out and the game offers nothing for it; stopped without crafting more at this depth", "加工份数为 0：有下级材料已用完，游戏没有给出合成入口，不再合成"],
  ["the {position:position} ingredient is still short after {n} batches of it were crafted for one unit of its parent", "{position}的材料合成了 {n} 次后仍然不足"],
  ["could not return to the parent recipe (no return arrow found) after crafting the {position:position} ingredient", "合成{position}的材料后无法返回上级配方（没有找到返回箭头）"],
  ["the workshop operator slot was empty right before 加工; nothing is crafted without an operator", "加工前发现没有进驻干员，没有合成"],
  ["after + the number on the page could not be read back, nor confirmed back at one unit; nothing more is crafted", "增加数量后无法识别页面上的数量，也无法确认已改回 1 个，不再合成"],
  ["超负荷加工 still showed with one unit selected right before 加工; nothing is crafted overloaded", "只加工 1 个时仍显示「超负荷加工」，没有合成"],
  ["cancelled", "已取消"],
  ["an unknown result", "未知错误"],
  ["the workshop's recipe page was not reached", "没有进入加工站的配方页面"],
  ["not found in the workshop's list", "加工站列表中找不到"],
  ["not an item of the workshop's list", "不是加工站可以合成的材料"],
  ["its name is not known", "没有该材料的名称"],
  ["its recipe page did not open", "配方页面没有打开"],
  ["the opened recipe was not recognised", "无法识别打开的配方"],
  ["the opened recipe was recognised as {item}", "打开的配方被识别为 {item}"],
  ["the operator slot was not empty after {n} tries of 清空", "点击 {n} 次「清空」后仍有干员进驻"],
  ["could not make sure that no operator is left in the workshop ({why:line}); one left there is not sent to a dormitory by the base shift", "无法确认加工站中没有干员（{why}）；留在加工站的干员在换班时不会进驻宿舍"],
  ["the operator was taken out of the workshop, so the next base shift can send them to a dormitory", "已将干员移出加工站，下次换班时可进驻宿舍"],
  ["dual chips: nothing to make", "双芯片: 无需制造"],
  ["dual chips: the production page of a factory was not reached; nothing was made", "双芯片: 没有进入制造站的生产页面，没有制造"],
  ["dual chips: the factory's product was not recognised, so it could not be set back; nothing was changed", "双芯片: 无法识别制造站原来的产物，之后无法改回，因此没有改动"],
  ["dual chips: {n} made in {done} of {total} classes; {line:line}", "双芯片: 共制造 {n} 个（{done} / {total} 种）；{line}"],
  ["{line:line}; the factory's pages were lost on the way", "{line}；中途无法识别制造站的页面"],
  ["the line made chips before and is left on dual chips, as MaaCore does", "该产线原本就在生产芯片，保持为双芯片"],
  ["the line makes its product again", "产线已改回原来的产物"],
  ["the line was not changed", "产线没有改动"],
  ["the factory line could not be set back to {product:product}, which it made before; it has to be set back by hand", "无法将产线改回原来的 {product}，需要手动改回"],
  ["{item}: {have} of {target}; not made: {why:line}", "{item}: 现有 {have} / {target}，没有制造: {why}"],
  ["{item}: {have} of {target}, making {n} ({why:line})", "{item}: 现有 {have} / {target}，制造 {n} 个（{why}）"],
  ["{item}: {have} of {target}, making {n}", "{item}: 现有 {have} / {target}，制造 {n} 个"],
  ["crafted {n} [{item}] in the factory, from {a} [{x}] and {b} [{y}]", "已在制造站制造 {n} 个 [{item}]，消耗 {a} 个 [{x}] 和 {b} 个 [{y}]"],
  ["stopped while a factory line was changed to dual chips; it made {product} before and has to be set back by hand", "停止时制造站的产线正在制造双芯片；它原本生产 {product}，需要手动改回"],
  ["the workshop's pages were not recognised twice in a row", "连续两次无法识别加工站页面"],
  ["the number of {item} in the depot could not be read", "无法识别仓库中 {item} 的数量"],
  ["fewer than {n} {item} ({have})", "{item} 不足 {n} 个（现有 {have}）"],
  ["{have} {item} are enough for {n}", "{have} 个 {item} 只够制造 {n} 个"],
  ["no {item} left for it", "没有剩余的 {item}"],
  ["{have} {item} left for it", "只剩 {have} 个 {item}"],
  ["at most {n} a class and run (the factory's places)", "每种每次最多制造 {n} 个（制造站的容量）"],
  ["{item}: the factory's chip list did not open; no dual chip is made", "{item}: 制造站的芯片列表没有打开，没有制造"],
  ["{item}: not found in the factory's chip list; skipped", "{item}: 制造站的芯片列表中找不到，已跳过"],
  ["{item}: the game did not take it (an ingredient is short); skipped", "{item}: 材料不足，已跳过"],
  ["{item}: the number chosen was read as {n}, not {want}; cancelled, skipped", "{item}: 选择的数量识别为 {n}，应为 {want}，已取消并跳过"],
  ["{item}: the number chosen could not be read; cancelled, skipped", "{item}: 无法识别选择的数量，已取消并跳过"],
  ["{item}: the change was not taken; cancelled, skipped", "{item}: 产物没有更改成功，已取消并跳过"],
  ["{item}: the page does not show a chip product after the change; not counted", "{item}: 更改后页面没有显示芯片产物，不计入"],

  // The summary at the end.
  ["Summary", "运行小结"],
  ["Summary:", "小结:"],
  ["[{title:task}] {from} - {to} ({time:span}) {reason:reason}", "[{title}] {from} - {to} (用时 {time}) {reason}"],
  ["[{title:task}] {from} - {reason:reason}", "[{title}] {from} - {reason}"],
  ["[{title:task}] {reason:reason}", "[{title}] {reason}"],
  ["total drops: {items}", "掉落统计: {items}"],
  ["Detected tags:", "公招识别结果:"],
  ["{line:line}, Refreshed", "{line}，已刷新"],
  ["{line:line}, Recruited", "{line}，已招募"],
  ["Recruited {n} times", "招募 {n} 次"],
  ["Refreshed {n} times", "刷新 {n} 次"],
  ["Explorations:", "探索:"],
  ["Total invest {n} originium ingotes", "共投资 {n} 源石锭"],
  ["Total gained {n} exp", "共获得 {n} 经验"],
  ["Cleared {n}/{total} in {runs} runs", "共 {runs} 局，已通关 {n}/{total}"],
  ["{index}. {name}: {n} cleared, {m} failed", "{index}. {name}: 通关 {n}，失败 {m}"],
];

type Rule = {test: RegExp; places: [string, string][]; zh: string};
const starts = new Map<string, Rule[]>();
const anywhere: Rule[] = [];
// Split off first: the reason before it may be anybody's text, which a rule's last place would take together with this.
const NOT_STARTED = "; MaaCore was not started";
const first: Rule[] = [];

const quote = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
for (const [line, zh] of RULES) {
  const places: [string, string][] = [];
  const pattern = line.split(/(\{\w+(?::\w+)?\})/).map((part) => {
    const place = part.match(/^\{(\w+)(?::(\w+))?\}$/);
    if (!place) return quote(part);
    places.push([place[1], place[2] || "text"]);
    return "(.+?)";
  });
  const rule = {test: new RegExp(`^${pattern.join("")}$`), places, zh};
  // By their first four characters, so that a line is tried against few of them.
  const head = line.slice(0, 4);
  if (line.endsWith(NOT_STARTED)) first.push(rule);
  else if (head.length === 4 && !head.includes("{")) starts.set(head, [...(starts.get(head) || []), rule]);
  else anywhere.push(rule);
}

const from = (names: Record<string, string>, key: string) => names[key] ?? key;
const span = (text: string) => text.replace(/(\d+)h/, "$1 小时").replace(/(\d+)m\b/, "$1 分").replace(/(\d+)s\b/, "$1 秒");

// `task`: the name of a task type in the page's language, else null.
export type TaskName = (type: string) => string | null;

function place(kind: string, text: string, task: TaskName): string {
  switch (kind) {
    case "line": return chinese(text, task);
    case "task": return task(text) ?? text;
    case "tasks": return text.split(", ").map((one) => task(one) ?? one).join(", ");
    case "facility": return from(FACILITIES, text);
    case "product": return from(PRODUCTS, text);
    case "position": return from(POSITIONS, text);
    case "room": return /^\d+$/.test(text) ? String(Number(text) + 1).padStart(2, "0") : text;
    case "span": return span(text);
    case "reason": return from(REASONS, text);
    case "outcome": return from(OUTCOMES, text);
    case "none": return text === "none" ? "无" : text;
    default: return from(DAYS, text);
  }
}

// The lines of the summary whose parts may be missing: a battle's, a base room's, an exploration's.
function parts(text: string): string | null {
  const fight = text.match(/^Fight (.+?)(?: (\d+) times)?(?:, used (\d+) medicine)?(?: \((\d+) expiring\))?(?:, used (\d+) stone)?(, drops:)?$/);
  if (fight && /^Fight \S+( \d+ times|, )/.test(text)) {
    const [, stage, times, medicine, expiring, stone, drops] = fight;
    return [`${stage}${times ? ` ${times} 次` : ""}`, medicine && `药: ${medicine}${expiring ? `,${expiring}(临期)` : ""}`, stone && `石: ${stone}`, drops && "掉落统计:"].filter(Boolean).join("，");
  }
  const room = text.match(/^([A-Z][a-z]+)(?:\((.+?)\))? with operators: (.*)$/);
  if (room && room[1] in FACILITIES) return `${from(FACILITIES, room[1])}${room[2] ? `（${from(PRODUCTS, room[2])}）` : ""} 干员: ${room[3].replace(/^unknown\b/, "未知")}`;
  const run = text.match(/^(\d+)\. (Passed|Failed|Abandoned|Unknown)(?:, invest (\d+) originium ingotes)?(?:, gained (\d+) exp)?;$/);
  if (run) return [`${run[1]}. ${from(REASONS, run[2])}`, run[3] && `投资 ${run[3]} 源石锭`, run[4] && `获得 ${run[4]} 经验`].filter(Boolean).join("，");
  if (/^(Passed|Failed|Abandoned|Unknown) \d+(, (Passed|Failed|Abandoned|Unknown) \d+)*$/.test(text)) return text.replace(/[A-Z][a-z]+/g, (state) => from(REASONS, state));
  return null;
}

const known = new Map<string, string>();

export function chinese(text: string, task: TaskName): string {
  const before = known.get(text);
  if (before !== undefined) return before;
  let found = parts(text);
  if (found === null) {
    for (const rule of [...(text.endsWith(NOT_STARTED) ? first : []), ...(starts.get(text.slice(0, 4)) || []), ...anywhere]) {
      const match = text.match(rule.test);
      if (!match) continue;
      const values = new Map(rule.places.map(([name, kind], index) => [name, place(kind, match[index + 1], task)]));
      // A task's line is one only when its first word is a task type: "Mission Error" is somebody else's.
      if (rule.places.some(([, kind], index) => kind === "task" && !rule.zh.startsWith("[") && task(match[index + 1]) === null)) continue;
      found = rule.zh.replace(/\{(\w+)\}/g, (_, name) => values.get(name) ?? "");
      break;
    }
  }
  const result = found ?? text;
  if (known.size > 5000) known.clear();
  known.set(text, result);
  return result;
}
