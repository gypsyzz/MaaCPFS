//! The credit store's names for 信用收支: MaaCore compares them with what the game shows, so they have to be in the language of
//! the game's client. The names our list offers are turned into it, and the operators the store sells are never bought,
//! both as in MAA's GUI (`MallTaskUserControlModel.cs`, `Mall.*Default` of its texts), which names the operators nowhere.

use serde_json::{Map, Value, json};

/// The columns: Simplified Chinese, English, Japanese, Korean, Traditional Chinese.
const ITEMS: &[[&str; 5]] = &[
    ["招聘许可", "Recruitment Permit", "求人票", "모집 허가증", "招聘許可"],
    ["龙门币", "LMD", "龍門幣", "용문폐", "龍門幣"],
    ["碳", "Carbon", "炭素材", "카본", "碳"],
    ["家具", "Furniture Part", "家具", "가구 부품", "傢俱"],
    ["加急许可", "Expedited Plan", "緊急招集票", "즉시 완료 허가증", "加急許可"],
];
const OPERATORS: [[&str; 5]; 3] = [["讯使", "Courier", "クーリエ", "쿠리어", "訊使"], ["嘉维尔", "Gavial", "ガヴィル", "가비알", "嘉維爾"], ["坚雷", "Dur-nar", "ジュナー", "듀나", "堅雷"]];

fn column(client_type: &str) -> usize {
    match client_type {
        "YoStarEN" => 1,
        "YoStarJP" => 2,
        "YoStarKR" => 3,
        "txwy" => 4,
        _ => 0,
    }
}

/// The params of a 信用收支 task as this client needs them. Names we do not know stay as they were typed.
pub fn localise(params: &mut Map<String, Value>, client_type: &str) {
    let column = column(client_type);
    let named = |name: &str| ITEMS.iter().chain(&OPERATORS).find(|names| names.contains(&name)).map_or_else(|| name.to_owned(), |names| names[column].to_owned());
    for key in ["buy_first", "blacklist"] {
        let Some(Value::Array(list)) = params.get_mut(key) else { continue };
        for name in list.iter_mut() {
            if let Some(text) = name.as_str() {
                *name = json!(named(text.trim()));
            }
        }
    }
    if params.get("shopping") == Some(&json!(false)) {
        return;
    }
    if let Value::Array(list) = params.entry("blacklist").or_insert_with(|| json!([])) {
        for names in &OPERATORS {
            if !list.iter().any(|name| name == names[column]) {
                list.push(json!(names[column]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn localised(params: Value, client_type: &str) -> Value {
        let mut params = params.as_object().unwrap().clone();
        localise(&mut params, client_type);
        Value::Object(params)
    }

    #[test]
    fn names_follow_the_client_and_operators_are_not_bought() {
        let params = json!({"buy_first": ["招聘许可", "自己写的"], "blacklist": ["碳", "Furniture Part", "讯使"], "shopping": true});
        assert_eq!(localised(params.clone(), "Bilibili"), json!({"buy_first": ["招聘许可", "自己写的"], "blacklist": ["碳", "家具", "讯使", "嘉维尔", "坚雷"], "shopping": true}));
        assert_eq!(localised(params, "YoStarJP"), json!({"buy_first": ["求人票", "自己写的"], "blacklist": ["炭素材", "家具", "クーリエ", "ガヴィル", "ジュナー"], "shopping": true}));
        assert_eq!(localised(json!({}), "YoStarEN"), json!({"blacklist": ["Courier", "Gavial", "Dur-nar"]}));
        assert_eq!(localised(json!({"shopping": false}), "Official"), json!({"shopping": false}));
    }
}
