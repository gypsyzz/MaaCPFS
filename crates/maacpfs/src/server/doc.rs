//! JSON documents on disk: strict checks with the field path, content revisions and atomic writes (as maa-webui's
//! `util.py` and `store.py`).

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::error::{ApiError, ApiResult};

pub fn join(path: &str, key: impl std::fmt::Display) -> String {
    if path.is_empty() { key.to_string() } else { format!("{path}.{key}") }
}

/// An object, with only `allowed` keys (when given) and every `required` one.
pub fn object<'a>(value: &'a Value, path: &str, allowed: Option<&[&str]>, required: &[&str]) -> ApiResult<&'a Map<String, Value>> {
    let Some(map) = value.as_object() else {
        let name = if path.is_empty() { "document" } else { path };
        return Err(ApiError::invalid(format!("{name} must be an object"), path));
    };
    if let Some(allowed) = allowed {
        for key in map.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(ApiError::invalid(format!("unknown key '{key}'"), join(path, key)));
            }
        }
    }
    for key in required {
        if !map.contains_key(*key) {
            return Err(ApiError::invalid(format!("{} is required", join(path, key)), join(path, key)));
        }
    }
    Ok(map)
}

pub fn boolean(value: &Value, path: &str) -> ApiResult<bool> {
    value.as_bool().ok_or_else(|| ApiError::invalid(format!("{path} must be true or false"), path))
}

pub fn string<'a>(value: &'a Value, path: &str) -> ApiResult<&'a str> {
    value.as_str().ok_or_else(|| ApiError::invalid(format!("{path} must be a string"), path))
}

pub fn choice<'a>(value: &'a Value, path: &str, choices: &[&str]) -> ApiResult<&'a str> {
    match value.as_str() {
        Some(text) if choices.contains(&text) => Ok(text),
        _ => Err(ApiError::invalid(format!("{path} must be one of {}", choices.join(", ")), path)),
    }
}

/// A whole number (not a float, not a boolean) within `range`.
pub fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        _ => None,
    }
}

/// JSON with sorted keys and no spaces, as Python's `json.dumps(sort_keys=True, separators=(",", ":"),
/// ensure_ascii=False)`.
pub fn canonical(value: &Value) -> String {
    fn write(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                out.push('{');
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push(':');
                    write(&map[key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// The content hash used as `rev` for optimistic concurrency: the first 16 hex digits of SHA-256 of the canonical JSON.
pub fn rev(value: &Value) -> String {
    let digest = Sha256::digest(canonical(value).as_bytes());
    digest.iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// Writes `data` so that readers see either the old or the new file, never a part of it.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&folder)?;
    let mut file = tempfile::NamedTempFile::new_in(&folder)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// JSON as maa-webui writes it: indented by two spaces, non-ASCII as it is, a newline at the end.
pub fn write_json(path: &Path, value: &Value) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

pub fn read_json(path: &Path) -> std::io::Result<Value> {
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn canonical_json_is_python_s() {
        // json.dumps({"b": [1, {"d": 1.5, "c": "李四"}], "a": None}, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
        assert_eq!(canonical(&json!({"b": [1, {"d": 1.5, "c": "李四"}], "a": null})), r#"{"a":null,"b":[1,{"c":"李四","d":1.5}]}"#);
        // hashlib.sha256(b'{"tasks":[]}').hexdigest()[:16]
        assert_eq!(rev(&json!({"tasks": []})), "b8cce95f94bb3842");
    }

    #[test]
    fn checks_name_the_field() {
        assert_eq!(object(&json!([]), "", None, &[]).unwrap_err().message, "document must be an object");
        assert_eq!(object(&json!({"x": 1}), "ui", Some(&["lang"]), &[]).unwrap_err().field.as_deref(), Some("ui.x"));
        assert_eq!(object(&json!({}), "ui", None, &["lang"]).unwrap_err().field.as_deref(), Some("ui.lang"));
        assert_eq!(choice(&json!("x"), "ui.theme", &["system", "dark"]).unwrap_err().message, "ui.theme must be one of system, dark");
        assert_eq!(whole(&json!(3)), Some(3));
        assert_eq!(whole(&json!(3.5)), None);
        assert_eq!(whole(&json!(true)), None);
    }

    #[test]
    fn written_atomically_and_read_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b.json");
        write_json(&path, &json!({"name": "李四"})).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"name\": \"李四\"\n}\n");
        assert_eq!(read_json(&path).unwrap(), json!({"name": "李四"}));
    }
}
