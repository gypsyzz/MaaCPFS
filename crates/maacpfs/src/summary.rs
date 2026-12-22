//! The summary at the end of a run: each task with its times and what it did.
//!
//! Ported from maa-cli 0.7.8, `crates/maa-cli/src/run/callback/summary.rs` (AGPL-3.0-only, see CREDITS.md).

use std::{
    collections::BTreeMap,
    fmt::{self, Display, Formatter},
};

use jiff::{SignedDuration, ZonedDateTime};

type Drops = BTreeMap<String, i64>;

#[derive(Default)]
pub struct Summary {
    tasks: BTreeMap<i32, TaskSummary>,
    current: Option<i32>,
}

struct TaskSummary {
    title: String,
    detail: Detail,
    started: Option<ZonedDateTime>,
    ended: Option<ZonedDateTime>,
    reason: Reason,
}

#[derive(Clone, Copy, Debug)]
pub enum Reason {
    Completed,
    Stopped,
    Error,
    Unstarted,
    Unfinished,
}

enum Detail {
    None,
    Fight(Fight),
    Infrast(Infrast),
    Recruit(Recruit),
    Roguelike(Roguelike),
    Stronghold(Stronghold),
}

impl Summary {
    pub fn insert(&mut self, id: i32, name: &str, kind: &str) {
        let detail = match kind {
            "Fight" => Detail::Fight(Fight::default()),
            "Infrast" => Detail::Infrast(Infrast::default()),
            "Recruit" => Detail::Recruit(Recruit::default()),
            "Roguelike" => Detail::Roguelike(Roguelike::default()),
            "StrongholdProtocol" => Detail::Stronghold(Stronghold::default()),
            _ => Detail::None,
        };
        let title = if name.is_empty() { kind } else { name }.to_owned();
        self.tasks.insert(id, TaskSummary { title, detail, started: None, ended: None, reason: Reason::Unstarted });
    }

    pub fn start(&mut self, id: i32) {
        if let Some(task) = self.tasks.get_mut(&id) {
            task.started = Some(ZonedDateTime::now());
            task.reason = Reason::Unfinished;
            self.current = Some(id);
        }
    }

    pub fn end(&mut self, reason: Reason) {
        if let Some(task) = self.current.take().and_then(|id| self.tasks.get_mut(&id)) {
            task.ended = Some(ZonedDateTime::now());
            task.reason = reason;
        }
    }

    fn detail(&mut self) -> Option<&mut Detail> {
        Some(&mut self.tasks.get_mut(&self.current?)?.detail)
    }

    pub fn fight(&mut self) -> Option<&mut Fight> {
        if let Detail::Fight(fight) = self.detail()? { Some(fight) } else { None }
    }

    pub fn infrast(&mut self) -> Option<&mut Infrast> {
        if let Detail::Infrast(infrast) = self.detail()? { Some(infrast) } else { None }
    }

    pub fn recruit(&mut self) -> Option<&mut Recruit> {
        if let Detail::Recruit(recruit) = self.detail()? { Some(recruit) } else { None }
    }

    pub fn roguelike(&mut self) -> Option<&mut Roguelike> {
        if let Detail::Roguelike(roguelike) = self.detail()? { Some(roguelike) } else { None }
    }

    pub fn stronghold(&mut self) -> Option<&mut Stronghold> {
        if let Detail::Stronghold(stronghold) = self.detail()? { Some(stronghold) } else { None }
    }
}

impl Display for Summary {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.tasks.is_empty() {
            return Ok(());
        }
        writeln!(f, "Summary")?;
        for task in self.tasks.values() {
            writeln!(f, "----------------------------------------")?;
            write!(f, "[{}]", task.title)?;
            match (&task.started, &task.ended) {
                (Some(started), Some(ended)) => write!(f, " {} - {} ({})", started.strftime("%H:%M:%S"), ended.strftime("%H:%M:%S"), duration(ended.duration_since(started)))?,
                (Some(started), None) => write!(f, " {} -", started.strftime("%H:%M:%S"))?,
                _ => {}
            }
            writeln!(f, " {:?}", task.reason)?;
            match &task.detail {
                Detail::None => {}
                Detail::Fight(fight) => fight.fmt(f)?,
                Detail::Infrast(infrast) => infrast.fmt(f)?,
                Detail::Recruit(recruit) => recruit.fmt(f)?,
                Detail::Roguelike(roguelike) => roguelike.fmt(f)?,
                Detail::Stronghold(stronghold) => stronghold.fmt(f)?,
            }
        }
        Ok(())
    }
}

fn duration(time: SignedDuration) -> String {
    let seconds = time.as_secs();
    let parts: Vec<String> = [(seconds / 3600, "h"), (seconds / 60 % 60, "m"), (seconds % 60, "s")].into_iter().filter(|(count, _)| *count > 0).map(|(count, unit)| format!("{count}{unit}")).collect();
    if parts.is_empty() { "0s".to_owned() } else { parts.join(" ") }
}

fn list(drops: &Drops) -> String {
    drops.iter().map(|(item, count)| format!("{item} × {count}")).collect::<Vec<_>>().join(", ")
}

#[derive(Default)]
pub struct Fight {
    pub stage: Option<String>,
    times: i64,
    /// The battles and the sanity of the last start.
    series: (i64, i64),
    /// All medicine used, and how much of it was about to expire.
    medicine: (i64, i64),
    pub stone: i64,
    /// A battle each; one without drops, or whose drops were not recognised, is missing.
    pub drops: Vec<Drops>,
}

impl Fight {
    pub fn series(&self) -> Option<(i64, i64)> {
        (self.series != (0, 0)).then_some(self.series)
    }

    pub fn set_series(&mut self, series: (i64, i64)) {
        self.series = series;
    }

    pub fn start(&mut self) {
        self.times += self.series.0;
    }

    pub fn use_medicine(&mut self, count: i64, expiring: bool) {
        self.medicine.0 += count;
        if expiring {
            self.medicine.1 += count;
        }
    }
}

impl Display for Fight {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Some(stage) = &self.stage else { return Ok(()) };
        write!(f, "Fight {stage}")?;
        if self.times != 0 {
            write!(f, " {} times", self.times)?;
        }
        if self.medicine.0 != 0 {
            write!(f, ", used {} medicine", self.medicine.0)?;
        }
        if self.medicine.1 != 0 {
            write!(f, " ({} expiring)", self.medicine.1)?;
        }
        if self.stone != 0 {
            write!(f, ", used {} stone", self.stone)?;
        }
        if !self.drops.is_empty() {
            writeln!(f, ", drops:")?;
            let mut total = Drops::new();
            for (index, drops) in self.drops.iter().enumerate() {
                writeln!(f, "{}. {}", index + 1, list(drops))?;
                for (item, count) in drops {
                    *total.entry(item.clone()).or_default() += count;
                }
            }
            write!(f, "total drops: {}", list(&total))?;
        }
        writeln!(f)
    }
}

/// Rooms by facility, in maa-cli's order of the facilities, then by number.
#[derive(Default)]
pub struct Infrast(BTreeMap<(usize, i64), Room>);

#[derive(Default)]
struct Room {
    product: Option<String>,
    operators: Vec<String>,
    candidates: Vec<String>,
}

const FACILITIES: [&str; 10] = ["Control", "Mfg", "Trade", "Power", "Office", "Reception", "Dorm", "Processing", "Training", "Unknown"];

impl Infrast {
    fn room(&mut self, facility: &str, index: i64) -> &mut Room {
        let place = FACILITIES.iter().position(|name| *name == facility).unwrap_or(FACILITIES.len() - 1);
        self.0.entry((place, index)).or_default()
    }

    pub fn set_product(&mut self, facility: &str, index: i64, product: &str) {
        if matches!(facility, "Mfg" | "Trade") {
            self.room(facility, index).product = Some(product.to_owned());
        }
    }

    pub fn set_operators(&mut self, facility: &str, index: i64, operators: Vec<String>, candidates: Vec<String>) {
        let room = self.room(facility, index);
        (room.operators, room.candidates) = (operators, candidates);
    }
}

impl Display for Infrast {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for ((facility, _), room) in &self.0 {
            write!(f, "{}", FACILITIES[*facility])?;
            if let Some(product) = &room.product {
                write!(f, "({product})")?;
            }
            write!(f, " with operators: {}", if room.operators.is_empty() { "unknown".to_owned() } else { room.operators.join(", ") })?;
            if !room.candidates.is_empty() {
                write!(f, ", [{}]", room.candidates.join(", "))?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Recruit {
    refreshed: i64,
    recruited: i64,
    /// Stars, tags, and what was done with them.
    records: Vec<(usize, Vec<String>, &'static str)>,
}

impl Recruit {
    pub fn push(&mut self, level: usize, tags: Vec<String>) {
        self.records.push((level, tags, ""));
    }

    pub fn refresh(&mut self) {
        self.refreshed += 1;
        self.mark(", Refreshed");
    }

    pub fn confirm(&mut self) {
        self.recruited += 1;
        self.mark(", Recruited");
    }

    fn mark(&mut self, what: &'static str) {
        if let Some(record) = self.records.last_mut() {
            record.2 = what;
        }
    }
}

impl Display for Recruit {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.records.is_empty() {
            return Ok(());
        }
        writeln!(f, "Detected tags:")?;
        for (index, (level, tags, what)) in self.records.iter().enumerate() {
            writeln!(f, "{}. {} {}{what}", index + 1, "★".repeat(*level), if tags.is_empty() { "unknown".to_owned() } else { tags.join(", ") })?;
        }
        if self.recruited > 0 {
            writeln!(f, "Recruited {} times", self.recruited)?;
        }
        if self.refreshed > 0 {
            writeln!(f, "Refreshed {} times", self.refreshed)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exploration {
    Passed,
    Failed,
    Abandoned,
    Unknown,
}

const STATES: [Exploration; 4] = [Exploration::Passed, Exploration::Failed, Exploration::Abandoned, Exploration::Unknown];

struct Run {
    state: Exploration,
    invested: Option<i64>,
    exp: Option<i64>,
}

#[derive(Default)]
pub struct Roguelike(Vec<Run>);

impl Roguelike {
    pub fn start(&mut self) {
        self.0.push(Run { state: Exploration::Unknown, invested: None, exp: None });
    }

    pub fn set_state(&mut self, state: Exploration) {
        if let Some(run) = self.0.last_mut() {
            run.state = state;
        }
    }

    pub fn invest(&mut self, count: i64) {
        if let Some(run) = self.0.last_mut() {
            *run.invested.get_or_insert(0) += count;
        }
    }

    pub fn set_exp(&mut self, exp: i64) {
        if let Some(run) = self.0.last_mut() {
            run.exp = Some(exp);
        }
    }
}

impl Display for Roguelike {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        writeln!(f, "Explorations:")?;
        for (index, run) in self.0.iter().enumerate() {
            write!(f, "{}. {:?}", index + 1, run.state)?;
            if let Some(count) = run.invested {
                write!(f, ", invest {count} originium ingotes")?;
            }
            if let Some(exp) = run.exp {
                write!(f, ", gained {exp} exp")?;
            }
            writeln!(f, ";")?;
        }
        let counts: Vec<String> = STATES.iter().map(|state| (state, self.0.iter().filter(|run| run.state == *state).count())).filter(|(_, count)| *count > 0).map(|(state, count)| format!("{state:?} {count}")).collect();
        writeln!(f, "Summary:")?;
        writeln!(f, "{}", counts.join(", "))?;
        writeln!(f, "Total invest {} originium ingotes", self.0.iter().filter_map(|run| run.invested).sum::<i64>())?;
        writeln!(f, "Total gained {} exp", self.0.iter().filter_map(|run| run.exp).sum::<i64>())
    }
}

/// 卫戍协议 (StrongholdProtocol). maa-cli has no summary for it; this one is ours, from MaaCore's callbacks.
#[derive(Default)]
pub struct Stronghold {
    /// Per strategy, in the order first played: runs cleared and failed.
    strategies: Vec<(String, i64, i64)>,
    /// MaaCore's own count at the last settlement: cleared, the task's goal, attempted.
    progress: Option<(i64, i64, i64)>,
    /// Every strategy reached this many clears, so the task ended early.
    completed: Option<i64>,
}

impl Stronghold {
    pub fn settle(&mut self, strategy: &str, cleared: bool, progress: (i64, i64, i64)) {
        let index = match self.strategies.iter().position(|(name, _, _)| name == strategy) {
            Some(index) => index,
            None => {
                self.strategies.push((strategy.to_owned(), 0, 0));
                self.strategies.len() - 1
            }
        };
        let entry = &mut self.strategies[index];
        if cleared {
            entry.1 += 1;
        } else {
            entry.2 += 1;
        }
        self.progress = Some(progress);
    }

    pub fn complete(&mut self, target: i64) {
        self.completed = Some(target);
    }
}

impl Display for Stronghold {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some((cleared, total, attempted)) = self.progress {
            writeln!(f, "Cleared {cleared}/{total} in {attempted} runs")?;
        }
        for (index, (name, cleared, failed)) in self.strategies.iter().enumerate() {
            let name = if name.is_empty() { "?" } else { name };
            writeln!(f, "{}. {name}: {cleared} cleared, {failed} failed", index + 1)?;
        }
        if let Some(target) = self.completed {
            writeln!(f, "Every strategy has been passed {target} times")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_in_maa_cli() {
        for (seconds, text) in [(0, "0s"), (1, "1s"), (60, "1m"), (3600, "1h"), (3601, "1h 1s"), (3660, "1h 1m"), (3661, "1h 1m 1s"), (172_800, "48h")] {
            assert_eq!(duration(SignedDuration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn a_base_shift_and_an_exploration() {
        let mut summary = Summary::default();
        summary.insert(1, "", "Infrast");
        summary.insert(2, "", "Roguelike");
        summary.insert(3, "", "Award");
        summary.start(1);
        let infrast = summary.infrast().unwrap();
        infrast.set_operators("Dorm", 1, vec![], vec![]);
        infrast.set_product("Trade", 1, "Money");
        infrast.set_product("Power", 1, "ignored");
        infrast.set_operators("Mfg", 2, vec!["A".into(), "B".into()], vec!["C".into()]);
        summary.end(Reason::Error);
        summary.start(2);
        let roguelike = summary.roguelike().unwrap();
        roguelike.start();
        roguelike.invest(3);
        roguelike.invest(4);
        roguelike.set_state(Exploration::Failed);
        roguelike.start();
        roguelike.set_exp(100);
        let text = summary.to_string();
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('[') && !line.starts_with('-')).collect();
        let infrast = ["Mfg with operators: A, B, [C]", "Trade(Money) with operators: unknown", "Dorm with operators: unknown"];
        let roguelike = ["Explorations:", "1. Failed, invest 7 originium ingotes;", "2. Unknown, gained 100 exp;", "Summary:", "Failed 1, Unknown 1", "Total invest 7 originium ingotes", "Total gained 100 exp"];
        assert_eq!(lines, [&["Summary"][..], &infrast, &roguelike].concat());
        assert!(text.contains("[Award] Unstarted\n"));
        assert!(text.contains(" - Unfinished\n") || text.contains(" - Unfinished"), "{text}");
    }
}
