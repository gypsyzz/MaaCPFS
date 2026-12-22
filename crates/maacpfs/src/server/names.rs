//! Profile names and their folder names (slugs), as maa-webui's 添加用户 makes them (its DESIGN 12.5 and 12.6): a
//! display name of 1 to 40 printable characters; the slug from the name with its Chinese characters as pinyin without
//! tones (`ü` as `v`), in lower case with `-` for spaces, at most 32 characters; a taken slug gets the smallest number
//! from 2 that makes it free; a name with nothing left (kana, emoji) gets `user<N>`.
//!
//! maa-webui ran Python's pypinyin, which knows phrases; the `pinyin` crate reads each character alone, so a character
//! with several readings takes its first (重庆 gives `zhongqing`, not `chongqing`). For a folder name that does not
//! matter, and migrated profiles keep the slugs they have.

use pinyin::ToPinyin;

pub const MAX_NAME: usize = 40;
pub const MAX_SLUG: usize = 32;
/// Path segments of the server's own, never a profile's.
pub const RESERVED: &[&str] = &["api", "static", "assets", "login", "logout", "auth", "local"];

/// A slug: `[a-z0-9][a-z0-9_-]{0,31}`.
pub fn is_slug(text: &str) -> bool {
    let bytes = text.as_bytes();
    (1..=MAX_SLUG).contains(&bytes.len()) && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) && bytes.iter().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-')
}

/// Whether a character may stand in a display name: no control, format or separator character but the space (close to
/// Python's `str.isprintable`).
fn printable(character: char) -> bool {
    if character == ' ' {
        return true;
    }
    !(character.is_control() || character.is_whitespace() || matches!(character, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'))
}

/// A display name: without surrounding white space, 1 to 40 characters, all printable. None otherwise.
pub fn display_name(text: &str) -> Option<String> {
    let name = text.trim();
    let count = name.chars().count();
    ((1..=MAX_NAME).contains(&count) && name.chars().all(printable)).then(|| name.to_owned())
}

/// The name with its Chinese characters as pinyin without tones (`ü` as `v`), everything else as it is.
pub fn transliterate(name: &str) -> String {
    let mut out = String::new();
    for (character, reading) in name.chars().zip(name.to_pinyin()) {
        match reading {
            Some(reading) => out.push_str(&reading.plain().replace('ü', "v")),
            None => out.push(character),
        }
    }
    out
}

/// A slug from a display name: (slug, exact). Exact when the name in lower case, spaces as `-`, is a slug as it is;
/// else what is left after dropping the other characters (possibly nothing).
pub fn derive_slug(name: &str) -> (String, bool) {
    let lowered = name.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    if is_slug(&lowered) {
        return (lowered, true);
    }
    let mut rest = String::new();
    for character in lowered.chars() {
        let keep = character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_' || character == '-';
        let next = if keep { character } else { '-' };
        if next == '-' && rest.ends_with('-') {
            continue;
        }
        rest.push(next);
    }
    let trim = |text: &str| text.trim_matches(|character| character == '-' || character == '_').to_owned();
    let mut rest = trim(&rest);
    rest.truncate(MAX_SLUG);
    let rest = trim(&rest);
    (if is_slug(&rest) { rest } else { String::new() }, false)
}

/// The folder name of a new profile named `name`, not one of `taken` (compared in lower case) or reserved. `count` is the
/// number of profiles there are, for `user<N>`.
pub fn choose_slug(name: &str, taken: &[String], count: usize) -> String {
    let taken: Vec<String> = taken.iter().map(|slug| slug.to_lowercase()).chain(RESERVED.iter().map(|slug| (*slug).to_owned())).collect();
    let is_taken = |slug: &str| taken.iter().any(|other| other == slug);
    let base = derive_slug(&transliterate(name)).0;
    if base.is_empty() {
        let mut number = count + 1;
        while is_taken(&format!("user{number}")) {
            number += 1;
        }
        return format!("user{number}");
    }
    let mut slug = base.clone();
    let mut number = 1;
    while is_taken(&slug) {
        number += 1;
        let suffix = number.to_string();
        let mut head = base.clone();
        head.truncate(MAX_SLUG - suffix.len());
        slug = format!("{head}{suffix}");
    }
    slug
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_slugs_as_in_maa_webui() {
        // the examples of maa-webui's DESIGN 12.5
        assert_eq!(choose_slug("张三", &[], 0), "zhangsan");
        assert_eq!(choose_slug("吕布", &[], 0), "lvbu");
        assert_eq!(choose_slug("小明 A", &[], 0), "xiaoming-a");
        assert_eq!(choose_slug("张三", &["zhangsan".into()], 1), "zhangsan2");
        assert_eq!(choose_slug("张三", &["zhangsan".into(), "ZHANGSAN2".into()], 2), "zhangsan3");
        assert_eq!(choose_slug("かな", &["user2".into()], 1), "user3");
        assert_eq!(choose_slug("API", &[], 0), "api2");
        assert_eq!(choose_slug(&"a".repeat(40), &["a".repeat(32)], 1), format!("{}2", "a".repeat(31)));
        for (name, slug) in [("李四", "lisi"), ("王五", "wangwu"), ("小红", "xiaohong"), ("女", "nv"), ("绿", "lv")] {
            assert_eq!(choose_slug(name, &[], 0), slug);
        }
    }

    #[test]
    fn derived_slugs() {
        assert_eq!(derive_slug("Main"), ("main".into(), true));
        assert_eq!(derive_slug("  My  Phone "), ("my-phone".into(), true));
        assert_eq!(derive_slug("a.b!c"), ("a-b-c".into(), false));
        assert_eq!(derive_slug("--x__"), ("x".into(), false));
        assert_eq!(derive_slug("…"), (String::new(), false));
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name("  李四 "), Some("李四".into()));
        assert_eq!(display_name(""), None);
        assert_eq!(display_name("a\tb"), None);
        assert_eq!(display_name("a\u{200B}b"), None);
        assert_eq!(display_name(&"字".repeat(40)), Some("字".repeat(40)));
        assert_eq!(display_name(&"字".repeat(41)), None);
    }
}
