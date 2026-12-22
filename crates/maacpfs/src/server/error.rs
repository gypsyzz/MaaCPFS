//! Errors of the HTTP API: `{"error": message, "field": path, "code": code, "vars": {...}}` with a 4xx or 5xx status,
//! as maa-webui answers them (its DESIGN section 8).

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
    /// The dot path of the offending value, for the page to mark the field.
    pub field: Option<String>,
    /// A cause the page shows in its own words.
    pub code: Option<String>,
    pub vars: Option<Box<Map<String, Value>>>,
    /// More keys at the top of the body (a refusal that names the game day).
    pub extra: Option<Box<Map<String, Value>>>,
}

impl ApiError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), field: None, code: None, vars: None, extra: None }
    }

    /// A document failed validation (400), with the dot path of the value.
    pub fn invalid(message: impl Into<String>, field: impl Into<String>) -> Self {
        Self::new(400, message).field(field)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(409, message)
    }

    pub fn field(mut self, field: impl Into<String>) -> Self {
        let field = field.into();
        self.field = if field.is_empty() { None } else { Some(field) };
        self
    }

    /// A key beside `error` at the top of the answer (`retry_in`, `weekday`, …).
    pub fn extra(mut self, key: &str, value: Value) -> Self {
        self.extra.get_or_insert_with(Default::default).insert(key.to_owned(), value);
        self
    }

    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn body(&self) -> Value {
        let mut body = json!({"error": self.message});
        if let Some(field) = &self.field {
            body["field"] = json!(field);
        }
        if let Some(code) = &self.code {
            body["code"] = json!(code);
        }
        if let Some(vars) = &self.vars {
            body["vars"] = Value::Object((**vars).clone());
        }
        for (key, value) in self.extra.iter().flat_map(|extra| extra.iter()) {
            body[key] = value.clone();
        }
        body
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.field {
            Some(field) => write!(f, "{} (at {field})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ApiError {}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, axum::Json(self.body())).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_carries_only_what_is_set() {
        assert_eq!(ApiError::new(500, "broken").body(), json!({"error": "broken"}));
        assert_eq!(ApiError::invalid("must be a string", "connection.address").body(), json!({"error": "must be a string", "field": "connection.address"}));
        assert_eq!(ApiError::conflict("taken").code("name_taken").body(), json!({"error": "taken", "code": "name_taken"}));
    }
}
