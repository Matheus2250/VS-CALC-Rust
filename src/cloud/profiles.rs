//! Profile queries ported from `AuthContext.tsx`, `authQueries.ts`, `calcs.ts` and `MyProfile.tsx`.

use serde_json::{json, Value};

use crate::cloud::client::{parse_one, CloudClient};
use crate::cloud::error::CloudError;
use crate::cloud::query::PostgrestQuery;
use crate::cloud::types::{Account, AuthUser, Profile, ProfileSummary, ProfileUpdate};

fn looks_like_http_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn nonempty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

impl CloudClient {
    /// Loads the user's profile row, creating it from provider metadata if missing.
    ///
    /// Port of `fetchOrCreateProfile` from `src/contexts/AuthContext.tsx`.
    pub fn fetch_or_create_profile(&self, user: &AuthUser) -> Result<Option<Profile>, CloudError> {
        let existing = self.rest_get_maybe_single(
            "profiles",
            &PostgrestQuery::new().select("*").eq("id", &user.id),
        )?;
        if let Some(row) = existing {
            let profile: Profile = serde_json::from_value(row)?;
            return Ok(Some(profile));
        }

        let metadata = user.user_metadata.as_object();
        let metadata_avatar = metadata
            .and_then(|map| map.get("avatar_url"))
            .and_then(Value::as_str);
        let avatar_url = metadata_avatar
            .filter(|url| looks_like_http_url(url))
            .map(str::to_owned);

        let display_name = nonempty(metadata.and_then(|map| map.get("full_name")))
            .or_else(|| nonempty(metadata.and_then(|map| map.get("name"))))
            .or_else(|| {
                user.email
                    .as_deref()
                    .and_then(|email| email.split('@').next())
                    .filter(|prefix| !prefix.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "User".to_owned());

        let body = json!({
            "id": user.id,
            "display_name": display_name,
            "avatar_url": avatar_url,
        });

        match self.rest_send_value(
            "POST",
            "profiles",
            &PostgrestQuery::new(),
            Some(&body),
            &[("Prefer", "return=representation")],
        ) {
            Ok(value) => {
                let profile: Profile = parse_one(value)?;
                Ok(Some(profile))
            }
            Err(_insert_error) => {
                // Another tab or the sign-up may have created the profile first.
                let existing = self.rest_get_maybe_single(
                    "profiles",
                    &PostgrestQuery::new().select("*").eq("id", &user.id),
                )?;
                match existing {
                    Some(row) => Ok(Some(serde_json::from_value(row)?)),
                    None => Ok(None),
                }
            }
        }
    }

    /// Profile + staff role, swallowing each failure into `None` (fail closed for staff).
    /// Port of `loadAccount` from `src/contexts/AuthContext.tsx`.
    pub fn load_account(&self, user: &AuthUser) -> Account {
        let profile = self.fetch_or_create_profile(user).ok().flatten();
        let staff_role = self.get_staff_role(&user.id).ok().flatten();
        Account {
            profile,
            staff_role,
        }
    }

    /// Full profile row (`profiles.select('*')`) used by `useProfileQuery`.
    pub fn get_profile(&self, user_id: &str) -> Result<Option<Profile>, CloudError> {
        let existing = self.rest_get_maybe_single(
            "profiles",
            &PostgrestQuery::new().select("*").eq("id", user_id),
        )?;
        match existing {
            Some(row) => Ok(Some(serde_json::from_value(row)?)),
            None => Ok(None),
        }
    }

    /// Public profile summary columns:
    /// `id, display_name, avatar_url, created_at, bio, website_url, banner_url`.
    pub fn get_profile_summary(&self, user_id: &str) -> Result<Option<ProfileSummary>, CloudError> {
        let existing = self.rest_get_maybe_single(
            "profiles",
            &PostgrestQuery::new()
                .select("id, display_name, avatar_url, created_at, bio, website_url, banner_url")
                .eq("id", user_id),
        )?;
        match existing {
            Some(row) => Ok(Some(serde_json::from_value(row)?)),
            None => Ok(None),
        }
    }

    /// Updates the signed-in user's profile columns
    /// (`display_name`, `bio`, `avatar_url`, `website_url`, `banner_url`).
    pub fn update_profile(&self, update: &ProfileUpdate) -> Result<Profile, CloudError> {
        let user_id = self.require_user_id("Not authenticated")?;
        let body = serde_json::to_value(update)?;
        if body
            .as_object()
            .map(|object| object.is_empty())
            .unwrap_or(false)
        {
            return self
                .get_profile(&user_id)?
                .ok_or_else(|| CloudError::new("Profile not found"));
        }

        let value = self.rest_send_value(
            "PATCH",
            "profiles",
            &PostgrestQuery::new().eq("id", &user_id),
            Some(&body),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }
}
