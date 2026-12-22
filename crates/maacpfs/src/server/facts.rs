//! What a run's callbacks tell beyond the log (SPEC 3.3), taken from MaaCore's JSON instead of maa-cli's output:
//! the depot stock (maa-webui DESIGN 9.4, `depot.py`) and the next base plan (9.6, `baseplan.py`).

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{doc, resource::ItemTable};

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

/// The stock: from `depot.json`, replaced by a finished scan, raised by drops, changed by crafts.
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
            Some("DepotInfo") if details["taskchain"] == "Depot" && details["details"]["done"] == true => self.scanned(&details["details"]),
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

/// The file as MaaCore gets it: an absolute path as it is, a relative one under the profile's `files/infrast/`.
pub fn plan_file(files: &Path, filename: &str) -> PathBuf {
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
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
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
pub fn next_plan(files: &Path, shift: &BaseShift) -> Move {
    let path = plan_file(files, &shift.filename);
    let plans = match read_plans(&path) {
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
        let task_id = i32::try_from(details["taskid"].as_i64()?).ok()?;
        let id = self.appended.get(&task_id)?;
        Some((id.clone(), self.shifts.get(id)?.clone()))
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

    #[test]
    fn base_shifts_take_turns() {
        assert_eq!(base_shift(&json!({"mode": 10000, "filename": "a.json", "plan_index": 2})), Some(BaseShift { filename: "a.json".into(), plan_index: 2 }));
        assert_eq!(base_shift(&json!({"mode": 10000, "filename": "a.json"})).unwrap().plan_index, 0);
        assert!(base_shift(&json!({"mode": 0, "filename": "a.json"})).is_none());
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("infrast")).unwrap();
        let text = "\u{feff}{\n// two shifts\n\"plans\": [{\"name\": \"早  班\"}, /* the other */ {\"name\": \"a // b\"}, {}]}";
        std::fs::write(folder.path().join("infrast/a.json"), text).unwrap();
        let line = |index| match next_plan(folder.path(), &BaseShift { filename: "a.json".into(), plan_index: index }) {
            Move::To { index, line } => format!("{index} {line}"),
            Move::Warn(text) => text,
            Move::Nothing => "nothing".into(),
        };
        assert_eq!(line(0), "1 base plan: 早 班 is in place; the next base shift uses a // b (plan 1)");
        assert_eq!(line(2), "0 base plan: plan 2 is in place; the next base shift uses 早 班 (plan 0)");
        assert_eq!(line(3), "nothing");
        assert!(line(0).starts_with('1'));
        let missing = next_plan(folder.path(), &BaseShift { filename: "b.json".into(), plan_index: 0 });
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
