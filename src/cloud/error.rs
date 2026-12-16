//! Error type shared by every cloud operation.

use std::fmt;

/// Error returned by all network-facing cloud helpers.
///
/// The message is extracted from PostgREST / GoTrue JSON error bodies
/// (`message`, `error_description`, `msg`, `error`, plus `hint`) when available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudError {
    pub message: String,
}

impl CloudError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Builds a readable error from a non-2xx HTTP response body.
    pub(crate) fn from_response(status: u16, body: &str) -> Self {
        let trimmed = body.trim();

        if !trimmed.is_empty() {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if let Some(obj) = value.as_object() {
                    let primary = ["message", "error_description", "msg", "error"]
                        .iter()
                        .find_map(|key| obj.get(*key).and_then(value_to_nonempty_string));

                    let hint = obj.get("hint").and_then(value_to_nonempty_string);

                    if let Some(primary) = primary {
                        let message = match hint {
                            Some(hint) if !hint.eq_ignore_ascii_case(&primary) => {
                                format!("{primary} ({hint})")
                            }
                            _ => primary,
                        };
                        return Self::new(message);
                    }
                }
            }
        }

        if trimmed.is_empty() {
            Self::new(format!("Request failed with HTTP status {status}"))
        } else {
            Self::new(format!("HTTP {status}: {trimmed}"))
        }
    }
}

impl fmt::Display for CloudError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CloudError {}

impl From<serde_json::Error> for CloudError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(format!("Invalid JSON: {err}"))
    }
}

fn value_to_nonempty_string(value: &serde_json::Value) -> Option<String> {
    let text = match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Extracts the Postgres/PostgREST error code (`code` or `error_code`) from a body.
pub(crate) fn error_code_from_body(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    let obj = value.as_object()?;
    obj.get("code")
        .and_then(value_to_nonempty_string)
        .or_else(|| obj.get("error_code").and_then(value_to_nonempty_string))
}
