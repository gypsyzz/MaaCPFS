//! The 精英 stage of an operator's requirement in a 作业, completed before MaaCore reads it (logic sheet B37, B38).
//!
//! MaaCore compares the level on an operator's card only when the 作业 also names the 精英 stage: with a level alone
//! every card passes, and a stage written lower than the skill needs makes it refuse the whole 作业. MAA's GUI
//! completes the stage from the skill, the mastery and the module before it hands a 作业 over
//! (`CopilotViewModel.ParseCopilotAsync`); this does the same, and takes the level into account as well, by the level
//! caps of the operator's rarity.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::{doc, resource};
use crate::prepare::Installation;

/// MaaCore's one operator below six stars with a third skill.
const THIRD_SKILL: &str = "char_002_amiya";
const PROFESSIONS: [&str; 8] = ["WARRIOR", "PIONEER", "MEDIC", "TANK", "SNIPER", "CASTER", "SUPPORT", "SPECIAL"];

/// What the installed resource says of an operator's name: the rarity, and whether the third skill is theirs anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub rarity: i64,
    pub third_skill: bool,
}

/// By the name a 作业 uses (the Chinese one, as MaaCore looks it up): of the operators of that name the highest rarity.
pub type Rarities = HashMap<String, Known>;

/// The operators of the installed battle_data.json; empty without one.
pub fn rarities(installation: Option<&Installation>) -> Rarities {
    let files: Vec<_> = installation.map(resource::dirs).unwrap_or_default().iter().map(|folder| folder.join("battle_data.json")).collect();
    let data = files.iter().rev().find_map(|file| doc::read_json(file).ok()).unwrap_or(Value::Null);
    from_chars(&data["chars"])
}

fn from_chars(chars: &Value) -> Rarities {
    let mut found = Rarities::new();
    for (id, character) in chars.as_object().into_iter().flatten() {
        let (Some(name), Some(rarity)) = (character["name"].as_str().filter(|name| !name.is_empty()), doc::whole(&character["rarity"]).filter(|rarity| (1..=6).contains(rarity))) else { continue };
        if !character["profession"].as_str().is_some_and(|profession| PROFESSIONS.contains(&profession.to_uppercase().as_str())) {
            continue;
        }
        let entry = found.entry(name.to_owned()).or_insert(Known { rarity, third_skill: false });
        entry.rarity = entry.rarity.max(rarity);
        entry.third_skill |= id == THIRD_SKILL;
    }
    found
}

/// The highest level of 精英 0 and of 精英 1 for a rarity.
fn caps(rarity: i64) -> (i64, i64) {
    match rarity {
        6 => (50, 80),
        5 => (50, 70),
        4 => (45, 60),
        3 => (40, 55),
        _ => (30, 30),
    }
}

/// The lowest 精英 stage at which a level exists. An operator the resource does not know: the two levels that say it
/// for every rarity.
fn stage_of_level(level: i64, known: Option<Known>) -> i64 {
    match known {
        Some(Known { rarity, .. }) => {
            let (zero, one) = caps(rarity);
            if rarity >= 4 && level > one {
                2
            } else if rarity >= 3 && level > zero {
                1
            } else {
                0
            }
        }
        None if level > 80 => 2,
        None if level > 50 => 1,
        None => 0,
    }
}

/// The 精英 stage the rest of an operator's row needs: the skill (2 needs 精英 1, 3 needs 精英 2; one the rarity cannot
/// have counts for nothing, as MaaCore drops it), the skill level (5 to 7 need 精英 1, a mastery 精英 2), a module
/// (精英 2) and the level.
fn needed(skill: i64, requirements: Option<&Map<String, Value>>, known: Option<Known>) -> i64 {
    let skill = match (skill, known) {
        (3, Some(Known { rarity, third_skill })) if rarity < 6 && !third_skill => 0,
        (2, Some(Known { rarity, .. })) if rarity < 4 => 0,
        (1, Some(Known { rarity, .. })) if rarity < 3 => 0,
        (1..=3, _) => skill,
        _ => 0,
    };
    let number = |key: &str| requirements.and_then(|requirements| requirements.get(key)).and_then(doc::whole).unwrap_or(0);
    let mastery = match number("skill_level") {
        level if level > 7 => 2,
        level if level > 4 => 1,
        _ => 0,
    };
    let module = if number("module") > 0 { 2 } else { 0 };
    (skill - 1).max(mastery).max(module).max(stage_of_level(number("level"), known))
}

/// One operator's row. The stage is only ever raised. Gives the stage when the change is worth a word: a level that
/// is compared from now on, or a written stage that was too low; not the stage that only says what the skill says.
fn complete_row(row: &mut Value, known: &Rarities) -> Option<(String, i64)> {
    let row = row.as_object_mut()?;
    let name = row.get("name")?.as_str()?.to_owned();
    let skill = row.get("skill").and_then(doc::whole).unwrap_or(0);
    let known = known.get(&name).copied();
    match row.get_mut("requirements") {
        Some(Value::Object(requirements)) => {
            let need = needed(skill, Some(&*requirements), known);
            let written = requirements.get("elite").and_then(doc::whole);
            if need == 0 || written.is_some_and(|written| written >= need) {
                return None;
            }
            let level = requirements.get("level").and_then(doc::whole).unwrap_or(0) > 0;
            requirements.insert("elite".into(), json!(need));
            (written.is_some() || level).then_some((name, need))
        }
        None | Some(Value::Null) => {
            let need = needed(skill, None, known);
            if need > 0 {
                row.insert("requirements".into(), json!({"elite": need}));
            }
            None
        }
        // Not what a 作业 holds there: MaaCore's to judge.
        Some(_) => None,
    }
}

/// Completes every operator's requirement of a 作业, the single ones and those of its groups. Gives, for the log, the
/// operators whose check changed, each with its 精英 stage.
pub fn complete(content: &mut Map<String, Value>, known: &Rarities) -> Vec<(String, i64)> {
    let mut changed = Vec::new();
    let mut rows = |items: Option<&mut Value>| {
        for row in items.and_then(Value::as_array_mut).into_iter().flatten() {
            changed.extend(complete_row(row, known));
        }
    };
    rows(content.get_mut("opers"));
    for group in content.get_mut("groups").and_then(Value::as_array_mut).into_iter().flatten() {
        rows(group.get_mut("opers"));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Rarities {
        from_chars(&json!({
            "char_1035_wisdel": {"name": "维什戴尔", "profession": "SNIPER", "rarity": 6},
            "char_002_amiya": {"name": "阿米娅", "profession": "CASTER", "rarity": 5},
            "char_1001_amiya2": {"name": "阿米娅", "profession": "WARRIOR", "rarity": 5},
            "trap_627_xb2amy": {"name": "阿米娅", "profession": "TRAP", "rarity": 1},
            "char_215_mantic": {"name": "狮蝎", "profession": "SPECIAL", "rarity": 5},
            "trap_470_tmantic": {"name": "狮蝎", "profession": "TRAP", "rarity": 1},
            "char_159_peacok": {"name": "断罪者", "profession": "WARRIOR", "rarity": 4},
            "char_505_rcast": {"name": "预备干员-术师", "profession": "CASTER", "rarity": 3},
            "char_604_ccast": {"name": "预备干员-术师", "profession": "CASTER", "rarity": 4},
            "char_123_fang": {"name": "芬", "profession": "PIONEER", "rarity": 3},
            "char_285_medic2": {"name": "Lancet-2", "profession": "MEDIC", "rarity": 1},
            "token_10000_silent_healrb": {"name": "医疗探机", "profession": "TOKEN", "rarity": 5},
            "char_000_bad": {"name": "", "profession": "CASTER", "rarity": 6},
        }))
    }

    /// The requirement an operator's row has afterwards, and what the log is told.
    fn after(row: Value) -> (Value, Vec<(String, i64)>) {
        let mut content = json!({"opers": [row]}).as_object().unwrap().clone();
        let changed = complete(&mut content, &known());
        (content["opers"][0].get("requirements").cloned().unwrap_or(Value::Null), changed)
    }

    #[test]
    fn the_operators_of_the_resource() {
        let known = known();
        assert_eq!(known["维什戴尔"], Known { rarity: 6, third_skill: false });
        assert_eq!(known["阿米娅"], Known { rarity: 5, third_skill: true });
        assert_eq!(known["狮蝎"], Known { rarity: 5, third_skill: false }, "the trap of the same name is no operator");
        assert_eq!(known["预备干员-术师"].rarity, 4, "the highest of a name, as MaaCore takes it");
        assert!(!known.contains_key("医疗探机") && !known.contains_key(""));
        assert!(rarities(None).is_empty());
    }

    #[test]
    fn a_level_alone_gets_its_stage() {
        // The case of the report: level 90 without a stage, so MaaCore compared no level at all.
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"level": 90}})), (json!({"level": 90, "elite": 2}), vec![("维什戴尔".into(), 2)]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 3, "requirements": {"level": 90, "skill_level": 10, "module": 1}})).0["elite"], 2);
        // By the caps of the rarity: 80 is 精英 2 for five stars and 精英 1 for six.
        assert_eq!(after(json!({"name": "狮蝎", "skill": 1, "requirements": {"level": 80}})).0["elite"], 2);
        assert_eq!(after(json!({"name": "狮蝎", "skill": 1, "requirements": {"level": 70}})).0["elite"], 1);
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"level": 80}})).0["elite"], 1);
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"level": 81}})).0["elite"], 2);
        assert_eq!(after(json!({"name": "断罪者", "skill": 1, "requirements": {"level": 61}})).0["elite"], 2);
        assert_eq!(after(json!({"name": "断罪者", "skill": 1, "requirements": {"level": 46}})).0["elite"], 1);
        assert_eq!(after(json!({"name": "芬", "skill": 1, "requirements": {"level": 55}})).0["elite"], 1, "three stars have no 精英 2");
        // A level that 精英 0 has asks for no stage, and nothing is written.
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"level": 50}})), (json!({"level": 50}), vec![]));
        assert_eq!(after(json!({"name": "Lancet-2", "requirements": {"level": 30}})), (json!({"level": 30}), vec![]));
        // An operator the resource does not know: 81 and 51, which hold for every rarity.
        assert_eq!(after(json!({"name": "新干员", "skill": 1, "requirements": {"level": 81}})).0["elite"], 2);
        assert_eq!(after(json!({"name": "新干员", "skill": 1, "requirements": {"level": 80}})).0["elite"], 1);
        assert_eq!(after(json!({"name": "新干员", "skill": 1, "requirements": {"level": 50}})).0.get("elite"), None);
    }

    #[test]
    fn a_written_stage_is_raised_and_never_lowered() {
        // MaaCore refuses a 作业 whose stage is below what the skill, the mastery or the module needs.
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 3, "requirements": {"elite": 1, "level": 60, "skill_level": 7, "module": -1}})), (json!({"elite": 2, "level": 60, "skill_level": 7, "module": -1}), vec![("维什戴尔".into(), 2)]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"elite": 0, "module": 2}})).0["elite"], 2);
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"elite": 0, "skill_level": 7}})).0["elite"], 1);
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1, "requirements": {"elite": 1, "level": 90}})).0["elite"], 2, "精英 1 ends at 80");
        // What is written and enough stays, a higher stage too.
        for requirements in [json!({"elite": 2, "level": 60}), json!({"elite": 2, "level": 90, "skill_level": 10, "module": 1, "potentiality": 1}), json!({"elite": 2}), json!({"elite": 1, "level": 80})] {
            assert_eq!(after(json!({"name": "维什戴尔", "skill": 2, "requirements": requirements.clone()})), (requirements, vec![]));
        }
    }

    #[test]
    fn the_stage_of_the_skill_is_filled_in_without_a_word() {
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 3})), (json!({"elite": 2}), vec![]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 2, "requirements": null})), (json!({"elite": 1}), vec![]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 2, "requirements": {"skill_level": 10}})), (json!({"skill_level": 10, "elite": 2}), vec![]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 1})), (Value::Null, vec![]));
        assert_eq!(after(json!({"name": "维什戴尔"})), (Value::Null, vec![]));
        // A skill the rarity cannot have counts for nothing, as MaaCore drops it before it works out the stage.
        assert_eq!(after(json!({"name": "狮蝎", "skill": 3})), (Value::Null, vec![]));
        assert_eq!(after(json!({"name": "芬", "skill": 2})), (Value::Null, vec![]));
        assert_eq!(after(json!({"name": "Lancet-2", "skill": 1})), (Value::Null, vec![]));
        assert_eq!(after(json!({"name": "阿米娅", "skill": 3})), (json!({"elite": 2}), vec![]), "the one third skill below six stars");
        assert_eq!(after(json!({"name": "新干员", "skill": 3})), (json!({"elite": 2}), vec![]));
        assert_eq!(after(json!({"name": "维什戴尔", "skill": 9})), (Value::Null, vec![]));
    }

    #[test]
    fn groups_too_and_odd_rows_are_left() {
        let mut content = json!({
            "opers": [{"name": "维什戴尔", "skill": 1, "requirements": "elite 2"}, {"skill": 3}, "x", {"name": 7}],
            "groups": [{"name": "输出", "opers": [{"name": "维什戴尔", "skill": 3, "requirements": {"level": 90}}, {"name": "狮蝎", "skill": 2, "requirements": {"elite": 2, "level": 60}}]}, {"name": "空"}, 3],
            "actions": [],
        })
        .as_object()
        .unwrap()
        .clone();
        let before = content.clone();
        assert_eq!(complete(&mut content, &known()), [("维什戴尔".to_owned(), 2)]);
        assert_eq!(content["groups"][0]["opers"][0]["requirements"], json!({"level": 90, "elite": 2}));
        assert_eq!((&content["opers"], &content["groups"][0]["opers"][1], &content["actions"]), (&before["opers"], &before["groups"][0]["opers"][1], &before["actions"]));
        let mut empty = Map::new();
        assert!(complete(&mut empty, &known()).is_empty() && empty.is_empty());
    }
}
