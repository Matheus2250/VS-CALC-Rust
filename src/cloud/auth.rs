//! GoTrue authentication endpoints (`/auth/v1`), session parsing and JWT decoding.

use base64::Engine as _;
use serde_json::{json, Value};
use url::form_urlencoded;

use crate::cloud::client::{now_unix, parse_json_body, ApiFailure, AuthMode, CloudClient};
use crate::cloud::error::CloudError;
use crate::cloud::query::encode_query_pairs;
use crate::cloud::types::{AuthUser, Session};

/// Redirect URL expected by the desktop paste flow for OAuth and magic links.
pub const OAUTH_REDIRECT: &str = "http://localhost:3000";

/// Decodes the payload (second segment) of a JWT without verifying its signature.
pub fn decode_jwt_payload(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload = parts.next()?;
    let payload = payload.trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn parse_redirect_params(raw: &str) -> Vec<(String, String)> {
    let raw = raw.trim();
    let (before_fragment, fragment) = match raw.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (raw, None),
    };

    let query = if let Some((_, query)) = before_fragment.split_once('?') {
        Some(query)
    } else if !before_fragment.contains("://") && !before_fragment.is_empty() {
        Some(before_fragment)
    } else {
        None
    };

    let mut params = Vec::new();
    if let Some(query) = query {
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            params.push((key.into_owned(), value.into_owned()));
        }
    }
    if let Some(fragment) = fragment {
        for (key, value) in form_urlencoded::parse(fragment.as_bytes()) {
            params.push((key.into_owned(), value.into_owned()));
        }
    }
    params
}

fn param_value<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn param_i64(params: &[(String, String)], key: &str) -> Option<i64> {
    param_value(params, key).and_then(|value| value.trim().parse::<i64>().ok())
}

fn nonempty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

impl CloudClient {
    /// POST `/auth/v1/otp` — sends a magic link / OTP email.
    pub fn sign_in_with_otp(&self, email: &str) -> Result<(), CloudError> {
        self.sign_in_with_otp_redirect(email, Some(OAUTH_REDIRECT))
    }

    /// POST `/auth/v1/otp?redirect_to=...` — magic link with an explicit redirect URL.
    pub fn sign_in_with_otp_redirect(
        &self,
        email: &str,
        redirect_to: Option<&str>,
    ) -> Result<(), CloudError> {
        let body = json!({ "email": email, "create_user": true });
        let path = match redirect_to.filter(|value| !value.is_empty()) {
            Some(redirect) => format!(
                "/auth/v1/otp?{}",
                encode_query_pairs(&[("redirect_to", redirect)])
            ),
            None => "/auth/v1/otp".to_owned(),
        };
        self.request_raw("POST", &path, Some(&body), &[], AuthMode::AnonOnly)
            .map_err(ApiFailure::into_cloud_error)?;
        Ok(())
    }

    /// POST `/auth/v1/token?grant_type=password` — email/password sign-in.
    /// Stores the resulting session on the client.
    pub fn sign_in_with_password(
        &mut self,
        email: &str,
        password: &str,
    ) -> Result<Session, CloudError> {
        let body = json!({ "email": email, "password": password });
        let path = format!(
            "/auth/v1/token?{}",
            encode_query_pairs(&[("grant_type", "password")])
        );
        let raw = self
            .request_raw("POST", &path, Some(&body), &[], AuthMode::AnonOnly)
            .map_err(ApiFailure::into_cloud_error)?;
        let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
        let session = session_from_response(&value)?;
        self.session = Some(session.clone());
        Ok(session)
    }

    /// Builds the GoTrue OAuth authorize URL
    /// (`{supabase}/auth/v1/authorize?provider=...&redirect_to=...`).
    /// The caller should open this URL in a browser; no redirect is followed here.
    pub fn oauth_authorize_url(&self, provider: &str, redirect_to: &str) -> String {
        let base = self.config().url.trim_end_matches('/');
        let pairs: Vec<(&str, &str)> = if redirect_to.is_empty() {
            vec![("provider", provider)]
        } else {
            vec![("provider", provider), ("redirect_to", redirect_to)]
        };
        format!("{base}/auth/v1/authorize?{}", encode_query_pairs(&pairs))
    }

    /// Parses a session from an OAuth/magic-link redirect URL (fragment or query).
    ///
    /// Supports `#access_token=...&refresh_token=...&expires_in=...` and
    /// `?access_token=...` style query parameters. User id, email, metadata and
    /// token expiry are filled from the JWT payload when not present in the URL.
    ///
    /// If only `?code=...` is present, the code is exchanged with
    /// `exchange_code_for_session` (no PKCE verifier is available here).
    pub fn parse_session_from_redirect(
        &self,
        url_or_fragment: &str,
    ) -> Result<Session, CloudError> {
        let params = parse_redirect_params(url_or_fragment);

        let access_token = param_value(&params, "access_token")
            .map(str::trim)
            .filter(|token| !token.is_empty());

        if let Some(access_token) = access_token {
            let payload = decode_jwt_payload(access_token);
            let refresh_token = param_value(&params, "refresh_token")
                .unwrap_or_default()
                .to_owned();

            let user_id = payload
                .as_ref()
                .and_then(|p| nonempty(p.get("sub")))
                .ok_or_else(|| {
                    CloudError::new("Redirect access_token is missing the user id (sub claim).")
                })?;

            let email = payload
                .as_ref()
                .and_then(|p| nonempty(p.get("email")))
                .or_else(|| param_value(&params, "email").map(str::to_owned));

            let user_metadata = payload
                .as_ref()
                .and_then(|p| p.get("user_metadata"))
                .filter(|value| !value.is_null())
                .cloned()
                .unwrap_or_else(|| json!({}));

            let exp = payload
                .as_ref()
                .and_then(|p| p.get("exp"))
                .and_then(Value::as_i64);

            let expires_at = param_i64(&params, "expires_at")
                .or_else(|| param_i64(&params, "expires_in").map(|seconds| now_unix() + seconds))
                .or(exp)
                .unwrap_or_else(|| now_unix() + 3600);

            return Ok(Session {
                access_token: access_token.to_owned(),
                refresh_token,
                expires_at,
                user_id,
                email,
                user_metadata,
            });
        }

        if let Some(code) = param_value(&params, "code")
            .map(str::trim)
            .filter(|code| !code.is_empty())
        {
            return self.exchange_code_for_session(code, None);
        }

        Err(CloudError::new(
            "Redirect URL does not contain a session access_token or authorization code.",
        ))
    }

    /// Exchanges a PKCE authorization code for a session
    /// (`POST /auth/v1/token?grant_type=pkce`).
    pub fn exchange_code_for_session(
        &self,
        auth_code: &str,
        code_verifier: Option<&str>,
    ) -> Result<Session, CloudError> {
        let body = match code_verifier {
            Some(verifier) => json!({ "auth_code": auth_code, "code_verifier": verifier }),
            None => json!({ "auth_code": auth_code }),
        };
        let path = format!(
            "/auth/v1/token?{}",
            encode_query_pairs(&[("grant_type", "pkce")])
        );
        let raw = self
            .request_raw("POST", &path, Some(&body), &[], AuthMode::AnonOnly)
            .map_err(ApiFailure::into_cloud_error)?;
        let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
        session_from_response(&value)
    }

    /// Refreshes the access token using the stored refresh token and updates the
    /// session on this client.
    pub fn refresh_session(&mut self) -> Result<Session, CloudError> {
        let refresh_token = self
            .session
            .as_ref()
            .map(|session| session.refresh_token.clone())
            .filter(|token| !token.is_empty())
            .ok_or_else(|| CloudError::new("No active session to refresh."))?;

        let body = json!({ "refresh_token": refresh_token });
        let path = format!(
            "/auth/v1/token?{}",
            encode_query_pairs(&[("grant_type", "refresh_token")])
        );
        let raw = self
            .request_raw("POST", &path, Some(&body), &[], AuthMode::AnonOnly)
            .map_err(ApiFailure::into_cloud_error)?;
        let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
        let mut session = session_from_response(&value)?;
        if session.refresh_token.is_empty() {
            session.refresh_token = refresh_token;
        }
        self.session = Some(session.clone());
        Ok(session)
    }

    /// GET `/auth/v1/user` for the current session.
    pub fn get_user(&self) -> Result<AuthUser, CloudError> {
        let raw = self
            .request_raw("GET", "/auth/v1/user", None, &[], AuthMode::SessionOnly)
            .map_err(ApiFailure::into_cloud_error)?;
        let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
        serde_json::from_value(value)
            .map_err(|err| CloudError::new(format!("Unexpected user response: {err}")))
    }

    /// POST `/auth/v1/logout` and clear the local session (always clears locally).
    pub fn sign_out(&mut self) -> Result<(), CloudError> {
        let has_token = self.access_token().is_some();
        if !has_token {
            self.session = None;
            return Ok(());
        }

        let result = self.request_raw("POST", "/auth/v1/logout", None, &[], AuthMode::SessionOnly);
        self.session = None;
        result.map(|_| ()).map_err(ApiFailure::into_cloud_error)
    }
}

fn session_from_response(value: &Value) -> Result<Session, CloudError> {
    let obj = value
        .as_object()
        .ok_or_else(|| CloudError::new("Unexpected auth token response."))?;

    let access_token = obj
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| CloudError::new("Auth response is missing access_token."))?
        .to_owned();

    let refresh_token = obj
        .get("refresh_token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    let payload = decode_jwt_payload(&access_token);

    let user = obj.get("user").filter(|user| user.is_object());
    let user_id = user
        .and_then(|u| nonempty(u.get("id")))
        .or_else(|| payload.as_ref().and_then(|p| nonempty(p.get("sub"))))
        .ok_or_else(|| CloudError::new("Auth response is missing the user id."))?;

    let email = user
        .and_then(|u| nonempty(u.get("email")))
        .or_else(|| payload.as_ref().and_then(|p| nonempty(p.get("email"))));

    let user_metadata = user
        .and_then(|u| u.get("user_metadata"))
        .filter(|metadata| !metadata.is_null())
        .or_else(|| {
            payload
                .as_ref()
                .and_then(|p| p.get("user_metadata"))
                .filter(|metadata| !metadata.is_null())
        })
        .cloned()
        .unwrap_or_else(|| json!({}));

    let exp = payload
        .as_ref()
        .and_then(|p| p.get("exp"))
        .and_then(Value::as_i64);

    let expires_at = obj
        .get("expires_at")
        .and_then(Value::as_i64)
        .or_else(|| {
            obj.get("expires_in")
                .and_then(Value::as_i64)
                .map(|seconds| now_unix() + seconds)
        })
        .or(exp)
        .unwrap_or_else(|| now_unix() + 3600);

    Ok(Session {
        access_token,
        refresh_token,
        expires_at,
        user_id,
        email,
        user_metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::types::CloudConfig;

    fn fake_jwt(payload: Value) -> String {
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"alg":"none","typ":"JWT"}"#);
        let body =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        format!("{header}.{body}.sig")
    }

    #[test]
    fn decode_jwt_payload_reads_claims() {
        let token = fake_jwt(json!({
            "sub": "user-1",
            "email": "ann@example.com",
            "user_metadata": { "full_name": "Ann" },
            "exp": 4102444800i64
        }));
        let payload = decode_jwt_payload(&token).expect("payload");
        assert_eq!(payload["sub"], "user-1");
        assert_eq!(payload["email"], "ann@example.com");
        assert_eq!(payload["user_metadata"]["full_name"], "Ann");
    }

    #[test]
    fn parse_session_from_fragment_and_query() {
        let client = CloudClient::new(CloudConfig::new("https://demo.supabase.co", "anon"));
        let token = fake_jwt(json!({
            "sub": "user-1",
            "email": "ann@example.com",
            "user_metadata": { "full_name": "Ann" },
            "exp": 4102444800i64
        }));

        let fragment = format!(
            "https://app.example.com/callback#access_token={token}&refresh_token=refresh-1&expires_in=3600&token_type=bearer"
        );
        let session = client
            .parse_session_from_redirect(&fragment)
            .expect("session from fragment");
        assert_eq!(session.access_token, token);
        assert_eq!(session.refresh_token, "refresh-1");
        assert_eq!(session.user_id, "user-1");
        assert_eq!(session.email.as_deref(), Some("ann@example.com"));
        assert_eq!(session.user_metadata["full_name"], "Ann");
        assert!(session.expires_at > now_unix() + 3000);

        let query = format!(
            "https://app.example.com/callback?access_token={token}&refresh_token=refresh-2&expires_at=4102444800"
        );
        let session = client
            .parse_session_from_redirect(&query)
            .expect("session from query");
        assert_eq!(session.refresh_token, "refresh-2");
        assert_eq!(session.expires_at, 4102444800);
        assert_eq!(session.user_id, "user-1");
    }

    #[test]
    fn magic_link_default_redirect_matches_desktop_flow() {
        assert_eq!(OAUTH_REDIRECT, "http://localhost:3000");
    }

    #[test]
    fn oauth_authorize_url_encodes_provider_and_redirect() {
        let client = CloudClient::new(CloudConfig::new("https://demo.supabase.co/", "anon"));
        let url = client.oauth_authorize_url("google", "https://app.example.com/callback");
        assert_eq!(
            url,
            "https://demo.supabase.co/auth/v1/authorize?provider=google&redirect_to=https%3A%2F%2Fapp.example.com%2Fcallback"
        );
    }

    #[test]
    fn parse_session_without_tokens_reports_error() {
        let client = CloudClient::new(CloudConfig::new("https://demo.supabase.co", "anon"));
        let err = client
            .parse_session_from_redirect("https://app.example.com/callback")
            .unwrap_err();
        assert!(err.message.contains("access_token"));
    }
}
