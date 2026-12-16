//! Comments, favorites, reports and notifications (ported from `calcs.ts` and pages).

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::cloud::calcs::parse_public_calc_summary_rows;
use crate::cloud::client::{now_iso, parse_list, parse_one, CloudClient};
use crate::cloud::error::CloudError;
use crate::cloud::query::PostgrestQuery;
use crate::cloud::types::{
    CalcComment, CalcReport, FavoriteState, ProfileSummary, PublicCalcSummary, PublicComment,
    ReportReason, UserNotification,
};

fn unique_in_order(values: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for value in values {
        if seen.insert(value.clone()) {
            out.push(value);
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct FavoriteCalcIdRow {
    calc_id: String,
}

impl CloudClient {
    // ─── Comments ───────────────────────────────────────────────────────────

    /// Comments for a public calc, newest first, with author profiles attached.
    pub fn get_public_calc_comments(
        &self,
        calc_id: &str,
    ) -> Result<Vec<PublicComment>, CloudError> {
        let value = self.rest_get_value(
            "calc_comments",
            &PostgrestQuery::new()
                .select("*")
                .eq("calc_id", calc_id)
                .order("created_at", false),
            &[],
        )?;
        let comments: Vec<CalcComment> = parse_list(value)?;
        if comments.is_empty() {
            return Ok(Vec::new());
        }

        let user_ids = unique_in_order(comments.iter().map(|comment| comment.user_id.clone()));
        let mut profiles_by_id: HashMap<String, ProfileSummary> = HashMap::new();
        if !user_ids.is_empty() {
            // The profile read is best-effort, matching calcs.ts (errors become null profiles).
            if let Ok(profile_value) = self.rest_get_value(
                "profiles",
                &PostgrestQuery::new()
                    .select("id, display_name, avatar_url, created_at, bio, website_url")
                    .in_("id", &user_ids),
                &[],
            ) {
                if let Ok(profiles) = parse_list::<ProfileSummary>(profile_value) {
                    for profile in profiles {
                        profiles_by_id.insert(profile.id.clone(), profile);
                    }
                }
            }
        }

        Ok(comments
            .into_iter()
            .map(|comment| {
                let profile = profiles_by_id.get(&comment.user_id).cloned();
                PublicComment {
                    id: comment.id,
                    calc_id: comment.calc_id,
                    user_id: comment.user_id,
                    body: comment.body,
                    created_at: comment.created_at,
                    updated_at: comment.updated_at,
                    profile,
                }
            })
            .collect())
    }

    /// Adds a trimmed comment as the signed-in user.
    pub fn add_public_calc_comment(
        &self,
        calc_id: &str,
        body: &str,
    ) -> Result<CalcComment, CloudError> {
        let user_id = self.require_user_id("Sign in to comment.")?;
        let payload = json!({
            "calc_id": calc_id,
            "user_id": user_id,
            "body": body.trim(),
        });
        let value = self.rest_send_value(
            "POST",
            "calc_comments",
            &PostgrestQuery::new(),
            Some(&payload),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }

    /// Updates a comment body and stamps `updated_at`.
    pub fn update_public_calc_comment(
        &self,
        comment_id: &str,
        body: &str,
    ) -> Result<CalcComment, CloudError> {
        let payload = json!({
            "body": body.trim(),
            "updated_at": now_iso(),
        });
        let value = self.rest_send_value(
            "PATCH",
            "calc_comments",
            &PostgrestQuery::new().eq("id", comment_id),
            Some(&payload),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }

    /// Deletes a comment (owner or staff).
    pub fn delete_public_calc_comment(&self, comment_id: &str) -> Result<(), CloudError> {
        self.rest_delete("calc_comments", &PostgrestQuery::new().eq("id", comment_id))
    }

    // ─── Favorites ──────────────────────────────────────────────────────────

    /// Returns `{ is_favorited, count }` for a calc.
    pub fn get_favorite_state(&self, calc_id: &str) -> Result<FavoriteState, CloudError> {
        let mut is_favorited = false;
        if let Some(user_id) = self.user_id() {
            let value = self.rest_get_value(
                "calc_favorites",
                &PostgrestQuery::new()
                    .select("id")
                    .eq("calc_id", calc_id)
                    .eq("user_id", user_id),
                &[],
            )?;
            let rows: Vec<Value> = parse_list(value)?;
            is_favorited = !rows.is_empty();
        }

        let (_value, total) = self.rest_get_with_count(
            "calc_favorites",
            &PostgrestQuery::new()
                .select("id")
                .eq("calc_id", calc_id)
                .limit(1),
            &[("Prefer", "count=exact")],
        )?;

        Ok(FavoriteState {
            is_favorited,
            count: total.unwrap_or(0),
        })
    }

    /// Adds/removes the signed-in user's favorite.
    ///
    /// Adding uses an upsert with `on_conflict=calc_id,user_id` and
    /// `Prefer: resolution=ignore-duplicates` (ON CONFLICT DO NOTHING), because
    /// Adding twice is ignored.
    pub fn toggle_favorite(&self, calc_id: &str, should_favorite: bool) -> Result<(), CloudError> {
        let user_id = self.require_user_id("Sign in to save favorites.")?;
        if should_favorite {
            let payload = json!({
                "calc_id": calc_id,
                "user_id": user_id,
            });
            let query = PostgrestQuery::new().param("on_conflict", "calc_id,user_id");
            self.rest_send_value(
                "POST",
                "calc_favorites",
                &query,
                Some(&payload),
                &[("Prefer", "resolution=ignore-duplicates")],
            )?;
            Ok(())
        } else {
            self.rest_delete(
                "calc_favorites",
                &PostgrestQuery::new()
                    .eq("calc_id", calc_id)
                    .eq("user_id", &user_id),
            )
        }
    }

    /// Saved public calcs for the signed-in user, newest favorite first (max 60).
    pub fn get_user_favorite_calcs(&self) -> Result<Vec<PublicCalcSummary>, CloudError> {
        let Some(user_id) = self.user_id().map(str::to_owned) else {
            return Ok(Vec::new());
        };

        let value = self.rest_get_value(
            "calc_favorites",
            &PostgrestQuery::new()
                .select("calc_id")
                .eq("user_id", &user_id)
                .order("created_at", false)
                .limit(60),
            &[],
        )?;
        let rows: Vec<FavoriteCalcIdRow> = parse_list(value)?;
        let calc_ids: Vec<String> = rows.into_iter().map(|row| row.calc_id).collect();
        if calc_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows_value = self.rest_get_value(
            "public_calc_summaries",
            &PostgrestQuery::new().select("*").in_("id", &calc_ids),
            &[],
        )?;
        let summaries = parse_public_calc_summary_rows(rows_value)?;
        let by_id: HashMap<String, PublicCalcSummary> = summaries
            .into_iter()
            .map(|summary| (summary.id.clone(), summary))
            .collect();

        Ok(calc_ids
            .into_iter()
            .filter_map(|calc_id| by_id.get(&calc_id).cloned())
            .collect())
    }

    // ─── Reports ────────────────────────────────────────────────────────────

    /// Reports a public calc. Repeated reports (`calc_id, reporter_id, reason`)
    /// are ignored on insert and the existing report row is returned.
    pub fn report_public_calc(
        &self,
        calc_id: &str,
        reason: ReportReason,
        details: Option<&str>,
    ) -> Result<CalcReport, CloudError> {
        let user_id = self.require_user_id("Sign in to report posts.")?;
        let trimmed_details = details.map(str::trim).filter(|value| !value.is_empty());
        let payload = json!({
            "calc_id": calc_id,
            "reporter_id": user_id,
            "reason": reason,
            "details": trimmed_details,
        });
        let query = PostgrestQuery::new().param("on_conflict", "calc_id,reporter_id,reason");
        let inserted = self.rest_send_value(
            "POST",
            "calc_reports",
            &query,
            Some(&payload),
            &[(
                "Prefer",
                "resolution=ignore-duplicates,return=representation",
            )],
        )?;

        match inserted {
            Value::Array(ref rows) if !rows.is_empty() => {
                return parse_one(inserted);
            }
            Value::Object(_) => {
                return parse_one(inserted);
            }
            _ => {}
        }

        let existing = self.rest_get_maybe_single(
            "calc_reports",
            &PostgrestQuery::new()
                .select("*")
                .eq("calc_id", calc_id)
                .eq("reporter_id", &user_id)
                .eq("reason", reason.as_str()),
        )?;
        match existing {
            Some(row) => Ok(serde_json::from_value(row)?),
            None => Err(CloudError::new("No rows returned")),
        }
    }

    // ─── Notifications ──────────────────────────────────────────────────────

    /// Notifications are created by the server only; this lists the
    /// signed-in user's notifications newest first.
    pub fn get_user_notifications(
        &self,
        limit: usize,
    ) -> Result<Vec<UserNotification>, CloudError> {
        let Some(user_id) = self.user_id().map(str::to_owned) else {
            return Ok(Vec::new());
        };
        let value = self.rest_get_value(
            "user_notifications",
            &PostgrestQuery::new()
                .select("*")
                .eq("user_id", &user_id)
                .order("created_at", false)
                .limit(u32::try_from(limit).unwrap_or(u32::MAX)),
            &[],
        )?;
        parse_list(value)
    }

    /// Marks a notification as read (`read_at = now()`).
    pub fn mark_notification_read(&self, notification_id: &str) -> Result<(), CloudError> {
        let payload = json!({ "read_at": now_iso() });
        self.rest_send_value(
            "PATCH",
            "user_notifications",
            &PostgrestQuery::new().eq("id", notification_id),
            Some(&payload),
            &[],
        )?;
        Ok(())
    }
}
