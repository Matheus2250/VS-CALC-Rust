//! Blocking Supabase client core: persistent `ureq::Agent`, session storage and PostgREST helpers.

use std::io::Read;
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::Agent;

use crate::cloud::error::{error_code_from_body, CloudError};
use crate::cloud::query::{parse_content_range_total, PostgrestQuery};
use crate::cloud::types::{CloudConfig, Session};

/// Shown to the user; the technical cause only goes to stderr.
pub(super) const NETWORK_ERROR: &str = "Could not reach the server. Check your internet connection.";

pub(crate) const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const EXPORT_MAX_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

pub(crate) struct RawResponse {
    #[allow(dead_code)]
    pub status: u16,
    pub content_range: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ApiFailure {
    #[allow(dead_code)]
    pub status: u16,
    pub code: Option<String>,
    pub message: String,
}

impl ApiFailure {
    pub(crate) fn new(status: u16, code: Option<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub(crate) fn from_body(status: u16, body: &str) -> Self {
        Self {
            status,
            code: error_code_from_body(body),
            message: CloudError::from_response(status, body).message,
        }
    }

    pub(crate) fn network(message: impl Into<String>) -> Self {
        Self::new(0, None, message)
    }

    pub(crate) fn into_cloud_error(self) -> CloudError {
        CloudError::new(self.message)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthMode {
    /// Send `apikey` + `Authorization: Bearer <session token or anon key>` (PostgREST).
    Postgrest,
    /// Send only `apikey` (GoTrue public endpoints such as `/otp` and `/token`).
    AnonOnly,
    /// Send `apikey` + `Authorization: Bearer <session token>` (GoTrue `/user`, `/logout`).
    SessionOnly,
}

/// Blocking Supabase REST client (PostgREST + GoTrue auth).
pub struct CloudClient {
    config: CloudConfig,
    pub(crate) session: Option<Session>,
    agent: Agent,
}

impl CloudClient {
    pub fn new(config: CloudConfig) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(45))
            .build();
        Self {
            config,
            session: None,
            agent,
        }
    }

    pub fn with_session(config: CloudConfig, session: Option<Session>) -> Self {
        let mut client = Self::new(config);
        client.session = session;
        client
    }

    pub fn config(&self) -> &CloudConfig {
        &self.config
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn set_session(&mut self, session: Option<Session>) {
        self.session = session;
    }

    pub fn clear_session(&mut self) {
        self.session = None;
    }

    pub fn access_token(&self) -> Option<&str> {
        self.session
            .as_ref()
            .map(|session| session.access_token.as_str())
            .filter(|token| !token.is_empty())
    }

    pub fn user_id(&self) -> Option<&str> {
        self.session
            .as_ref()
            .map(|session| session.user_id.as_str())
            .filter(|id| !id.is_empty())
    }

    pub fn is_authenticated(&self) -> bool {
        self.user_id().is_some()
    }

    /// Returns the current session's user id or a friendly "not signed in" error.
    pub(crate) fn require_user_id(&self, message: &str) -> Result<String, CloudError> {
        self.user_id()
            .map(str::to_owned)
            .ok_or_else(|| CloudError::new(message))
    }

    pub(crate) fn require_session(&self, message: &str) -> Result<&Session, CloudError> {
        match self.session.as_ref() {
            Some(session) if !session.user_id.is_empty() && !session.access_token.is_empty() => {
                Ok(session)
            }
            _ => Err(CloudError::new(message)),
        }
    }

    /// Executes a raw request against the configured Supabase URL.
    ///
    /// `path_and_query` starts with `/`; a full `http(s)://` URL is also accepted.
    pub(crate) fn request_raw(
        &self,
        method: &str,
        path_and_query: &str,
        body: Option<&Value>,
        headers: &[(&str, &str)],
        auth_mode: AuthMode,
    ) -> Result<RawResponse, ApiFailure> {
        self.request_raw_with_limit(
            method,
            path_and_query,
            body,
            headers,
            auth_mode,
            MAX_RESPONSE_BYTES,
        )
    }

    fn request_raw_with_limit(
        &self,
        method: &str,
        path_and_query: &str,
        body: Option<&Value>,
        headers: &[(&str, &str)],
        auth_mode: AuthMode,
        max_response_bytes: usize,
    ) -> Result<RawResponse, ApiFailure> {
        let url = if path_and_query.starts_with("http://") || path_and_query.starts_with("https://")
        {
            path_and_query.to_owned()
        } else {
            let base = self.config.url.trim_end_matches('/');
            let path = if path_and_query.starts_with('/') {
                path_and_query
            } else {
                return Err(ApiFailure::network(format!(
                    "Invalid request path: {path_and_query}"
                )));
            };
            format!("{base}{path}")
        };

        let mut request = self.agent.request(method, &url);
        request = request.set("apikey", &self.config.anon_key);
        request = request.set("Accept", "application/json");

        match auth_mode {
            AuthMode::AnonOnly => {}
            AuthMode::Postgrest => {
                let token = self.access_token().unwrap_or(&self.config.anon_key);
                request = request.set("Authorization", &format!("Bearer {token}"));
            }
            AuthMode::SessionOnly => {
                let token = self
                    .access_token()
                    .ok_or_else(|| ApiFailure::new(401, None, "Not authenticated"))?;
                request = request.set("Authorization", &format!("Bearer {token}"));
            }
        }

        for (key, value) in headers {
            request = request.set(key, value);
        }

        let result = if let Some(body_value) = body {
            let text = serde_json::to_string(body_value).map_err(|err| {
                ApiFailure::network(format!("Could not encode request body: {err}"))
            })?;
            request = request.set("Content-Type", "application/json");
            request.send_string(&text)
        } else {
            request.call()
        };

        match result {
            Ok(response) => {
                let status = response.status();
                let content_range = response.header("Content-Range").map(str::to_owned);
                let body = read_response_body(response, max_response_bytes)
                    .map_err(ApiFailure::network)?;
                Ok(RawResponse {
                    status,
                    content_range,
                    body,
                })
            }
            Err(ureq::Error::Status(status, response)) => {
                let body = read_response_body(response, max_response_bytes).unwrap_or_default();
                Err(ApiFailure::from_body(status, &body))
            }
            Err(ureq::Error::Transport(transport)) => {
                eprintln!("network error: {:?}", transport.kind());
                Err(ApiFailure::network(NETWORK_ERROR.to_string()))
            }
        }
    }

    pub(crate) fn rest_request_raw(
        &self,
        method: &str,
        table: &str,
        query: &PostgrestQuery,
        body: Option<&Value>,
        headers: &[(&str, &str)],
    ) -> Result<RawResponse, ApiFailure> {
        self.rest_request_raw_with_limit(
            method,
            table,
            query,
            body,
            headers,
            MAX_RESPONSE_BYTES,
        )
    }

    pub(crate) fn rest_request_raw_with_limit(
        &self,
        method: &str,
        table: &str,
        query: &PostgrestQuery,
        body: Option<&Value>,
        headers: &[(&str, &str)],
        max_response_bytes: usize,
    ) -> Result<RawResponse, ApiFailure> {
        let path = query.build_path(table);
        self.request_raw_with_limit(
            method,
            &path,
            body,
            headers,
            AuthMode::Postgrest,
            max_response_bytes,
        )
    }

    pub(crate) fn rest_get_value(
        &self,
        table: &str,
        query: &PostgrestQuery,
        headers: &[(&str, &str)],
    ) -> Result<Value, CloudError> {
        self.rest_get_value_with_limit(table, query, headers, MAX_RESPONSE_BYTES)
    }

    pub(crate) fn rest_get_value_with_limit(
        &self,
        table: &str,
        query: &PostgrestQuery,
        headers: &[(&str, &str)],
        max_response_bytes: usize,
    ) -> Result<Value, CloudError> {
        let raw = self
            .rest_request_raw_with_limit("GET", table, query, None, headers, max_response_bytes)
            .map_err(ApiFailure::into_cloud_error)?;
        parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)
    }

    pub(crate) fn rest_get_with_count(
        &self,
        table: &str,
        query: &PostgrestQuery,
        headers: &[(&str, &str)],
    ) -> Result<(Value, Option<i64>), CloudError> {
        let raw = self
            .rest_request_raw("GET", table, query, None, headers)
            .map_err(ApiFailure::into_cloud_error)?;
        let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
        let total = raw
            .content_range
            .as_deref()
            .and_then(parse_content_range_total);
        Ok((value, total))
    }

    pub(crate) fn rest_get_maybe_single(
        &self,
        table: &str,
        query: &PostgrestQuery,
    ) -> Result<Option<Value>, CloudError> {
        self.rest_get_maybe_single_with_limit(table, query, MAX_RESPONSE_BYTES)
    }

    pub(crate) fn rest_get_maybe_single_with_limit(
        &self,
        table: &str,
        query: &PostgrestQuery,
        max_response_bytes: usize,
    ) -> Result<Option<Value>, CloudError> {
        let value = self.rest_get_value_with_limit(table, query, &[], max_response_bytes)?;
        match value {
            Value::Array(mut rows) => Ok(rows.drain(..).next()),
            Value::Null => Ok(None),
            Value::Object(_) => Ok(Some(value)),
            _ => Err(CloudError::new("Unexpected response from the server")),
        }
    }

    pub(crate) fn rest_send_value(
        &self,
        method: &str,
        table: &str,
        query: &PostgrestQuery,
        body: Option<&Value>,
        headers: &[(&str, &str)],
    ) -> Result<Value, CloudError> {
        let raw = self
            .rest_request_raw(method, table, query, body, headers)
            .map_err(ApiFailure::into_cloud_error)?;
        parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)
    }

    pub(crate) fn rest_send_raw(
        &self,
        method: &str,
        table: &str,
        query: &PostgrestQuery,
        body: Option<&Value>,
        headers: &[(&str, &str)],
    ) -> Result<RawResponse, ApiFailure> {
        self.rest_request_raw(method, table, query, body, headers)
    }

    pub(crate) fn rest_delete(
        &self,
        table: &str,
        query: &PostgrestQuery,
    ) -> Result<(), CloudError> {
        self.rest_send_value("DELETE", table, query, None, &[])
            .map(|_| ())
    }

    pub(crate) fn rest_rpc(&self, function: &str, args: &Value) -> Result<Value, CloudError> {
        let path = format!("/rest/v1/rpc/{function}");
        let raw = self
            .request_raw("POST", &path, Some(args), &[], AuthMode::Postgrest)
            .map_err(ApiFailure::into_cloud_error)?;
        parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)
    }

    /// Refreshes the session if it expires within `skew_seconds`.
    /// Returns `Ok(true)` when a refresh request was performed.
    pub fn ensure_fresh_session(&mut self, skew_seconds: i64) -> Result<bool, CloudError> {
        let should_refresh = match self.session.as_ref() {
            Some(session) => {
                !session.refresh_token.is_empty() && session.expires_at <= now_unix() + skew_seconds
            }
            None => false,
        };
        if should_refresh {
            self.refresh_session()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

fn read_limited_body<R: Read>(reader: R, max_bytes: usize) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut limited = reader.take((max_bytes as u64).saturating_add(1));
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Could not read response body: {err}"))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "Response body exceeds the {max_bytes} byte limit"
        ));
    }
    String::from_utf8(bytes).map_err(|err| format!("Could not decode response body: {err}"))
}

pub(crate) fn read_response_body(
    response: ureq::Response,
    max_bytes: usize,
) -> Result<String, String> {
    read_limited_body(response.into_reader(), max_bytes)
}

pub(crate) fn parse_json_body(body: &str) -> Result<Value, ApiFailure> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(trimmed)
        .map_err(|err| ApiFailure::network(format!("Invalid JSON response: {err}")))
}

pub(crate) fn parse_one<T: DeserializeOwned>(value: Value) -> Result<T, CloudError> {
    match value {
        Value::Array(mut rows) => {
            let first = rows
                .drain(..)
                .next()
                .ok_or_else(|| CloudError::new("No rows returned"))?;
            serde_json::from_value(first)
                .map_err(|err| CloudError::new(format!("Unexpected row shape: {err}")))
        }
        Value::Object(_) => serde_json::from_value(value)
            .map_err(|err| CloudError::new(format!("Unexpected row shape: {err}"))),
        Value::Null => Err(CloudError::new("No rows returned")),
        _ => Err(CloudError::new("Unexpected response from the server")),
    }
}

pub(crate) fn parse_list<T: DeserializeOwned>(value: Value) -> Result<Vec<T>, CloudError> {
    match value {
        Value::Array(rows) => rows
            .into_iter()
            .map(|row| {
                serde_json::from_value(row)
                    .map_err(|err| CloudError::new(format!("Unexpected row shape: {err}")))
            })
            .collect(),
        Value::Null => Ok(Vec::new()),
        Value::Object(_) => {
            let row = serde_json::from_value(value)
                .map_err(|err| CloudError::new(format!("Unexpected row shape: {err}")))?;
            Ok(vec![row])
        }
        _ => Err(CloudError::new("Unexpected response from the server")),
    }
}

pub(crate) fn now_unix() -> i64 {
    Utc::now().timestamp()
}

pub(crate) fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn limited_body_reads_within_limit_and_rejects_oversized() {
        assert_eq!(
            read_limited_body(Cursor::new("hello".as_bytes()), 5),
            Ok("hello".to_owned())
        );
        assert!(read_limited_body(Cursor::new("hello!".as_bytes()), 5).is_err());
        assert_eq!(
            read_limited_body(Cursor::new("héllo 😀 結果 İ".as_bytes()), 100),
            Ok("héllo 😀 結果 İ".to_owned())
        );
        assert!(EXPORT_MAX_RESPONSE_BYTES > MAX_RESPONSE_BYTES);
    }
}
