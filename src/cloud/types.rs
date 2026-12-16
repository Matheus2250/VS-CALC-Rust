//! Data types mirroring `src/lib/database.types.ts`, `calcs.ts`, `staff.ts` and auth.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cloud::error::CloudError;

fn empty_metadata() -> Value {
    Value::Object(serde_json::Map::new())
}

// ─── Configuration / auth ────────────────────────────────────────────────────

/// Supabase project URL and anon key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudConfig {
    pub url: String,
    pub anon_key: String,
}

impl CloudConfig {
    pub fn new(url: impl Into<String>, anon_key: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            anon_key: anon_key.into(),
        }
    }

    /// Port of `getSupabaseConfigIssue()` from `src/lib/supabase.ts`.
    pub fn config_issue(&self) -> Option<String> {
        if self.url.trim().is_empty() {
            return Some(
                "VITE_SUPABASE_URL is not set. Add your Supabase project URL to .env.local."
                    .to_owned(),
            );
        }
        if self.anon_key.trim().is_empty() {
            return Some(
                "VITE_SUPABASE_ANON_KEY is not set. Add your anon key from the Supabase dashboard to .env.local."
                    .to_owned(),
            );
        }
        match url::Url::parse(&self.url) {
            Ok(parsed) => match parsed.host_str() {
                Some(host) if host.ends_with(".supabase.co") => None,
                _ => Some(
                    "VITE_SUPABASE_URL should point to your Supabase project URL, such as https://project-ref.supabase.co. The current value looks like an app URL, so auth and public posts may fail."
                        .to_owned(),
                ),
            },
            Err(_) => Some("VITE_SUPABASE_URL must be a valid URL.".to_owned()),
        }
    }
}

/// Persisted auth session (compatible with the fields exposed by supabase-js).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    /// Unix timestamp in seconds when the access token expires.
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default = "empty_metadata")]
    pub user_metadata: Value,
}

/// Subset of the GoTrue user object used by the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AuthUser {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default = "empty_metadata")]
    pub user_metadata: Value,
}

/// Account bundle returned by `load_account` (errors are swallowed into `None`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Account {
    pub profile: Option<Profile>,
    pub staff_role: Option<StaffRole>,
}

// ─── Enums ───────────────────────────────────────────────────────────────────

macro_rules! string_enum_impl {
    ($name:ident { $($variant:ident => $literal:literal),+ $(,)? }) => {
        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $literal),+
                }
            }

            pub fn parse(value: &str) -> Result<Self, CloudError> {
                match value {
                    $($literal => Ok(Self::$variant),)+
                    _ => Err(CloudError::new(format!(
                        "Invalid {} value: {}",
                        stringify!($name),
                        value
                    ))),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = CloudError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::parse(s)
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Private,
    Public,
}

string_enum_impl!(Visibility { Private => "private", Public => "public" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Manual,
    Generated,
}

string_enum_impl!(SourceType { Manual => "manual", Generated => "generated" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Approved,
    Pending,
    ChangesRequested,
    Rejected,
}

string_enum_impl!(ReviewStatus {
    Approved => "approved",
    Pending => "pending",
    ChangesRequested => "changes_requested",
    Rejected => "rejected",
});

/// Status a reviewer can submit (`calc_reviews.status` check).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    Approved,
    Rejected,
}

string_enum_impl!(ReviewVerdict { Approved => "approved", Rejected => "rejected" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicCalcSort {
    UpdatedDesc,
    CreatedDesc,
    CreatedAsc,
    TitleAsc,
}

string_enum_impl!(PublicCalcSort {
    UpdatedDesc => "updated_desc",
    CreatedDesc => "created_desc",
    CreatedAsc => "created_asc",
    TitleAsc => "title_asc",
});

impl Default for PublicCalcSort {
    fn default() -> Self {
        Self::UpdatedDesc
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportReason {
    IncorrectFormula,
    BadContent,
    Spam,
    Other,
}

string_enum_impl!(ReportReason {
    IncorrectFormula => "incorrect_formula",
    BadContent => "bad_content",
    Spam => "spam",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    Open,
    Reviewed,
    Dismissed,
}

string_enum_impl!(ReportStatus {
    Open => "open",
    Reviewed => "reviewed",
    Dismissed => "dismissed",
});

/// UI filter for the staff reports queue (`'open' | 'reviewed' | 'dismissed' | 'all'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReportStatusFilter {
    #[default]
    Open,
    Reviewed,
    Dismissed,
    All,
}

impl ReportStatusFilter {
    pub fn as_filter(self) -> Option<ReportStatus> {
        match self {
            Self::Open => Some(ReportStatus::Open),
            Self::Reviewed => Some(ReportStatus::Reviewed),
            Self::Dismissed => Some(ReportStatus::Dismissed),
            Self::All => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationType {
    Comment,
    ReviewApproved,
    ReviewRejected,
    ReportStatus,
    System,
}

string_enum_impl!(NotificationType {
    Comment => "comment",
    ReviewApproved => "review_approved",
    ReviewRejected => "review_rejected",
    ReportStatus => "report_status",
    System => "system",
});

// ─── Profiles ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub website_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<String>,
}

/// Patch for the `profiles` table.
///
/// Outer `Option` = "field omitted"; `Some(None)` serializes as JSON `null` to clear a column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ProfileUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website_url: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<Option<String>>,
}

impl ProfileUpdate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_display_name(mut self, display_name: impl Into<String>) -> Self {
        self.display_name = Some(display_name.into());
        self
    }

    pub fn with_bio(mut self, bio: Option<&str>) -> Self {
        self.bio = Some(bio.map(str::to_owned));
        self
    }

    pub fn with_avatar_url(mut self, avatar_url: Option<&str>) -> Self {
        self.avatar_url = Some(avatar_url.map(str::to_owned));
        self
    }

    pub fn with_website_url(mut self, website_url: Option<&str>) -> Self {
        self.website_url = Some(website_url.map(str::to_owned));
        self
    }

    pub fn with_banner_url(mut self, banner_url: Option<&str>) -> Self {
        self.banner_url = Some(banner_url.map(str::to_owned));
        self
    }
}

// ─── Calcs / versions ────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Calc {
    pub id: String,
    pub owner_id: String,
    pub title: String,
    pub visibility: Visibility,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionCountRow {
    #[serde(default)]
    pub count: i64,
}

/// Row from `calcs?select=*,calc_versions(count)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcWithVersionCount {
    #[serde(flatten)]
    pub calc: Calc,
    #[serde(default)]
    pub calc_versions: Vec<VersionCountRow>,
}

impl CalcWithVersionCount {
    pub fn version_count(&self) -> i64 {
        self.calc_versions.first().map(|row| row.count).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CalcUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

impl CalcUpdate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = Some(visibility);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalcVersion {
    pub id: String,
    pub calc_id: String,
    pub version_number: i64,
    pub source_type: SourceType,
    #[serde(default)]
    pub source_module: Option<String>,
    #[serde(default)]
    pub source_snapshot: Option<Value>,
    pub document: Value,
    #[serde(default)]
    pub created_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateCalcWithVersionResult {
    pub calc: Calc,
    pub version: CalcVersion,
}

// ─── Public summaries ────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicCalcVersion {
    pub id: String,
    pub version_number: i64,
    pub source_type: SourceType,
    #[serde(default)]
    pub source_module: Option<String>,
    #[serde(default)]
    pub source_snapshot: Option<Value>,
    pub created_at: String,
    #[serde(default)]
    pub document: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicCalcSummary {
    pub id: String,
    pub title: String,
    pub owner_id: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub owner_profile: Option<ProfileSummary>,
    #[serde(default)]
    pub latest_version: Option<PublicCalcVersion>,
    #[serde(default)]
    pub review_status: Option<ReviewStatus>,
    #[serde(default)]
    pub favorite_count: i64,
    #[serde(default)]
    pub comment_count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicCalcQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub search: Option<String>,
    pub source_module: Option<String>,
    pub owner_id: Option<String>,
    pub sort: Option<PublicCalcSort>,
    pub review_status: Option<ReviewStatus>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PublicCalcPage {
    pub items: Vec<PublicCalcSummary>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileWithPublicCalcs {
    pub profile: Option<ProfileSummary>,
    pub calcs: Vec<PublicCalcSummary>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcResultSummary {
    pub result: Option<String>,
    pub tier: Option<String>,
}

// ─── Social: comments, favorites, reports, notifications ────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcComment {
    pub id: String,
    pub calc_id: String,
    pub user_id: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicComment {
    pub id: String,
    pub calc_id: String,
    pub user_id: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub profile: Option<ProfileSummary>,
}

impl PublicComment {
    pub fn comment(&self) -> CalcComment {
        CalcComment {
            id: self.id.clone(),
            calc_id: self.calc_id.clone(),
            user_id: self.user_id.clone(),
            body: self.body.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteState {
    pub is_favorited: bool,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcReport {
    pub id: String,
    pub calc_id: String,
    pub reporter_id: String,
    pub reason: ReportReason,
    #[serde(default)]
    pub details: Option<String>,
    pub status: ReportStatus,
    pub created_at: String,
    #[serde(default)]
    pub reviewed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserNotification {
    pub id: String,
    pub user_id: String,
    #[serde(default)]
    pub actor_id: Option<String>,
    #[serde(default)]
    pub calc_id: Option<String>,
    #[serde(rename = "type")]
    pub notification_type: NotificationType,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub read_at: Option<String>,
    pub created_at: String,
}

// ─── Staff / reviews ─────────────────────────────────────────────────────────

pub const STAFF_ROLE_NAMES: &[&str] = &["Calc Group Member"];

pub fn is_staff_role_name(value: &str) -> bool {
    STAFF_ROLE_NAMES.contains(&value)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffRole {
    pub id: String,
    pub user_id: String,
    pub role_name: String,
    #[serde(default)]
    pub granted_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffProfileRef {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffWithProfile {
    pub id: String,
    pub user_id: String,
    pub role_name: String,
    #[serde(default)]
    pub granted_by: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub profile: Option<StaffProfileRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSearchResult {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcReview {
    pub id: String,
    pub calc_version_id: String,
    pub reviewer_id: String,
    pub status: ReviewVerdict,
    #[serde(default)]
    pub reason: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewerProfile {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffRoleRef {
    pub role_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcReviewWithProfile {
    pub id: String,
    pub calc_version_id: String,
    pub reviewer_id: String,
    pub status: ReviewVerdict,
    #[serde(default)]
    pub reason: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub reviewer: Option<ReviewerProfile>,
    #[serde(default)]
    pub staff_role: Option<StaffRoleRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewVersion {
    pub id: String,
    pub calc_id: String,
    pub version_number: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcReviewSummary {
    pub latest_version_id: Option<String>,
    pub latest_version_number: Option<i64>,
    pub latest_status: Option<ReviewStatus>,
    pub approved_version_number: Option<i64>,
    #[serde(default)]
    pub edited_after_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffReportCalc {
    pub title: String,
    pub owner_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffReport {
    pub id: String,
    pub calc_id: String,
    pub reporter_id: String,
    pub reason: ReportReason,
    #[serde(default)]
    pub details: Option<String>,
    pub status: ReportStatus,
    pub created_at: String,
    #[serde(default)]
    pub reviewed_at: Option<String>,
    #[serde(default)]
    pub calc: Option<StaffReportCalc>,
    #[serde(default)]
    pub reporter_profile: Option<ProfileSummary>,
}
