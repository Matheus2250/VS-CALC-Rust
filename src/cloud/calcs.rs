//! Calcs, versions, public summary view queries and RPCs (ported from `calcs.ts`).

use serde::Deserialize;
use serde_json::{json, Value};

use crate::cloud::client::{now_iso, parse_list, parse_one, CloudClient};
use crate::cloud::error::CloudError;
use crate::cloud::query::{to_ilike_or_value, PostgrestQuery};
use crate::cloud::types::{
    Calc, CalcUpdate, CalcVersion, CalcWithVersionCount, CreateCalcWithVersionResult,
    ProfileSummary, ProfileWithPublicCalcs, PublicCalcPage, PublicCalcQuery, PublicCalcSort,
    PublicCalcSummary, PublicCalcVersion, ReviewStatus, SourceType, Visibility,
};

#[derive(Debug, Deserialize)]
struct PublicCalcSummaryViewRow {
    id: String,
    title: String,
    owner_id: String,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    owner_display_name: Option<String>,
    #[serde(default)]
    owner_avatar_url: Option<String>,
    #[serde(default)]
    latest_version_id: Option<String>,
    #[serde(default)]
    latest_version_number: Option<i64>,
    #[serde(default)]
    source_type: Option<SourceType>,
    #[serde(default)]
    source_module: Option<String>,
    #[serde(default)]
    source_snapshot: Option<Value>,
    #[serde(default)]
    latest_document: Option<Value>,
    #[serde(default)]
    latest_version_created_at: Option<String>,
    #[serde(default)]
    review_status: Option<ReviewStatus>,
    #[serde(default)]
    favorite_count: Option<i64>,
    #[serde(default)]
    comment_count: Option<i64>,
}

fn map_summary_view_row(row: PublicCalcSummaryViewRow) -> PublicCalcSummary {
    let owner_profile =
        row.owner_display_name
            .filter(|name| !name.is_empty())
            .map(|display_name| ProfileSummary {
                id: row.owner_id.clone(),
                display_name,
                avatar_url: row.owner_avatar_url.clone(),
                created_at: None,
                bio: None,
                website_url: None,
                banner_url: None,
            });

    let has_latest_version = row
        .latest_version_id
        .as_deref()
        .map(|id| !id.is_empty())
        .unwrap_or(false)
        && row.latest_version_number.map(|n| n != 0).unwrap_or(false)
        && row.source_type.is_some();

    let latest_version = if has_latest_version {
        let created_at = row
            .latest_version_created_at
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| row.updated_at.clone());
        Some(PublicCalcVersion {
            id: row.latest_version_id.clone().unwrap_or_default(),
            version_number: row.latest_version_number.unwrap_or(0),
            source_type: row.source_type.unwrap(),
            source_module: row.source_module.clone(),
            source_snapshot: row.source_snapshot.clone(),
            created_at,
            document: row.latest_document.clone(),
        })
    } else {
        None
    };

    PublicCalcSummary {
        id: row.id,
        title: row.title,
        owner_id: row.owner_id,
        created_at: row.created_at,
        updated_at: row.updated_at,
        owner_profile,
        latest_version,
        review_status: row.review_status,
        favorite_count: row.favorite_count.unwrap_or(0),
        comment_count: row.comment_count.unwrap_or(0),
    }
}

pub(crate) fn parse_public_calc_summary_rows(
    value: Value,
) -> Result<Vec<PublicCalcSummary>, CloudError> {
    let rows: Vec<PublicCalcSummaryViewRow> = parse_list(value)?;
    Ok(rows.into_iter().map(map_summary_view_row).collect())
}

impl CloudClient {
    /// Loads a page of public calculations from the `public_calc_summaries` view
    /// with an exact row count parsed from `Content-Range`.
    pub fn get_public_calcs(&self, params: &PublicCalcQuery) -> Result<PublicCalcPage, CloudError> {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(24).clamp(1, 60);
        let from = (page - 1).saturating_mul(page_size);
        let to = from.saturating_add(page_size - 1);

        let mut query = PostgrestQuery::new().select("*");

        if let Some(owner_id) = params.owner_id.as_deref().filter(|value| !value.is_empty()) {
            query = query.eq("owner_id", owner_id);
        }

        if let Some(source_module) = params
            .source_module
            .as_deref()
            .filter(|value| !value.is_empty() && *value != "all")
        {
            query = query.eq("source_module", source_module);
        }

        if let Some(review_status) = params.review_status {
            query = query.eq("review_status", review_status.as_str());
        }

        if let Some(search) = params
            .search
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let pattern = to_ilike_or_value(search);
            let expression = format!(
                "title.ilike.{pattern},owner_display_name.ilike.{pattern},source_module.ilike.{pattern}"
            );
            query = query.or(&expression);
        }

        query = match params.sort.unwrap_or_default() {
            PublicCalcSort::TitleAsc => query.order("title", true).order("updated_at", false),
            PublicCalcSort::CreatedAsc => query.order("created_at", true),
            PublicCalcSort::CreatedDesc => query.order("created_at", false),
            PublicCalcSort::UpdatedDesc => query.order("updated_at", false),
        };

        query = query.offset(from).limit(page_size);

        let (value, total) = self.rest_get_with_count(
            "public_calc_summaries",
            &query,
            &[("Prefer", "count=exact")],
        )?;

        let items = parse_public_calc_summary_rows(value)?;
        let total = total.unwrap_or(0);

        Ok(PublicCalcPage {
            items,
            total,
            page,
            page_size,
            has_more: i64::from(to) + 1 < total,
        })
    }

    /// Latest updated public posts (any review status).
    pub fn get_recent_public_calcs(
        &self,
        limit: usize,
    ) -> Result<Vec<PublicCalcSummary>, CloudError> {
        let page = self.get_public_calcs(&PublicCalcQuery {
            page: Some(1),
            page_size: Some(u32::try_from(limit).unwrap_or(u32::MAX)),
            sort: Some(PublicCalcSort::UpdatedDesc),
            ..Default::default()
        })?;
        Ok(page.items)
    }

    /// Latest public posts filtered to `review_status = 'approved'` in the database.
    pub fn get_approved_public_calcs(
        &self,
        limit: usize,
    ) -> Result<Vec<PublicCalcSummary>, CloudError> {
        let page = self.get_public_calcs(&PublicCalcQuery {
            page: Some(1),
            page_size: Some(u32::try_from(limit).unwrap_or(u32::MAX)),
            sort: Some(PublicCalcSort::UpdatedDesc),
            review_status: Some(ReviewStatus::Approved),
            ..Default::default()
        })?;
        Ok(page.items)
    }

    /// Up to 60 public posts by a given author, newest update first.
    pub fn get_public_calcs_by_author(
        &self,
        user_id: &str,
    ) -> Result<Vec<PublicCalcSummary>, CloudError> {
        let page = self.get_public_calcs(&PublicCalcQuery {
            page: None,
            page_size: Some(60),
            owner_id: Some(user_id.to_owned()),
            sort: Some(PublicCalcSort::UpdatedDesc),
            ..Default::default()
        })?;
        Ok(page.items)
    }

    /// Public profile summary plus authored posts; profile errors degrade to `None`.
    pub fn get_profile_with_public_calcs(
        &self,
        user_id: &str,
    ) -> Result<ProfileWithPublicCalcs, CloudError> {
        let profile = self.get_profile_summary(user_id).ok().flatten();
        let calcs = self.get_public_calcs_by_author(user_id)?;
        Ok(ProfileWithPublicCalcs { profile, calcs })
    }

    /// Distinct source modules via RPC `public_calc_source_modules`.
    /// Mirrors the TS behavior of returning an empty list when the RPC fails.
    pub fn get_public_calc_source_modules(&self) -> Result<Vec<String>, CloudError> {
        let value = match self.rest_rpc("public_calc_source_modules", &json!({})) {
            Ok(value) => value,
            Err(_) => return Ok(Vec::new()),
        };

        let mut modules: Vec<String> = match value {
            Value::Array(items) => items
                .into_iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .filter(|item| !item.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        modules.sort_by(|a, b| {
            a.to_lowercase()
                .cmp(&b.to_lowercase())
                .then_with(|| a.cmp(b))
        });
        Ok(modules)
    }

    // ─── User calcs ─────────────────────────────────────────────────────────

    /// Inserts a new private/public calc owned by the signed-in user.
    pub fn create_calc(&self, title: &str, visibility: Visibility) -> Result<Calc, CloudError> {
        let user_id = self.require_user_id("Not authenticated")?;
        let body = json!({
            "owner_id": user_id,
            "title": title,
            "visibility": visibility,
        });
        let value = self.rest_send_value(
            "POST",
            "calcs",
            &PostgrestQuery::new(),
            Some(&body),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }

    /// Signed-in user's calcs with embedded version count:
    /// `select=*,calc_versions(count)` ordered by `updated_at desc`.
    pub fn get_user_calcs(&self) -> Result<Vec<CalcWithVersionCount>, CloudError> {
        let user_id = self.require_user_id("Not authenticated")?;
        let value = self.rest_get_value(
            "calcs",
            &PostgrestQuery::new()
                .select("*,calc_versions(count)")
                .eq("owner_id", &user_id)
                .order("updated_at", false),
            &[],
        )?;
        parse_list(value)
    }

    /// Single calc row (the server decides whether the caller can read private posts).
    pub fn get_calc(&self, id: &str) -> Result<Calc, CloudError> {
        let existing =
            self.rest_get_maybe_single("calcs", &PostgrestQuery::new().select("*").eq("id", id))?;
        match existing {
            Some(row) => Ok(serde_json::from_value(row)?),
            None => Err(CloudError::new("No rows returned")),
        }
    }

    /// Updates title/visibility and stamps `updated_at = now()`.
    pub fn update_calc(&self, id: &str, updates: &CalcUpdate) -> Result<Calc, CloudError> {
        let mut body = match serde_json::to_value(updates)? {
            Value::Object(map) => map,
            _ => serde_json::Map::new(),
        };
        body.insert("updated_at".to_owned(), Value::String(now_iso()));
        let value = self.rest_send_value(
            "PATCH",
            "calcs",
            &PostgrestQuery::new().eq("id", id),
            Some(&Value::Object(body)),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }

    /// Deletes a calc (versions/favorites/comments cascade in the database).
    pub fn delete_calc(&self, id: &str) -> Result<(), CloudError> {
        self.rest_delete("calcs", &PostgrestQuery::new().eq("id", id))
    }

    // ─── Versions ───────────────────────────────────────────────────────────

    /// Inserts a new version. The server assigns `version_number` and touches the post date.
    pub fn create_version(
        &self,
        calc_id: &str,
        document: &Value,
        source_type: SourceType,
        source_module: Option<&str>,
        source_snapshot: Option<&Value>,
    ) -> Result<CalcVersion, CloudError> {
        let user_id = self.require_user_id("Not authenticated")?;
        let body = json!({
            "calc_id": calc_id,
            "source_type": source_type,
            "source_module": source_module,
            "source_snapshot": source_snapshot,
            "document": document,
            "created_by": user_id,
        });
        let value = self.rest_send_value(
            "POST",
            "calc_versions",
            &PostgrestQuery::new(),
            Some(&body),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }

    /// Convenience wrapper for a manual version with no module/snapshot.
    pub fn create_manual_version(
        &self,
        calc_id: &str,
        document: &Value,
    ) -> Result<CalcVersion, CloudError> {
        self.create_version(calc_id, document, SourceType::Manual, None, None)
    }

    /// Versions of a calc, newest `version_number` first.
    pub fn get_versions(&self, calc_id: &str) -> Result<Vec<CalcVersion>, CloudError> {
        let value = self.rest_get_value(
            "calc_versions",
            &PostgrestQuery::new()
                .select("*")
                .eq("calc_id", calc_id)
                .order("version_number", false),
            &[],
        )?;
        parse_list(value)
    }

    /// Single version row by id.
    pub fn get_version(&self, version_id: &str) -> Result<CalcVersion, CloudError> {
        let existing = self.rest_get_maybe_single(
            "calc_versions",
            &PostgrestQuery::new().select("*").eq("id", version_id),
        )?;
        match existing {
            Some(row) => Ok(serde_json::from_value(row)?),
            None => Err(CloudError::new("No rows returned")),
        }
    }

    // ─── Transactional create (RPC) ─────────────────────────────────────────

    /// Calls RPC `create_calc_with_version` with the exact parameter names:
    /// `p_title`, `p_visibility`, `p_document`, `p_source_type`,
    /// `p_source_module`, `p_source_snapshot`. Returns `{ calc, version }`.
    pub fn create_calc_with_version(
        &self,
        title: &str,
        visibility: Visibility,
        document: &Value,
        source_type: SourceType,
        source_module: Option<&str>,
        source_snapshot: Option<&Value>,
    ) -> Result<CreateCalcWithVersionResult, CloudError> {
        let _ = self.require_user_id("Not authenticated")?;
        let body = json!({
            "p_title": title,
            "p_visibility": visibility,
            "p_document": document,
            "p_source_type": source_type,
            "p_source_module": source_module,
            "p_source_snapshot": source_snapshot,
        });
        let value = self.rest_rpc("create_calc_with_version", &body)?;
        serde_json::from_value(value)
            .map_err(|err| CloudError::new(format!("Unexpected RPC response: {err}")))
    }

    /// Convenience wrapper for creating a manual post with its first version.
    pub fn create_manual_calc_with_version(
        &self,
        title: &str,
        visibility: Visibility,
        document: &Value,
    ) -> Result<CreateCalcWithVersionResult, CloudError> {
        self.create_calc_with_version(title, visibility, document, SourceType::Manual, None, None)
    }
}
