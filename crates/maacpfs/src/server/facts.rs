//! What a run's callbacks tell beyond the log (SPEC 3.3), taken from MaaCore's JSON instead of maa-cli's output:
//! the depot stock (maa-webui DESIGN 9.4, `depot.py`), the next base plan (9.6, `baseplan.py`) and the reached goals of
//! 干员培养.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{doc, render::BUILTIN_PLAN, resource::ItemTable};
use crate::prepare::Installation;

pub const DEPOT_VERSION: i64 = 1;
/// Items the GUI never adds from drops: furniture parts, carbon, EXP (ShouldExcludeItem); ids that are not numbers too.
const EXCLUDED_DROPS: [&str; 5] = ["3401", "3112", "3113", "3114", "5001"];
const SUB_TASK_EXTRA_INFO: i32 = 20003;
const TASK_CHAIN_COMPLETED: i32 = 10002;

fn now_iso() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn count(value: &Value) -> Option<i64> {
    doc::whole(value).filter(|count| *count >= 0)
}

/// Item counts of a finished depot scan's `details`: `data`, a JSON object or a string holding one, else the older
/// `arkplanner.object.items` list. None when it has none.
pub fn depot_items(details: &Value) -> Option<BTreeMap<String, i64>> {
    let data = match &details["data"] {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    };
    let mut items: BTreeMap<String, i64> = data.as_object().into_iter().flatten().filter(|(key, _)| !key.is_empty()).filter_map(|(key, value)| count(value).map(|value| (key.clone(), value))).collect();
    if items.is_empty() {
        for row in details["arkplanner"]["object"]["items"].as_array().into_iter().flatten() {
            if let (Some(id), Some(have)) = (row["id"].as_str().filter(|id| !id.is_empty()), count(&row["have"])) {
                items.insert(id.to_owned(), have);
            }
        }
    }
    (!items.is_empty()).then_some(items)
}

/// The stock: from `depot.json`, replaced by a finished scan (仓库识别's, or the one 库存合成 begins with), raised by drops,
/// changed by crafts.
pub struct Depot {
    path: PathBuf,
    pub items: BTreeMap<String, i64>,
    pub synced_at: Option<String>,
}

impl Depot {
    /// Reads `depot.json`; a missing file is no stock, an invalid one too, with a warning for the log.
    pub fn load(path: PathBuf) -> (Self, Option<String>) {
        let mut depot = Self { path, items: BTreeMap::new(), synced_at: None };
        let stored = match doc::read_json(&depot.path) {
            Ok(stored) => stored,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (depot, None),
            Err(error) => return (depot, Some(format!("depot.json cannot be read ({error}); no depot stock until the next Depot scan"))),
        };
        let items: Option<BTreeMap<String, i64>> = stored["items"].as_object().and_then(|items| items.iter().map(|(key, value)| count(value).filter(|_| !key.is_empty()).map(|value| (key.clone(), value))).collect());
        match (doc::whole(&stored["version"]), stored["synced_at"].as_str(), items) {
            (Some(DEPOT_VERSION), Some(at), Some(items)) => {
                depot.items = items;
                depot.synced_at = Some(at.to_owned());
                (depot, None)
            }
            _ => (depot, Some("depot.json is not valid; no depot stock until the next Depot scan".into())),
        }
    }

    pub fn doc(&self) -> Value {
        json!({"version": DEPOT_VERSION, "items": self.items, "synced_at": self.synced_at})
    }

    fn save(&self) -> Option<String> {
        doc::write_json(&self.path, &self.doc()).err().map(|error| format!("cannot write depot.json: {error}"))
    }

    /// A callback: whether the stock changed, and a warning when it could not be written. `table` gives the recipes of
    /// crafted items.
    pub fn message(&mut self, code: i32, details: &Value, table: &mut dyn FnMut() -> ItemTable) -> (bool, Option<String>) {
        if code != SUB_TASK_EXTRA_INFO {
            return (false, None);
        }
        let changed = match details["what"].as_str() {
            // 仓库识别, and the scan that 库存合成 makes itself inside its Custom task (only our crafting scans there).
            Some("DepotInfo") if matches!(details["taskchain"].as_str(), Some("Depot" | "Custom")) && details["details"]["done"] == true => self.scanned(&details["details"]),
            Some("StageDrops") => self.dropped(&details["details"]["drops"]),
            Some("MaaCPFSLine") => self.crafted(&details["details"]["crafted"], table),
            _ => false,
        };
        (changed, changed.then(|| self.save()).flatten())
    }

    /// A finished scan replaces the stock; an empty result is a failed scan, after which the stock stays.
    fn scanned(&mut self, details: &Value) -> bool {
        match depot_items(details) {
            Some(items) => {
                self.items = items;
                self.synced_at = Some(now_iso());
                true
            }
            None => false,
        }
    }

    /// One battle's drops, added to a stock that has been scanned (without one there is nothing to add to). An item the
    /// scan did not list starts at the dropped count, as in the GUI.
    fn dropped(&mut self, drops: &Value) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let mut changed = false;
        for drop in drops.as_array().into_iter().flatten() {
            let (Some(item), Some(quantity)) = (drop["itemId"].as_str(), count(&drop["quantity"])) else {
                continue;
            };
            if super::resource::is_item_number(item) && !EXCLUDED_DROPS.contains(&item) && quantity > 0 {
                *self.items.entry(item.to_owned()).or_insert(0) += quantity;
                changed = true;
            }
        }
        changed
    }

    /// A craft of our crafting code: the item plus its units; its ingredients less what it `used`, or less its recipe
    /// times the units; never below 0. Only to a stock that has been scanned.
    fn crafted(&mut self, crafted: &Value, table: &mut dyn FnMut() -> ItemTable) -> bool {
        let (Some(item), Some(units)) = (crafted["item"].as_str(), count(&crafted["units"])) else {
            return false;
        };
        if self.items.is_empty() || units == 0 || !super::resource::is_item_number(item) {
            return false;
        }
        let used: Vec<(String, i64)> = match crafted["used"].as_object() {
            Some(used) => used.iter().filter_map(|(ingredient, amount)| count(amount).map(|amount| (ingredient.clone(), amount))).collect(),
            None => table().get(item).map(|row| row.formula.iter().map(|(ingredient, amount)| (ingredient.clone(), amount * units)).collect()).unwrap_or_default(),
        };
        *self.items.entry(item.to_owned()).or_insert(0) += units;
        for (ingredient, amount) in used {
            let have = self.items.entry(ingredient).or_insert(0);
            *have = (*have - amount).max(0);
        }
        true
    }
}

// The next base plan ------------------------------------------------------------------------------------------------

const CUSTOM_MODE: i64 = 10000;

/// An Infrast task of a run that uses a plan file: its params as the list has them.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseShift {
    pub filename: String,
    pub plan_index: i64,
}

/// The base shift of an Infrast task with these params: `mode` 10000, a `filename`, a whole `plan_index` (absent: 0).
pub fn base_shift(params: &Value) -> Option<BaseShift> {
    let mode = params.get("mode").map_or(Some(0), doc::whole)?;
    let index = params.get("plan_index").map_or(Some(0), doc::whole)?;
    let filename = params["filename"].as_str().filter(|name| !name.is_empty())?;
    (mode == CUSTOM_MODE).then(|| BaseShift { filename: filename.to_owned(), plan_index: index })
}

/// The file as MaaCore gets it: an absolute path as it is, a relative one under the profile's `files/infrast/`, one of
/// MaaCore's own (`builtin:`) in the installed version.
pub fn plan_file(files: &Path, installation: &Installation, filename: &str) -> PathBuf {
    if let Some(name) = filename.strip_prefix(BUILTIN_PLAN) {
        return installation.plans_folder().join(Path::new(name).file_name().unwrap_or_default());
    }
    let path = Path::new(filename);
    if path.is_absolute() { path.to_path_buf() } else { files.join("infrast").join(path) }
}

/// JSON with comments, as MaaCore reads plan files: `//` and `/* */` outside strings are left out.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' => {
                out.push('"');
                while let Some(inner) = chars.next() {
                    out.push(inner);
                    match inner {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for skipped in chars.by_ref() {
                    if last == '*' && skipped == '/' {
                        break;
                    }
                    last = skipped;
                }
                out.push(' ');
            }
            other => out.push(other),
        }
    }
    out
}

/// The `plans` of a plan file: a byte order mark and comments are allowed.
pub fn read_plans(path: &Path) -> Result<Vec<Value>, String> {
    // The system's words, as Python's strerror: without Rust's " (os error 2)".
    let bytes = std::fs::read(path).map_err(|error| error.to_string().split(" (os error").next().unwrap_or_default().to_owned())?;
    parse_plans(&String::from_utf8_lossy(&bytes))
}

pub fn parse_plans(text: &str) -> Result<Vec<Value>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let document: Value = serde_json::from_str(&without_comments(text)).map_err(|error| error.to_string())?;
    document["plans"].as_array().cloned().ok_or_else(|| "no list of plans in it".to_owned())
}

fn plan_name(plans: &[Value], index: usize) -> String {
    plans[index]["name"].as_str().map(|name| name.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// What a completed base shift does: the next plan for the stored task, and the line that says so.
pub enum Move {
    To { index: i64, line: String },
    Warn(String),
    Nothing,
}

/// The move after the shift of an Infrast task completed (the GUI's IncreaseCustomInfrastPlanIndex): the next plan of its
/// file, after the last one back to the first.
pub fn next_plan(path: &Path, shift: &BaseShift) -> Move {
    let plans = match read_plans(path) {
        Ok(plans) => plans,
        Err(reason) => return Move::Warn(format!("base plan: cannot read {} ({reason}); plan_index stays at {}", path.display(), shift.plan_index)),
    };
    let Ok(index) = usize::try_from(shift.plan_index) else {
        return Move::Nothing;
    };
    if plans.len() < 2 || index >= plans.len() {
        return Move::Nothing;
    }
    let following = (index + 1) % plans.len();
    let used = match plan_name(&plans, index) {
        name if name.is_empty() => format!("plan {index}"),
        name => name,
    };
    let upcoming = match plan_name(&plans, following) {
        name if name.is_empty() => format!("plan {following}"),
        name => format!("{name} (plan {following})"),
    };
    Move::To { index: i64::try_from(following).unwrap_or(0), line: format!("base plan: {used} is in place; the next base shift uses {upcoming}") }
}

// The plans of 干员培养 ----------------------------------------------------------------------------------------------

/// The goal of a 干员培养 task this callback says was reached: `role`, `name` and one of `elite`, `skill_level` and
/// `skill_mastery` with the level. A mastery goal counts as reached when the training of its last level has begun; one
/// whose earlier level is being trained comes with that level.
pub fn reached_goal(code: i32, details: &Value) -> Option<&Value> {
    let goal = &details["details"];
    (code == SUB_TASK_EXTRA_INFO && details["taskchain"] == "OperProgress" && details["what"] == "OperProgressDetail" && goal["result"] == "Success" && goal["name"].is_string()).then_some(goal)
}

/// The plans without what was reached (the GUI's ProcOperProgressMsg and RemoveFinishedPlans): the goal goes, and an
/// operator with it who has no other. None when that changes nothing.
pub fn plans_left(plans: &Value, goal: &Value) -> Option<Value> {
    let listed = plans.as_array()?;
    let left: Vec<Value> = listed.iter().filter_map(|plan| plan_left(plan, goal)).collect();
    (left != *listed).then_some(Value::Array(left))
}

fn plan_left(plan: &Value, goal: &Value) -> Option<Value> {
    // A plan may be without a class; MaaCore looks it up then.
    let role = |value: &Value| value["role"].as_str().filter(|role| !role.eq_ignore_ascii_case("Unknown")).map(str::to_ascii_lowercase);
    let other_role = matches!((role(plan), role(goal)), (Some(planned), Some(reached)) if planned != reached);
    let Some(fields) = plan.as_object().filter(|_| plan["name"] == goal["name"] && !other_role) else {
        return Some(plan.clone());
    };
    let mut left = fields.clone();
    for key in ["elite", "skill_level"] {
        if let (Some(target), Some(level)) = (doc::whole(&plan[key]), doc::whole(&goal[key]))
            && level >= target
        {
            left.remove(key);
        }
    }
    if let (Some(targets), Some(levels)) = (plan["skill_mastery"].as_array(), goal["skill_mastery"].as_array()) {
        let targets: Vec<Value> = targets.iter().enumerate().map(|(skill, target)| if doc::whole(target).is_some_and(|target| levels.get(skill).and_then(doc::whole).is_some_and(|level| level >= target)) { json!(0) } else { target.clone() }).collect();
        left.insert("skill_mastery".into(), Value::Array(targets));
    }
    if left == *fields {
        return Some(plan.clone());
    }
    if left.get("skill_mastery").and_then(Value::as_array).is_some_and(|targets| targets.iter().all(|target| *target == 0)) {
        left.remove("skill_mastery");
    }
    ["elite", "skill_level", "skill_mastery"].iter().any(|key| left.contains_key(*key)).then_some(Value::Object(left))
}

/// What a run remembers to follow its callbacks: MaaCore's task numbers, and the base shifts of its Infrast tasks.
#[derive(Default)]
pub struct RunFacts {
    /// MaaCore's task id -> the list task's id.
    pub appended: HashMap<i32, String>,
    /// The list task's id -> its base shift, as the list had it when the run started.
    pub shifts: HashMap<String, BaseShift>,
}

impl RunFacts {
    /// The base shift whose chain this callback says has completed.
    pub fn completed_shift(&self, code: i32, details: &Value) -> Option<(String, BaseShift)> {
        if code != TASK_CHAIN_COMPLETED || details["taskchain"] != "Infrast" {
            return None;
        }
        let id = self.list_task(details)?;
        Some((id.to_owned(), self.shifts.get(id)?.clone()))
    }

    /// The list's id of the task a callback is about.
    pub fn list_task(&self, details: &Value) -> Option<&str> {
        self.appended.get(&i32::try_from(details["taskid"].as_i64()?).ok()?).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::resource::Item;

    fn table() -> ItemTable {
        let mut table = ItemTable::new();
        table.insert("3303".into(), Item { name: "技巧概要·卷3".into(), rarity: Some(3), sort: None, formula: [("3302".to_owned(), 3)].into() });
        table
    }

    fn extra(what: &str, taskchain: &str, details: Value) -> Value {
        json!({"what": what, "taskchain": taskchain, "details": details})
    }

    #[test]
    fn the_depot_follows_scans_drops_and_crafts() {
        let folder = tempfile::tempdir().unwrap();
        let (mut depot, warning) = Depot::load(folder.path().join("depot.json"));
        assert!(warning.is_none());
        let mut table = table;
        let drops = extra("StageDrops", "Fight", json!({"drops": [{"itemId": "30012", "quantity": 2}]}));
        assert!(!depot.message(20003, &drops, &mut table).0, "nothing to add to before a scan");
        let partial = extra("DepotInfo", "Depot", json!({"done": false, "data": "{\"30012\": 1}"}));
        assert!(!depot.message(20003, &partial, &mut table).0);
        let scan = extra("DepotInfo", "Depot", json!({"done": true, "data": "{\"30012\": 10, \"3302\": 7, \"3303\": 1}"}));
        assert!(depot.message(20003, &scan, &mut table).0);
        let drops = extra("StageDrops", "Fight", json!({"drops": [{"itemId": "30012", "quantity": 2}, {"itemId": "furni", "quantity": 1}, {"itemId": "3401", "quantity": 5}, {"itemId": "30062", "quantity": 1}]}));
        assert!(depot.message(20003, &drops, &mut table).0);
        let craft = extra("MaaCPFSLine", "Custom", json!({"level": "INFO", "text": "stock crafting: crafted 2 [3303] (2/5)", "crafted": {"item": "3303", "units": 2, "depth": 0}}));
        assert!(depot.message(20003, &craft, &mut table).0);
        let chips = extra("MaaCPFSLine", "Custom", json!({"level": "INFO", "text": "…", "crafted": {"item": "3263", "units": 2, "used": {"3262": 4, "32001": 2}}}));
        assert!(depot.message(20003, &chips, &mut table).0);
        assert_eq!(json!(depot.items), json!({"30012": 12, "30062": 1, "3302": 1, "3303": 3, "3263": 2, "3262": 0, "32001": 0}));
        let stored = doc::read_json(&folder.path().join("depot.json")).unwrap();
        assert_eq!((stored["version"].clone(), stored["items"]["3303"].clone()), (json!(1), json!(3)));
        let (again, _) = Depot::load(folder.path().join("depot.json"));
        assert_eq!(again.items, depot.items);
        std::fs::write(folder.path().join("depot.json"), "{\"version\": 2}").unwrap();
        assert_eq!(Depot::load(folder.path().join("depot.json")).1.unwrap(), "depot.json is not valid; no depot stock until the next Depot scan");
    }

    /// 库存合成 scans the depot itself, inside its Custom task: a finished scan of it is the stock from then on, as one of
    /// 仓库识别 is (the user's choice, 2026-12-28).
    #[test]
    fn the_scan_of_stock_crafting_is_stored_too() {
        let folder = tempfile::tempdir().unwrap();
        let (mut depot, _) = Depot::load(folder.path().join("depot.json"));
        let mut table = table;
        let earlier = extra("DepotInfo", "Depot", json!({"done": true, "data": "{\"30012\": 10, \"3302\": 7}"}));
        assert!(depot.message(20003, &earlier, &mut table).0);
        let at = depot.synced_at.clone();
        // A page of the crafting's scan is no result yet; the finished scan replaces the stock whole.
        let page = extra("DepotInfo", "Custom", json!({"done": false, "data": "{\"30012\": 4}"}));
        assert!(!depot.message(20003, &page, &mut table).0);
        assert_eq!(json!(depot.items), json!({"30012": 10, "3302": 7}));
        let own = extra("DepotInfo", "Custom", json!({"done": true, "data": "{\"30012\": 4, \"3302\": 9, \"3303\": 2}"}));
        assert!(depot.message(20003, &own, &mut table).0);
        assert_eq!(json!(depot.items), json!({"30012": 4, "3302": 9, "3303": 2}));
        assert!(depot.synced_at.is_some() && depot.synced_at >= at);
        // The crafts that follow it move the stock it gave.
        let craft = extra("MaaCPFSLine", "Custom", json!({"level": "INFO", "text": "…", "crafted": {"item": "3303", "units": 1, "depth": 0}}));
        assert!(depot.message(20003, &craft, &mut table).0);
        assert_eq!(json!(depot.items), json!({"30012": 4, "3302": 6, "3303": 3}));
        let (again, _) = Depot::load(folder.path().join("depot.json"));
        assert_eq!(again.items, depot.items);
        // An empty one is a failed scan, and a scan of any other task is not taken.
        for (chain, data) in [("Custom", "{}"), ("OperProgress", "{\"30012\": 1}")] {
            assert!(!depot.message(20003, &extra("DepotInfo", chain, json!({"done": true, "data": data})), &mut table).0, "{chain}");
        }
        assert_eq!(depot.items["30012"], 4);
    }

    #[test]
    fn reached_goals_leave_the_plans() {
        let detail = |details: Value| extra("OperProgressDetail", "OperProgress", details);
        let reached = |plans: Value, details: Value| plans_left(&plans, reached_goal(20003, &detail(details)).unwrap());
        let plan = json!({"role": "Warrior", "name": "陈", "elite": 2, "skill_level": 7, "skill_mastery": [0, 3, 3]});
        let other = json!({"role": "Caster", "name": "艾雅法拉", "elite": 2});
        let list = json!([other, plan]);
        assert_eq!(reached(list.clone(), json!({"role": "Warrior", "name": "陈", "result": "Success", "elite": 2})), Some(json!([other, {"role": "Warrior", "name": "陈", "skill_level": 7, "skill_mastery": [0, 3, 3]}])));
        assert_eq!(reached(list.clone(), json!({"role": "Warrior", "name": "陈", "result": "Success", "skill_mastery": [0, 0, 3]})), Some(json!([other, {"role": "Warrior", "name": "陈", "elite": 2, "skill_level": 7, "skill_mastery": [0, 3, 0]}])));
        // An earlier level in training, a lower goal than the one in the list now, somebody else.
        for details in [
            json!({"role": "Warrior", "name": "陈", "result": "Success", "skill_mastery": [0, 0, 2]}),
            json!({"role": "Warrior", "name": "陈", "result": "Success", "elite": 1}),
            json!({"role": "Guard", "name": "年", "result": "Success", "elite": 2}),
            json!({"role": "Caster", "name": "陈", "result": "Success", "elite": 2}),
        ] {
            assert_eq!(reached(list.clone(), details.clone()), None, "{details}");
        }
        // The last goal: the operator goes, in every entry; without a class, and in other letter case, as MaaCore reads it.
        let twice = json!([{"name": "陈", "elite": 1}, {"role": "WARRIOR", "name": "陈", "elite": 2, "skill_mastery": [0, 0, 0]}, {"name": "陈", "skill_mastery": [1, 0, 0]}, {"name": "陈"}, "text"]);
        assert_eq!(reached(twice, json!({"role": "Warrior", "name": "陈", "result": "Success", "elite": 2})), Some(json!([{"name": "陈", "skill_mastery": [1, 0, 0]}, {"name": "陈"}, "text"])));
        assert_eq!(reached(json!([{"name": "陈", "skill_mastery": [0, 0, 3]}]), json!({"role": "Warrior", "name": "陈", "result": "Success", "skill_mastery": [0, 0, 3]})), Some(json!([])));
        assert!(reached_goal(20003, &detail(json!({"role": "Warrior", "name": "陈", "result": "Failed", "result_detail": "ResourceInsufficient"}))).is_none());
        assert!(reached_goal(20003, &extra("OperProgressSummary", "OperProgress", json!({"success": 1}))).is_none());
    }

    #[test]
    fn base_shifts_take_turns() {
        assert_eq!(base_shift(&json!({"mode": 10000, "filename": "a.json", "plan_index": 2})), Some(BaseShift { filename: "a.json".into(), plan_index: 2 }));
        assert_eq!(base_shift(&json!({"mode": 10000, "filename": "a.json"})).unwrap().plan_index, 0);
        assert!(base_shift(&json!({"mode": 0, "filename": "a.json"})).is_none());
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("infrast")).unwrap();
        let text = "\u{feff}{\n// two shifts\n\"plans\": [{\"name\": \"早  班\"}, /* the other */ {\"name\": \"a // b\"}, {}]}";
        std::fs::write(folder.path().join("infrast/a.json"), text).unwrap();
        let line = |index| match next_plan(&folder.path().join("infrast/a.json"), &BaseShift { filename: "a.json".into(), plan_index: index }) {
            Move::To { index, line } => format!("{index} {line}"),
            Move::Warn(text) => text,
            Move::Nothing => "nothing".into(),
        };
        assert_eq!(line(0), "1 base plan: 早 班 is in place; the next base shift uses a // b (plan 1)");
        assert_eq!(line(2), "0 base plan: plan 2 is in place; the next base shift uses 早 班 (plan 0)");
        assert_eq!(line(3), "nothing");
        assert!(line(0).starts_with('1'));
        let missing = next_plan(&folder.path().join("infrast/b.json"), &BaseShift { filename: "b.json".into(), plan_index: 0 });
        assert!(
            matches!(&missing, Move::Warn(text) if text.ends_with("b.json (No such file or directory); plan_index stays at 0") || cfg!(windows)),
            "{}",
            match missing {
                Move::Warn(text) => text,
                _ => String::new(),
            }
        );
        let mut facts = RunFacts::default();
        facts.appended.insert(5, "inf".into());
        facts.shifts.insert("inf".into(), BaseShift { filename: "a.json".into(), plan_index: 0 });
        assert_eq!(facts.completed_shift(10002, &json!({"taskchain": "Infrast", "taskid": 5})).unwrap().0, "inf");
        assert!(facts.completed_shift(10001, &json!({"taskchain": "Infrast", "taskid": 5})).is_none());
    }
}

// The recruitment permits ------------------------------------------------------------------------------------------

pub const PERMITS_VERSION: i64 = 1;
const MAX_PERMITS: i64 = 99999;
const MIN_SCORE: f64 = 0.9;
const SUB_TASK_START: i32 = 20001;
const CHAIN_ENDS: [i32; 3] = [10000, 10002, 10004];

/// How many 招聘许可 the account has (maa-webui DESIGN 9.7), from `permits.json`.
pub struct Permits {
    path: PathBuf,
    pub count: Option<i64>,
    pub at: Option<String>,
}

impl Permits {
    pub fn load(path: PathBuf) -> (Self, Option<String>) {
        let mut permits = Self { path, count: None, at: None };
        let stored = match doc::read_json(&permits.path) {
            Ok(stored) => stored,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (permits, None),
            Err(error) => return (permits, Some(format!("permits.json cannot be read ({error}); no recruitment permits until the next Recruit task reads them"))),
        };
        match (doc::whole(&stored["version"]), doc::whole(&stored["count"]), stored["at"].as_str()) {
            (Some(PERMITS_VERSION), Some(count), Some(at)) if (0..=MAX_PERMITS).contains(&count) && !at.is_empty() => {
                permits.count = Some(count);
                permits.at = Some(at.to_owned());
                (permits, None)
            }
            _ => (permits, Some("permits.json is not valid; no recruitment permits until the next Recruit task reads them".into())),
        }
    }

    pub fn doc(&self) -> Value {
        json!({"count": self.count, "at": self.at})
    }

    /// A new number: whether it changed, and a warning when it could not be written.
    pub fn set(&mut self, count: i64, at: String) -> (bool, Option<String>) {
        if self.count == Some(count) && self.at.as_deref() == Some(at.as_str()) {
            return (false, None);
        }
        self.count = Some(count);
        self.at = Some(at);
        let written = doc::write_json(&self.path, &json!({"version": PERMITS_VERSION, "count": self.count, "at": self.at}));
        (true, written.err().map(|error| format!("cannot write permits.json: {error}")))
    }
}

/// A number as the page shows it, read for sure: no sign, no leading zero, at most five digits, score at least 0.9.
fn reading_of(result: &Value) -> Option<i64> {
    let text = result["text"].as_str()?;
    let score = result["score"].as_f64().filter(|_| !result["score"].is_boolean())?;
    let well_formed = !text.is_empty() && text.len() <= 5 && text.bytes().all(|byte| byte.is_ascii_digit()) && (text == "0" || !text.starts_with('0'));
    (well_formed && score >= MIN_SCORE).then(|| text.parse().ok()).flatten()
}

#[derive(Default, Clone)]
struct Chain {
    reading: Option<i64>,
    taps: i64,
    at: Option<String>,
    ended: bool,
    order: u64,
}

/// The Recruit chains of one run that reads the permits: each one's last reading and the recruitments confirmed after it.
#[derive(Default)]
pub struct PermitWatch {
    chains: HashMap<i64, Chain>,
    readings: u64,
}

impl PermitWatch {
    /// A callback. Returns true when a chain has ended, so the number can be taken.
    pub fn message(&mut self, code: i32, details: &Value) -> bool {
        if details["taskchain"] != "Recruit" {
            return false;
        }
        let Some(task) = details["taskid"].as_i64() else {
            return false;
        };
        if code == 10001 {
            self.chains.insert(task, Chain::default());
            return false;
        }
        let chain = self.chains.entry(task).or_default();
        if CHAIN_ENDS.contains(&code) {
            chain.ended = true;
            if chain.reading.is_some() {
                chain.at = Some(now_iso());
            }
            return true;
        }
        if code != SUB_TASK_START {
            return false;
        }
        match details["details"]["task"].as_str() {
            // A retried Recruit task reads the page again; a reading that is not one for sure changes nothing.
            Some(super::generated::PERMITS_COUNT) => {
                if let Some(number) = reading_of(&details["details"]["result"]) {
                    self.readings += 1;
                    *chain = Chain { reading: Some(number), taps: 0, at: Some(now_iso()), ended: false, order: self.readings };
                }
            }
            Some(super::generated::RECRUIT_CONFIRM) if chain.reading.is_some() => {
                chain.taps += 1;
                chain.at = Some(now_iso());
            }
            _ => {}
        }
        false
    }

    /// The permits after the chain with the latest reading: the reading less the recruitments confirmed after it, never
    /// below 0, and when. Before the run's end (`last` false) only chains that have ended count.
    pub fn result(&self, last: bool) -> Option<(i64, String)> {
        let chain = self.chains.values().filter(|chain| chain.reading.is_some() && chain.at.is_some() && (chain.ended || last)).max_by_key(|chain| chain.order)?;
        Some(((chain.reading? - chain.taps).max(0), chain.at.clone()?))
    }
}

#[cfg(test)]
mod permit_tests {
    use super::*;

    fn sub(task: &str, result: Value) -> Value {
        json!({"taskchain": "Recruit", "taskid": 6, "subtask": "ProcessTask", "details": {"task": task, "result": result}})
    }

    #[test]
    fn a_reading_less_the_recruitments_after_it() {
        let mut watch = PermitWatch::default();
        let chain = json!({"taskchain": "Recruit", "taskid": 6});
        watch.message(10001, &chain);
        watch.message(20001, &sub("MaaCPFSPermitsCount", json!({"text": "1630", "score": 0.94})));
        watch.message(20001, &sub("RecruitConfirm", Value::Null));
        watch.message(20001, &sub("RecruitConfirm", Value::Null));
        assert!(watch.result(false).is_none(), "the chain has not ended");
        assert_eq!(watch.result(true).unwrap().0, 1628);
        assert!(watch.message(10002, &chain));
        assert_eq!(watch.result(false).unwrap().0, 1628);
        watch.message(20001, &sub("MaaCPFSPermitsCount", json!({"text": "07", "score": 0.99})));
        assert_eq!(watch.result(true).unwrap().0, 1628, "07 is not a number as the page shows it");
        assert_eq!(reading_of(&json!({"text": "12", "score": 0.5})), None);
        assert_eq!(reading_of(&json!({"text": "0", "score": 0.95})), Some(0));
    }

    #[test]
    fn permits_json() {
        let folder = tempfile::tempdir().unwrap();
        let (mut permits, warning) = Permits::load(folder.path().join("permits.json"));
        assert!(warning.is_none() && permits.count.is_none());
        assert!(permits.set(12, "2026-12-22T10:00:00+08:00".into()).0);
        assert!(!permits.set(12, "2026-12-22T10:00:00+08:00".into()).0);
        let (again, _) = Permits::load(folder.path().join("permits.json"));
        assert_eq!(again.doc(), json!({"count": 12, "at": "2026-12-22T10:00:00+08:00"}));
    }
}
