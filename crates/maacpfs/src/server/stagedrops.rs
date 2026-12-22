//! Normal drops of stages from the game's stage table (maa-webui DESIGN 6.4, its `stagedrops.py`), for the stages MAA's
//! data names no item for: a small extract of `stage_table.json` in `cache/stage_drops.json`. The table (about 20 MB)
//! is read in a background thread into only the fields needed. An attempt that fails, or does not find the wanted
//! stages, holds off the next one for 6 hours.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};

use super::doc;

/// The table is the Chinese server's: only these client types use it.
pub const CLIENT_TYPES: [&str; 2] = ["Official", "Bilibili"];
pub const DEFAULT_URLS: [&str; 2] = ["https://raw.githubusercontent.com/yuanyan3060/ArknightsGameResource/main/gamedata/excel/stage_table.json", "https://raw.githubusercontent.com/Kengxxiao/ArknightsGameData/master/zh_CN/gamedata/excel/stage_table.json"];
const RETRY_SECONDS: i64 = 6 * 3600;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CODES: usize = 20000;
const MAX_ITEMS: usize = 16;

pub type Drops = BTreeMap<String, Vec<String>>;

fn is_item_id(text: &str) -> bool {
    (1..=64).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub fn is_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    (1..=32).contains(&bytes.len()) && bytes[0].is_ascii_alphanumeric() && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
}

#[derive(Deserialize)]
struct Table {
    stages: HashMap<String, Stage>,
}

#[derive(Deserialize)]
struct Stage {
    #[serde(default)]
    code: Value,
    #[serde(default, rename = "stageDropInfo")]
    drop_info: Option<DropInfo>,
}

#[derive(Deserialize)]
struct DropInfo {
    #[serde(default, rename = "displayDetailRewards")]
    rewards: Option<Vec<Reward>>,
}

#[derive(Deserialize)]
struct Reward {
    #[serde(default, rename = "type")]
    kind: Value,
    #[serde(default)]
    id: Value,
    #[serde(default, rename = "dropType")]
    drop_type: Value,
}

/// A NORMAL drop: one source writes the enum's name, the other its number (2).
fn is_normal(drop_type: &Value) -> bool {
    drop_type == "NORMAL" || drop_type.as_i64() == Some(2) && !drop_type.is_f64()
}

fn normal_items(stage: &Stage) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for reward in stage.drop_info.as_ref().and_then(|info| info.rewards.as_ref()).into_iter().flatten() {
        if reward.kind != "MATERIAL" || !is_normal(&reward.drop_type) {
            continue;
        }
        if let Some(item) = reward.id.as_str().filter(|item| is_item_id(item))
            && !items.iter().any(|known| known == item)
        {
            items.push(item.to_owned());
        }
    }
    items.truncate(MAX_ITEMS);
    items
}

/// Stage code -> its normal material drops, `[]` for a code listed without one. Tough variants (`#f#`) are skipped; a
/// code of several stage ids whose listings with drops disagree gets `[]`.
pub fn extract(bytes: &[u8]) -> Result<Drops, String> {
    let table: Table = serde_json::from_slice(bytes).map_err(|_| "no `stages` object".to_owned())?;
    let mut listings: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for (stage_id, stage) in &table.stages {
        let Some(code) = stage.code.as_str().filter(|code| !stage_id.contains("#f#") && is_code(code)) else { continue };
        if !listings.contains_key(code) && listings.len() >= MAX_CODES {
            return Err(format!("more than {MAX_CODES} stage codes"));
        }
        let items = normal_items(stage);
        let found = listings.entry(code.to_owned()).or_default();
        if !items.is_empty() {
            found.push(items);
        }
    }
    let drops: Drops = listings
        .into_iter()
        .map(|(code, found)| {
            let mut sets: Vec<Vec<&String>> = found
                .iter()
                .map(|items| {
                    let mut set: Vec<&String> = items.iter().collect();
                    set.sort();
                    set
                })
                .collect();
            sets.dedup();
            let items = if sets.len() == 1 { found[0].clone() } else { Vec::new() };
            (code, items)
        })
        .collect();
    if !drops.values().any(|items| !items.is_empty()) {
        return Err("no stage with a normal material drop".into());
    }
    Ok(drops)
}

fn valid(value: &Value) -> Option<Drops> {
    let map = value.as_object().filter(|map| map.len() <= MAX_CODES)?;
    let mut drops = Drops::new();
    for (code, items) in map {
        let items = items.as_array().filter(|items| items.len() <= MAX_ITEMS && is_code(code))?;
        let items: Option<Vec<String>> = items.iter().map(|item| item.as_str().filter(|item| is_item_id(item)).map(str::to_owned)).collect();
        drops.insert(code.clone(), items?);
    }
    Some(drops)
}

fn score(drops: &Drops, wanted: &[String]) -> (usize, usize) {
    (wanted.iter().filter(|code| drops.contains_key(*code)).count(), drops.values().filter(|items| !items.is_empty()).count())
}

/// The extract and its fetching, for the whole server.
pub struct StageDrops {
    urls: Vec<String>,
    folder: PathBuf,
    busy: AtomicBool,
    blocked_until: Mutex<Option<Timestamp>>,
}

impl StageDrops {
    pub fn new(urls: Vec<String>, folder: PathBuf) -> Self {
        Self { urls, folder, busy: AtomicBool::new(false), blocked_until: Mutex::new(None) }
    }

    fn extract_path(&self) -> PathBuf {
        self.folder.join("stage_drops.json")
    }

    fn attempt_path(&self) -> PathBuf {
        self.folder.join("stage_drops_attempt.json")
    }

    /// The stored extract; empty when there is none.
    pub fn table(&self) -> Drops {
        doc::read_json(&self.extract_path()).ok().filter(|stored| stored["version"] == 1).and_then(|stored| valid(&stored["drops"])).unwrap_or_default()
    }

    /// Stages the extract does not list: fetch the table in the background, unless an attempt runs or the last one
    /// that failed is less than 6 hours ago. `done` is called when a new extract was written.
    pub fn want(self: &std::sync::Arc<Self>, codes: Vec<String>, done: impl FnOnce() + Send + 'static) {
        let mut wanted: Vec<String> = codes.into_iter().filter(|code| is_code(code)).collect();
        wanted.sort();
        wanted.dedup();
        let blocked = self.blocked_until.lock().expect("stage drops lock").is_some_and(|until| Timestamp::now() < until);
        if self.urls.is_empty() || wanted.is_empty() || blocked || self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = self.clone();
        std::thread::spawn(move || {
            if this.attempt(&wanted) {
                done();
            }
            this.busy.store(false, Ordering::SeqCst);
        });
    }

    fn block(&self, from: Timestamp) {
        *self.blocked_until.lock().expect("stage drops lock") = from.checked_add(jiff::SignedDuration::from_secs(RETRY_SECONDS)).ok();
    }

    /// One attempt; whether a new extract was written.
    fn attempt(&self, wanted: &[String]) -> bool {
        let old = self.table();
        if wanted.iter().all(|code| old.contains_key(code)) {
            return false;
        }
        let now = Timestamp::now();
        let last = doc::read_json(&self.attempt_path()).ok().and_then(|stored| Some((stored["at"].as_str()?.parse::<Timestamp>().ok()?, stored["ok"] == true)));
        if let Some((at, false)) = last
            && at <= now
            && now.duration_since(at).as_secs() < RETRY_SECONDS
        {
            self.block(at);
            return false;
        }
        let at = now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
        let _ = doc::write_json(&self.attempt_path(), &json!({"version": 1, "at": at, "ok": false}));
        let mut best: Option<((usize, usize), String, Drops)> = None;
        for url in &self.urls {
            let Ok(drops) = fetch(url) else { continue };
            let found = score(&drops, wanted);
            let complete = found.0 == wanted.len();
            if best.as_ref().is_none_or(|(known, _, _)| found > *known) {
                best = Some((found, url.clone(), drops));
            }
            if complete {
                break;
            }
        }
        let ok = best.as_ref().is_some_and(|(found, _, _)| found.0 == wanted.len());
        let written = match &best {
            Some((found, url, drops)) if *found >= score(&old, wanted) => doc::write_json(&self.extract_path(), &json!({"version": 1, "checked_at": at, "url": url, "drops": drops})).is_ok(),
            _ => false,
        };
        let _ = doc::write_json(&self.attempt_path(), &json!({"version": 1, "at": at, "ok": ok}));
        if !ok {
            self.block(now);
        }
        written
    }
}

fn fetch(url: &str) -> Result<Drops, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).build();
    let mut response = ureq::Agent::new_with_config(config).get(url).call().map_err(|error| error.to_string())?;
    let bytes = response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|error| error.to_string())?;
    extract(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_normal_material_drops_of_each_code() {
        let table = json!({"stages": {
            "main_01-07": {"code": "1-7", "stageDropInfo": {"displayDetailRewards": [{"type": "MATERIAL", "id": "30012", "dropType": 2}, {"type": "MATERIAL", "id": "30011", "dropType": "NORMAL"}, {"type": "FURN", "id": "x", "dropType": 2}, {"type": "MATERIAL", "id": "30012", "dropType": 2}]}},
            "main_01-07#f#": {"code": "1-7", "stageDropInfo": {"displayDetailRewards": [{"type": "MATERIAL", "id": "99999", "dropType": 2}]}},
            "story_01-07": {"code": "1-7"},
            "a": {"code": "X-1", "stageDropInfo": {"displayDetailRewards": [{"type": "MATERIAL", "id": "1", "dropType": 2}]}},
            "b": {"code": "X-1", "stageDropInfo": {"displayDetailRewards": [{"type": "MATERIAL", "id": "2", "dropType": 2}]}},
            "c": {"code": "TR-1"},
        }});
        let drops = extract(table.to_string().as_bytes()).unwrap();
        assert_eq!(drops["1-7"], ["30012", "30011"]);
        assert!(drops["X-1"].is_empty(), "listings that disagree");
        assert!(drops["TR-1"].is_empty());
        assert!(extract(br#"{"stages": {}}"#).is_err());
        assert!(extract(b"[]").is_err());
    }

    #[test]
    fn the_extract_is_read_back_and_checked() {
        let folder = tempfile::tempdir().unwrap();
        let drops = StageDrops::new(Vec::new(), folder.path().to_owned());
        assert!(drops.table().is_empty());
        doc::write_json(&folder.path().join("stage_drops.json"), &json!({"version": 1, "drops": {"1-7": ["30012"]}})).unwrap();
        assert_eq!(drops.table()["1-7"], ["30012"]);
        doc::write_json(&folder.path().join("stage_drops.json"), &json!({"version": 1, "drops": {"1-7": ["bad id!"]}})).unwrap();
        assert!(drops.table().is_empty());
    }
}
