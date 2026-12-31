//! The log lines of a run, written from MaaCore's callbacks.
//!
//! The wording is that of maa-cli, so a log reads as it did with maa-webui; ported from maa-cli 0.7.8,
//! `crates/maa-cli/src/run/callback/mod.rs` (AGPL-3.0-only, see CREDITS.md). Messages maa-cli shows only with more
//! verbosity (debug, trace) give no line here.
//!
//! One deliberate difference: maa-cli prints every result of 仓库识别 and 干员识别 as indented JSON, the whole operator
//! list again at each partial result, which made maa-webui's log of one day reach a million lines. Here a finished
//! scan gives one line; the data itself arrives as the callback and is kept by the server, not in the log.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    protocol::{Task, msg},
    report::Report,
    summary::{Exploration, Reason, Summary},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

impl Line {
    pub fn info(text: impl Into<String>) -> Self {
        Self { level: Level::Info, text: text.into() }
    }

    pub fn warn(text: impl Into<String>) -> Self {
        Self { level: Level::Warn, text: text.into() }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self { level: Level::Error, text: text.into() }
    }
}

/// Whether an account can own this operator of MaaCore's list. The numbers 504 to 699 are those the game only lends for a
/// time (预备干员, Sharp, 郁金香, ...); MAA's GUI leaves the same ones out, by a list of their ids.
pub fn obtainable(operator: &Value) -> bool {
    let number = operator["id"].as_str().and_then(|id| id.strip_prefix("char_")?.split('_').next()?.parse::<u32>().ok());
    !number.is_some_and(|number| (504..700).contains(&number))
}

/// What a callback leads to.
#[derive(Debug)]
pub enum Outcome {
    Line(Line),
    /// MaaCore sends nothing to the internet itself: it hands over the report of a drop, and the caller sends it.
    Report(Report),
}

/// Follows one run and turns each callback into lines.
#[derive(Default)]
pub struct Reader {
    summary: Summary,
    out: Vec<Outcome>,
}

impl Reader {
    /// A task of the list has got its number.
    pub fn appended(&mut self, task_id: i32, task: &Task) {
        self.summary.insert(task_id, &task.name, &task.kind);
    }

    pub fn message(&mut self, code: i32, details: &Value) -> Vec<Outcome> {
        if let Some(message) = details.as_object() {
            // `None`: a field is missing or of another type, which maa-cli notes only in its debug output.
            let _ = match code {
                msg::INIT_FAILED => {
                    self.error("InitializationError");
                    Some(())
                }
                msg::ALL_TASKS_COMPLETED => {
                    self.info("AllTasksCompleted");
                    Some(())
                }
                msg::CONNECTION_INFO => self.connection(message),
                msg::TASK_CHAIN_START | msg::TASK_CHAIN_COMPLETED | msg::TASK_CHAIN_STOPPED | msg::TASK_CHAIN_ERROR => self.task_chain(code, message),
                msg::SUB_TASK_ERROR => self.sub_task_error(message),
                msg::SUB_TASK_START => self.sub_task_start(message),
                msg::SUB_TASK_EXTRA_INFO => self.extra_info(message),
                msg::REPORT_REQUEST => self.report(message),
                _ => None,
            };
        }
        std::mem::take(&mut self.out)
    }

    /// The summary at the end of a run, a line each.
    pub fn summary(&self) -> Vec<Line> {
        self.summary.to_string().lines().map(Line::info).collect()
    }

    fn info(&mut self, text: impl Into<String>) {
        self.out.push(Outcome::Line(Line::info(text)));
    }

    fn warn(&mut self, text: impl Into<String>) {
        self.out.push(Outcome::Line(Line::warn(text)));
    }

    fn error(&mut self, text: impl Into<String>) {
        self.out.push(Outcome::Line(Line::error(text)));
    }

    /// A finished depot or operator scan, in one line; partial results give none.
    fn scan(&mut self, what: &str, details: &Value) -> Option<()> {
        if !details.get("done")?.as_bool()? {
            return Some(());
        }
        match what {
            "DepotInfo" => {
                let items: Map<String, Value> = serde_json::from_str(details.get("data")?.as_str()?).ok()?;
                self.info(format!("Depot: {} kinds of items recognised", items.len()));
            }
            "OperBoxInfo" => {
                let own = details.get("own_opers")?.as_array()?.len();
                // By name: an operator with a second form has an entry for each.
                let all: HashSet<&str> = details.get("all_opers")?.as_array()?.iter().filter(|operator| obtainable(operator)).filter_map(|operator| operator.get("name")?.as_str()).collect();
                let all = all.len().max(own);
                self.info(format!("OperBox: {own} of {all} operators owned"));
            }
            _ => {}
        }
        Some(())
    }

    fn connection(&mut self, message: &Map<String, Value>) -> Option<()> {
        let details = message.get("details");
        match message.get("what")?.as_str()? {
            "ConnectFailed" => {
                let text = format!("Failed to connect to android device, {}, Please check your connect configuration: {}", message.get("why")?.as_str()?, serde_json::to_string_pretty(details?).unwrap_or_default());
                for line in text.lines() {
                    self.error(line);
                }
            }
            // With the size, which maa-cli leaves out.
            "UnsupportedResolution" => {
                let side = |key: &str| details?.get(key)?.as_i64();
                self.error(side("width").zip(side("height")).map_or_else(|| "UnsupportedResolution".to_owned(), |(width, height)| format!("UnsupportedResolution {width}x{height}")));
            }
            "ResolutionError" => self.error("ResolutionAcquisitionFailure"),
            "Connected" => self.info("Connected"),
            "Disconnect" => self.warn("Disconnected"),
            "Reconnecting" => self.warn(format!("Reconnect {} times", details?.get("times")?.as_i64()?)),
            "Reconnected" => self.info("ReconnectSuccess"),
            "ScreencapFailed" => self.error("ScreencapFailed"),
            "FastestWayToScreencap" => self.info(format!("FastestWayToScreencap {} {}", details?.get("method")?.as_str()?, details?.get("cost")?.as_i64()?)),
            "TouchModeNotAvailable" => self.error("TouchModeNotAvailable"),
            _ => {}
        }
        Some(())
    }

    fn task_chain(&mut self, code: i32, message: &Map<String, Value>) -> Option<()> {
        let chain = message.get("taskchain")?.as_str()?;
        match code {
            msg::TASK_CHAIN_START => {
                self.info(format!("{chain} Start"));
                self.summary.start(message.get("taskid")?.as_i64()? as i32);
            }
            msg::TASK_CHAIN_COMPLETED => {
                self.info(format!("{chain} Completed"));
                self.summary.end(Reason::Completed);
            }
            msg::TASK_CHAIN_STOPPED => {
                self.warn(format!("{chain} Stopped"));
                self.summary.end(Reason::Stopped);
            }
            _ => {
                self.error(format!("{chain} Error"));
                self.summary.end(Reason::Error);
            }
        }
        Some(())
    }

    fn sub_task_error(&mut self, message: &Map<String, Value>) -> Option<()> {
        let why = || message.get("why")?.as_str();
        match message.get("subtask")?.as_str()? {
            "StartGameTask" => self.error("FailedToStartGame"),
            "AutoRecruitTask" => self.error(format!("{} HasReturned", why()?)),
            "RecognizeDrops" => self.error("FailedToRecognizeDrops"),
            "ReportToPenguinStats" => self.error(format!("FailedToReportToPenguinStats, {}", why()?)),
            "CheckStageValid" => self.error("TheEX"),
            // 自动编队 gave up: the groups without an operator. One of a single operator is that operator's name.
            "BattleFormationTask" if why() == Some("OperatorMissing") => {
                let groups = message.get("details")?.get("opers")?.as_object()?;
                let named = |(group, opers): (&String, &Value)| {
                    let names: Vec<&str> = opers.as_array().into_iter().flatten().filter_map(|oper| oper.get("name")?.as_str()).collect();
                    if names.len() > 1 { format!("{group} ({})", names.join(" / ")) } else { group.clone() }
                };
                self.error(format!("MissingOperators {}", or_none(groups.iter().map(named).collect())));
            }
            _ => {}
        }
        Some(())
    }

    fn sub_task_start(&mut self, message: &Map<String, Value>) -> Option<()> {
        if message.get("subtask")?.as_str()? != "ProcessTask" {
            return Some(());
        }
        let details = message.get("details")?.as_object()?;
        let times = || details.get("exec_times")?.as_i64();
        match details.get("task")?.as_str()? {
            "StartButton2" | "AnnihilationConfirm" => {
                // maa-cli names the sanity only inside a Fight task that has told its series.
                let started = self.summary.fight().and_then(|fight| fight.series().inspect(|_| fight.start()));
                match started {
                    Some((series, sanity)) => self.info(format!("Mission started ({series} times, use {sanity} sanity)")),
                    None => self.info("Mission started"),
                }
            }
            "StoneConfirm" => {
                let times = times()?;
                if let Some(fight) = self.summary.fight() {
                    fight.stone = times;
                }
                self.info(format!("Use {times} stones"));
            }
            "AbandonAction" => self.warn("PRTS error"),
            "RecruitRefreshConfirm" => {
                if let Some(recruit) = self.summary.recruit() {
                    recruit.refresh();
                }
                self.info("Refresh Tags");
            }
            "RecruitConfirm" => {
                if let Some(recruit) = self.summary.recruit() {
                    recruit.confirm();
                }
                self.info("Recruit");
            }
            "InfrastDormDoubleConfirmButton" => self.warn("InfrastDormDoubleConfirmed"),
            "StartExplore" => {
                let times = times()?;
                if let Some(roguelike) = self.summary.roguelike() {
                    roguelike.start();
                }
                self.info(format!("Start exploration {times} times"));
            }
            "ExitThenAbandon" => {
                self.exploration(Exploration::Abandoned);
                self.info("Exploration Abandoned");
            }
            "ExitThenConfirm" => self.info("ExplorationConfirmed"),
            "MissionCompletedFlag" => self.info("MissionCompleted"),
            "MissionFailedFlag" => {
                // A failed battle is not always the end of an exploration; a later message sets the state again.
                if message.get("taskchain")?.as_str()? == "Roguelike" {
                    self.exploration(Exploration::Failed);
                }
                self.info("MissionFailed");
            }
            "StageTraderEnter" => self.info("StageTraderEnter"),
            "StageSafeHouseEnter" => self.info("StageSafeHouseEnter"),
            "StageCombatOpsEnter" | "StageCombatDpsEnter" => self.info("StageCombatOpsEnter"),
            "StageEmergencyOps" | "StageEmergencyDps" => self.info("EmergencyOpsEnter"),
            "StageDreadfulFoe" | "StageDreadfulFoe-5Enter" => self.info("DreadfulFoe"),
            "StageTraderInvestSystemFull" => self.warn("TraderInvestSystemFull"),
            "GamePass" => self.info("RoguelikeGamePass"),
            "OfflineConfirm" => self.warn("GameOffline"),
            "BattleStartAll" => self.info("MissionStart"),
            "StageTraderSpecialShoppingAfterRefresh" => self.info("RoguelikeSpecialItemBought"),
            _ => {}
        }
        Some(())
    }

    fn exploration(&mut self, state: Exploration) {
        if let Some(roguelike) = self.summary.roguelike() {
            roguelike.set_state(state);
        }
    }

    fn extra_info(&mut self, message: &Map<String, Value>) -> Option<()> {
        let what = message.get("what")?.as_str()?;
        let details = message.get("details")?;
        if let "DepotInfo" | "OperBoxInfo" = what {
            return self.scan(what, details);
        }
        let number = |key: &str| details.get(key)?.as_i64();
        let word = |key: &str| details.get(key)?.as_str();
        match what {
            // Our crafting code in the patched MaaCore (core-patch/): a line with its level, as maa-webui's hook wrote it.
            "MaaCPFSLine" => {
                let text = word("text")?.to_owned();
                match word("level")? {
                    "ERROR" => self.error(text),
                    "WARN" => self.warn(text),
                    _ => self.info(text),
                }
            }
            // 卫戍协议: maa-cli has no lines for it; the wording is that of MAA's own GUI.
            "StrongholdStrategy" => {
                self.info(format!("Strategy {}: passed {}/{}", word("name")?, number("passed")?, number("target")?));
            }
            "StrongholdSettlement" => {
                let cleared = details.get("cleared")?.as_bool()?;
                let progress = (number("progress")?, number("total")?, number("attempted").unwrap_or(0));
                let text = format!("{}, cleared {}/{}", if cleared { "Run cleared" } else { "Run failed" }, progress.0, progress.1);
                if cleared {
                    self.info(text)
                } else {
                    self.warn(text)
                }
                if let Some(stronghold) = self.summary.stronghold() {
                    stronghold.settle(word("strategy").unwrap_or_default(), cleared, progress);
                }
            }
            "StrongholdStrategiesCompleted" => {
                let target = number("target")?;
                self.info(format!("Every strategy has been passed {target} times"));
                if let Some(stronghold) = self.summary.stronghold() {
                    stronghold.complete(target);
                }
            }
            // 干员培养, no lines in maa-cli either: one per goal as in MAA's own GUI, with MaaCore's reason beside it.
            "OperProgressDetail" => {
                let (name, result) = (word("name")?, word("result")?);
                let why = word("result_detail").filter(|why| *why != "Completed").map(|why| format!(" ({why})")).unwrap_or_default();
                let mastery = details.get("skill_mastery").and_then(Value::as_array).into_iter().flatten().enumerate();
                let goals = [number("elite").map(|elite| format!(", Elite {elite}")), number("skill_level").map(|level| format!(", skill level {level}"))].into_iter().flatten();
                let goals: String = goals.chain(mastery.filter_map(|(skill, level)| level.as_i64().filter(|level| *level > 0).map(|level| format!(", skill {} mastery {level}", skill + 1)))).collect();
                let text = format!("Operator progression: {name}: {result}{why}{goals}");
                if result == "Success" { self.info(text) } else { self.warn(text) }
            }
            "OperProgressSummary" => {
                let (success, failed, skipped) = (number("success")?, number("failed")?, number("skipped")?);
                let text = format!("Operator progression finished: {success} completed, {failed} failed, {skipped} skipped");
                if failed > 0 { self.warn(text) } else { self.info(text) }
            }
            "FightTimes" => {
                let series = (number("series")?, number("sanity_cost")?);
                if let Some(fight) = self.summary.fight() {
                    fight.set_series(series);
                }
            }
            "StageDrops" => {
                let mut drops = std::collections::BTreeMap::new();
                for drop in details.get("drops")?.as_array()? {
                    drops.insert(drop.get("itemName")?.as_str()?.to_owned(), drop.get("quantity")?.as_i64()?);
                }
                let items: Vec<String> = drops.iter().map(|(item, count)| format!("{item} × {count}")).collect();
                self.info(format!("Drops: {}", or_none(items)));
                if let Some(fight) = self.summary.fight() {
                    fight.drops.push(drops);
                }
                let stage = details.get("stage")?.get("stageCode")?.as_str()?;
                if let Some(fight) = self.summary.fight() {
                    fight.stage.get_or_insert_with(|| stage.to_owned());
                }
            }
            "SanityBeforeStage" => self.info(format!("Current sanity: {}/{}", number("current_sanity")?, number("max_sanity")?)),
            "UseMedicine" => {
                let (count, expiring) = (number("count")?, details.get("is_expiring")?.as_bool()?);
                if let Some(fight) = self.summary.fight() {
                    fight.use_medicine(count, expiring);
                }
                self.info(if expiring { format!("Use {count} expiring medicine") } else { format!("Use {count} medicine") });
            }
            "EnterFacility" => self.info(format!("EnterFacility {} #{}", word("facility")?, number("index")?)),
            "ProductIncorrect" => self.warn("ProductIncorrect"),
            "ProductUnknown" => self.error("ProductUnknown"),
            "ProductChanged" => self.info("ProductChanged"),
            "NotEnoughStaff" => self.error("NotEnoughStaff"),
            "ProductOfFacility" => {
                let (facility, index, product) = (word("facility")?, number("index")?, word("product")?);
                if let Some(infrast) = self.summary.infrast() {
                    infrast.set_product(facility, index, product);
                }
                self.info(format!("ProductOfFacility: {product}"));
            }
            "CustomInfrastRoomOperators" => {
                let (facility, index, names, candidates) = (word("facility")?, number("index")?, texts(details.get("names")?)?, texts(details.get("candidates")?)?);
                if let Some(infrast) = self.summary.infrast() {
                    infrast.set_operators(facility, index, names.clone(), candidates);
                }
                self.info(format!("CustomInfrastRoomOperators: {}", or_none(names)));
            }
            "RecruitSpecialTag" | "RecruitRobotTag" => self.info(format!("RecruitingTips: {}", word("tag")?)),
            "RecruitResult" => {
                let (level, tags) = (details.get("level")?.as_u64()? as usize, texts(details.get("tags")?)?);
                if let Some(recruit) = self.summary.recruit() {
                    recruit.push(level, tags.clone());
                }
                self.info(format!("RecruitResult: {} {}", "★".repeat(level), or_none(tags)));
            }
            "RecruitTagsSelected" => self.info(format!("RecruitTagsSelected: {}", or_none(texts(details.get("tags")?)?))),
            "RecruitTagsRefreshed" => self.info(format!("RecruitTagsRefreshed: {} times", number("count")?)),
            "StageInfo" => self.info(format!("StartCombat {}", word("name")?)),
            "StageInfoError" => self.error("StageInfoError"),
            "RoguelikeInvestment" => {
                let (count, total, deposit) = (number("count")?, number("total")?, number("deposit")?);
                if let Some(roguelike) = self.summary.roguelike() {
                    roguelike.invest(count);
                }
                self.info(format!("Deposit {count} / {total} / {deposit} originium ingots"));
            }
            "RoguelikeSettlement" => {
                let exp = number("exp")?;
                if let Some(roguelike) = self.summary.roguelike() {
                    roguelike.set_exp(exp);
                }
                self.info(format!("Gain {exp} exp during this exploration"));
            }
            "BattleFormation" => self.info(format!("BattleFormation {}", or_none(texts(details.get("formation")?)?))),
            "BattleFormationSelected" => self.info(format!("BattleFormationSelected {}", word("selected")?)),
            // An operator the 作业 asks more of than the card shows. With 忽略干员属性要求 MaaCore takes them all the same,
            // but for the 精英 stage; the reader does not know the box, so this is a warning either way.
            "BattleFormationOperUnavailable" => match word("requirement_type")? {
                "elite" => self.warn(format!("OperUnavailable {}: Elite", word("oper_name")?)),
                "level" => self.warn(format!("OperUnavailable {}: Level", word("oper_name")?)),
                "skill_level" => self.warn(format!("OperUnavailable {}: SkillLevel", word("oper_name")?)),
                "module" => self.warn(format!("OperUnavailable {}: Module", word("oper_name")?)),
                _ => {}
            },
            "CopilotAction" => self.info(format!("CurrentSteps {} {}", word("action")?, word("target")?)),
            "SSSStage" => self.info(format!("CurrentStage {}", word("stage")?)),
            "SSSSettlement" => self.info(format!("SSSSettlement {}", word("why")?)),
            "SSSGamePass" => self.info("SSSGamePass"),
            "UnsupportedLevel" => self.error("UnsupportedLevel"),
            _ => {}
        }
        Some(())
    }

    fn report(&mut self, message: &Map<String, Value>) -> Option<()> {
        let word = |key: &str| Some(message.get(key)?.as_str()?.to_owned());
        let headers = message.get("headers")?.as_object()?.iter().filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect();
        let report = Report { subtask: word("subtask")?, url: word("url")?, body: word("body")?, headers };
        self.info(format!("{}: {}", report.subtask, report.url));
        self.out.push(Outcome::Report(report));
        Some(())
    }
}

fn texts(value: &Value) -> Option<Vec<String>> {
    Some(value.as_array()?.iter().filter_map(|text| Some(text.as_str()?.to_owned())).collect())
}

fn or_none(items: Vec<String>) -> String {
    if items.is_empty() { "none".to_owned() } else { items.join(", ") }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(reader: &mut Reader, code: i32, details: Value) -> Vec<String> {
        reader
            .message(code, &details)
            .into_iter()
            .map(|outcome| match outcome {
                Outcome::Line(line) => format!("{:?} {}", line.level, line.text),
                Outcome::Report(report) => format!("-> {}", report.url),
            })
            .collect()
    }

    fn reader(kind: &str, name: &str) -> Reader {
        let mut reader = Reader::default();
        reader.appended(1, &Task { id: "a".into(), kind: kind.into(), name: name.into(), params: Map::new() });
        read(&mut reader, msg::TASK_CHAIN_START, json!({"taskchain": kind, "taskid": 1}));
        reader
    }

    #[test]
    fn trained_operators() {
        let mut reader = reader("OperProgress", "");
        let info = |what: &str, details: Value| json!({"taskchain": "OperProgress", "what": what, "details": details});
        let goal = |details: Value| info("OperProgressDetail", details);
        assert_eq!(read(&mut reader, 20003, goal(json!({"role": "Warrior", "name": "陈", "result": "Success", "result_detail": "Completed", "elite": 2}))), ["Info Operator progression: 陈: Success, Elite 2"]);
        assert_eq!(read(&mut reader, 20003, goal(json!({"role": "Warrior", "name": "陈", "result": "Success", "result_detail": "AlreadySatisfied", "skill_level": 7}))), ["Info Operator progression: 陈: Success (AlreadySatisfied), skill level 7"]);
        assert_eq!(read(&mut reader, 20003, goal(json!({"role": "Warrior", "name": "陈", "result": "Success", "result_detail": "PrerequisiteTraining", "skill_mastery": [0, 0, 2]}))), ["Info Operator progression: 陈: Success (PrerequisiteTraining), skill 3 mastery 2"]);
        assert_eq!(read(&mut reader, 20003, goal(json!({"role": "Warrior", "name": "陈", "result": "Failed", "result_detail": "ResourceInsufficient"}))), ["Warn Operator progression: 陈: Failed (ResourceInsufficient)"]);
        assert_eq!(read(&mut reader, 20003, info("OperProgressSummary", json!({"finished": [], "success": 3, "failed": 1, "skipped": 0}))), ["Warn Operator progression finished: 3 completed, 1 failed, 0 skipped"]);
    }

    #[test]
    fn a_battle() {
        let mut reader = reader("Fight", "活动作战");
        let info = |what: &str, details: Value| json!({"taskchain": "Fight", "what": what, "details": details});
        let step = |task: &str| json!({"taskchain": "Fight", "subtask": "ProcessTask", "details": {"task": task, "exec_times": 1}});
        assert_eq!(read(&mut reader, 20003, info("SanityBeforeStage", json!({"current_sanity": 52, "max_sanity": 210}))), ["Info Current sanity: 52/210"]);
        assert_eq!(read(&mut reader, 20001, step("StartButton2")), ["Info Mission started"]);
        assert!(read(&mut reader, 20003, info("FightTimes", json!({"series": 4, "sanity_cost": 48}))).is_empty());
        assert_eq!(read(&mut reader, 20001, step("StartButton2")), ["Info Mission started (4 times, use 48 sanity)"]);
        assert_eq!(read(&mut reader, 20003, info("UseMedicine", json!({"count": 2, "is_expiring": true}))), ["Info Use 2 expiring medicine"]);
        let drops = json!({"stage": {"stageCode": "UR-5"}, "drops": [{"itemName": "糖", "quantity": 1}, {"itemName": "固源岩", "quantity": 6}]});
        assert_eq!(read(&mut reader, 20003, info("StageDrops", drops)), ["Info Drops: 固源岩 × 6, 糖 × 1"]);
        assert_eq!(read(&mut reader, 10002, json!({"taskchain": "Fight", "taskid": 1})), ["Info Fight Completed"]);
        let summary: Vec<String> = reader.summary().into_iter().map(|line| line.text).collect();
        assert_eq!(summary[..2], ["Summary", "----------------------------------------"]);
        assert!(summary[2].starts_with("[活动作战] ") && summary[2].ends_with(" Completed"), "{}", summary[2]);
        assert_eq!(summary[3..], ["Fight UR-5 4 times, used 2 medicine (2 expiring), drops:", "1. 固源岩 × 6, 糖 × 1", "total drops: 固源岩 × 6, 糖 × 1"]);
    }

    #[test]
    fn a_squad_that_cannot_be_made() {
        let mut reader = reader("Copilot", "");
        let info = |what: &str, details: Value| json!({"taskchain": "Copilot", "what": what, "details": details});
        assert_eq!(read(&mut reader, 20003, info("BattleFormation", json!({"formation": ["维什戴尔", "输出"]}))), ["Info BattleFormation 维什戴尔, 输出"]);
        assert_eq!(read(&mut reader, 20003, info("BattleFormationOperUnavailable", json!({"oper_name": "维什戴尔", "requirement_type": "level"}))), ["Warn OperUnavailable 维什戴尔: Level"]);
        for (kind, word) in [("elite", "Elite"), ("skill_level", "SkillLevel"), ("module", "Module")] {
            assert_eq!(read(&mut reader, 20003, info("BattleFormationOperUnavailable", json!({"oper_name": "陈", "requirement_type": kind}))), [format!("Warn OperUnavailable 陈: {word}")]);
        }
        assert!(read(&mut reader, 20003, info("BattleFormationOperUnavailable", json!({"oper_name": "陈", "requirement_type": "other"}))).is_empty());
        let missing = json!({"taskchain": "Copilot", "subtask": "BattleFormationTask", "why": "OperatorMissing", "details": {"opers": {"维什戴尔": [{"name": "维什戴尔", "reason": "Unavailable"}], "输出": [{"name": "陈", "reason": "Missing"}, {"name": "银灰", "reason": "Unavailable"}]}}});
        assert_eq!(read(&mut reader, 20000, missing), ["Error MissingOperators 维什戴尔, 输出 (陈 / 银灰)"]);
        // The task's own end comes after it, without a reason, and says nothing more.
        assert!(read(&mut reader, 20000, json!({"taskchain": "Copilot", "subtask": "BattleFormationTask", "details": {}})).is_empty());
    }

    #[test]
    fn a_report_is_handed_over_with_its_headers() {
        let mut reader = Reader::default();
        let request = json!({"subtask": "ReportToPenguinStats", "url": "https://example.org/report", "headers": {"X-A": "1"}, "body": "{}"});
        assert_eq!(read(&mut reader, 30000, request), ["Info ReportToPenguinStats: https://example.org/report", "-> https://example.org/report"]);
    }

    #[test]
    fn lines_of_the_patched_crafting_keep_their_level() {
        let mut reader = Reader::default();
        let line = |level: &str, text: &str| json!({"taskchain": "Custom", "what": "MaaCPFSLine", "details": {"level": level, "text": text}});
        assert_eq!(read(&mut reader, 20003, line("INFO", "stock crafting: crafted 2 [3303] (1/2)")), ["Info stock crafting: crafted 2 [3303] (1/2)"]);
        assert_eq!(read(&mut reader, 20003, line("WARN", "synthesis count: stopped after 1/3: cancelled")), ["Warn synthesis count: stopped after 1/3: cancelled"]);
        assert_eq!(read(&mut reader, 20003, line("ERROR", "stock crafting: the depot scan did not complete; nothing is crafted")), ["Error stock crafting: the depot scan did not complete; nothing is crafted"]);
        assert!(read(&mut reader, 20003, json!({"taskchain": "Custom", "what": "MaaCPFSLine", "details": {"text": "no level"}})).is_empty());
    }

    #[test]
    fn stronghold_protocol() {
        let mut reader = reader("StrongholdProtocol", "卫戍协议");
        let info = |what: &str, details: Value| json!({"taskchain": "StrongholdProtocol", "what": what, "details": details});
        assert_eq!(read(&mut reader, 20003, info("StrongholdStrategy", json!({"name": "稳扎稳打", "passed": 2, "target": 3}))), ["Info Strategy 稳扎稳打: passed 2/3"]);
        let settled = |cleared: bool, progress: i64, attempted: i64| info("StrongholdSettlement", json!({"cleared": cleared, "progress": progress, "total": 60, "attempted": attempted, "strategy": "稳扎稳打"}));
        assert_eq!(read(&mut reader, 20003, settled(true, 1, 1)), ["Info Run cleared, cleared 1/60"]);
        assert_eq!(read(&mut reader, 20003, settled(false, 1, 2)), ["Warn Run failed, cleared 1/60"]);
        assert_eq!(read(&mut reader, 20003, info("StrongholdStrategiesCompleted", json!({"target": 3}))), ["Info Every strategy has been passed 3 times"]);
        let summary: Vec<String> = reader.summary().into_iter().map(|line| line.text).collect();
        assert_eq!(summary[3..], ["Cleared 1/60 in 2 runs", "1. 稳扎稳打: 1 cleared, 1 failed", "Every strategy has been passed 3 times"]);
    }

    #[test]
    fn unknown_and_broken_messages_give_no_line() {
        let mut reader = Reader::default();
        for (code, details) in [(9999, json!({})), (10001, json!({"taskid": 1})), (20003, json!({"taskchain": "Fight", "what": "StageDrops", "details": {}})), (2, json!("text")), (20001, json!({"subtask": "ProcessTask", "details": {"task": "Other"}}))] {
            assert!(read(&mut reader, code, details).is_empty());
        }
    }

    #[test]
    fn recruiting_and_the_depot() {
        let mut reader = reader("Recruit", "");
        let info = |what: &str, details: Value| json!({"taskchain": "Recruit", "what": what, "details": details});
        assert_eq!(read(&mut reader, 20003, info("RecruitResult", json!({"level": 3, "tags": ["近战位", "生存"]}))), ["Info RecruitResult: ★★★ 近战位, 生存"]);
        assert_eq!(read(&mut reader, 20003, info("RecruitTagsSelected", json!({"tags": []}))), ["Info RecruitTagsSelected: none"]);
        read(&mut reader, 20001, json!({"subtask": "ProcessTask", "details": {"task": "RecruitConfirm"}}));
        let summary: Vec<String> = reader.summary().into_iter().map(|line| line.text).collect();
        assert_eq!(summary[3..], ["Detected tags:", "1. ★★★ 近战位, 生存, Recruited", "Recruited 1 times"]);
        let depot = |done: bool| json!({"taskchain": "Depot", "what": "DepotInfo", "details": {"done": done, "data": "{\"2001\":42000,\"30012\":448}"}});
        assert!(read(&mut reader, 20003, depot(false)).is_empty());
        assert_eq!(read(&mut reader, 20003, depot(true)), ["Info Depot: 2 kinds of items recognised"]);
        let operators = |done: bool| json!({"taskchain": "OperBox", "what": "OperBoxInfo", "details": {"done": done, "all_opers": [{"id": "char_002_amiya", "name": "阿米娅"}, {"id": "char_1001_amiya2", "name": "阿米娅"}, {"id": "char_502_nblade", "name": "夜刀"}, {"id": "char_504_rguard", "name": "预备干员-近战"}, {"id": "char_614_acsupo", "name": "Raidian"}, {"id": "char_4195_radian", "name": "电弧"}], "own_opers": [{"id": "char_002_amiya", "name": "阿米娅"}]}});
        assert!(read(&mut reader, 20003, operators(false)).is_empty());
        assert_eq!(read(&mut reader, 20003, operators(true)), ["Info OperBox: 1 of 3 operators owned"]);
    }
}
