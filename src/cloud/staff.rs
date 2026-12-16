//! Staff roles, reviews, review summaries and moderation reports
//! (ported from `src/lib/staff.ts` and `AdminPanel.tsx`).

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::cloud::client::{now_iso, parse_list, parse_one, CloudClient};
use crate::cloud::error::CloudError;
use crate::cloud::query::PostgrestQuery;
use crate::cloud::types::{
    is_staff_role_name, CalcReport, CalcReview, CalcReviewSummary, CalcReviewWithProfile,
    ProfileSearchResult, ProfileSummary, ReportStatus, ReportStatusFilter, ReviewStatus,
    ReviewVerdict, ReviewVersion, StaffReport, StaffRole, StaffRoleRef, StaffWithProfile,
    STAFF_ROLE_NAMES,
};

const REVIEW_LOOKUP_CHUNK_SIZE: usize = 50;
const REVIEW_PAGE_SIZE: u32 = 1000;

fn unique_ids(ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        if seen.insert(id.clone()) {
            out.push(id.clone());
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct ReviewRow {
    #[allow(dead_code)]
    id: String,
    calc_version_id: String,
    status: ReviewVerdict,
}

#[derive(Debug, Deserialize)]
struct RoleNameRow {
    user_id: String,
    role_name: String,
}

/// Resumo de revisão de um post a partir das versões e das revisões de cada versão.
/// Port of `summarizeVersionReviews` from `src/lib/staff.ts`.
pub fn summarize_version_reviews(
    versions: &[ReviewVersion],
    reviews_by_version_id: &HashMap<String, Vec<ReviewVerdict>>,
) -> CalcReviewSummary {
    if versions.is_empty() {
        return CalcReviewSummary::default();
    }

    let mut latest = &versions[0];
    for version in versions.iter().skip(1) {
        if version.version_number > latest.version_number {
            latest = version;
        }
    }

    let latest_reviews = reviews_by_version_id
        .get(&latest.id)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let latest_status = if latest_reviews.contains(&ReviewVerdict::Approved) {
        Some(ReviewStatus::Approved)
    } else if !latest_reviews.is_empty()
        && latest_reviews
            .iter()
            .all(|status| *status == ReviewVerdict::Rejected)
    {
        Some(ReviewStatus::Rejected)
    } else {
        Some(ReviewStatus::Pending)
    };

    let approved_version_number = versions
        .iter()
        .filter(|version| {
            reviews_by_version_id
                .get(&version.id)
                .map(|reviews| reviews.contains(&ReviewVerdict::Approved))
                .unwrap_or(false)
        })
        .map(|version| version.version_number)
        .max();

    let edited_after_approval = approved_version_number
        .map(|approved| approved < latest.version_number)
        .unwrap_or(false);

    CalcReviewSummary {
        latest_version_id: Some(latest.id.clone()),
        latest_version_number: Some(latest.version_number),
        latest_status,
        approved_version_number,
        edited_after_approval,
    }
}

impl CloudClient {
    // ─── Staff roles ────────────────────────────────────────────────────────

    /// Fail-closed staff check (errors become `false`, matching `isUserStaff`).
    pub fn is_user_staff(&self, user_id: &str) -> Result<bool, CloudError> {
        match self.rest_get_maybe_single(
            "staff_roles",
            &PostgrestQuery::new().select("id").eq("user_id", user_id),
        ) {
            Ok(row) => Ok(row.is_some()),
            Err(_) => Ok(false),
        }
    }

    /// Reads the staff role row for a user; errors are propagated.
    pub fn get_staff_role(&self, user_id: &str) -> Result<Option<StaffRole>, CloudError> {
        let existing = self.rest_get_maybe_single(
            "staff_roles",
            &PostgrestQuery::new().select("*").eq("user_id", user_id),
        )?;
        match existing {
            Some(row) => Ok(Some(serde_json::from_value(row)?)),
            None => Ok(None),
        }
    }

    /// Staff roster with embedded profile `(display_name, avatar_url)`.
    pub fn get_all_staff(&self) -> Result<Vec<StaffWithProfile>, CloudError> {
        let value = self.rest_get_value(
            "staff_roles",
            &PostgrestQuery::new()
                .select("*,profile:profiles!staff_roles_user_id_fkey(display_name,avatar_url)")
                .order("created_at", true),
            &[],
        )?;
        parse_list(value)
    }

    /// Grants a whitelisted staff role as the signed-in staff user.
    /// Duplicate grants (Postgres 23505) map to `"User already has a staff role"`.
    pub fn grant_staff_role(&self, user_id: &str, role_name: &str) -> Result<(), CloudError> {
        if !is_staff_role_name(role_name) {
            return Err(CloudError::new(format!("Unknown staff role: {role_name}")));
        }
        let granted_by = self.require_session("Not authenticated")?.user_id.clone();
        let body = json!({
            "user_id": user_id,
            "role_name": role_name,
            "granted_by": granted_by,
        });
        match self.rest_send_raw(
            "POST",
            "staff_roles",
            &PostgrestQuery::new(),
            Some(&body),
            &[],
        ) {
            Ok(_) => Ok(()),
            Err(failure) => {
                if failure.code.as_deref() == Some("23505")
                    || failure.message.to_lowercase().contains("duplicate key")
                {
                    Err(CloudError::new("User already has a staff role"))
                } else {
                    Err(failure.into_cloud_error())
                }
            }
        }
    }

    /// Grants the default `"Calc Group Member"` role.
    pub fn grant_default_staff_role(&self, user_id: &str) -> Result<(), CloudError> {
        self.grant_staff_role(user_id, STAFF_ROLE_NAMES[0])
    }

    /// Removes a user's staff role (the server refuses to remove the last one).
    pub fn revoke_staff_role(&self, user_id: &str) -> Result<(), CloudError> {
        self.rest_delete("staff_roles", &PostgrestQuery::new().eq("user_id", user_id))
    }

    // ─── Reviews ────────────────────────────────────────────────────────────

    /// Reviews for a version with reviewer profile and a second lookup for their
    /// staff role (`calc_reviews` has no FK to `staff_roles`).
    pub fn get_reviews_for_version(
        &self,
        version_id: &str,
    ) -> Result<Vec<CalcReviewWithProfile>, CloudError> {
        let value = self.rest_get_value(
            "calc_reviews",
            &PostgrestQuery::new()
                .select(
                    "*,reviewer:profiles!calc_reviews_reviewer_id_fkey(id,display_name,avatar_url)",
                )
                .eq("calc_version_id", version_id)
                .order("created_at", false),
            &[],
        )?;
        let mut reviews: Vec<CalcReviewWithProfile> = parse_list(value)?;
        if reviews.is_empty() {
            return Ok(reviews);
        }

        let reviewer_ids: Vec<String> = unique_ids(
            reviews
                .iter()
                .map(|review| review.reviewer_id.clone())
                .collect::<Vec<_>>()
                .as_slice(),
        );
        let mut role_by_user: HashMap<String, String> = HashMap::new();
        if let Ok(roles_value) = self.rest_get_value(
            "staff_roles",
            &PostgrestQuery::new()
                .select("user_id,role_name")
                .in_("user_id", &reviewer_ids),
            &[],
        ) {
            if let Ok(rows) = parse_list::<RoleNameRow>(roles_value) {
                for row in rows {
                    role_by_user.insert(row.user_id, row.role_name);
                }
            }
        }

        for review in &mut reviews {
            if let Some(role_name) = role_by_user.get(&review.reviewer_id) {
                review.staff_role = Some(StaffRoleRef {
                    role_name: role_name.clone(),
                });
            }
        }
        Ok(reviews)
    }

    /// Upserts a review for `(calc_version_id, reviewer_id)` and returns the row.
    pub fn submit_review(
        &self,
        version_id: &str,
        status: ReviewVerdict,
        reason: Option<&str>,
    ) -> Result<CalcReview, CloudError> {
        let reviewer_id = self.require_user_id("Not authenticated")?;
        let reason_value = reason.filter(|value| !value.is_empty());
        let body = json!({
            "calc_version_id": version_id,
            "reviewer_id": reviewer_id,
            "status": status,
            "reason": reason_value,
        });
        let query = PostgrestQuery::new().param("on_conflict", "calc_version_id,reviewer_id");
        let value = self.rest_send_value(
            "POST",
            "calc_reviews",
            &query,
            Some(&body),
            &[(
                "Prefer",
                "resolution=merge-duplicates,return=representation",
            )],
        )?;
        parse_one(value)
    }

    /// Convenience: approve a version (optional reason).
    pub fn approve_version(
        &self,
        version_id: &str,
        reason: Option<&str>,
    ) -> Result<CalcReview, CloudError> {
        self.submit_review(version_id, ReviewVerdict::Approved, reason)
    }

    /// Convenience: reject a version with a reason.
    pub fn reject_version(&self, version_id: &str, reason: &str) -> Result<CalcReview, CloudError> {
        self.submit_review(version_id, ReviewVerdict::Rejected, Some(reason))
    }

    /// Convenience: "request changes" is stored as a rejection with a reason.
    /// The schema's `calc_reviews.status` only allows `approved` / `rejected`
    /// (`changes_requested` exists only in the public filter contract).
    pub fn request_changes(
        &self,
        version_id: &str,
        reason: &str,
    ) -> Result<CalcReview, CloudError> {
        self.reject_version(version_id, reason)
    }

    pub fn get_latest_review_status(
        &self,
        calc_id: &str,
    ) -> Result<Option<ReviewStatus>, CloudError> {
        let summary = self.get_calc_review_summary(calc_id)?;
        Ok(summary.latest_status)
    }

    fn fetch_all_rows<T: serde::de::DeserializeOwned>(
        &self,
        mut fetch_page: impl FnMut(u32, u32) -> Result<Value, CloudError>,
    ) -> Result<Vec<T>, CloudError> {
        let mut rows = Vec::new();
        let mut from: u32 = 0;
        loop {
            let to = from.saturating_add(REVIEW_PAGE_SIZE - 1);
            let value = fetch_page(from, to)?;
            let page: Vec<T> = parse_list(value)?;
            if page.is_empty() {
                return Ok(rows);
            }
            let page_len = page.len() as u32;
            rows.extend(page);
            from = from.saturating_add(page_len);
        }
    }

    /// Batched review summaries for several posts, chunking `.in()` filters by
    /// 50 ids and paginating each lookup by 1000 rows so PostgREST max-rows
    /// never truncates the result. Query errors are propagated.
    pub fn get_calc_review_summaries(
        &self,
        calc_ids: &[String],
    ) -> Result<HashMap<String, CalcReviewSummary>, CloudError> {
        let ids = unique_ids(calc_ids);
        let mut summaries = HashMap::new();
        if ids.is_empty() {
            return Ok(summaries);
        }

        let mut versions_by_calc: HashMap<String, Vec<ReviewVersion>> = HashMap::new();
        for batch in ids.chunks(REVIEW_LOOKUP_CHUNK_SIZE) {
            let rows: Vec<ReviewVersion> = self.fetch_all_rows(|from, to| {
                let query = PostgrestQuery::new()
                    .select("id,calc_id,version_number")
                    .in_("calc_id", batch)
                    .order("id", true)
                    .range(from, to);
                self.rest_get_value("calc_versions", &query, &[])
            })?;
            for row in rows {
                versions_by_calc
                    .entry(row.calc_id.clone())
                    .or_default()
                    .push(row);
            }
        }

        let version_ids: Vec<String> = versions_by_calc
            .values()
            .flat_map(|versions| versions.iter().map(|version| version.id.clone()))
            .collect();
        let mut reviews_by_version: HashMap<String, Vec<ReviewVerdict>> = HashMap::new();
        for batch in version_ids.chunks(REVIEW_LOOKUP_CHUNK_SIZE) {
            let rows: Vec<ReviewRow> = self.fetch_all_rows(|from, to| {
                let query = PostgrestQuery::new()
                    .select("id,calc_version_id,status")
                    .in_("calc_version_id", batch)
                    .order("id", true)
                    .range(from, to);
                self.rest_get_value("calc_reviews", &query, &[])
            })?;
            for row in rows {
                reviews_by_version
                    .entry(row.calc_version_id)
                    .or_default()
                    .push(row.status);
            }
        }

        for id in ids {
            let versions = versions_by_calc.remove(&id).unwrap_or_default();
            let summary = summarize_version_reviews(&versions, &reviews_by_version);
            summaries.insert(id, summary);
        }
        Ok(summaries)
    }

    /// Review summary for a single post.
    pub fn get_calc_review_summary(&self, calc_id: &str) -> Result<CalcReviewSummary, CloudError> {
        let mut summaries = self.get_calc_review_summaries(&[calc_id.to_owned()])?;
        Ok(summaries
            .remove(calc_id)
            .unwrap_or_else(|| summarize_version_reviews(&[], &HashMap::new())))
    }

    // ─── Admin: profile search + reports queue ──────────────────────────────

    /// Case-insensitive partial match on `profiles.display_name` (max 10).
    pub fn search_profiles(&self, query: &str) -> Result<Vec<ProfileSearchResult>, CloudError> {
        let value = self.rest_get_value(
            "profiles",
            &PostgrestQuery::new()
                .select("id,display_name,avatar_url")
                .ilike("display_name", &format!("%{query}%"))
                .limit(10),
            &[],
        )?;
        parse_list(value)
    }

    /// Moderation reports queue with embedded calc and reporter profile.
    /// `ReportStatusFilter::Open` is the default; `All` omits the status filter.
    pub fn get_staff_reports(
        &self,
        status: ReportStatusFilter,
    ) -> Result<Vec<StaffReport>, CloudError> {
        let mut query = PostgrestQuery::new()
            .select("*,calc:calcs(title,owner_id)")
            .order("created_at", false)
            .limit(100);
        if let Some(status) = status.as_filter() {
            query = query.eq("status", status.as_str());
        }
        let value = self.rest_get_value("calc_reports", &query, &[])?;
        let mut reports: Vec<StaffReport> = parse_list(value)?;
        if reports.is_empty() {
            return Ok(reports);
        }

        let reporter_ids = unique_ids(
            reports
                .iter()
                .map(|report| report.reporter_id.clone())
                .collect::<Vec<_>>()
                .as_slice(),
        );
        let mut profiles_by_id: HashMap<String, ProfileSummary> = HashMap::new();
        if !reporter_ids.is_empty() {
            if let Ok(profiles_value) = self.rest_get_value(
                "profiles",
                &PostgrestQuery::new()
                    .select("id, display_name, avatar_url, created_at, bio, website_url")
                    .in_("id", &reporter_ids),
                &[],
            ) {
                if let Ok(profiles) = parse_list::<ProfileSummary>(profiles_value) {
                    for profile in profiles {
                        profiles_by_id.insert(profile.id.clone(), profile);
                    }
                }
            }
        }
        for report in &mut reports {
            report.reporter_profile = profiles_by_id.get(&report.reporter_id).cloned();
        }
        Ok(reports)
    }

    /// Marks a report as `reviewed` or `dismissed` and stamps `reviewed_at`.
    /// The server notifies the reporter.
    pub fn update_staff_report_status(
        &self,
        report_id: &str,
        status: ReportStatus,
    ) -> Result<CalcReport, CloudError> {
        if !matches!(status, ReportStatus::Reviewed | ReportStatus::Dismissed) {
            return Err(CloudError::new(
                "Report status must be 'reviewed' or 'dismissed'.",
            ));
        }
        let body = json!({
            "status": status,
            "reviewed_at": now_iso(),
        });
        let value = self.rest_send_value(
            "PATCH",
            "calc_reports",
            &PostgrestQuery::new().eq("id", report_id),
            Some(&body),
            &[("Prefer", "return=representation")],
        )?;
        parse_one(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from src/lib/__tests__/staff.test.ts.
    #[test]
    fn summarize_marks_latest_rejected_and_older_approved_as_edited() {
        let summary = summarize_version_reviews(
            &[
                ReviewVersion {
                    id: "v1".to_owned(),
                    calc_id: "c1".to_owned(),
                    version_number: 1,
                },
                ReviewVersion {
                    id: "v2".to_owned(),
                    calc_id: "c1".to_owned(),
                    version_number: 2,
                },
            ],
            &HashMap::from([
                ("v1".to_owned(), vec![ReviewVerdict::Approved]),
                ("v2".to_owned(), vec![ReviewVerdict::Rejected]),
            ]),
        );

        assert_eq!(
            summary,
            CalcReviewSummary {
                latest_version_id: Some("v2".to_owned()),
                latest_version_number: Some(2),
                latest_status: Some(ReviewStatus::Rejected),
                approved_version_number: Some(1),
                edited_after_approval: true,
            }
        );
    }

    #[test]
    fn summarize_approved_latest_version_not_edited() {
        let summary = summarize_version_reviews(
            &[ReviewVersion {
                id: "v1".to_owned(),
                calc_id: "c1".to_owned(),
                version_number: 1,
            }],
            &HashMap::from([("v1".to_owned(), vec![ReviewVerdict::Approved])]),
        );
        assert_eq!(summary.latest_status, Some(ReviewStatus::Approved));
        assert_eq!(summary.approved_version_number, Some(1));
        assert!(!summary.edited_after_approval);
    }

    #[test]
    fn summarize_pending_when_latest_has_no_reviews() {
        let summary = summarize_version_reviews(
            &[ReviewVersion {
                id: "v1".to_owned(),
                calc_id: "c1".to_owned(),
                version_number: 1,
            }],
            &HashMap::new(),
        );
        assert_eq!(summary.latest_status, Some(ReviewStatus::Pending));
        assert_eq!(summary.approved_version_number, None);
        assert!(!summary.edited_after_approval);
    }

    #[test]
    fn summarize_empty_versions_returns_nulls() {
        let summary = summarize_version_reviews(&[], &HashMap::new());
        assert_eq!(
            summary,
            CalcReviewSummary {
                latest_version_id: None,
                latest_version_number: None,
                latest_status: None,
                approved_version_number: None,
                edited_after_approval: false,
            }
        );
    }

    #[test]
    fn staff_role_whitelist_is_closed() {
        assert!(STAFF_ROLE_NAMES.contains(&"Calc Group Member"));
        assert!(is_staff_role_name("Calc Group Member"));
        assert!(!is_staff_role_name("Admin"));
        assert!(!is_staff_role_name(""));
    }
}
