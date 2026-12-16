//! Account deletion endpoint and "Export My Data" payload (Settings.tsx + api/delete-account.ts).

use std::time::Duration;

use serde_json::{json, Value};

use crate::cloud::client::{
    now_iso, parse_json_body, read_response_body, ApiFailure, CloudClient,
    EXPORT_MAX_RESPONSE_BYTES, MAX_RESPONSE_BYTES,
};
use crate::cloud::error::CloudError;
use crate::cloud::query::PostgrestQuery;

/// Default server endpoint used by the web app's `POST /api/delete-account`.
pub const DEFAULT_DELETE_ACCOUNT_URL: &str = "https://vs-calc.vercel.app/api/delete-account";

fn delete_account_error(body: &str) -> CloudError {
    if let Ok(value) = serde_json::from_str::<Value>(body.trim()) {
        if let Some(error) = value
            .get("error")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return CloudError::new(error);
        }
    }
    CloudError::new("Failed to delete account. Please try again later.")
}

/// POSTs the Supabase access token (Bearer) to the server account-deletion endpoint.
///
/// Mirrors `Settings.tsx::handleDeleteAccount`: the server validates the token,
/// deletes posts/versions/reviews/profile and finally the auth user. On success
/// the caller should clear the local session (`CloudClient::delete_account`
/// clears it automatically).
pub fn delete_account(account_api_url: &str, access_token: &str) -> Result<(), CloudError> {
    let url = if account_api_url.trim().is_empty() {
        DEFAULT_DELETE_ACCOUNT_URL
    } else {
        account_api_url
    };

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();

    let result = agent
        .request("POST", url)
        .set("Authorization", &format!("Bearer {access_token}"))
        .call();

    match result {
        Ok(_response) => Ok(()),
        Err(ureq::Error::Status(_status, response)) => {
            let body = read_response_body(response, MAX_RESPONSE_BYTES).unwrap_or_default();
            Err(delete_account_error(&body))
        }
        Err(ureq::Error::Transport(transport)) => {
            eprintln!("network error: {:?}", transport.kind());
            Err(CloudError::new(super::client::NETWORK_ERROR))
        }
    }
}

fn is_missing_table(code: Option<&str>) -> bool {
    matches!(code, Some("42P01") | Some("PGRST205"))
}

fn value_rows(value: Value) -> Vec<Value> {
    match value {
        Value::Array(rows) => rows,
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

impl CloudClient {
    /// Deletes the signed-in account through the server endpoint (defaults to
    /// [`DEFAULT_DELETE_ACCOUNT_URL`]) and clears the local session on success.
    ///
    /// `account_api_url = None` (or an empty string) uses the default URL; the
    /// desktop app may point this at its own deployment.
    pub fn delete_account(&mut self, account_api_url: Option<&str>) -> Result<(), CloudError> {
        let access_token = self
            .access_token()
            .map(str::to_owned)
            .ok_or_else(|| CloudError::new("Session expired. Please sign in again and retry."))?;
        let url = account_api_url.filter(|url| !url.trim().is_empty());
        delete_account(url.unwrap_or(DEFAULT_DELETE_ACCOUNT_URL), &access_token)?;
        self.clear_session();
        Ok(())
    }

    /// Convenience: delete the signed-in account using the default endpoint.
    pub fn delete_current_account(&mut self) -> Result<(), CloudError> {
        self.delete_account(None)
    }

    pub(crate) fn rest_get_optional_table(
        &self,
        table: &str,
        query: &PostgrestQuery,
        max_response_bytes: usize,
    ) -> Result<Option<Value>, CloudError> {
        match self.rest_request_raw_with_limit(
            "GET",
            table,
            query,
            None,
            &[],
            max_response_bytes,
        ) {
            Ok(raw) => {
                let value = parse_json_body(&raw.body).map_err(ApiFailure::into_cloud_error)?;
                Ok(Some(value))
            }
            Err(failure) => {
                if is_missing_table(failure.code.as_deref()) {
                    Ok(None)
                } else {
                    Err(failure.into_cloud_error())
                }
            }
        }
    }

    /// Gathers profile, calcs, versions, images, authored reviews and staff role
    /// into the Settings "Export My Data" JSON payload:
    /// `{ export: {...}, account: { email, profile, staff_role }, content: { calcs, calc_versions, calc_images, authored_reviews } }`.
    ///
    /// Missing optional tables (`42P01` / `PGRST205`) export as empty arrays/null,
    /// matching `Settings.tsx`.
    pub fn export_user_data(&self) -> Result<Value, CloudError> {
        let session = self.require_session("Not authenticated")?;
        let user_id = session.user_id.clone();
        let email = session.email.clone().filter(|email| !email.is_empty());
        let generated_at = now_iso();

        let profile = self
            .rest_get_maybe_single_with_limit(
                "profiles",
                &PostgrestQuery::new().select("*").eq("id", &user_id),
                EXPORT_MAX_RESPONSE_BYTES,
            )?
            .unwrap_or(Value::Null);

        let calcs_value = self.rest_get_value_with_limit(
            "calcs",
            &PostgrestQuery::new()
                .select("*")
                .eq("owner_id", &user_id)
                .order("updated_at", false),
            &[],
            EXPORT_MAX_RESPONSE_BYTES,
        )?;
        let calcs = value_rows(calcs_value);

        let calc_ids: Vec<String> = calcs
            .iter()
            .filter_map(|calc| calc.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();

        let versions = if calc_ids.is_empty() {
            Vec::new()
        } else {
            let value = self.rest_get_value_with_limit(
                "calc_versions",
                &PostgrestQuery::new()
                    .select("*")
                    .in_("calc_id", &calc_ids)
                    .order("created_at", true),
                &[],
                EXPORT_MAX_RESPONSE_BYTES,
            )?;
            value_rows(value)
        };

        let version_ids: Vec<String> = versions
            .iter()
            .filter_map(|version| version.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();

        let images = if version_ids.is_empty() {
            Vec::new()
        } else {
            let query = PostgrestQuery::new()
                .select("*")
                .in_("calc_version_id", &version_ids)
                .order("created_at", true);
            match self.rest_get_optional_table(
                "calc_images",
                &query,
                EXPORT_MAX_RESPONSE_BYTES,
            )? {
                Some(value) => value_rows(value),
                None => Vec::new(),
            }
        };

        let reviews = {
            let query = PostgrestQuery::new()
                .select("*")
                .eq("reviewer_id", &user_id)
                .order("created_at", true);
            match self.rest_get_optional_table(
                "calc_reviews",
                &query,
                EXPORT_MAX_RESPONSE_BYTES,
            )? {
                Some(value) => value_rows(value),
                None => Vec::new(),
            }
        };

        let staff_role = {
            let query = PostgrestQuery::new().select("*").eq("user_id", &user_id);
            match self.rest_get_optional_table(
                "staff_roles",
                &query,
                EXPORT_MAX_RESPONSE_BYTES,
            )? {
                Some(Value::Array(mut rows)) => rows.drain(..).next().unwrap_or(Value::Null),
                Some(value @ Value::Object(_)) => value,
                Some(Value::Null) | None => Value::Null,
                Some(other) => other,
            }
        };

        Ok(json!({
            "export": {
                "source": "VS Calc",
                "generated_at": generated_at,
                "user_id": user_id,
            },
            "account": {
                "email": email,
                "profile": profile,
                "staff_role": staff_role,
            },
            "content": {
                "calcs": calcs,
                "calc_versions": versions,
                "calc_images": images,
                "authored_reviews": reviews,
            },
        }))
    }
}

/// Free-function helper mirroring `CloudClient::export_user_data`.
pub fn export_user_data(client: &CloudClient) -> Result<Value, CloudError> {
    client.export_user_data()
}
