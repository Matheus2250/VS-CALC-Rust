//! Social/cloud pages: Posts hub, post view/editor, dashboard, profile, activity,
//! admin panel, settings, public author, auth modal and the "Save as Post" modal.
//!
//! All network work happens on background threads; results come back through
//! `std::sync::mpsc` channels polled from the UI thread (`update` or the page's
//! own `ui_*` method). `CloudClient` is blocking and not shared across threads.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout, Margin, RichText,
    Sense, Stroke, Ui,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cloud::{
    self, clean_post_title, extract_document_lines, format_clock_time, format_full_date, format_relative_time,
    format_short_date, format_short_date_time, get_calc_tags, get_source_module_label, summarize_calc_result,
    Account, AuthUser, Calc, CalcReviewSummary, CalcReviewWithProfile, CalcUpdate, CalcVersion,
    CalcWithVersionCount, CloudClient, CloudConfig, FavoriteState, Profile, ProfileSearchResult, ProfileSummary,
    ProfileUpdate, ProfileWithPublicCalcs, PublicCalcPage, PublicCalcQuery, PublicCalcSort, PublicCalcSummary,
    PublicComment, ReportReason, ReportStatus, ReportStatusFilter, ReviewStatus, ReviewVerdict, Session, SourceType,
    StaffReport, StaffRole, StaffWithProfile, UserNotification, Visibility, STAFF_ROLE_NAMES,
};
use crate::pages::{Actions, PageAction};
use crate::remote_image::{self, RemoteImage};
use crate::route::Route;
use crate::state::Settings;
use crate::theme::Theme;
use crate::tiptap::{markdown_to_tiptap, tiptap_to_markdown};
use crate::tiptap_view::{editor_toolbar, DocumentView, ToolbarState};
use crate::ui;
use crate::wiki::{TierType, WikiExportData};

const OFFLINE_MSG: &str = "Posts and accounts are not available in this version of the app.";
const PAGE_SIZE: u32 = 9;
/// Rows of columns set the spacing to zero to size them exactly; each column restores it.
const COLUMN_SPACING: f32 = 8.0;
const WEB_ORIGIN: &str = "https://vs-calc.vercel.app";
/// Redirect used for OAuth sign-in from the desktop app.
const OAUTH_REDIRECT: &str = "http://localhost:3000";

// ─────────────────────────────────────────────────────────────────────────────
// Small helpers
// ─────────────────────────────────────────────────────────────────────────────

fn config_from_settings(settings: &Settings) -> Option<CloudConfig> {
    let url = settings.effective_supabase_url()?;
    let key = settings.effective_supabase_key()?;
    Some(CloudConfig::new(url.trim().to_string(), key.trim().to_string()))
}

fn session_from_settings(settings: &Settings) -> Option<Session> {
    let value = settings.session.as_ref()?;
    let session: Session = serde_json::from_value(value.clone()).ok()?;
    if session.user_id.is_empty() || session.access_token.is_empty() {
        return None;
    }
    Some(session)
}

fn persist_session(settings: &mut Settings, session: Option<&Session>) {
    settings.session = session.and_then(|s| serde_json::to_value(s).ok());
    settings.save();
}

fn auth_user_from_session(session: &Session) -> AuthUser {
    AuthUser {
        id: session.user_id.clone(),
        email: session.email.clone(),
        user_metadata: session.user_metadata.clone(),
    }
}

fn public_post_url(id: &str) -> String {
    format!("{WEB_ORIGIN}/posts/{id}")
}

fn public_profile_url(id: &str) -> String {
    format!("{WEB_ORIGIN}/users/{id}")
}

fn is_http_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn safe_http_url(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if is_http_url(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn normalize_optional_url(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_http_url(trimmed) {
        Some(trimmed.to_string())
    } else {
        Some(format!("https://{trimmed}"))
    }
}

fn strip_http_prefix(value: &str) -> String {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") {
        trimmed[8..].to_string()
    } else if lower.starts_with("http://") {
        trimmed[7..].to_string()
    } else {
        trimmed.to_string()
    }
}

fn clamp_chars(value: &mut String, max: usize) {
    if value.chars().count() > max {
        if let Some((idx, _)) = value.char_indices().nth(max) {
            value.truncate(idx);
        }
    }
}

const PROFILE_SAVED_TTL: Duration = Duration::from_millis(2200);
const SETTINGS_SAVED_TTL: Duration = Duration::from_millis(2000);

fn saved_confirmation_visible(saved_at: Option<Instant>, ttl: Duration, now: Instant) -> bool {
    saved_at
        .map(|at| now.saturating_duration_since(at) < ttl)
        .unwrap_or(false)
}

fn saved_confirmation_repaint(saved_at: Option<Instant>, ttl: Duration, now: Instant) -> Option<Duration> {
    let at = saved_at?;
    let elapsed = now.saturating_duration_since(at);
    if elapsed < ttl {
        Some(ttl - elapsed)
    } else {
        None
    }
}

fn trimmed_name_unchanged(input: &str, current: Option<&str>) -> bool {
    current.map(|name| input.trim() == name).unwrap_or(false)
}

fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn seed_color(seed: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(0x1F, 0x6F, 0xB2),
        Color32::from_rgb(0x2E, 0x8B, 0x57),
        Color32::from_rgb(0x8A, 0x4F, 0xB5),
        Color32::from_rgb(0xB5, 0x5A, 0x2A),
        Color32::from_rgb(0x0E, 0x7C, 0x86),
        Color32::from_rgb(0xB0, 0x3A, 0x5B),
        Color32::from_rgb(0x4A, 0x5F, 0xB0),
        Color32::from_rgb(0x7A, 0x6A, 0x1F),
    ];
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    PALETTE[(hash % PALETTE.len() as u64) as usize]
}

// ─────────────────────────────────────────────────────────────────────────────
// Background task machinery
// ─────────────────────────────────────────────────────────────────────────────

struct InFlightGuard(Arc<AtomicUsize>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn spawn_task<T: Send + 'static>(
    counter: &Arc<AtomicUsize>,
    ctx: &egui::Context,
    f: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    let counter = counter.clone();
    counter.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let _guard = InFlightGuard(counter);
        let value = f();
        let _ = tx.send(value);
        ctx.request_repaint();
    });
    rx
}

type SlotMsg<T> = (String, Result<T, String>);

/// Polls a keyed slot receiver and stores the result when the key still matches.
fn poll_slot<T>(
    key: &mut Option<String>,
    data: &mut Option<Result<T, String>>,
    rx: &mut Option<Receiver<SlotMsg<T>>>,
    disconnected_msg: &str,
) {
    let Some(receiver) = rx.as_ref() else { return };
    match receiver.try_recv() {
        Ok((result_key, result)) => {
            *rx = None;
            if key.as_deref() == Some(result_key.as_str()) {
                *data = Some(result);
            }
        }
        Err(TryRecvError::Empty) => {}
        Err(TryRecvError::Disconnected) => {
            *rx = None;
            if data.is_none() {
                *data = Some(Err(disconnected_msg.to_string()));
            }
        }
    }
}

/// Keeps previously loaded data visible while a refetch is in flight; only drops a stale error.
fn keep_loaded_on_refetch<T>(data: &mut Option<Result<T, String>>) {
    if matches!(data, Some(Err(_))) {
        *data = None;
    }
}

fn draft_is_newer(draft_saved_at: &str, version_created_at: &str) -> bool {
    match (
        chrono::DateTime::parse_from_rfc3339(draft_saved_at.trim()),
        chrono::DateTime::parse_from_rfc3339(version_created_at.trim()),
    ) {
        (Ok(d), Ok(v)) => d > v,
        _ => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TipTap helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Port of `wikiDataToTipTapDoc` from `SaveAsPostButton.tsx`.
fn wiki_data_to_tiptap_doc(data: &WikiExportData) -> Value {
    let mut content: Vec<Value> = Vec::new();
    content.push(json!({
        "type": "heading",
        "attrs": { "level": 1 },
        "content": [{ "type": "text", "text": data.title }],
    }));
    content.push(json!({
        "type": "heading",
        "attrs": { "level": 2 },
        "content": [{ "type": "text", "text": "Inputs" }],
    }));
    let input_items: Vec<Value> = data
        .inputs
        .iter()
        .map(|input| {
            let unit = input
                .unit
                .as_deref()
                .filter(|u| !u.is_empty())
                .map(|u| format!(" {u}"))
                .unwrap_or_default();
            json!({
                "type": "listItem",
                "content": [{
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "marks": [{ "type": "bold" }], "text": format!("{}: ", input.label) },
                        { "type": "text", "text": format!("{}{}", input.value, unit) },
                    ],
                }],
            })
        })
        .collect();
    content.push(json!({ "type": "bulletList", "content": input_items }));

    if !data.steps.is_empty() {
        content.push(json!({
            "type": "heading",
            "attrs": { "level": 2 },
            "content": [{ "type": "text", "text": "Calculation" }],
        }));
        for (i, step) in data.steps.iter().enumerate() {
            content.push(json!({
                "type": "paragraph",
                "content": [{
                    "type": "text",
                    "marks": [{ "type": "bold" }],
                    "text": format!("Step {}: {}", i + 1, step.label),
                }],
            }));
            if let Some(substitution) = step.substitution.as_deref().filter(|s| !s.is_empty()) {
                content.push(json!({
                    "type": "codeBlock",
                    "content": [{ "type": "text", "text": substitution }],
                }));
            }
            content.push(json!({
                "type": "paragraph",
                "content": [
                    { "type": "text", "marks": [{ "type": "bold" }], "text": "Result: " },
                    { "type": "text", "text": step.result },
                ],
            }));
        }
    }

    content.push(json!({
        "type": "heading",
        "attrs": { "level": 2 },
        "content": [{ "type": "text", "text": "Result" }],
    }));
    let mut parts = vec![json!({
        "type": "text",
        "marks": [{ "type": "bold" }],
        "text": format!("{} {}", data.final_result.primary_value, data.final_result.primary_unit),
    })];
    if let Some(tier) = data.final_result.tier.as_deref().filter(|t| !t.is_empty()) {
        parts.push(json!({ "type": "text", "text": format!(" - {tier}") }));
    }
    content.push(json!({ "type": "paragraph", "content": parts }));

    json!({ "type": "doc", "content": content })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDoc<'a> {
    title: &'a str,
    calculator_type: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'a str>,
    inputs: Vec<SnapshotInput<'a>>,
    steps: Vec<SnapshotStep<'a>>,
    final_result: SnapshotFinal<'a>,
}

#[derive(Serialize)]
struct SnapshotInput<'a> {
    label: &'a str,
    value: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<&'a str>,
}

#[derive(Serialize)]
struct SnapshotStep<'a> {
    label: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    formula: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    substitution: Option<&'a str>,
    result: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotFinal<'a> {
    primary_value: &'a str,
    primary_unit: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tier: Option<&'a str>,
    tier_type: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_tier: Option<&'a str>,
    conversions: Vec<SnapshotConversion<'a>>,
}

#[derive(Serialize)]
struct SnapshotConversion<'a> {
    label: &'a str,
    value: &'a str,
}

/// Serializes `WikiExportData` with the same camelCase shape the web app stores in
/// `source_snapshot` (the Rust `WikiExportData` type itself does not implement `Serialize`).
fn wiki_data_to_snapshot(data: &WikiExportData) -> Value {
    let doc = SnapshotDoc {
        title: &data.title,
        calculator_type: &data.calculator_type,
        mode: data.mode.as_deref(),
        inputs: data
            .inputs
            .iter()
            .map(|input| SnapshotInput {
                label: &input.label,
                value: &input.value,
                unit: input.unit.as_deref(),
            })
            .collect(),
        steps: data
            .steps
            .iter()
            .map(|step| SnapshotStep {
                label: &step.label,
                formula: step.formula.as_deref(),
                substitution: step.substitution.as_deref(),
                result: &step.result,
                note: step.note.as_deref(),
            })
            .collect(),
        final_result: SnapshotFinal {
            primary_value: &data.final_result.primary_value,
            primary_unit: &data.final_result.primary_unit,
            tier: data.final_result.tier.as_deref(),
            tier_type: match data.final_result.tier_type {
                TierType::AttackPotency => "attackPotency",
                TierType::LiftingStrength => "liftingStrength",
            },
            speed_tier: data.final_result.speed_tier.as_deref(),
            conversions: data
                .final_result
                .conversions
                .iter()
                .map(|c| SnapshotConversion {
                    label: &c.label,
                    value: &c.value,
                })
                .collect(),
        },
    };
    serde_json::to_value(&doc).unwrap_or(Value::Null)
}

fn inline_to_plain_text(node: &Value, out: &mut String) {
    let Some(obj) = node.as_object() else { return };
    if let Some(text) = obj.get("text").and_then(Value::as_str) {
        out.push_str(text);
    }
    if let Some(content) = obj.get("content").and_then(Value::as_array) {
        for child in content {
            inline_to_plain_text(child, out);
        }
    }
}

fn node_plain_text(node: &Value) -> String {
    let mut out = String::new();
    inline_to_plain_text(node, &mut out);
    out
}

fn document_is_empty(doc: &Value) -> bool {
    match doc {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Object(obj) => {
            if let Some(content) = obj.get("content").and_then(Value::as_array) {
                content.is_empty()
            } else {
                let text = node_plain_text(doc);
                text.trim().is_empty()
            }
        }
        _ => true,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// SavePostModal
// ─────────────────────────────────────────────────────────────────────────────

pub struct SavePostModal {
    pub data: WikiExportData,
    pub title: String,
    pub visibility_public: bool,
    pub error: Option<String>,
    pub saving: bool,
    request_id: Option<u64>,
}

impl SavePostModal {
    pub fn new(data: WikiExportData) -> Self {
        let title = data.title.clone();
        Self { data, title, visibility_public: false, error: None, saving: false, request_id: None }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Page state structs
// ─────────────────────────────────────────────────────────────────────────────

pub struct HomeRecentState {
    pub loading: bool,
    pub offline: bool,
    pub error: Option<String>,
    pub items: Vec<PublicCalcSummary>,
    key: Option<String>,
    rx: Option<Receiver<SlotMsg<Vec<PublicCalcSummary>>>>,
}

impl Default for HomeRecentState {
    fn default() -> Self {
        Self { loading: false, offline: false, error: None, items: Vec::new(), key: None, rx: None }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PostsTab {
    All,
    Featured,
    Saved,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ReviewFilter {
    #[default]
    All,
    Approved,
    Pending,
    Rejected,
}

impl ReviewFilter {
    fn status(self) -> Option<ReviewStatus> {
        match self {
            ReviewFilter::All => None,
            ReviewFilter::Approved => Some(ReviewStatus::Approved),
            ReviewFilter::Pending => Some(ReviewStatus::Pending),
            ReviewFilter::Rejected => Some(ReviewStatus::Rejected),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum PostsMode {
    #[default]
    Posts,
    Authors,
}

struct PostsState {
    mode: PostsMode,
    tab: PostsTab,
    search_input: String,
    submitted_search: String,
    source_module: String,
    review_filter: ReviewFilter,
    sort: PublicCalcSort,
    page: u32,
    modules: Vec<String>,
    modules_loaded: bool,
    modules_rx: Option<Receiver<Result<Vec<String>, String>>>,
    page_key: Option<String>,
    page_data: Option<Result<PublicCalcPage, String>>,
    page_rx: Option<Receiver<SlotMsg<PublicCalcPage>>>,
    authors_input: String,
    authors_query: String,
    authors_key: Option<String>,
    authors_data: Option<Result<Vec<ProfileSearchResult>, String>>,
    authors_rx: Option<Receiver<SlotMsg<Vec<ProfileSearchResult>>>>,
}

impl Default for PostsState {
    fn default() -> Self {
        Self {
            mode: PostsMode::Posts,
            tab: PostsTab::All,
            search_input: String::new(),
            submitted_search: String::new(),
            source_module: "all".to_string(),
            review_filter: ReviewFilter::All,
            sort: PublicCalcSort::UpdatedDesc,
            page: 1,
            modules: Vec::new(),
            modules_loaded: false,
            modules_rx: None,
            page_key: None,
            page_data: None,
            page_rx: None,
            authors_input: String::new(),
            authors_query: String::new(),
            authors_key: None,
            authors_data: None,
            authors_rx: None,
        }
    }
}

#[derive(Clone)]
struct PostMain {
    calc: Calc,
    versions: Vec<CalcVersion>,
    owner_profile: Option<ProfileSummary>,
    review_summary: Option<CalcReviewSummary>,
    related: Vec<PublicCalcSummary>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CommentOp {
    Add,
    Edit,
    Delete,
}

struct ReviewSubmitOutcome {
    reviews: Vec<CalcReviewWithProfile>,
    summary: Option<CalcReviewSummary>,
}

struct PostViewState {
    post_id: Option<String>,
    select_latest_version: bool,
    main_key: Option<String>,
    main: Option<Result<PostMain, String>>,
    main_rx: Option<Receiver<SlotMsg<PostMain>>>,
    version_id: Option<String>,
    comments_key: Option<String>,
    comments: Option<Result<Vec<PublicComment>, String>>,
    comments_rx: Option<Receiver<SlotMsg<Vec<PublicComment>>>>,
    comment_op_rx: Option<Receiver<(String, CommentOp, Result<Vec<PublicComment>, String>)>>,
    comment_op: Option<CommentOp>,
    comment_input: String,
    editing_comment: Option<(String, String)>,
    pending_delete_comment: Option<String>,
    comments_error: Option<String>,
    reviews_key: Option<String>,
    reviews: Option<Result<Vec<CalcReviewWithProfile>, String>>,
    reviews_rx: Option<Receiver<SlotMsg<Vec<CalcReviewWithProfile>>>>,
    review_submit_rx: Option<Receiver<(String, Result<ReviewSubmitOutcome, String>)>>,
    review_form_open: bool,
    review_reason: String,
    review_error: Option<String>,
    review_submitting: bool,
    fav_key: Option<String>,
    fav_state: Option<Result<FavoriteState, String>>,
    fav_rx: Option<Receiver<SlotMsg<FavoriteState>>>,
    fav_toggle_rx: Option<Receiver<SlotMsg<FavoriteState>>>,
    fav_toggling: bool,
    report_open: bool,
    report_reason: ReportReason,
    report_details: String,
    report_submitting: bool,
    report_rx: Option<Receiver<Result<(), String>>>,
    report_error: Option<String>,
    report_message: Option<String>,
    copied_at: Option<Instant>,
}

impl PostViewState {
    fn new(post_id: &str) -> Self {
        Self {
            post_id: Some(post_id.to_string()),
            select_latest_version: false,
            main_key: None,
            main: None,
            main_rx: None,
            version_id: None,
            comments_key: None,
            comments: None,
            comments_rx: None,
            comment_op_rx: None,
            comment_op: None,
            comment_input: String::new(),
            editing_comment: None,
            pending_delete_comment: None,
            comments_error: None,
            reviews_key: None,
            reviews: None,
            reviews_rx: None,
            review_submit_rx: None,
            review_form_open: false,
            review_reason: String::new(),
            review_error: None,
            review_submitting: false,
            fav_key: None,
            fav_state: None,
            fav_rx: None,
            fav_toggle_rx: None,
            fav_toggling: false,
            report_open: false,
            report_reason: ReportReason::IncorrectFormula,
            report_details: String::new(),
            report_submitting: false,
            report_rx: None,
            report_error: None,
            report_message: None,
            copied_at: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct EditorDraft {
    #[serde(default)]
    title: String,
    #[serde(default)]
    visibility: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    saved_at: String,
}

fn draft_key(user_id: Option<&str>, post_id: Option<&str>) -> String {
    let user = user_id.map(str::trim).filter(|id| !id.is_empty()).unwrap_or("anonymous");
    let post = post_id.map(str::trim).filter(|id| !id.is_empty()).unwrap_or("new");
    format!("{user}:{post}")
}

fn migrate_legacy_drafts_in_map(
    drafts: &mut std::collections::BTreeMap<String, String>,
    user_id: &str,
) -> bool {
    let user = user_id.trim();
    if user.is_empty() {
        return false;
    }
    let legacy_keys: Vec<String> = drafts.keys().filter(|key| !key.contains(':')).cloned().collect();
    let mut changed = false;
    for legacy in legacy_keys {
        let Some(raw) = drafts.remove(&legacy) else { continue };
        let target = format!("{user}:{legacy}");
        if !drafts.contains_key(&target) {
            drafts.insert(target, raw);
        }
        changed = true;
    }
    changed
}

fn migrate_legacy_drafts(settings: &mut Settings, user_id: &str) -> bool {
    let changed = migrate_legacy_drafts_in_map(&mut settings.drafts, user_id);
    if changed {
        settings.save();
    }
    changed
}

fn read_draft_migrating(settings: &mut Settings, key: &str, legacy_key: &str) -> Option<EditorDraft> {
    if let Some(draft) = read_draft(settings, key) {
        if key != legacy_key && settings.drafts.remove(legacy_key).is_some() {
            settings.save();
        }
        return Some(draft);
    }
    if key == legacy_key {
        return None;
    }
    let raw = settings.drafts.remove(legacy_key)?;
    let draft = serde_json::from_str::<EditorDraft>(&raw).ok();
    if draft.is_some() {
        settings.drafts.insert(key.to_string(), raw);
    }
    settings.save();
    draft
}

fn read_draft(settings: &Settings, key: &str) -> Option<EditorDraft> {
    let raw = settings.drafts.get(key)?;
    match serde_json::from_str::<EditorDraft>(raw) {
        Ok(draft) => Some(draft),
        Err(_) => None,
    }
}

fn write_draft(settings: &mut Settings, key: &str, draft: &EditorDraft) {
    if let Ok(raw) = serde_json::to_string(draft) {
        settings.drafts.insert(key.to_string(), raw);
        settings.save();
    }
}

fn clear_draft(settings: &mut Settings, key: &str) {
    if settings.drafts.remove(key).is_some() {
        settings.save();
    }
}

struct EditorLoad {
    calc: Calc,
    versions: Vec<CalcVersion>,
}

struct EditorSaved {
    calc: Calc,
    versions: Vec<CalcVersion>,
}

enum PendingDiscard {
    Leave,
    SwitchVersion(CalcVersion),
}

#[derive(Default)]
struct EditorState {
    initialized_for: Option<String>,
    loading: bool,
    load_key: Option<String>,
    load_rx: Option<Receiver<SlotMsg<EditorLoad>>>,
    load_error: Option<String>,
    calc: Option<Calc>,
    versions: Vec<CalcVersion>,
    version_id: Option<String>,
    title: String,
    visibility_public: bool,
    text: String,
    original_document: Option<Value>,
    original_text: Option<String>,
    saving: bool,
    save_request_id: Option<u64>,
    save_rx: Option<Receiver<(u64, Result<EditorSaved, String>)>>,
    error: Option<String>,
    dirty: bool,
    draft_restored: bool,
    draft_saved_at: Option<String>,
    autosave_at: Option<Instant>,
    pending_discard: Option<PendingDiscard>,
}

#[derive(Clone)]
struct DashboardData {
    calcs: Vec<CalcWithVersionCount>,
    reviews: HashMap<String, CalcReviewSummary>,
}

#[derive(Default)]
struct DashboardState {
    key: Option<String>,
    data: Option<Result<DashboardData, String>>,
    rx: Option<Receiver<SlotMsg<DashboardData>>>,
    copied_id: Option<(String, Instant)>,
    delete_target: Option<(String, String)>,
    deleting: bool,
    delete_rx: Option<Receiver<(String, Result<(), String>)>>,
    action_error: Option<String>,
}

struct ProfilePageState {
    form_user: Option<String>,
    form_touched: bool,
    editing: bool,
    display_name: String,
    bio: String,
    avatar_url: String,
    website_url: String,
    banner_url: String,
    saving: bool,
    save_rx: Option<Receiver<Result<Profile, String>>>,
    error: Option<String>,
    saved_at: Option<Instant>,
    saved_key: Option<String>,
    saved: Option<Result<Vec<PublicCalcSummary>, String>>,
    saved_rx: Option<Receiver<SlotMsg<Vec<PublicCalcSummary>>>>,
    copied_at: Option<Instant>,
}

impl Default for ProfilePageState {
    fn default() -> Self {
        Self {
            form_user: None,
            form_touched: false,
            editing: false,
            display_name: String::new(),
            bio: String::new(),
            avatar_url: String::new(),
            website_url: String::new(),
            banner_url: String::new(),
            saving: false,
            save_rx: None,
            error: None,
            saved_at: None,
            saved_key: None,
            saved: None,
            saved_rx: None,
            copied_at: None,
        }
    }
}

#[derive(Clone)]
struct ActivityData {
    notifications: Vec<UserNotification>,
    my_posts: Vec<CalcWithVersionCount>,
    saved_posts: Vec<PublicCalcSummary>,
    recent_posts: Vec<PublicCalcSummary>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ActivityTab {
    #[default]
    Notifications,
    Recent,
}

#[derive(Default)]
struct ActivityState {
    tab: ActivityTab,
    key: Option<String>,
    data: Option<Result<ActivityData, String>>,
    rx: Option<Receiver<SlotMsg<ActivityData>>>,
    mark_rx: Option<Receiver<(String, String, Result<(), String>)>>,
    marking_id: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum AdminTab {
    #[default]
    Reports,
    Staff,
    Grant,
    Pending,
}

enum AdminMutation {
    ReportStatus { result: Result<(), String> },
    Grant { user_id: String, result: Result<(), String> },
    Revoke { result: Result<(), String> },
}

struct AdminState {
    tab: AdminTab,
    report_filter: ReportStatusFilter,
    reports_key: Option<String>,
    reports: Option<Result<Vec<StaffReport>, String>>,
    reports_rx: Option<Receiver<SlotMsg<Vec<StaffReport>>>>,
    staff_key: Option<String>,
    staff: Option<Result<Vec<StaffWithProfile>, String>>,
    staff_rx: Option<Receiver<SlotMsg<Vec<StaffWithProfile>>>>,
    pending_key: Option<String>,
    pending: Option<Result<Vec<PublicCalcSummary>, String>>,
    pending_rx: Option<Receiver<SlotMsg<Vec<PublicCalcSummary>>>>,
    search_input: String,
    search_query: String,
    search_key: Option<String>,
    search_results: Option<Result<Vec<ProfileSearchResult>, String>>,
    search_rx: Option<Receiver<SlotMsg<Vec<ProfileSearchResult>>>>,
    role_name: String,
    action_error: Option<String>,
    pending_revoke: Option<(String, String)>,
    mutation_rx: Option<Receiver<AdminMutation>>,
    updating_report_id: Option<String>,
    granting_id: Option<String>,
    revoking: bool,
}

impl Default for AdminState {
    fn default() -> Self {
        Self {
            tab: AdminTab::Reports,
            report_filter: ReportStatusFilter::Open,
            reports_key: None,
            reports: None,
            reports_rx: None,
            staff_key: None,
            staff: None,
            staff_rx: None,
            pending_key: None,
            pending: None,
            pending_rx: None,
            search_input: String::new(),
            search_query: String::new(),
            search_key: None,
            search_results: None,
            search_rx: None,
            role_name: STAFF_ROLE_NAMES.first().copied().unwrap_or("Calc Group Member").to_string(),
            action_error: None,
            pending_revoke: None,
            mutation_rx: None,
            updating_report_id: None,
            granting_id: None,
            revoking: false,
        }
    }
}

struct SettingsState {
    name_touched: bool,
    name_sync: Option<String>,
    display_name: String,
    saving_name: bool,
    name_saved_at: Option<Instant>,
    name_error: Option<String>,
    name_rx: Option<Receiver<Result<Profile, String>>>,
    exporting: bool,
    export_rx: Option<Receiver<Result<Value, String>>>,
    export_json: Option<String>,
    export_path_message: Option<String>,
    export_error: Option<String>,
    delete_modal_open: bool,
    deleting: bool,
    delete_rx: Option<Receiver<Result<(), String>>>,
    delete_error: Option<String>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            name_touched: false,
            name_sync: None,
            display_name: String::new(),
            saving_name: false,
            name_saved_at: None,
            name_error: None,
            name_rx: None,
            exporting: false,
            export_rx: None,
            export_json: None,
            export_path_message: None,
            export_error: None,
            delete_modal_open: false,
            deleting: false,
            delete_rx: None,
            delete_error: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum AuthorSort {
    #[default]
    BestMatch,
    UpdatedDesc,
    CreatedDesc,
    TitleAsc,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum AuthorTab {
    #[default]
    Posts,
    About,
}

struct AuthorState {
    author_id: Option<String>,
    key: Option<String>,
    data: Option<Result<ProfileWithPublicCalcs, String>>,
    rx: Option<Receiver<SlotMsg<ProfileWithPublicCalcs>>>,
    tab: AuthorTab,
    type_filter: String,
    review_filter: ReviewFilter,
    sort: AuthorSort,
    page: u32,
    copied_at: Option<Instant>,
}

impl Default for AuthorState {
    fn default() -> Self {
        Self {
            author_id: None,
            key: None,
            data: None,
            rx: None,
            tab: AuthorTab::default(),
            type_filter: "all".to_string(),
            review_filter: ReviewFilter::All,
            sort: AuthorSort::BestMatch,
            page: 1,
            copied_at: None,
        }
    }
}

#[derive(Default)]
struct AuthModalState {
    email: String,
    email_sent: bool,
    sending_email: bool,
    email_error: Option<String>,
    link_input: String,
    submitting_link: bool,
    link_error: Option<String>,
    google_error: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// SocialState
// ─────────────────────────────────────────────────────────────────────────────

pub struct SocialState {
    config: Option<CloudConfig>,
    session: Option<Session>,
    profile: Option<Profile>,
    staff_role: Option<StaffRole>,
    account_loaded: bool,
    account_in_flight: bool,
    account_rx: Option<Receiver<(String, Account)>>,
    refresh_rx: Option<Receiver<Result<Session, String>>>,
    refresh_attempt_at: Option<Instant>,
    in_flight: Arc<AtomicUsize>,
    auth: AuthModalState,
    otp_rx: Option<Receiver<Result<(), String>>>,
    redirect_rx: Option<Receiver<Result<Session, String>>>,
    save_post_rx: Option<Receiver<(u64, Result<String, String>)>>,
    save_post_request_id: Option<u64>,
    save_post_pending: Option<(u64, Result<String, String>)>,
    save_post_modal_visible: bool,
    legacy_drafts_migrated: bool,
    next_request_id: u64,
    home: HomeRecentState,
    posts: PostsState,
    post_view: PostViewState,
    editor: EditorState,
    dashboard: DashboardState,
    profile_page: ProfilePageState,
    activity: ActivityState,
    admin: AdminState,
    settings_page: SettingsState,
    author: AuthorState,
    pending_routes: Vec<Route>,
    document_view: DocumentView,
    editor_toolbar: ToolbarState,
    pending_toasts: Vec<String>,
}

impl SocialState {
    pub fn new(settings: &Settings) -> Self {
        let config = config_from_settings(settings);
        let session = session_from_settings(settings);
        Self {
            config,
            session,
            profile: None,
            staff_role: None,
            account_loaded: false,
            account_in_flight: false,
            account_rx: None,
            refresh_rx: None,
            refresh_attempt_at: None,
            in_flight: Arc::new(AtomicUsize::new(0)),
            auth: AuthModalState::default(),
            otp_rx: None,
            redirect_rx: None,
            save_post_rx: None,
            save_post_request_id: None,
            save_post_pending: None,
            save_post_modal_visible: false,
            legacy_drafts_migrated: false,
            next_request_id: 1,
            home: HomeRecentState::default(),
            posts: PostsState::default(),
            post_view: PostViewState::new(""),
            editor: EditorState::default(),
            dashboard: DashboardState::default(),
            profile_page: ProfilePageState::default(),
            activity: ActivityState::default(),
            admin: AdminState::default(),
            settings_page: SettingsState::default(),
            author: AuthorState::default(),
            pending_routes: Vec::new(),
            pending_toasts: Vec::new(),
            document_view: DocumentView::default(),
            editor_toolbar: ToolbarState::default(),
        }
    }

    pub fn is_logged_in(&self) -> bool {
        self.session.is_some()
    }

    /// Returns a fresh blocking cloud client for background work, if Supabase is configured.
    pub fn cloud_client(&self) -> Option<CloudClient> {
        self.make_client()
    }

    pub fn avatar_url(&self) -> Option<String> {
        self.profile.as_ref().and_then(|p| p.avatar_url.clone())
    }

    pub fn display_name(&self) -> String {
        if let Some(profile) = &self.profile {
            if !profile.display_name.trim().is_empty() {
                return profile.display_name.clone();
            }
        }
        if let Some(name) = self.metadata_string("full_name").or_else(|| self.metadata_string("name")) {
            return name;
        }
        if let Some(email) = self.session.as_ref().and_then(|s| s.email.as_deref()) {
            if let Some(prefix) = email.split('@').next().filter(|p| !p.is_empty()) {
                return prefix.to_string();
            }
        }
        "User".to_string()
    }

    pub fn is_staff(&self) -> bool {
        self.staff_role.is_some()
    }

    fn metadata_string(&self, key: &str) -> Option<String> {
        self.session
            .as_ref()
            .and_then(|s| s.user_metadata.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    fn user_id(&self) -> Option<String> {
        self.session.as_ref().map(|s| s.user_id.clone())
    }

    fn user_email(&self) -> Option<String> {
        self.session.as_ref().and_then(|s| s.email.clone())
    }

    fn staff_role_name(&self) -> Option<String> {
        self.staff_role.as_ref().map(|r| r.role_name.clone())
    }

    fn make_client(&self) -> Option<CloudClient> {
        let config = self.config.as_ref()?;
        Some(CloudClient::with_session(config.clone(), self.session.clone()))
    }

    fn alloc_request_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);
        id
    }

    fn spawn_oneshot<T: Send + 'static>(
        &self,
        ctx: &egui::Context,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Receiver<T> {
        spawn_task(&self.in_flight, ctx, f)
    }

    fn start_slot<T: Send + 'static>(
        &self,
        ctx: &egui::Context,
        key: String,
        f: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Receiver<SlotMsg<T>> {
        spawn_task(&self.in_flight, ctx, move || (key, f()))
    }

    fn spawn_detached(&self, f: impl FnOnce() + Send + 'static) {
        // Fire-and-forget work (e.g. remote logout) is not tracked as pending UI work.
        std::thread::spawn(f);
    }

    pub fn has_pending(&self) -> bool {
        self.in_flight.load(Ordering::SeqCst) > 0
    }

    pub fn flush_pending(&mut self, actions: &mut Actions) {
        for route in self.pending_routes.drain(..) {
            actions.push(PageAction::Navigate(route));
        }
        for msg in self.pending_toasts.drain(..) {
            actions.push(PageAction::Toast(msg));
        }
    }

    /// Marks cached lists and post detail stale while keeping their current data visible.
    /// Pending receivers are dropped so an older response cannot overwrite the refetch.
    fn invalidate_caches(&mut self, reset_post_version: bool) {
        self.home.key = None;
        self.home.rx = None;
        self.posts.page_key = None;
        self.posts.page_rx = None;
        self.post_view.main_key = None;
        self.post_view.main_rx = None;
        self.post_view.comments_key = None;
        self.post_view.comments_rx = None;
        self.post_view.reviews_key = None;
        self.post_view.reviews_rx = None;
        self.post_view.fav_key = None;
        self.post_view.fav_rx = None;
        if reset_post_version {
            self.post_view.select_latest_version = true;
        }
        self.dashboard.key = None;
        self.dashboard.rx = None;
        self.activity.key = None;
        self.activity.rx = None;
        self.profile_page.saved_key = None;
        self.profile_page.saved_rx = None;
        self.author.key = None;
        self.author.rx = None;
    }

    fn poll_save_post_rx(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.save_post_rx {
            match rx.try_recv() {
                Ok((request_id, result)) => {
                    self.save_post_rx = None;
                    self.save_post_request_id = None;
                    if result.is_ok() {
                        self.invalidate_caches(false);
                    }
                    self.save_post_pending = Some((request_id, result));
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.save_post_rx = None;
                    if let Some(request_id) = self.save_post_request_id.take() {
                        self.save_post_pending =
                            Some((request_id, Err("Failed to create post".to_string())));
                    }
                }
            }
        }
    }

    fn handle_save_post_result(&mut self, result: Result<String, String>) {
        match result {
            Ok(calc_id) => {
                self.pending_toasts.push("Post created.".to_string());
                self.pending_routes.push(Route::PostEdit(Some(calc_id)));
            }
            Err(msg) => self.pending_toasts.push(msg),
        }
    }

    fn poll_save_post_result(&mut self, ctx: &egui::Context) {
        let was_visible = self.save_post_modal_visible;
        self.save_post_modal_visible = false;
        self.poll_save_post_rx(ctx);
        if was_visible {
            return;
        }
        if let Some((_request_id, result)) = self.save_post_pending.take() {
            self.handle_save_post_result(result);
        }
    }

    pub fn sign_out(&mut self, settings: &mut Settings) {
        let session = self.session.take();
        self.profile = None;
        self.staff_role = None;
        self.account_loaded = false;
        self.account_in_flight = false;
        self.account_rx = None;
        self.refresh_rx = None;
        self.refresh_attempt_at = None;
        self.otp_rx = None;
        self.redirect_rx = None;
        self.auth = AuthModalState::default();
        self.home = HomeRecentState::default();
        self.posts.page_key = None;
        self.posts.page_data = None;
        self.posts.page_rx = None;
        self.dashboard = DashboardState::default();
        self.profile_page = ProfilePageState::default();
        self.activity = ActivityState::default();
        self.admin = AdminState::default();
        self.settings_page = SettingsState::default();
        self.editor.load_rx = None;
        self.editor.save_rx = None;
        self.post_view.fav_key = None;
        self.post_view.fav_state = None;
        self.post_view.fav_rx = None;
        self.post_view.fav_toggling = false;
        persist_session(settings, None);
        if let (Some(config), Some(session)) = (self.config.clone(), session) {
            self.spawn_detached(move || {
                let mut client = CloudClient::with_session(config, Some(session));
                let _ = client.sign_out();
            });
        }
    }

    pub fn update(&mut self, ctx: &egui::Context, settings: &mut Settings) {
        self.editor_poll_autosave(ctx, settings);
        if !self.legacy_drafts_migrated {
            if let Some(uid) = self.user_id() {
                let _ = migrate_legacy_drafts(settings, &uid);
                self.legacy_drafts_migrated = true;
            }
        }
        self.poll_save_post_result(ctx);

        // Poll account loading.
        if let Some(rx) = &self.account_rx {
            match rx.try_recv() {
                Ok((user_id, account)) => {
                    self.account_rx = None;
                    self.account_in_flight = false;
                    if self.session.as_ref().map(|s| s.user_id == user_id).unwrap_or(false) {
                        self.profile = account.profile;
                        self.staff_role = account.staff_role;
                        self.account_loaded = true;
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.account_rx = None;
                    self.account_in_flight = false;
                    self.account_loaded = true;
                }
            }
        }

        // Poll token refresh.
        let mut refresh_failed_permanently = false;
        if let Some(rx) = &self.refresh_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.refresh_rx = None;
                    match result {
                        Ok(new_session) => {
                            if self.session.is_some() {
                                self.session = Some(new_session.clone());
                                persist_session(settings, Some(&new_session));
                            }
                        }
                        Err(msg) => {
                            let lower = msg.to_ascii_lowercase();
                            if lower.contains("invalid refresh token")
                                || lower.contains("refresh token not found")
                                || lower.contains("invalid_grant")
                                || lower.contains("refresh token is invalid")
                            {
                                refresh_failed_permanently = true;
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.refresh_rx = None;
                }
            }
        }
        if refresh_failed_permanently {
            self.sign_out(settings);
            return;
        }

        if self.session.is_some() {
            if let Some(client) = self.make_client() {
                if !self.account_loaded && !self.account_in_flight {
                    if let Some(session) = self.session.clone() {
                        let user = auth_user_from_session(&session);
                        let uid = session.user_id.clone();
                        let rx = self.spawn_oneshot(ctx, move || {
                            let account = client.load_account(&user);
                            (uid, account)
                        });
                        self.account_rx = Some(rx);
                        self.account_in_flight = true;
                    }
                }
            }

            // Refresh the session when the access token is about to expire.
            let should_refresh = match (&self.session, &self.config) {
                (Some(session), Some(_)) => {
                    !session.refresh_token.is_empty()
                        && session.expires_at <= chrono::Utc::now().timestamp() + 60
                        && self.refresh_rx.is_none()
                        && self
                            .refresh_attempt_at
                            .map(|t| t.elapsed() > Duration::from_secs(30))
                            .unwrap_or(true)
                }
                _ => false,
            };
            if should_refresh {
                if let (Some(mut client), Some(session)) = (self.make_client(), self.session.clone()) {
                    client.set_session(Some(session));
                    self.refresh_attempt_at = Some(Instant::now());
                    let rx = self.spawn_oneshot(ctx, move || {
                        client.refresh_session().map_err(|e| e.message)
                    });
                    self.refresh_rx = Some(rx);
                }
            }
        }
    }

    pub fn set_posts_search(&mut self, q: &str) {
        let query = q.trim().to_string();
        self.posts.mode = PostsMode::Posts;
        self.posts.tab = PostsTab::All;
        self.posts.search_input = query.clone();
        self.posts.submitted_search = query;
        self.posts.source_module = "all".to_string();
        self.posts.review_filter = ReviewFilter::All;
        self.posts.sort = PublicCalcSort::UpdatedDesc;
        self.posts.page = 1;
        self.posts.page_key = None;
        self.posts.page_data = None;
        self.posts.page_rx = None;
    }

    pub fn set_authors_search(&mut self, q: &str) {
        let query = q.trim().to_string();
        self.posts.mode = PostsMode::Authors;
        self.posts.authors_input = query.clone();
        self.posts.authors_query = query;
        self.posts.authors_key = None;
        self.posts.authors_data = None;
        self.posts.authors_rx = None;
    }

    /// Loads (or returns) the recent public calcs shown on the Home page.
    pub fn home_recent(&mut self, ctx: &egui::Context) -> &HomeRecentState {
        if self.config.is_none() {
            self.home.offline = true;
            self.home.loading = false;
            self.home.error = None;
            self.home.items.clear();
            self.home.rx = None;
            self.home.key = None;
            return &self.home;
        }
        if self.home.offline {
            self.home.offline = false;
            self.home.key = None;
            self.home.rx = None;
        }
        if self.home.key.is_none() && self.home.rx.is_none() {
            if let Some(client) = self.make_client() {
                let key = "home_recent".to_string();
                let rx = self.start_slot(ctx, key.clone(), move || {
                    client.get_recent_public_calcs(5).map_err(|e| e.message)
                });
                self.home.key = Some(key);
                self.home.loading = true;
                self.home.error = None;
                self.home.rx = Some(rx);
            }
        }
        if let Some(rx) = &self.home.rx {
            match rx.try_recv() {
                Ok((key, result)) => {
                    self.home.rx = None;
                    self.home.loading = false;
                    if self.home.key.as_deref() == Some(key.as_str()) {
                        match result {
                            Ok(items) => {
                                self.home.items = items;
                                self.home.error = None;
                            }
                            Err(msg) => {
                                self.home.items.clear();
                                self.home.error = Some(msg);
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.home.rx = None;
                    self.home.loading = false;
                    self.home.error = Some("Failed to load public posts".to_string());
                }
            }
        }
        &self.home
    }

    // ─── Auth modal ──────────────────────────────────────────────────────────

    pub fn auth_modal(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        settings: &mut Settings,
        open: &mut bool,
        toast: &mut Option<(String, Instant)>,
    ) {
        // Poll magic link request.
        if let Some(rx) = &self.otp_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.otp_rx = None;
                    self.auth.sending_email = false;
                    match result {
                        Ok(()) => {
                            self.auth.email_sent = true;
                            self.auth.email_error = None;
                        }
                        Err(msg) => {
                            self.auth.email_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.otp_rx = None;
                    self.auth.sending_email = false;
                    self.auth.email_error = Some("Could not send the sign-in link. Please try again.".to_string());
                }
            }
        }

        // Poll redirect-link sign in.
        if let Some(rx) = &self.redirect_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.redirect_rx = None;
                    self.auth.submitting_link = false;
                    match result {
                        Ok(session) => {
                            self.session = Some(session.clone());
                            self.profile = None;
                            self.staff_role = None;
                            self.account_loaded = false;
                            self.account_in_flight = false;
                            self.account_rx = None;
                            persist_session(settings, Some(&session));
                            self.auth = AuthModalState::default();
                            *open = false;
                            *toast = Some(("Signed in.".to_string(), Instant::now()));
                        }
                        Err(msg) => {
                            self.auth.link_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.redirect_rx = None;
                    self.auth.submitting_link = false;
                    self.auth.link_error = Some("Could not complete sign-in. Please try again.".to_string());
                }
            }
        }

        let tooltip = "After approving access in your browser, copy the full redirect URL (it starts with http://localhost:3000/#access_token=...) and paste it below to finish signing in.";
        let mut window_open = *open;
        egui::Window::new("Sign in to VS Calc")
            .open(&mut window_open)
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                    if self.config.is_none() {
                        ui.add(
                            egui::Label::new(RichText::new(OFFLINE_MSG).size(14.0).color(theme.text_secondary))
                                .wrap(),
                        );
                        return;
                    }

                    if self.auth.email_sent {
                        egui::Frame::new()
                            .fill(theme.panel_bg)
                            .stroke(Stroke::new(1.0_f32, theme.panel_border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new("@").size(30.0).color(theme.accent_primary).strong());
                                    ui.label(RichText::new("Check your email").size(18.0).color(theme.text_primary).strong());
                                    let email = self.auth.email.trim().to_string();
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "We sent a magic link to {email}. Click the link in the email to sign in, then paste the redirect URL below."
                                            ))
                                            .size(13.5)
                                            .color(theme.text_secondary),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(4.0);
                                    if ui::secondary_button(ui, theme, "Use a different email").clicked() {
                                        self.auth.email_sent = false;
                                        self.auth.email_error = None;
                                    }
                                });
                            });
                        ui.add_space(10.0);
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Sign in to save your calculations, create posts, and review content.")
                                    .size(14.0)
                                    .color(theme.text_secondary),
                            )
                            .wrap(),
                        );
                        ui.add_space(8.0);
                        if ui::primary_button(ui, theme, "Continue with Google").clicked() {
                            if let Some(client) = self.make_client() {
                                let url = client.oauth_authorize_url("google", OAUTH_REDIRECT);
                                match open::that(&url) {
                                    Ok(()) => self.auth.google_error = None,
                                    Err(_) => self.auth.google_error = Some("Failed to launch Google Sign In".to_string()),
                                }
                            }
                        }
                        if let Some(err) = &self.auth.google_error {
                            ui::error_box(ui, theme, err);
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Browser sign-in opens Google. After signing in, copy the redirect URL and paste it below.",
                                    )
                                    .size(12.0)
                                    .color(theme.text_muted),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("or continue with email").size(12.0).color(theme.text_muted));
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("Email address").size(14.0).color(theme.text_primary).strong());
                        let mut submit_email = false;
                        let resp = singleline(ui, theme, &mut self.auth.email, "you@email.com", f32::INFINITY);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            submit_email = true;
                        }
                        if ui::primary_button(ui, theme, if self.auth.sending_email { "Sending..." } else { "Send Magic Link" }).clicked() {
                            submit_email = true;
                        }
                        if submit_email && !self.auth.sending_email {
                            let email = self.auth.email.trim().to_string();
                            if email.is_empty() || !email.contains('@') {
                                self.auth.email_error = Some("Enter a valid email address.".to_string());
                            } else if let Some(client) = self.make_client() {
                                self.auth.email_error = None;
                                self.auth.sending_email = true;
                                let email_clone = email.clone();
                                let rx = self.spawn_oneshot(ctx, move || {
                                    client.sign_in_with_otp(&email_clone).map_err(|e| e.message)
                                });
                                self.otp_rx = Some(rx);
                            } else {
                                self.auth.email_error = Some(OFFLINE_MSG.to_string());
                            }
                        }
                        if let Some(err) = &self.auth.email_error {
                            ui.add_space(2.0);
                            ui::error_box(ui, theme, err);
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }

                    // Desktop completion: paste the redirect URL containing tokens.
                    ui.label(RichText::new("Paste the sign-in link / redirect URL").size(14.0).color(theme.text_primary).strong());
                    ui.add(
                        egui::Label::new(RichText::new(tooltip).size(12.0).color(theme.text_muted)).wrap(),
                    );
                    ui.add_space(2.0);
                    multiline(
                        ui,
                        theme,
                        &mut self.auth.link_input,
                        "http://localhost:3000/#access_token=...&refresh_token=...",
                        3,
                    );
                    ui.add_space(2.0);
                    let mut complete = false;
                    if ui::primary_button(
                        ui,
                        theme,
                        if self.auth.submitting_link { "Signing in..." } else { "Complete sign-in" },
                    )
                    .clicked()
                    {
                        complete = true;
                    }
                    if complete && !self.auth.submitting_link {
                        let link = self.auth.link_input.trim().to_string();
                        if link.is_empty() {
                            self.auth.link_error = Some("Paste the sign-in link first.".to_string());
                        } else if let Some(client) = self.make_client() {
                            self.auth.link_error = None;
                            self.auth.submitting_link = true;
                            let rx = self.spawn_oneshot(ctx, move || {
                                client.parse_session_from_redirect(&link).map_err(|e| e.message)
                            });
                            self.redirect_rx = Some(rx);
                        } else {
                            self.auth.link_error = Some(OFFLINE_MSG.to_string());
                        }
                    }
                    if let Some(err) = &self.auth.link_error {
                        ui.add_space(2.0);
                        ui::error_box(ui, theme, err);
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(RichText::new("Privacy Policy").size(15.0).color(theme.text_primary).strong());
                    ui.label(RichText::new("Last updated: April 2026").size(12.0).color(theme.text_muted));
                    let policy = |ui: &mut Ui, text: &str| {
                        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(theme.text_secondary)).wrap());
                    };
                    policy(
                        ui,
                        "We respect your privacy. This policy explains what data VS Calc collects, how it's used, and your rights over it.",
                    );
                    ui.label(RichText::new("What we collect").size(12.5).color(theme.text_primary).strong());
                    policy(
                        ui,
                        "When you sign in with Google, we receive your email address, full name, and profile picture URL. We also store a display name you can set yourself, along with the calculations you create - including inputs, results, and image URLs you add to posts.",
                    );
                    ui.label(RichText::new("How we use your data").size(12.5).color(theme.text_primary).strong());
                    policy(
                        ui,
                        "Your data is used exclusively to authenticate you, link your calculations to your account, and make the platform work. We never sell, rent, or share your data with third parties for commercial or advertising purposes.",
                    );
                    ui.label(RichText::new("Third-party services").size(12.5).color(theme.text_primary).strong());
                    policy(
                        ui,
                        "We use Google OAuth for authentication and Supabase for database storage. Images added to posts are loaded from the external URLs you provide. Each service processes only the data necessary for its function.",
                    );
                    ui.label(RichText::new("Age restriction").size(12.5).color(theme.text_primary).strong());
                    policy(
                        ui,
                        "VS Calc is intended for users aged 18 and over. By creating an account, you confirm that you are at least 18 years old. We do not knowingly collect data from minors. If we become aware that a user is under 18, we will delete their account and all associated data immediately.",
                    );
                    ui.label(RichText::new("Your rights").size(12.5).color(theme.text_primary).strong());
                    policy(
                        ui,
                        "You can export all your data at any time in JSON format. You can permanently delete your account and all associated data - at any time from the Settings page.",
                    );
                });
                if self.auth.sending_email || self.auth.submitting_link {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
            });
        *open = window_open && *open;
    }

    // ─── Save as Post modal ──────────────────────────────────────────────────

    pub fn save_post_modal(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        modal: &mut SavePostModal,
        _settings: &Settings,
        open: &mut bool,
        toast: &mut Option<(String, Instant)>,
        created: &mut Option<String>,
    ) {
        self.poll_save_post_rx(ctx);
        self.save_post_modal_visible = true;
        if let Some((request_id, result)) = self.save_post_pending.take() {
            if modal.request_id == Some(request_id) {
                modal.saving = false;
                match result {
                    Ok(calc_id) => {
                        *open = false;
                        modal.error = None;
                        *created = Some(calc_id);
                        *toast = Some(("Post created.".to_string(), Instant::now()));
                    }
                    Err(msg) => {
                        modal.error = Some(msg);
                    }
                }
            } else {
                self.handle_save_post_result(result);
            }
        }

        let mut window_open = *open;
        let mut cancel = false;
        egui::Window::new("Save as Calculation Post")
            .open(&mut window_open)
            .collapsible(false)
            .resizable(true)
            .default_width(440.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if let Some(err) = &modal.error {
                    ui::error_box(ui, theme, err);
                    ui.add_space(4.0);
                }
                if !modal.saving {
                    ui::text_field(ui, theme, &mut modal.title, "Title", "Post title");
                } else {
                    ui.label(RichText::new("Title").size(14.0).color(theme.text_primary).strong());
                    ui.label(RichText::new(&modal.title).size(14.0).color(theme.text_secondary));
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Visibility").size(14.0).color(theme.text_primary).strong());
                ui.add_enabled_ui(!modal.saving, |ui| {
                    segmented(
                        ui,
                        theme,
                        &[(false, "Private"), (true, "Public")],
                        &mut modal.visibility_public,
                    );
                });
                ui.add_space(10.0);
                let mut create = false;
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!modal.saving, |ui| {
                        if ui::primary_button(ui, theme, if modal.saving { "Creating..." } else { "Create Post" }).clicked() {
                            create = true;
                        }
                        if ui::secondary_button(ui, theme, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
                if create && !modal.saving {
                    let title = modal.title.trim().to_string();
                    if title.is_empty() {
                        modal.error = Some("Title is required".to_string());
                    } else if let Some(client) = self.make_client() {
                        let request_id = self.alloc_request_id();
                        let data = modal.data.clone();
                        let visibility = if modal.visibility_public { Visibility::Public } else { Visibility::Private };
                        modal.saving = true;
                        modal.error = None;
                        modal.request_id = Some(request_id);
                        self.save_post_request_id = Some(request_id);
                        self.save_post_pending = None;
                        let rx = self.spawn_oneshot(ctx, move || {
                            let document = wiki_data_to_tiptap_doc(&data);
                            let snapshot = wiki_data_to_snapshot(&data);
                            let result = client.create_calc_with_version(
                                &title,
                                visibility,
                                &document,
                                SourceType::Generated,
                                Some(data.calculator_type.as_str()),
                                Some(&snapshot),
                            );
                            (request_id, result.map(|res| res.calc.id).map_err(|e| e.message))
                        });
                        self.save_post_rx = Some(rx);
                    } else {
                        modal.error = Some(OFFLINE_MSG.to_string());
                    }
                }
            });
        if cancel && !modal.saving {
            window_open = false;
        }
        if modal.saving {
            // The modal cannot be dismissed while the post is being created.
            window_open = true;
        }
        *open = window_open && *open;
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Shared UI widgets
// ─────────────────────────────────────────────────────────────────────────────

fn singleline(ui: &mut Ui, theme: &Theme, value: &mut String, hint: &str, width: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(ui::hint(hint))
            .desired_width(width)
            .text_color(theme.text_primary)
            .background_color(theme.input_bg),
    )
}

fn multiline(ui: &mut Ui, theme: &Theme, value: &mut String, hint: &str, rows: usize) -> egui::Response {
    ui.add(
        egui::TextEdit::multiline(value)
            .hint_text(ui::hint(hint))
            .desired_rows(rows)
            .desired_width(f32::INFINITY)
            .text_color(theme.text_primary)
            .background_color(theme.input_bg),
    )
}

fn combo_owned<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    width: f32,
    current: &mut T,
    options: &[(T, String)],
) -> bool {
    let mut changed = false;
    let selected = options
        .iter()
        .find(|(value, _)| *value == *current)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(id)
        .selected_text(RichText::new(selected).size(13.0))
        .width(width)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui.selectable_value(current, value.clone(), label).changed() {
                    changed = true;
                }
            }
        });
    changed
}

fn segmented<T: PartialEq + Copy>(ui: &mut Ui, theme: &Theme, options: &[(T, &str)], current: &mut T) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme.panel_bg)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, label) in options {
                    let active = *current == *value;
                    let btn = egui::Button::new(
                        RichText::new(*label)
                            .size(13.0)
                            .color(if active { Color32::WHITE } else { theme.text_secondary })
                            .strong(),
                    )
                    .fill(if active { theme.accent_primary } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT))
                    .corner_radius(CornerRadius::same(6));
                    if ui.add(btn).clicked() && !active {
                        *current = *value;
                        changed = true;
                    }
                }
            });
        });
    changed
}

fn badge(ui: &mut Ui, theme: &Theme, text: &str, fg: Color32) {
    let bg = tint(fg, if theme.dark { 46 } else { 26 });
    let border = tint(fg, if theme.dark { 150 } else { 110 });
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(fg).strong());
        });
}

fn review_badge(ui: &mut Ui, theme: &Theme, status: Option<ReviewStatus>, pending_label: &str) {
    match status {
        Some(ReviewStatus::Approved) => badge(ui, theme, "Approved", theme.accent_success),
        Some(ReviewStatus::Rejected) => badge(ui, theme, "Rejected", theme.accent_danger),
        Some(ReviewStatus::Pending) | Some(ReviewStatus::ChangesRequested) => {
            badge(ui, theme, pending_label, theme.accent_warning)
        }
        None => {}
    }
}

fn visibility_badge(ui: &mut Ui, theme: &Theme, visibility: Visibility) {
    match visibility {
        Visibility::Public => badge(ui, theme, "Public", theme.accent_primary),
        Visibility::Private => badge(ui, theme, "Private", theme.text_muted),
    }
}

fn report_status_label(status: ReportStatus) -> &'static str {
    match status {
        ReportStatus::Open => "Open",
        ReportStatus::Reviewed => "Reviewed",
        ReportStatus::Dismissed => "Dismissed",
    }
}

fn report_reason_label(reason: ReportReason) -> &'static str {
    match reason {
        ReportReason::IncorrectFormula => "Incorrect formula",
        ReportReason::BadContent => "Bad content",
        ReportReason::Spam => "Spam",
        ReportReason::Other => "Other",
    }
}

fn report_status_color(theme: &Theme, status: ReportStatus) -> Color32 {
    match status {
        ReportStatus::Open => theme.accent_warning,
        ReportStatus::Reviewed => theme.accent_success,
        ReportStatus::Dismissed => theme.text_muted,
    }
}

/// Paints `texture` covering `rect`, cropping the overflow like CSS `object-fit: cover`.
fn paint_cover(ui: &Ui, rect: egui::Rect, texture: &egui::TextureHandle, radius: CornerRadius) {
    let image = texture.size_vec2();
    if image.x <= 0.0 || image.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let scale = (rect.width() / image.x).max(rect.height() / image.y);
    let half = egui::vec2(rect.width() / (image.x * scale), rect.height() / (image.y * scale)) * 0.5;
    let center = egui::pos2(0.5, 0.5);
    egui::Image::new(egui::load::SizedTexture::new(texture.id(), rect.size()))
        .uv(egui::Rect::from_min_max(center - half, center + half))
        .corner_radius(radius)
        .paint_at(ui, rect);
}

/// Profile cover: the user's banner, or a personal colour while it loads or when there is none.
fn profile_cover(ui: &mut Ui, seed: &str, banner_url: Option<&str>) {
    let width = ui.available_width();
    let size = egui::vec2(width, (width * 0.16).clamp(96.0, 176.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
    ui.painter().rect_filled(rect, radius, seed_color(seed));
    if let Some(url) = safe_http_url(banner_url) {
        if let RemoteImage::Ready(texture) = remote_image::get(ui.ctx(), &url, remote_image::LARGE) {
            paint_cover(ui, rect, &texture, radius);
        }
    }
}

fn avatar_square(ui: &mut Ui, name: &str, src: Option<&str>, seed: &str, size: f32) {
    let color = seed_color(seed);
    let initial = name
        .chars()
        .find(|c| !c.is_whitespace())
        .unwrap_or('U')
        .to_uppercase()
        .next()
        .unwrap_or('U');
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = CornerRadius::same((size * 0.25) as u8);
    if let Some(url) = safe_http_url(src) {
        if let RemoteImage::Ready(texture) = remote_image::get(ui.ctx(), &url, remote_image::AVATAR) {
            paint_cover(ui, rect, &texture, radius);
            return;
        }
    }
    ui.painter().rect_filled(rect, radius, color);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial.to_string(),
        FontId::new(size * 0.45, FontFamily::Proportional),
        Color32::WHITE,
    );
}

fn offline_panel(ui: &mut Ui, theme: &Theme) {
    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Not available").size(19.0).color(theme.text_primary).strong());
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(OFFLINE_MSG).size(14.0).color(theme.text_secondary)).wrap());
        });
}

fn loading_panel(ui: &mut Ui, theme: &Theme, text: &str) {
    ui::card_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(text).size(14.0).color(theme.text_muted));
    });
}

/// Error card with a "Try again" button. Returns true when retry was clicked.
fn error_panel(ui: &mut Ui, theme: &Theme, title: &str, message: &str) -> bool {
    let mut retry = false;
    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(title).size(19.0).color(theme.text_primary).strong());
                ui.add(egui::Label::new(RichText::new(message).size(14.0).color(theme.text_secondary)).wrap());
                ui.add_space(8.0);
                if ui::secondary_button(ui, theme, "Try again").clicked() {
                    retry = true;
                }
            });
        });
    retry
}

fn empty_card(ui: &mut Ui, theme: &Theme, title: &str, message: &str) {
    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(title).size(18.0).color(theme.text_primary).strong());
                ui.add(egui::Label::new(RichText::new(message).size(13.5).color(theme.text_secondary)).wrap());
            });
        });
}

fn grid_columns(ui: &Ui) -> usize {
    let width = ui.available_width();
    if width >= 1120.0 {
        3
    } else if width >= 720.0 {
        2
    } else {
        1
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// PostCard (port of PostCard.tsx)
// ─────────────────────────────────────────────────────────────────────────────

fn post_card(ui: &mut Ui, theme: &Theme, calc: &PublicCalcSummary, hide_author: bool) -> bool {
    let summary = summarize_calc_result(calc);
    let module_label = get_source_module_label(
        calc.latest_version
            .as_ref()
            .and_then(|v| v.source_module.as_deref()),
    );
    let author = calc
        .owner_profile
        .as_ref()
        .map(|p| p.display_name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Unknown user".to_string());
    let review_tags = ["approved", "pending", "rejected"];
    let visible_tags: Vec<String> = get_calc_tags(calc)
        .into_iter()
        .filter(|tag| {
            !review_tags.contains(&tag.as_str())
                && *tag != module_label
                && Some(tag.as_str()) != summary.tier.as_deref()
        })
        .take(3)
        .collect();

    let resp = ui::card_frame(theme).show(ui, |ui| {
        ui.set_min_height(142.0);
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&module_label).size(11.5).color(theme.accent_primary).strong());
            review_badge(ui, theme, calc.review_status, "Awaiting review");
        });
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(clean_post_title(&calc.title))
                    .size(16.0)
                    .color(theme.text_link)
                    .strong(),
            )
            .wrap(),
        );
        if summary.tier.is_some() || summary.result.is_some() {
            ui.add_space(4.0);
            if let Some(tier) = &summary.tier {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Tier:").size(12.5).color(theme.label_strong).strong());
                    ui.add(egui::Label::new(RichText::new(tier).size(12.5).color(theme.text_primary)).wrap());
                });
            }
            if let Some(result) = &summary.result {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Result:").size(12.5).color(theme.label_strong).strong());
                    ui.add(egui::Label::new(RichText::new(result).size(12.5).color(theme.text_primary)).wrap());
                });
            }
        }
        if !visible_tags.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for tag in &visible_tags {
                    egui::Frame::new()
                        .fill(theme.panel_bg)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(RichText::new(tag).size(11.0).color(theme.text_secondary));
                        });
                }
            });
        }
        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            if hide_author {
                ui.label(
                    RichText::new(format_relative_time(&calc.updated_at))
                        .size(12.0)
                        .color(theme.text_muted),
                );
            } else {
                let short_author = if author.chars().count() > 26 {
                    let cut: String = author.chars().take(25).collect();
                    format!("{cut}…")
                } else {
                    author.clone()
                };
                ui.label(
                    RichText::new(format!(
                        "by {short_author} · {}",
                        format_relative_time(&calc.updated_at)
                    ))
                    .size(12.0)
                    .color(theme.text_muted),
                )
                .on_hover_text(format!("by {author}"));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(version) = &calc.latest_version {
                    ui.label(
                        RichText::new(format!("v{}", version.version_number))
                            .size(11.5)
                            .color(theme.text_muted),
                    );
                }
                ui.label(
                    RichText::new(format!("{} comments", calc.comment_count))
                        .size(11.5)
                        .color(theme.text_muted),
                );
                ui.label(
                    RichText::new(format!("{} saves", calc.favorite_count))
                        .size(11.5)
                        .color(theme.text_muted),
                );
            });
        });
    });
    let click_id = ui.next_auto_id();
    let card_resp = ui.interact(resp.response.rect, click_id, Sense::click());
    if card_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    card_resp.clicked()
}

fn post_card_grid(
    ui: &mut Ui,
    theme: &Theme,
    posts: &[PublicCalcSummary],
    hide_author: bool,
    _id_salt: &str,
) -> Option<String> {
    if posts.is_empty() {
        return None;
    }
    let cols = grid_columns(ui);
    let gap = 14.0;
    let total = ui.available_width();
    let card_w = ((total - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    let mut clicked: Option<String> = None;
    for row in posts.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, post) in row.iter().enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(card_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                        ui.set_width(card_w);
                        if post_card(ui, theme, post, hide_author) {
                            clicked = Some(post.id.clone());
                        }
                    },
                );
            }
        });
        ui.add_space(gap);
    }
    clicked
}

fn pager_ui(ui: &mut Ui, theme: &Theme, page: u32, page_count: u32) -> Option<u32> {
    let mut target = None;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(page > 1, |ui| {
            if ui::secondary_button(ui, theme, "Previous").clicked() {
                target = Some(page - 1);
            }
        });
        ui.label(
            RichText::new(format!("Page {page} of {page_count}"))
                .size(13.0)
                .color(theme.text_secondary),
        );
        ui.add_enabled_ui(page < page_count, |ui| {
            if ui::secondary_button(ui, theme, "Next").clicked() {
                target = Some(page + 1);
            }
        });
    });
    target
}

// ─────────────────────────────────────────────────────────────────────────────
// Posts hub (port of PublicPosts.tsx + author search mode)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    fn poll_posts(&mut self) {
        let p = &mut self.posts;
        poll_slot(
            &mut p.page_key,
            &mut p.page_data,
            &mut p.page_rx,
            "Could not load public posts right now.",
        );
        poll_slot(
            &mut p.authors_key,
            &mut p.authors_data,
            &mut p.authors_rx,
            "Search failed. Please try again.",
        );
        if let Some(rx) = &p.modules_rx {
            match rx.try_recv() {
                Ok(result) => {
                    p.modules_rx = None;
                    p.modules = result.unwrap_or_default();
                    p.modules_loaded = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    p.modules_rx = None;
                    p.modules_loaded = true;
                }
            }
        }
    }

    fn ensure_posts_page(&mut self, ctx: &egui::Context) {
        let tab = self.posts.tab;
        let desired = match tab {
            PostsTab::All => format!(
                "all|{}|{}|{}|{}|{}",
                self.posts.submitted_search,
                self.posts.source_module,
                self.posts.review_filter as u8,
                self.posts.sort.as_str(),
                self.posts.page
            ),
            PostsTab::Featured => "featured".to_string(),
            PostsTab::Saved => format!("saved|{}", self.user_id().unwrap_or_default()),
        };
        if self.posts.page_key.as_deref() == Some(desired.as_str()) {
            return;
        }
        let Some(client) = self.make_client() else { return };
        match tab {
            PostsTab::All => {
                let query = PublicCalcQuery {
                    page: Some(self.posts.page.max(1)),
                    page_size: Some(PAGE_SIZE),
                    search: if self.posts.submitted_search.is_empty() {
                        None
                    } else {
                        Some(self.posts.submitted_search.clone())
                    },
                    source_module: if self.posts.source_module == "all" {
                        None
                    } else {
                        Some(self.posts.source_module.clone())
                    },
                    owner_id: None,
                    sort: Some(self.posts.sort),
                    review_status: self.posts.review_filter.status(),
                };
                let rx = self.start_slot(ctx, desired.clone(), move || {
                    client.get_public_calcs(&query).map_err(|e| e.message)
                });
                self.posts.page_key = Some(desired);
                keep_loaded_on_refetch(&mut self.posts.page_data);
                self.posts.page_rx = Some(rx);
            }
            PostsTab::Featured => {
                let rx = self.start_slot(ctx, desired.clone(), move || {
                    let items = client.get_approved_public_calcs(60).map_err(|e| e.message)?;
                    let total = items.len() as i64;
                    Ok(PublicCalcPage { items, total, page: 1, page_size: 60, has_more: false })
                });
                self.posts.page_key = Some(desired);
                keep_loaded_on_refetch(&mut self.posts.page_data);
                self.posts.page_rx = Some(rx);
            }
            PostsTab::Saved => {
                let rx = self.start_slot(ctx, desired.clone(), move || {
                    let items = client.get_user_favorite_calcs().map_err(|e| e.message)?;
                    let total = items.len() as i64;
                    Ok(PublicCalcPage { items, total, page: 1, page_size: 60, has_more: false })
                });
                self.posts.page_key = Some(desired);
                keep_loaded_on_refetch(&mut self.posts.page_data);
                self.posts.page_rx = Some(rx);
            }
        }
    }

    pub fn ui_posts(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, _settings: &mut Settings) {
        let ctx = ui.ctx().clone();
        self.poll_posts();
        self.flush_pending(actions);

        // Header.
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui::h1(ui, theme, "Posts");
                ui.add(
                    egui::Label::new(
                        RichText::new("Calculations shared by the community and reviewed by the Calc Group.")
                            .size(15.0)
                            .color(theme.text_secondary),
                    )
                    .wrap(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::primary_button(ui, theme, "+ New post").clicked() {
                    actions.push(PageAction::Navigate(Route::PostEdit(None)));
                }
            });
        });
        ui.add_space(8.0);

        if self.config.is_none() {
            offline_panel(ui, theme);
            return;
        }

        if !self.posts.modules_loaded && self.posts.modules_rx.is_none() {
            if let Some(client) = self.make_client() {
                let rx = self.spawn_oneshot(&ctx, move || {
                    client.get_public_calc_source_modules().map_err(|e| e.message)
                });
                self.posts.modules_rx = Some(rx);
            }
        }

        if !self.is_logged_in() && self.posts.tab == PostsTab::Saved {
            self.posts.tab = PostsTab::All;
            self.posts.page = 1;
        }

        let mut tabs_vec: Vec<(PostsTab, &str)> = vec![(PostsTab::All, "All posts"), (PostsTab::Featured, "Featured")];
        if self.is_logged_in() {
            tabs_vec.push((PostsTab::Saved, "Saved"));
        }
        if ui::tabs(ui, theme, &tabs_vec, &mut self.posts.tab) {
            self.posts.mode = PostsMode::Posts;
            self.posts.page = 1;
        }
        ui.add_space(6.0);

        if self.posts.mode == PostsMode::Authors {
            self.posts_authors_ui(ui, theme, actions, &ctx);
            return;
        }

        // Toolbar (All posts tab only, mirroring PublicPosts.tsx).
        if self.posts.tab == PostsTab::All {
            let mut submit = false;
            let mut clear_search = false;
            ui.horizontal_wrapped(|ui| {
                let resp = singleline(
                    ui,
                    theme,
                    &mut self.posts.search_input,
                    "Search by title or author...",
                    300.0,
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                if ui::secondary_button(ui, theme, "Search").clicked() {
                    submit = true;
                }
                if !self.posts.search_input.is_empty() && ui::secondary_button(ui, theme, "Clear").clicked() {
                    clear_search = true;
                }
            });
            if submit {
                self.posts.submitted_search = self.posts.search_input.trim().to_string();
                self.posts.page = 1;
            }
            if clear_search {
                self.posts.search_input.clear();
                self.posts.submitted_search.clear();
                self.posts.page = 1;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if segmented(
                    ui,
                    theme,
                    &[
                        (ReviewFilter::All, "All"),
                        (ReviewFilter::Approved, "Approved"),
                        (ReviewFilter::Pending, "Pending"),
                        (ReviewFilter::Rejected, "Rejected"),
                    ],
                    &mut self.posts.review_filter,
                ) {
                    self.posts.page = 1;
                }
                let mut module_options: Vec<(String, String)> =
                    vec![("all".to_string(), "All types".to_string())];
                for module in &self.posts.modules {
                    module_options.push((module.clone(), get_source_module_label(Some(module))));
                }
                if combo_owned(ui, "posts-type-filter", 170.0, &mut self.posts.source_module, &module_options) {
                    self.posts.page = 1;
                }
                let sort_options: Vec<(PublicCalcSort, String)> = vec![
                    (PublicCalcSort::UpdatedDesc, "Most recent".to_string()),
                    (PublicCalcSort::CreatedDesc, "Newest created".to_string()),
                    (PublicCalcSort::CreatedAsc, "Oldest created".to_string()),
                    (PublicCalcSort::TitleAsc, "A-Z".to_string()),
                ];
                if combo_owned(ui, "posts-sort", 160.0, &mut self.posts.sort, &sort_options) {
                    self.posts.page = 1;
                }
                let has_active_filters = !self.posts.search_input.is_empty()
                    || !self.posts.submitted_search.is_empty()
                    || self.posts.source_module != "all"
                    || self.posts.review_filter != ReviewFilter::All
                    || self.posts.sort != PublicCalcSort::UpdatedDesc;
                if has_active_filters && ui::secondary_button(ui, theme, "Reset").clicked() {
                    self.posts.search_input.clear();
                    self.posts.submitted_search.clear();
                    self.posts.source_module = "all".to_string();
                    self.posts.review_filter = ReviewFilter::All;
                    self.posts.sort = PublicCalcSort::UpdatedDesc;
                    self.posts.page = 1;
                }
            });
            ui.add_space(6.0);
        }

        self.ensure_posts_page(&ctx);
        let tab = self.posts.tab;
        let has_active_filters = !self.posts.search_input.is_empty()
            || !self.posts.submitted_search.is_empty()
            || self.posts.source_module != "all"
            || self.posts.review_filter != ReviewFilter::All
            || self.posts.sort != PublicCalcSort::UpdatedDesc;

        let page_state = self.posts.page_data.clone();
        let mut retry = false;
        match page_state {
            None => {
                loading_panel(ui, theme, "Loading posts...");
            }
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Something went wrong", &format!("Could not load public posts right now. ({msg})")) {
                    retry = true;
                }
            }
            Some(Ok(page)) => {
                let (visible, total, current_page, page_count): (Vec<PublicCalcSummary>, i64, u32, u32) =
                    if tab == PostsTab::All {
                        let ps = page.page_size.max(1);
                        let count = if page.total > 0 {
                            ((page.total as u64 + ps as u64 - 1) / ps as u64) as u32
                        } else {
                            1
                        };
                        (page.items.clone(), page.total, page.page.max(1), count.max(1))
                    } else {
                        let total = page.items.len() as i64;
                        let ps = PAGE_SIZE;
                        let count = (((total.max(0) as u64) + ps as u64 - 1) / ps as u64) as u32;
                        let page_count = count.max(1);
                        let current = self.posts.page.clamp(1, page_count);
                        if self.posts.page != current {
                            self.posts.page = current;
                        }
                        let start = ((current - 1) * ps) as usize;
                        let end = (start + ps as usize).min(page.items.len());
                        let slice = if start < page.items.len() {
                            page.items[start..end].to_vec()
                        } else {
                            Vec::new()
                        };
                        (slice, total, current, page_count)
                    };

                if visible.is_empty() {
                    match tab {
                        PostsTab::Saved => {
                            empty_card(ui, theme, "No saved posts", "Save a post from its page to find it here.");
                        }
                        PostsTab::Featured => {
                            empty_card(ui, theme, "Nothing featured yet", "Posts approved by the Calc Group appear here.");
                        }
                        PostsTab::All if has_active_filters => {
                            empty_card(
                                ui,
                                theme,
                                "No matching posts",
                                "Try another review filter or clear the current search.",
                            );
                            ui.add_space(6.0);
                            if ui::secondary_button(ui, theme, "Clear filters").clicked() {
                                self.posts.search_input.clear();
                                self.posts.submitted_search.clear();
                                self.posts.source_module = "all".to_string();
                                self.posts.review_filter = ReviewFilter::All;
                                self.posts.sort = PublicCalcSort::UpdatedDesc;
                                self.posts.page = 1;
                            }
                        }
                        PostsTab::All => {
                            empty_card(ui, theme, "No public posts yet", "Shared calculation posts will appear here.");
                            ui.add_space(6.0);
                            if ui::primary_button(ui, theme, "Create the first post").clicked() {
                                actions.push(PageAction::Navigate(Route::PostEdit(None)));
                            }
                        }
                    }
                } else {
                    let salt = match tab {
                        PostsTab::All => "posts-grid",
                        PostsTab::Featured => "featured-grid",
                        PostsTab::Saved => "saved-grid",
                    };
                    if let Some(post_id) = post_card_grid(ui, theme, &visible, false, salt) {
                        actions.push(PageAction::Navigate(Route::PostView(post_id)));
                    }
                }

                if total > 0 {
                    ui.add_space(8.0);
                    let ps = if tab == PostsTab::All { page.page_size.max(1) as i64 } else { PAGE_SIZE as i64 };
                    let first = (current_page as i64 - 1) * ps + 1;
                    let last = (current_page as i64 * ps).min(total);
                    let label = format!(
                        "{first}–{last} of {total} post{}",
                        if total == 1 { "" } else { "s" }
                    );
                    let mut new_page: Option<u32> = None;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).size(13.0).color(theme.text_secondary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            new_page = pager_ui(ui, theme, current_page, page_count);
                        });
                    });
                    if let Some(next_page) = new_page {
                        self.posts.page = next_page;
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
        if retry {
            self.posts.page_key = None;
            self.posts.page_data = None;
            self.posts.page_rx = None;
            ui.ctx().request_repaint();
        }
    }

    fn posts_authors_ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, ctx: &egui::Context) {
        let mut submit = false;
        ui.horizontal_wrapped(|ui| {
            let resp = singleline(ui, theme, &mut self.posts.authors_input, "Author display name...", 280.0);
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if ui::primary_button(ui, theme, "Search authors").clicked() {
                submit = true;
            }
            if ui::secondary_button(ui, theme, "Back to posts").clicked() {
                self.posts.mode = PostsMode::Posts;
                self.posts.page = 1;
                ui.ctx().request_repaint();
            }
        });
        if submit {
            self.posts.authors_query = self.posts.authors_input.trim().to_string();
            self.posts.authors_key = None;
            self.posts.authors_data = None;
            self.posts.authors_rx = None;
        }
        ui.add_space(6.0);
        if self.posts.authors_query.is_empty() {
            ui::muted(ui, theme, "Type a display name to search for authors.");
            return;
        }
        let desired = format!("authors|{}", self.posts.authors_query);
        if self.posts.authors_key.as_deref() != Some(desired.as_str()) {
            if let Some(client) = self.make_client() {
                let query = self.posts.authors_query.clone();
                let rx = self.start_slot(ctx, desired.clone(), move || {
                    client.search_profiles(&query).map_err(|e| e.message)
                });
                self.posts.authors_key = Some(desired);
                self.posts.authors_data = None;
                self.posts.authors_rx = Some(rx);
            }
        }
        let data = self.posts.authors_data.clone();
        let query = self.posts.authors_query.clone();
        match data {
            None => loading_panel(ui, theme, "Searching authors..."),
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Search failed", &msg) {
                    self.posts.authors_key = None;
                    self.posts.authors_data = None;
                    self.posts.authors_rx = None;
                    ui.ctx().request_repaint();
                }
            }
            Some(Ok(list)) => {
                ui.label(
                    RichText::new(format!(
                        "{} author{} for \"{query}\"",
                        list.len(),
                        if list.len() == 1 { "" } else { "s" }
                    ))
                    .size(13.5)
                    .color(theme.text_secondary),
                );
                ui.add_space(4.0);
                if list.is_empty() {
                    empty_card(
                        ui,
                        theme,
                        "No authors found",
                        "Try another display name or check the spelling.",
                    );
                } else {
                    for author in list {
                        let name = if author.display_name.trim().is_empty() {
                            "Unknown user".to_string()
                        } else {
                            author.display_name.clone()
                        };
                        let resp = ui::card_frame(theme).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                avatar_square(ui, &name, author.avatar_url.as_deref(), &author.id, 36.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).size(15.5).color(theme.text_link).strong());
                                    ui.label(RichText::new("View profile →").size(12.0).color(theme.text_muted));
                                });
                            });
                        });
                        let click_id = ui.next_auto_id();
                        let r = ui.interact(resp.response.rect, click_id, Sense::click());
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if r.clicked() {
                            actions.push(PageAction::Navigate(Route::PublicAuthor(author.id.clone())));
                        }
                        ui.add_space(4.0);
                    }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Post view (port of PostView.tsx)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    fn poll_post_view(&mut self) {
        let mut invalidate = false;
        let pv = &mut self.post_view;
        poll_slot(&mut pv.main_key, &mut pv.main, &mut pv.main_rx, "Post not found");
        poll_slot(
            &mut pv.comments_key,
            &mut pv.comments,
            &mut pv.comments_rx,
            "Could not load comments.",
        );
        poll_slot(
            &mut pv.reviews_key,
            &mut pv.reviews,
            &mut pv.reviews_rx,
            "Could not load the reviews for this version.",
        );
        poll_slot(
            &mut pv.fav_key,
            &mut pv.fav_state,
            &mut pv.fav_rx,
            "Could not load favorite state.",
        );

        if let Some(rx) = &pv.fav_toggle_rx {
            match rx.try_recv() {
                Ok((key, result)) => {
                    pv.fav_toggle_rx = None;
                    pv.fav_toggling = false;
                    if pv.fav_key.as_deref() == Some(key.as_str()) {
                        match result {
                            Ok(state) => {
                                pv.fav_state = Some(Ok(state));
                                invalidate = true;
                            }
                            Err(msg) => self.pending_toasts.push(msg),
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    pv.fav_toggle_rx = None;
                    pv.fav_toggling = false;
                }
            }
        }

        if let Some(rx) = &pv.comment_op_rx {
            match rx.try_recv() {
                Ok((key, op, result)) => {
                    pv.comment_op_rx = None;
                    pv.comment_op = None;
                    match result {
                        Ok(list) => {
                            if pv.comments_key.as_deref() == Some(key.as_str()) {
                                pv.comments = Some(Ok(list));
                            }
                            pv.comments_error = None;
                            invalidate = true;
                            match op {
                                CommentOp::Add => pv.comment_input.clear(),
                                CommentOp::Edit => pv.editing_comment = None,
                                CommentOp::Delete => pv.pending_delete_comment = None,
                            }
                        }
                        Err(msg) => {
                            pv.comments_error = Some(msg.clone());
                            if op == CommentOp::Delete {
                                pv.pending_delete_comment = None;
                            }
                            self.pending_toasts.push(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    pv.comment_op_rx = None;
                    pv.comment_op = None;
                    pv.pending_delete_comment = None;
                    pv.comments_error = Some("Could not update comments.".to_string());
                }
            }
        }

        if let Some(rx) = &pv.review_submit_rx {
            match rx.try_recv() {
                Ok((key, result)) => {
                    pv.review_submit_rx = None;
                    pv.review_submitting = false;
                    match result {
                        Ok(outcome) => {
                            if pv.reviews_key.as_deref() == Some(key.as_str()) {
                                pv.reviews = Some(Ok(outcome.reviews));
                            }
                            if let Some(Ok(main)) = &mut pv.main {
                                if outcome.summary.is_some() {
                                    main.review_summary = outcome.summary;
                                }
                            }
                            pv.review_form_open = false;
                            pv.review_reason.clear();
                            pv.review_error = None;
                            invalidate = true;
                            self.pending_toasts.push("Review submitted.".to_string());
                        }
                        Err(msg) => pv.review_error = Some(msg),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    pv.review_submit_rx = None;
                    pv.review_submitting = false;
                    pv.review_error = Some("Review failed".to_string());
                }
            }
        }

        if let Some(rx) = &pv.report_rx {
            match rx.try_recv() {
                Ok(result) => {
                    pv.report_rx = None;
                    pv.report_submitting = false;
                    match result {
                        Ok(()) => {
                            pv.report_open = false;
                            pv.report_details.clear();
                            pv.report_error = None;
                            pv.report_message = Some("Report sent to the moderation queue.".to_string());
                        }
                        Err(msg) => pv.report_error = Some(msg),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    pv.report_rx = None;
                    pv.report_submitting = false;
                    pv.report_error = Some("Could not send the report.".to_string());
                }
            }
        }
        if invalidate {
            self.invalidate_caches(false);
        }
    }

    fn start_favorite_toggle(&mut self, ctx: &egui::Context, calc_id: &str, favorite: bool) {
        let Some(client) = self.make_client() else {
            self.pending_toasts.push(OFFLINE_MSG.to_string());
            return;
        };
        let key = self.post_view.fav_key.clone().unwrap_or_else(|| format!("fav|{calc_id}|anon"));
        let calc_id = calc_id.to_string();
        self.post_view.fav_toggling = true;
        let rx = self.spawn_oneshot(ctx, move || {
            let result: Result<FavoriteState, String> = (|| {
                client.toggle_favorite(&calc_id, favorite).map_err(|e| e.message)?;
                client.get_favorite_state(&calc_id).map_err(|e| e.message)
            })();
            (key, result)
        });
        self.post_view.fav_toggle_rx = Some(rx);
    }

    fn start_comment_op(
        &mut self,
        ctx: &egui::Context,
        calc_id: &str,
        op: CommentOp,
        comment_id: Option<String>,
        body: Option<String>,
    ) {
        if self.post_view.comment_op.is_some() {
            return;
        }
        let Some(client) = self.make_client() else {
            self.post_view.comments_error = Some(OFFLINE_MSG.to_string());
            return;
        };
        let key = self
            .post_view
            .comments_key
            .clone()
            .unwrap_or_else(|| format!("comments|{calc_id}"));
        let calc_id = calc_id.to_string();
        self.post_view.comment_op = Some(op);
        self.post_view.comments_error = None;
        let rx = self.spawn_oneshot(ctx, move || {
            let result: Result<Vec<PublicComment>, String> = (|| {
                match op {
                    CommentOp::Add => {
                        client
                            .add_public_calc_comment(&calc_id, body.as_deref().unwrap_or(""))
                            .map_err(|e| e.message)?;
                    }
                    CommentOp::Edit => {
                        client
                            .update_public_calc_comment(
                                comment_id.as_deref().unwrap_or(""),
                                body.as_deref().unwrap_or(""),
                            )
                            .map_err(|e| e.message)?;
                    }
                    CommentOp::Delete => {
                        client
                            .delete_public_calc_comment(comment_id.as_deref().unwrap_or(""))
                            .map_err(|e| e.message)?;
                    }
                }
                client.get_public_calc_comments(&calc_id).map_err(|e| e.message)
            })();
            (key, op, result)
        });
        self.post_view.comment_op_rx = Some(rx);
    }

    fn start_review_submit(
        &mut self,
        ctx: &egui::Context,
        calc_id: &str,
        version_id: &str,
        approve: bool,
        reason: String,
    ) {
        let Some(client) = self.make_client() else {
            self.post_view.review_error = Some(OFFLINE_MSG.to_string());
            return;
        };
        let key = self
            .post_view
            .reviews_key
            .clone()
            .unwrap_or_else(|| format!("reviews|{version_id}"));
        let calc_id = calc_id.to_string();
        let version_id = version_id.to_string();
        let trimmed = reason.trim().to_string();
        self.post_view.review_submitting = true;
        self.post_view.review_error = None;
        let rx = self.spawn_oneshot(ctx, move || {
            let result: Result<ReviewSubmitOutcome, String> = (|| {
                if approve {
                    let reason_opt = if trimmed.is_empty() { None } else { Some(trimmed.as_str()) };
                    client
                        .approve_version(&version_id, reason_opt)
                        .map_err(|e| e.message)?;
                } else {
                    client
                        .reject_version(&version_id, &trimmed)
                        .map_err(|e| e.message)?;
                }
                let reviews = client.get_reviews_for_version(&version_id).map_err(|e| e.message)?;
                let summary = client.get_calc_review_summary(&calc_id).ok();
                Ok(ReviewSubmitOutcome { reviews, summary })
            })();
            (key, result)
        });
        self.post_view.review_submit_rx = Some(rx);
    }

    pub fn ui_post_view(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
        id: &str,
    ) {
        let ctx = ui.ctx().clone();
        if self.post_view.post_id.as_deref() != Some(id) {
            self.post_view = PostViewState::new(id);
        }
        self.poll_post_view();
        self.flush_pending(actions);

        if self.config.is_none() {
            offline_panel(ui, theme);
            ui.add_space(8.0);
            if ui::secondary_button(ui, theme, "Back to posts").clicked() {
                actions.push(PageAction::Navigate(Route::Posts));
            }
            return;
        }

        let main_key = format!("postmain|{id}");
        if self.post_view.main_key.as_deref() != Some(main_key.as_str()) {
            if let Some(client) = self.make_client() {
                let post_id = id.to_string();
                let rx = self.start_slot(&ctx, main_key.clone(), move || {
                    let calc = client.get_calc(&post_id).map_err(|e| e.message)?;
                    let versions = client.get_versions(&post_id).map_err(|e| e.message)?;
                    let owner_profile = client.get_profile_summary(&calc.owner_id).ok().flatten();
                    let review_summary = client.get_calc_review_summary(&post_id).ok();
                    let source_module = versions.first().and_then(|v| v.source_module.clone());
                    let related = client
                        .get_public_calcs(&PublicCalcQuery {
                            page: Some(1),
                            page_size: Some(8),
                            source_module,
                            sort: Some(PublicCalcSort::UpdatedDesc),
                            ..Default::default()
                        })
                        .map(|page| {
                            page.items
                                .into_iter()
                                .filter(|post| post.id != calc.id)
                                .take(3)
                                .collect()
                        })
                        .unwrap_or_default();
                    Ok(PostMain { calc, versions, owner_profile, review_summary, related })
                });
                self.post_view.main_key = Some(main_key);
                keep_loaded_on_refetch(&mut self.post_view.main);
                self.post_view.main_rx = Some(rx);
            }
        }

        let main = match &self.post_view.main {
            None => {
                loading_panel(ui, theme, "Loading post...");
                return;
            }
            Some(Err(msg)) => {
                let msg = if msg.trim().is_empty() {
                    "This post may be private or deleted.".to_string()
                } else {
                    msg.clone()
                };
                let mut retry = false;
                egui::Frame::new()
                    .fill(theme.panel_sub)
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(26))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Post not found").size(22.0).color(theme.text_primary).strong());
                            ui.add(
                                egui::Label::new(RichText::new(&msg).size(14.0).color(theme.text_secondary)).wrap(),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui::primary_button(ui, theme, "Go Home").clicked() {
                                    actions.push(PageAction::Navigate(Route::Home));
                                }
                                if ui::secondary_button(ui, theme, "Back to posts").clicked() {
                                    actions.push(PageAction::Navigate(Route::Posts));
                                }
                                if ui::secondary_button(ui, theme, "Try again").clicked() {
                                    retry = true;
                                }
                            });
                        });
                    });
                if retry {
                    self.post_view.main_key = None;
                    self.post_view.main = None;
                    self.post_view.main_rx = None;
                    ui.ctx().request_repaint();
                }
                return;
            }
            Some(Ok(m)) => m.clone(),
        };
        if self.post_view.select_latest_version && self.post_view.main_rx.is_none() {
            self.post_view.version_id = None;
            self.post_view.select_latest_version = false;
        }

        let mut selected: Option<CalcVersion> = self
            .post_view
            .version_id
            .as_ref()
            .and_then(|vid| main.versions.iter().find(|v| &v.id == vid).cloned());
        if selected.is_none() {
            selected = main.versions.first().cloned();
            self.post_view.version_id = selected.as_ref().map(|v| v.id.clone());
        }

        // Load comments, favorite state and reviews lazily per post/version.
        let is_public = main.calc.visibility == Visibility::Public;
        if is_public {
            let comments_key = format!("comments|{}", main.calc.id);
            if self.post_view.comments_key.as_deref() != Some(comments_key.as_str()) {
                if let Some(client) = self.make_client() {
                    let calc_id = main.calc.id.clone();
                    let rx = self.start_slot(&ctx, comments_key.clone(), move || {
                        client.get_public_calc_comments(&calc_id).map_err(|e| e.message)
                    });
                    self.post_view.comments_key = Some(comments_key);
                    keep_loaded_on_refetch(&mut self.post_view.comments);
                    self.post_view.comments_rx = Some(rx);
                }
            }
            let fav_key = format!(
                "fav|{}|{}",
                main.calc.id,
                self.user_id().unwrap_or_else(|| "anon".to_string())
            );
            if self.post_view.fav_key.as_deref() != Some(fav_key.as_str()) {
                if let Some(client) = self.make_client() {
                    let calc_id = main.calc.id.clone();
                    let rx = self.start_slot(&ctx, fav_key.clone(), move || {
                        client.get_favorite_state(&calc_id).map_err(|e| e.message)
                    });
                    self.post_view.fav_key = Some(fav_key);
                    keep_loaded_on_refetch(&mut self.post_view.fav_state);
                    self.post_view.fav_rx = Some(rx);
                }
            }
        }
        if let Some(version) = &selected {
            let reviews_key = format!("reviews|{}", version.id);
            if self.post_view.reviews_key.as_deref() != Some(reviews_key.as_str()) {
                if let Some(client) = self.make_client() {
                    let vid = version.id.clone();
                    let rx = self.start_slot(&ctx, reviews_key.clone(), move || {
                        client.get_reviews_for_version(&vid).map_err(|e| e.message)
                    });
                    self.post_view.reviews_key = Some(reviews_key);
                    keep_loaded_on_refetch(&mut self.post_view.reviews);
                    self.post_view.reviews_rx = Some(rx);
                }
            }
        }

        let total_w = ui.available_width();
        let has_snapshot = selected
            .as_ref()
            .map(|v| v.source_type == SourceType::Generated && v.source_snapshot.is_some())
            .unwrap_or(false);
        if total_w >= 880.0 {
            let aside_w = 340.0;
            let main_w = (total_w - aside_w - 20.0).max(320.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(main_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(main_w);
                    self.post_view_main_ui(ui, theme, actions, &main, &selected);
                });
                ui.add_space(20.0);
                ui.allocate_ui_with_layout(egui::vec2(aside_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(aside_w);
                    post_view_aside_ui(ui, theme, &selected);
                });
            });
        } else {
            self.post_view_main_ui(ui, theme, actions, &main, &selected);
            if has_snapshot {
                ui.add_space(16.0);
                post_view_aside_ui(ui, theme, &selected);
            }
        }

        self.post_view_report_modal(&ctx, theme, &main.calc.id);
        self.post_view_delete_comment_modal(&ctx, theme, &main.calc.id);
        if self.post_view.report_submitting
            || self.post_view.comment_op.is_some()
            || self.post_view.review_submitting
            || self.post_view.fav_toggling
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn post_view_main_ui(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        main: &PostMain,
        selected: &Option<CalcVersion>,
    ) {
        let ctx = ui.ctx().clone();
        let owner_name = main
            .owner_profile
            .as_ref()
            .map(|p| p.display_name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unknown user".to_string());
        let my_id = self.user_id();
        let is_owner = my_id.as_deref() == Some(main.calc.owner_id.as_str());
        let is_public = main.calc.visibility == Visibility::Public;
        let logged_in = self.is_logged_in();

        // Breadcrumb.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("in:").size(13.0).color(theme.text_muted));
            if ui::link_button(ui, theme, "Posts").clicked() {
                actions.push(PageAction::Navigate(Route::Posts));
            }
            if let Some(version) = selected {
                if let Some(module) = &version.source_module {
                    ui.label(
                        RichText::new(format!("· {}", get_source_module_label(Some(module))))
                            .size(13.0)
                            .color(theme.text_muted),
                    );
                }
            }
        });
        ui.add_space(4.0);

        // Badges.
        let header_status: Option<ReviewStatus> = match &self.post_view.reviews {
            Some(Ok(list)) => {
                if list.is_empty() {
                    Some(ReviewStatus::Pending)
                } else if list.iter().any(|r| r.status == ReviewVerdict::Approved) {
                    Some(ReviewStatus::Approved)
                } else {
                    Some(ReviewStatus::Rejected)
                }
            }
            _ => main.review_summary.as_ref().and_then(|s| s.latest_status),
        };
        ui.horizontal_wrapped(|ui| {
            visibility_badge(ui, theme, main.calc.visibility);
            review_badge(ui, theme, header_status, "Pending review");
            if let Some(version) = selected {
                badge(ui, theme, &format!("v{}", version.version_number), theme.text_muted);
            }
        });
        ui.add_space(6.0);

        // Title.
        ui.add(
            egui::Label::new(
                RichText::new(clean_post_title(&main.calc.title))
                    .size(30.0)
                    .color(theme.text_primary)
                    .strong(),
            )
            .wrap(),
        );
        ui.add_space(8.0);

        // Byline + actions.
        let mut toggle_fav: Option<bool> = None;
        let mut copy_link = false;
        let mut open_report = false;
        ui.horizontal_wrapped(|ui| {
            avatar_square(
                ui,
                &owner_name,
                main.owner_profile.as_ref().and_then(|p| p.avatar_url.as_deref()),
                &main.calc.owner_id,
                30.0,
            );
            let author_resp = ui.add(
                egui::Label::new(RichText::new(&owner_name).size(14.5).color(theme.text_link).strong())
                    .sense(Sense::click()),
            );
            if author_resp.clicked() {
                actions.push(PageAction::Navigate(Route::PublicAuthor(main.calc.owner_id.clone())));
            }
            if author_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            ui.label(
                RichText::new(format!("· {}", format_short_date(&main.calc.created_at)))
                    .size(13.0)
                    .color(theme.text_muted),
            )
            .on_hover_text(format_full_date(&main.calc.created_at));

            if is_public {
                let fav = self.post_view.fav_state.as_ref().and_then(|r| r.as_ref().ok()).copied();
                let is_fav = fav.map(|f| f.is_favorited).unwrap_or(false);
                let fav_count = fav.map(|f| f.count).unwrap_or(0);
                let label = if is_fav {
                    format!("Saved ({fav_count})")
                } else {
                    format!("Save ({fav_count})")
                };
                let fav_disabled = !logged_in || self.post_view.fav_toggling;
                let resp = ui.add_enabled_ui(!fav_disabled, |ui| {
                    ui::secondary_button(ui, theme, if self.post_view.fav_toggling { "Saving..." } else { &label })
                });
                let btn_resp = resp.inner;
                if btn_resp.clicked() {
                    toggle_fav = Some(!is_fav);
                }
                if !logged_in {
                    btn_resp.on_hover_text("Sign in to save posts");
                }
            }
            if is_public {
                let copied = self.post_view.copied_at.map(|t| t.elapsed() < Duration::from_secs(2)).unwrap_or(false);
                if ui::secondary_button(ui, theme, if copied { "Copied!" } else { "Share" }).clicked() {
                    copy_link = true;
                }
            }
            if is_public {
                let resp = ui.add_enabled_ui(logged_in, |ui| {
                    ui::secondary_button(ui, theme, "Report")
                });
                let btn = resp.inner;
                if btn.clicked() {
                    open_report = true;
                }
                if !logged_in {
                    btn.on_hover_text("Sign in to report posts");
                }
            }
            if is_owner {
                if ui::primary_button(ui, theme, "Edit").clicked() {
                    actions.push(PageAction::Navigate(Route::PostEdit(Some(main.calc.id.clone()))));
                }
            }
        });

        // Version selector.
        if !main.versions.is_empty() {
            ui.add_space(8.0);
            let mut select_version: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Versions:").size(12.5).color(theme.text_muted).strong());
                for (index, version) in main.versions.iter().enumerate() {
                    let active = selected.as_ref().map(|v| v.id == version.id).unwrap_or(false);
                    let gen = if version.source_type == SourceType::Generated { " · Generated" } else { "" };
                    let latest = if index == 0 { " · Latest" } else { "" };
                    let label = format!(
                        "v{}{} · {}{}",
                        version.version_number,
                        latest,
                        format_short_date(&version.created_at),
                        gen
                    );
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(12.5)
                            .color(if active { Color32::WHITE } else { theme.text_primary })
                            .strong(),
                    )
                    .fill(if active { theme.accent_primary } else { theme.panel_sub })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if active { theme.accent_primary_dark } else { theme.panel_border },
                    ))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() && !active {
                        select_version = Some(version.id.clone());
                    }
                }
            });
            if let Some(vid) = select_version {
                self.post_view.version_id = Some(vid);
                self.post_view.reviews_key = None;
                self.post_view.reviews = None;
                self.post_view.reviews_rx = None;
                self.post_view.review_form_open = false;
                self.post_view.review_error = None;
                ctx.request_repaint();
            }
        }

        if let Some(warning) = main
            .review_summary
            .as_ref()
            .map(|s| s.edited_after_approval)
            .unwrap_or(false)
            .then_some("This post has been edited after approval. The latest version needs review.")
        {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(tint(theme.accent_warning, if theme.dark { 36 } else { 24 }))
                .stroke(Stroke::new(1.0_f32, theme.accent_warning))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(RichText::new(warning).size(13.5).color(theme.accent_warning).strong())
                            .wrap(),
                    );
                });
        }
        if let Some(message) = &self.post_view.report_message {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(message.as_str())
                        .size(13.5)
                        .color(theme.accent_success)
                        .strong(),
                )
                .wrap(),
            );
        }
        ui.add_space(10.0);

        if let Some(new_fav) = toggle_fav {
            self.start_favorite_toggle(&ctx, &main.calc.id, new_fav);
        }
        if copy_link {
            ctx.copy_text(public_post_url(&main.calc.id));
            self.post_view.copied_at = Some(Instant::now());
        }
        if open_report {
            self.post_view.report_open = true;
            self.post_view.report_error = None;
            self.post_view.report_message = None;
            self.post_view.report_details.clear();
            self.post_view.report_reason = ReportReason::IncorrectFormula;
        }
        if self.post_view.copied_at.map(|t| t.elapsed() < Duration::from_secs(2)).unwrap_or(false) {
            ctx.request_repaint_after(Duration::from_millis(400));
        }

        // Document.
        egui::Frame::new()
            .fill(theme.panel_sub)
            .stroke(Stroke::new(1.0_f32, theme.panel_border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match selected {
                    Some(version) => {
                        if document_is_empty(&version.document) {
                            ui::muted(ui, theme, "This version has no content.");
                        } else {
                            self.document_view.ui(ui, theme, &version.document);
                        }
                    }
                    None => {
                        ui::muted(ui, theme, "This post has no versions yet.");
                    }
                }
            });
        ui.add_space(12.0);

        // Version changes (diff with the previous version).
        if let Some(current) = selected {
            if let Some(index) = main.versions.iter().position(|v| v.id == current.id) {
                if let Some(previous) = main.versions.get(index + 1) {
                    let current_lines = extract_document_lines(&current.document);
                    let previous_lines = extract_document_lines(&previous.document);
                    let prev_set: HashSet<&String> = previous_lines.iter().collect();
                    let cur_set: HashSet<&String> = current_lines.iter().collect();
                    let added: Vec<String> = current_lines
                        .iter()
                        .filter(|line| !line.is_empty() && !prev_set.contains(line))
                        .take(8)
                        .cloned()
                        .collect();
                    let removed: Vec<String> = previous_lines
                        .iter()
                        .filter(|line| !line.is_empty() && !cur_set.contains(line))
                        .take(8)
                        .cloned()
                        .collect();
                    panel_frame(theme).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui::h3(ui, theme, "Version Changes");
                            ui.label(
                                RichText::new(format!(
                                    "v{} to v{}",
                                    previous.version_number, current.version_number
                                ))
                                .size(13.0)
                                .color(theme.text_muted),
                            );
                        });
                        ui.label(
                            RichText::new(format!("{} added · {} removed", added.len(), removed.len()))
                                .size(13.0)
                                .color(theme.text_secondary),
                        );
                        ui.add_space(4.0);
                        if added.is_empty() && removed.is_empty() {
                            ui::muted(ui, theme, "No text-level changes detected for this version.");
                        } else {
                            let avail = ui.available_width();
                            let added_col = |ui: &mut Ui| {
                                ui.label(RichText::new("Added").size(13.5).color(theme.accent_success).strong());
                                if added.is_empty() {
                                    ui::muted(ui, theme, "No added text.");
                                } else {
                                    for line in &added {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("+ {line}"))
                                                    .size(13.0)
                                                    .color(theme.accent_success),
                                            )
                                            .wrap(),
                                        );
                                    }
                                }
                            };
                            let removed_col = |ui: &mut Ui| {
                                ui.label(RichText::new("Removed").size(13.5).color(theme.accent_danger).strong());
                                if removed.is_empty() {
                                    ui::muted(ui, theme, "No removed text.");
                                } else {
                                    for line in &removed {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("- {line}"))
                                                    .size(13.0)
                                                    .color(theme.accent_danger),
                                            )
                                            .wrap(),
                                        );
                                    }
                                }
                            };
                            if avail >= 620.0 {
                                let col_w = (avail - 16.0) / 2.0;
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                                            ui.set_width(col_w);
                                            added_col(ui);
                                        },
                                    );
                                    ui.add_space(16.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                                            ui.set_width(col_w);
                                            removed_col(ui);
                                        },
                                    );
                                });
                            } else {
                                added_col(ui);
                                ui.add_space(6.0);
                                removed_col(ui);
                            }
                        }
                    });
                    ui.add_space(12.0);
                }
            }
        }

        // Reviews.
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let version_number = selected.as_ref().map(|v| v.version_number).unwrap_or(0);
            ui::h3(ui, theme, &format!("Reviews — Version {version_number}"));
            ui.add_space(4.0);
            let reviews_state = self.post_view.reviews.clone();
            let mut retry_reviews = false;
            match &reviews_state {
                None => {
                    if selected.is_none() {
                        ui::muted(ui, theme, "No reviews yet for this version.");
                    } else {
                        ui::muted(ui, theme, "Loading reviews...");
                    }
                }
                Some(Err(msg)) => {
                    ui::error_box(
                        ui,
                        theme,
                        &format!("Could not load the reviews for this version. ({msg})"),
                    );
                    if ui::secondary_button(ui, theme, "Try again").clicked() {
                        retry_reviews = true;
                    }
                }
                Some(Ok(list)) => {
                    if list.is_empty() {
                        ui::muted(ui, theme, "No reviews yet for this version.");
                    } else {
                        for review in list {
                            let approved = review.status == ReviewVerdict::Approved;
                            let color = if approved { theme.accent_success } else { theme.accent_danger };
                            egui::Frame::new()
                                .fill(theme.panel_bg)
                                .stroke(Stroke::new(1.0_f32, tint(color, 140)))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(if approved { "Approved" } else { "Rejected" })
                                                .size(13.5)
                                                .color(color)
                                                .strong(),
                                        );
                                        let reviewer = review
                                            .reviewer
                                            .as_ref()
                                            .map(|r| r.display_name.clone())
                                            .filter(|n| !n.is_empty())
                                            .unwrap_or_else(|| "Unknown".to_string());
                                        ui.label(
                                            RichText::new(reviewer)
                                                .size(13.0)
                                                .color(theme.text_primary)
                                                .strong(),
                                        );
                                        if let Some(role) = &review.staff_role {
                                            badge(ui, theme, &role.role_name, theme.accent_primary);
                                        }
                                        ui.label(
                                            RichText::new(format_short_date(&review.created_at))
                                                .size(12.0)
                                                .color(theme.text_muted),
                                        );
                                    });
                                    if let Some(reason) = review.reason.as_deref().filter(|r| !r.trim().is_empty()) {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(reason).size(13.5).color(theme.text_secondary),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                            ui.add_space(6.0);
                        }
                    }
                }
            }
            if retry_reviews {
                self.post_view.reviews_key = None;
                self.post_view.reviews = None;
                self.post_view.reviews_rx = None;
                ctx.request_repaint();
            }

            // Staff review form.
            if let Some(Ok(list)) = &reviews_state {
                let is_staff = self.is_staff();
                let existing_review = list
                    .iter()
                    .find(|review| Some(review.reviewer_id.as_str()) == my_id.as_deref());
                if is_staff && is_owner {
                    ui.add_space(4.0);
                    ui::muted(
                        ui,
                        theme,
                        "You can't review your own post. Another staff member has to review it.",
                    );
                }
                let can_review = is_staff && !is_owner && existing_review.is_none();
                if can_review {
                    ui.add_space(6.0);
                    if !self.post_view.review_form_open {
                        if ui::primary_button(ui, theme, "Write a Review").clicked() {
                            self.post_view.review_form_open = true;
                            self.post_view.review_error = None;
                        }
                    } else {
                        let submitting = self.post_view.review_submitting;
                        ui.label(
                            RichText::new("Review reason")
                                .size(13.5)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        ui.add_enabled_ui(!submitting, |ui| {
                            multiline(
                                ui,
                                theme,
                                &mut self.post_view.review_reason,
                                "Reason (required for rejection, optional for approval)...",
                                3,
                            );
                        });
                        if let Some(err) = &self.post_view.review_error {
                            ui.add_space(2.0);
                            ui::error_box(ui, theme, err);
                        }
                        ui.add_space(4.0);
                        let mut approve = false;
                        let mut reject = false;
                        let mut cancel = false;
                        ui.horizontal_wrapped(|ui| {
                            ui.add_enabled_ui(!submitting, |ui| {
                                if ui::primary_button(
                                    ui,
                                    theme,
                                    if submitting { "Submitting..." } else { "Approve" },
                                )
                                .clicked()
                                {
                                    approve = true;
                                }
                                if ui::secondary_button(ui, theme, "Reject").clicked() {
                                    reject = true;
                                }
                                if ui::secondary_button(ui, theme, "Cancel").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                        if cancel {
                            self.post_view.review_form_open = false;
                            self.post_view.review_reason.clear();
                            self.post_view.review_error = None;
                        }
                        if approve || reject {
                            let trimmed = self.post_view.review_reason.trim().to_string();
                            if reject && trimmed.is_empty() {
                                self.post_view.review_error =
                                    Some("A reason is required when rejecting.".to_string());
                            } else if let Some(version) = selected {
                                self.start_review_submit(
                                    &ctx,
                                    &main.calc.id,
                                    &version.id,
                                    approve,
                                    trimmed,
                                );
                            }
                        }
                    }
                }
                if is_staff {
                    if let Some(existing) = existing_review {
                        ui.add_space(4.0);
                        ui::muted(
                            ui,
                            theme,
                            &format!("You already reviewed this version ({}).", existing.status.as_str()),
                        );
                    }
                }
            }
        });
        ui.add_space(12.0);

        // Comments.
        if is_public {
            panel_frame(theme).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let comments_state = self.post_view.comments.clone();
                let count = match &comments_state {
                    Some(Ok(list)) => list.len(),
                    _ => 0,
                };
                ui.horizontal(|ui| {
                    ui::h3(ui, theme, "Comments");
                    ui.label(RichText::new(count.to_string()).size(13.0).color(theme.text_muted));
                });
                ui.add_space(4.0);

                let posting = self.post_view.comment_op == Some(CommentOp::Add);
                let busy = self.post_view.comment_op.is_some();
                if logged_in {
                    let name = self.display_name();
                    let uid = self.user_id().unwrap_or_default();
                    ui.horizontal_top(|ui| {
                        avatar_square(ui, &name, self.avatar_url().as_deref(), &uid, 30.0);
                        ui.vertical(|ui| {
                            let resp = multiline(
                                ui,
                                theme,
                                &mut self.post_view.comment_input,
                                "Ask a question or suggest a correction...",
                                2,
                            );
                            if resp.changed() {
                                clamp_chars(&mut self.post_view.comment_input, 2000);
                            }
                            let submit_shortcut = resp.has_focus()
                                && ui.input(|i| {
                                    (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Enter)
                                });
                            ui.horizontal(|ui| {
                                let len = self.post_view.comment_input.chars().count();
                                if len >= 1800 {
                                    ui.label(
                                        RichText::new(format!("{len}/2000"))
                                            .size(12.0)
                                            .color(theme.text_muted),
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let disabled = self.post_view.comment_input.trim().is_empty() || busy;
                                    let mut post_comment = submit_shortcut && !disabled;
                                    ui.add_enabled_ui(!disabled, |ui| {
                                        if ui::primary_button(
                                            ui,
                                            theme,
                                            if posting { "Posting..." } else { "Comment" },
                                        )
                                        .clicked()
                                        {
                                            post_comment = true;
                                        }
                                    });
                                    if post_comment {
                                        let body = self.post_view.comment_input.clone();
                                        self.start_comment_op(
                                            &ctx,
                                            &main.calc.id,
                                            CommentOp::Add,
                                            None,
                                            Some(body),
                                        );
                                    }
                                });
                            });
                        });
                    });
                } else {
                    ui::muted(ui, theme, "Sign in to join the discussion and save this post.");
                }
                if let Some(err) = &self.post_view.comments_error {
                    ui.add_space(2.0);
                    ui::error_box(ui, theme, err);
                }
                ui.add_space(6.0);

                let mut retry_comments = false;
                match &comments_state {
                    None => {
                        ui::muted(ui, theme, "Loading comments...");
                    }
                    Some(Err(msg)) => {
                        ui::error_box(ui, theme, &format!("Could not load comments. ({msg})"));
                        if ui::secondary_button(ui, theme, "Try again").clicked() {
                            retry_comments = true;
                        }
                    }
                    Some(Ok(list)) => {
                        if list.is_empty() {
                            ui::muted(ui, theme, "No comments yet");
                            ui::muted(ui, theme, "Be the first to start the conversation.");
                        }
                        for comment in list {
                            let is_post_author = comment.user_id == main.calc.owner_id;
                            let mine = my_id.as_deref() == Some(comment.user_id.as_str());
                            let can_delete = mine || self.is_staff();
                            let is_editing = self
                                .post_view
                                .editing_comment
                                .as_ref()
                                .map(|(id, _)| id == &comment.id)
                                .unwrap_or(false);
                            let author_name = comment
                                .profile
                                .as_ref()
                                .map(|p| p.display_name.clone())
                                .filter(|n| !n.is_empty())
                                .unwrap_or_else(|| "Unknown user".to_string());
                            let mut edit_text = self
                                .post_view
                                .editing_comment
                                .as_ref()
                                .filter(|(id, _)| id == &comment.id)
                                .map(|(_, text)| text.clone())
                                .unwrap_or_default();
                            let mut author_clicked = false;
                            let mut start_edit = false;
                            let mut ask_delete = false;
                            let mut save_edit = false;
                            let mut cancel_edit = false;

                            ui.horizontal_top(|ui| {
                                avatar_square(
                                    ui,
                                    &author_name,
                                    comment.profile.as_ref().and_then(|p| p.avatar_url.as_deref()),
                                    &comment.user_id,
                                    30.0,
                                );
                                egui::Frame::new()
                                    .fill(theme.panel_bg)
                                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            let name_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(&author_name)
                                                        .size(13.5)
                                                        .color(theme.text_link)
                                                        .strong(),
                                                )
                                                .sense(Sense::click()),
                                            );
                                            if name_resp.clicked() {
                                                author_clicked = true;
                                            }
                                            if is_post_author {
                                                badge(ui, theme, "Author", theme.accent_primary);
                                            }
                                            ui.label(
                                                RichText::new(format_relative_time(&comment.created_at))
                                                    .size(12.0)
                                                    .color(theme.text_muted),
                                            )
                                            .on_hover_text(format_full_date(&comment.created_at));
                                            if comment.updated_at != comment.created_at {
                                                ui.label(
                                                    RichText::new("edited")
                                                        .size(11.5)
                                                        .color(theme.text_muted),
                                                )
                                                .on_hover_text(format_full_date(&comment.updated_at));
                                            }
                                            if !is_editing && (mine || can_delete) {
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if can_delete && ui::link_button(ui, theme, "Delete").clicked() {
                                                        ask_delete = true;
                                                    }
                                                    if mine && ui::link_button(ui, theme, "Edit").clicked() {
                                                        start_edit = true;
                                                    }
                                                });
                                            }
                                        });
                                        if is_editing {
                                            ui.add_space(4.0);
                                            let resp = multiline(ui, theme, &mut edit_text, "Edit comment...", 3);
                                            if resp.changed() {
                                                clamp_chars(&mut edit_text, 2000);
                                            }
                                            let edit_shortcut = resp.has_focus()
                                                && ui.input(|i| {
                                                    (i.modifiers.command || i.modifiers.ctrl)
                                                        && i.key_pressed(egui::Key::Enter)
                                                });
                                            ui.add_space(4.0);
                                            ui.horizontal(|ui| {
                                                let disabled = edit_text.trim().is_empty() || busy;
                                                ui.add_enabled_ui(!disabled, |ui| {
                                                    if ui::primary_button(ui, theme, if busy { "Saving..." } else { "Save" }).clicked() {
                                                        save_edit = true;
                                                    }
                                                });
                                                if ui::secondary_button(ui, theme, "Cancel").clicked() {
                                                    cancel_edit = true;
                                                }
                                            });
                                            if edit_shortcut && !(edit_text.trim().is_empty() || busy) {
                                                save_edit = true;
                                            }
                                        } else {
                                            ui.add_space(3.0);
                                            let body_text = comment.body.clone();
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(body_text)
                                                        .size(14.0)
                                                        .color(theme.text_primary),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    });
                                ui.add_space(4.0);
                            });
                            ui.add_space(6.0);

                            if author_clicked {
                                actions.push(PageAction::Navigate(Route::PublicAuthor(
                                    comment.user_id.clone(),
                                )));
                            }
                            if is_editing && edit_text != comment.body {
                                self.post_view.editing_comment = Some((comment.id.clone(), edit_text.clone()));
                            }
                            if start_edit {
                                self.post_view.editing_comment = Some((comment.id.clone(), comment.body.clone()));
                            }
                            if cancel_edit {
                                self.post_view.editing_comment = None;
                            }
                            if ask_delete {
                                self.post_view.pending_delete_comment = Some(comment.id.clone());
                            }
                            if save_edit && !busy {
                                let trimmed = edit_text.trim().to_string();
                                if !trimmed.is_empty() {
                                    self.start_comment_op(
                                        &ctx,
                                        &main.calc.id,
                                        CommentOp::Edit,
                                        Some(comment.id.clone()),
                                        Some(trimmed),
                                    );
                                }
                            }
                        }
                    }
                }
                if retry_comments {
                    self.post_view.comments_key = None;
                    self.post_view.comments = None;
                    self.post_view.comments_rx = None;
                    ctx.request_repaint();
                }
            });
            ui.add_space(12.0);
        }

        // Related posts.
        if !main.related.is_empty() {
            ui::h3(ui, theme, "Related Posts");
            ui.add_space(4.0);
            if let Some(pid) = post_card_grid(ui, theme, &main.related, false, "related-grid") {
                actions.push(PageAction::Navigate(Route::PostView(pid)));
            }
        }
    }

    fn post_view_report_modal(&mut self, ctx: &egui::Context, theme: &Theme, calc_id: &str) {
        if !self.post_view.report_open {
            return;
        }
        let submitting = self.post_view.report_submitting;
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Report Post")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(430.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new("Reason").size(14.0).color(theme.text_primary).strong());
                let options = vec![
                    (ReportReason::IncorrectFormula, "Incorrect formula".to_string()),
                    (ReportReason::BadContent, "Bad content".to_string()),
                    (ReportReason::Spam, "Spam".to_string()),
                    (ReportReason::Other, "Other".to_string()),
                ];
                ui.add_enabled_ui(!submitting, |ui| {
                    combo_owned(ui, "report-reason", 240.0, &mut self.post_view.report_reason, &options);
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Details").size(14.0).color(theme.text_primary).strong());
                ui.add_enabled_ui(!submitting, |ui| {
                    multiline(
                        ui,
                        theme,
                        &mut self.post_view.report_details,
                        "Describe what staff should review...",
                        4,
                    );
                });
                clamp_chars(&mut self.post_view.report_details, 2000);
                if let Some(err) = &self.post_view.report_error {
                    ui.add_space(4.0);
                    ui::error_box(ui, theme, err);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!submitting, |ui| {
                        if ui::primary_button(ui, theme, if submitting { "Sending..." } else { "Send report" })
                            .clicked()
                        {
                            submit = true;
                        }
                        if ui::secondary_button(ui, theme, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if (cancel || !open) && !submitting {
            self.post_view.report_open = false;
            return;
        }
        if submit && !submitting {
            if let Some(client) = self.make_client() {
                let calc_id = calc_id.to_string();
                let reason = self.post_view.report_reason;
                let details = self.post_view.report_details.trim().to_string();
                self.post_view.report_submitting = true;
                self.post_view.report_error = None;
                let rx = self.spawn_oneshot(ctx, move || {
                    let details_opt = if details.is_empty() { None } else { Some(details.as_str()) };
                    client
                        .report_public_calc(&calc_id, reason, details_opt)
                        .map(|_| ())
                        .map_err(|e| e.message)
                });
                self.post_view.report_rx = Some(rx);
            } else {
                self.post_view.report_error = Some(OFFLINE_MSG.to_string());
            }
        }
    }

    fn post_view_delete_comment_modal(&mut self, ctx: &egui::Context, theme: &Theme, calc_id: &str) {
        let Some(comment_id) = self.post_view.pending_delete_comment.clone() else { return };
        let posting = self.post_view.comment_op.is_some();
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("Delete comment")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(390.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new("This comment will be permanently removed. This action cannot be undone.")
                            .size(14.0)
                            .color(theme.text_primary),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!posting, |ui| {
                        if ui::danger_button(ui, theme, if posting { "Processing..." } else { "Delete" }).clicked() {
                            confirm = true;
                        }
                        if ui::secondary_button(ui, theme, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if (cancel || !open) && !posting {
            self.post_view.pending_delete_comment = None;
            return;
        }
        if confirm && !posting {
            self.start_comment_op(ctx, calc_id, CommentOp::Delete, Some(comment_id), None);
        }
    }
}

/// Wiki infobox for the "Calculation" aside in PostView.
fn post_view_aside_ui(ui: &mut Ui, theme: &Theme, selected: &Option<CalcVersion>) {
    let Some(version) = selected else { return };
    if version.source_type != SourceType::Generated {
        return;
    }
    let Some(snapshot) = version.source_snapshot.as_ref() else { return };
    let Some(obj) = snapshot.as_object() else { return };
    let module_label = get_source_module_label(version.source_module.as_deref());

    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Frame::new()
                .fill(theme.table_head_bg)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Calculation").size(18.0).color(theme.table_head_fg).strong());
                });
            egui::Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let final_result = obj.get("finalResult").and_then(Value::as_object);
                if let Some(fr) = final_result {
                    if let Some(tier) = fr.get("tier").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        ui::tier_display(ui, theme, "Tier", tier);
                        ui.add_space(6.0);
                    }
                }
                let mut entries: Vec<(String, String)> = Vec::new();
                if let Some(fr) = final_result {
                    let value = fr.get("primaryValue").and_then(Value::as_str).unwrap_or("");
                    let unit = fr.get("primaryUnit").and_then(Value::as_str).unwrap_or("");
                    let text = format!("{value} {unit}").trim().to_string();
                    if !text.is_empty() {
                        entries.push(("Result".to_string(), text));
                    }
                    if let Some(speed_tier) = fr.get("speedTier").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        entries.push(("Speed".to_string(), speed_tier.to_string()));
                    }
                }
                if let Some(inputs) = obj.get("inputs").and_then(Value::as_array) {
                    for input in inputs {
                        let label = input.get("label").and_then(Value::as_str).unwrap_or("").trim();
                        if label.is_empty() {
                            continue;
                        }
                        let value = input.get("value").and_then(Value::as_str).unwrap_or("");
                        let unit = input.get("unit").and_then(Value::as_str).unwrap_or("");
                        let text = if unit.is_empty() {
                            value.to_string()
                        } else {
                            format!("{value} {unit}")
                        };
                        entries.push((label.to_string(), text));
                    }
                }
                entries.push(("Calculator".to_string(), module_label.clone()));
                let refs: Vec<(&str, String)> =
                    entries.iter().map(|(label, value)| (label.as_str(), value.clone())).collect();
                ui::results_grid(ui, theme, &refs);
            });
        });
}

fn panel_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
}

// ─────────────────────────────────────────────────────────────────────────────
// Post editor (port of PostEditor.tsx)
// ─────────────────────────────────────────────────────────────────────────────

fn document_for_save(text: &str, original_document: Option<&Value>, original_text: Option<&str>) -> Value {
    match (original_document, original_text) {
        (Some(document), Some(loaded_text)) if text == loaded_text => document.clone(),
        _ => markdown_to_tiptap(text),
    }
}

impl SocialState {
    fn editor_autosave(&mut self, settings: &mut Settings, editor_key: &str) {
        if self.editor.saving || self.editor.loading {
            self.editor.autosave_at = None;
            return;
        }
        if self.editor.title.trim().is_empty() && self.editor.text.trim().is_empty() {
            self.editor.autosave_at = None;
            return;
        }
        let saved_at = now_iso();
        let draft = EditorDraft {
            title: self.editor.title.clone(),
            visibility: if self.editor.visibility_public { "public".to_string() } else { "private".to_string() },
            text: self.editor.text.clone(),
            saved_at: saved_at.clone(),
        };
        write_draft(settings, editor_key, &draft);
        self.editor.draft_saved_at = Some(saved_at);
        self.editor.autosave_at = None;
        self.editor.dirty = true;
    }

    fn editor_poll_autosave(&mut self, ctx: &egui::Context, settings: &mut Settings) {
        let Some(started) = self.editor.autosave_at else { return; };
        let deadline = Duration::from_millis(800);
        let elapsed = started.elapsed();
        if elapsed < deadline {
            ctx.request_repaint_after(deadline.saturating_sub(elapsed));
            return;
        }
        if let Some(key) = self.editor.initialized_for.clone() {
            self.editor_autosave(settings, &key);
        } else {
            self.editor.autosave_at = None;
        }
    }

    /// Called once when the window closes: persists a pending draft and the settings synchronously.
    pub fn flush_on_exit(&mut self, settings: &mut Settings) {
        if let Some(key) = self.editor.initialized_for.clone() {
            self.editor_flush_pending_autosave(settings, &key);
        }
        settings.save_blocking();
    }

    fn editor_flush_pending_autosave(&mut self, settings: &mut Settings, editor_key: &str) {
        if self.editor.autosave_at.is_some() {
            self.editor_autosave(settings, editor_key);
        }
    }

    fn editor_apply_version(&mut self, version: &CalcVersion) {
        let text = tiptap_to_markdown(&version.document);
        self.editor.version_id = Some(version.id.clone());
        self.editor.text = text.clone();
        self.editor.original_document = Some(version.document.clone());
        self.editor.original_text = Some(text);
        self.editor.dirty = false;
        self.editor.autosave_at = None;
        self.editor.error = None;
    }

    fn editor_leave(&mut self, actions: &mut Actions, settings: &mut Settings, id: Option<&str>) {
        if let Some(key) = self.editor.initialized_for.clone() {
            self.editor_flush_pending_autosave(settings, &key);
        }
        if self.editor.dirty {
            self.editor.pending_discard = Some(PendingDiscard::Leave);
        } else if let Some(post_id) = id {
            actions.push(PageAction::Navigate(Route::PostView(post_id.to_string())));
        } else {
            actions.push(PageAction::Navigate(Route::Home));
        }
    }

    pub fn ui_post_editor(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        settings: &mut Settings,
        id: Option<&str>,
    ) {
        let ctx = ui.ctx().clone();
        let legacy_key = id.unwrap_or("new").to_string();
        let editor_key = draft_key(self.user_id().as_deref(), id);
        if self.editor.initialized_for.as_deref() != Some(editor_key.as_str()) {
            if let Some(previous_key) = self.editor.initialized_for.clone() {
                self.editor_flush_pending_autosave(settings, &previous_key);
            }
            self.editor = EditorState::default();
            self.editor.initialized_for = Some(editor_key.clone());
            if id.is_none() {
                if let Some(draft) = read_draft_migrating(settings, &editor_key, &legacy_key) {
                    self.editor.title = draft.title;
                    self.editor.visibility_public = draft.visibility == "public";
                    self.editor.text = draft.text;
                    self.editor.draft_restored = true;
                    self.editor.draft_saved_at = Some(draft.saved_at);
                    self.editor.dirty = true;
                }
            } else {
                self.editor.loading = true;
            }
        }
        self.flush_pending(actions);

        // Start loading an existing post (or retry after a failure).
        if let Some(post_id) = id {
            let should_load = self.editor.load_rx.is_none()
                && self.editor.load_key.as_deref() != Some(post_id)
                && self.editor.load_error.is_none();
            if should_load {
                if let Some(client) = self.make_client() {
                    let pid = post_id.to_string();
                    let rx = self.start_slot(&ctx, pid.clone(), move || {
                        let calc = client.get_calc(&pid).map_err(|e| e.message)?;
                        let versions = client.get_versions(&pid).map_err(|e| e.message)?;
                        Ok(EditorLoad { calc, versions })
                    });
                    self.editor.load_key = Some(post_id.to_string());
                    self.editor.load_rx = Some(rx);
                    self.editor.loading = true;
                    self.editor.load_error = None;
                }
            }
        }

        // Poll load receiver.
        if let Some(rx) = &self.editor.load_rx {
            match rx.try_recv() {
                Ok((key, result)) => {
                    self.editor.load_rx = None;
                    if self.editor.load_key.as_deref() == Some(key.as_str()) {
                        self.editor.loading = false;
                        match result {
                            Ok(load) => {
                                let latest = load.versions.first().cloned();
                                self.editor.calc = Some(load.calc.clone());
                                self.editor.versions = load.versions.clone();
                                self.editor.version_id = latest.as_ref().map(|v| v.id.clone());
                                self.editor.title = load.calc.title.clone();
                                self.editor.visibility_public = load.calc.visibility == Visibility::Public;
                                let loaded_text = latest
                                    .as_ref()
                                    .map(|v| tiptap_to_markdown(&v.document))
                                    .unwrap_or_default();
                                self.editor.original_document = latest.as_ref().map(|v| v.document.clone());
                                self.editor.original_text = latest.as_ref().map(|_| loaded_text.clone());
                                self.editor.text = loaded_text;
                                self.editor.dirty = false;
                                self.editor.error = None;
                                self.editor.draft_restored = false;
                                self.editor.draft_saved_at = None;
                                self.editor.autosave_at = None;
                                if let Some(draft) = read_draft_migrating(settings, &editor_key, &legacy_key) {
                                    let newer = match latest.as_ref() {
                                        Some(version) => draft_is_newer(&draft.saved_at, &version.created_at),
                                        None => true,
                                    };
                                    if newer {
                                        if !draft.title.trim().is_empty() {
                                            self.editor.title = draft.title;
                                        }
                                        self.editor.visibility_public = draft.visibility == "public";
                                        self.editor.text = draft.text;
                                        self.editor.draft_restored = true;
                                        self.editor.draft_saved_at = Some(draft.saved_at);
                                        self.editor.dirty = true;
                                    } else {
                                        clear_draft(settings, &editor_key);
                                    }
                                }
                            }
                            Err(msg) => {
                                self.editor.load_error = Some(msg);
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.editor.load_rx = None;
                    self.editor.loading = false;
                    if self.editor.load_error.is_none() {
                        self.editor.load_error = Some("Failed to load post".to_string());
                    }
                }
            }
        }

        // Poll save receiver.
        if let Some(rx) = &self.editor.save_rx {
            match rx.try_recv() {
                Ok((request_id, result)) => {
                    self.editor.save_rx = None;
                    if self.editor.save_request_id == Some(request_id) {
                        self.editor.saving = false;
                        match result {
                            Ok(saved) => {
                                clear_draft(settings, &editor_key);
                                self.editor.error = None;
                                self.editor.dirty = false;
                                self.editor.draft_restored = false;
                                self.editor.draft_saved_at = None;
                                self.editor.autosave_at = None;
                                let was_new = id.is_none();
                                self.editor.calc = Some(saved.calc.clone());
                                self.editor.versions = saved.versions.clone();
                                self.editor.version_id = saved.versions.first().map(|v| v.id.clone());
                                self.editor.original_document =
                                    saved.versions.first().map(|v| v.document.clone());
                                self.editor.original_text = Some(self.editor.text.clone());
                                self.invalidate_caches(true);
                                if was_new {
                                    actions.push(PageAction::Toast("Post created.".to_string()));
                                    actions.push(PageAction::Navigate(Route::PostEdit(Some(
                                        saved.calc.id.clone(),
                                    ))));
                                } else {
                                    actions.push(PageAction::Toast("New version saved.".to_string()));
                                }
                            }
                            Err(msg) => {
                                self.editor.error = Some(msg);
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.editor.save_rx = None;
                    self.editor.saving = false;
                    self.editor.error = Some("Failed to save".to_string());
                }
            }
        }

        if self.config.is_none() {
            offline_panel(ui, theme);
            ui.add_space(8.0);
            if ui::secondary_button(ui, theme, "Back to posts").clicked() {
                actions.push(PageAction::Navigate(Route::Posts));
            }
            return;
        }

        let is_new = id.is_none();
        if !is_new && self.editor.loading {
            loading_panel(ui, theme, "Loading...");
            return;
        }
        if let Some(err) = self.editor.load_error.clone() {
            egui::Frame::new()
                .fill(theme.panel_sub)
                .stroke(Stroke::new(1.0_f32, theme.panel_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Could not load post").size(20.0).color(theme.text_primary).strong());
                        ui.add(egui::Label::new(RichText::new(&err).size(14.0).color(theme.text_secondary)).wrap());
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui::secondary_button(ui, theme, "Try again").clicked() {
                                self.editor.load_key = None;
                                self.editor.load_rx = None;
                                self.editor.load_error = None;
                                self.editor.loading = true;
                                ui.ctx().request_repaint();
                            }
                            if ui::secondary_button(ui, theme, "Back to posts").clicked() {
                                actions.push(PageAction::Navigate(Route::Posts));
                            }
                        });
                    });
                });
            return;
        }

        let is_owner = self
            .editor
            .calc
            .as_ref()
            .map(|calc| self.user_id().as_deref() == Some(calc.owner_id.as_str()))
            .unwrap_or(true);
        let cannot_save = !is_new && (self.editor.calc.is_none() || !is_owner);

        // Header.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("in:").size(13.0).color(theme.text_muted));
            if ui::link_button(ui, theme, "Posts").clicked() {
                self.editor_flush_pending_autosave(settings, &editor_key);
                actions.push(PageAction::Navigate(Route::Posts));
            }
        });
        ui::h1(ui, theme, if is_new { "New Post" } else { "Edit Post" });
        ui.add_space(4.0);

        if let Some(err) = &self.editor.error {
            ui::error_box(ui, theme, err);
            ui.add_space(4.0);
        }
        if !is_owner {
            ui::error_box(ui, theme, "You can only edit your own posts.");
            ui.add_space(4.0);
        }
        if self.editor.draft_restored || self.editor.draft_saved_at.is_some() {
            egui::Frame::new()
                .fill(theme.panel_bg)
                .stroke(Stroke::new(1.0_f32, theme.panel_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let mut status = if self.editor.draft_restored {
                            "Local draft restored".to_string()
                        } else {
                            "Draft saved locally".to_string()
                        };
                        if let Some(saved_at) = &self.editor.draft_saved_at {
                            let clock = format_clock_time(saved_at);
                            if !clock.is_empty() {
                                status.push_str(&format!(" at {clock}"));
                            }
                        }
                        ui.label(RichText::new(status).size(12.5).color(theme.accent_warning).strong());
                        if ui::link_button(ui, theme, "Clear draft").clicked() {
                            clear_draft(settings, &editor_key);
                            self.editor.autosave_at = None;
                            self.editor.draft_restored = false;
                            self.editor.draft_saved_at = None;
                        }
                    });
                });
            ui.add_space(4.0);
        }

        let total_w = ui.available_width();
        let show_sidebar = !is_new && !self.editor.versions.is_empty();
        if show_sidebar && total_w >= 920.0 {
            let sidebar_w = 270.0;
            let main_w = total_w - sidebar_w - 20.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(main_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(main_w);
                    self.editor_main_ui(ui, theme, actions, settings, &editor_key, id, is_owner, cannot_save);
                });
                ui.add_space(20.0);
                ui.allocate_ui_with_layout(egui::vec2(sidebar_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(sidebar_w);
                    self.editor_versions_ui(ui, theme, settings, &editor_key);
                });
            });
        } else {
            self.editor_main_ui(ui, theme, actions, settings, &editor_key, id, is_owner, cannot_save);
            if show_sidebar {
                ui.add_space(12.0);
                self.editor_versions_ui(ui, theme, settings, &editor_key);
            }
        }

        // Pending discard confirmation modal.
        let pending = self.editor.pending_discard.take();
        if let Some(pending) = pending {
            let (title, message, confirm_text) = match &pending {
                PendingDiscard::Leave => (
                    "Discard unsaved changes?",
                    "Your edits since the last save will be lost. Nothing has been saved to your account yet.",
                    "Discard",
                ),
                PendingDiscard::SwitchVersion(_) => (
                    "Switch version?",
                    "Your unsaved changes will be replaced by the selected version.",
                    "Switch",
                ),
            };
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(message).size(14.0).color(theme.text_primary)).wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui::danger_button(ui, theme, confirm_text).clicked() {
                            confirm = true;
                        }
                        if ui::secondary_button(ui, theme, "Keep editing").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                clear_draft(settings, &editor_key);
                self.editor.autosave_at = None;
                self.editor.draft_restored = false;
                self.editor.draft_saved_at = None;
                match pending {
                    PendingDiscard::Leave => {
                        self.editor.dirty = false;
                        if let Some(post_id) = id {
                            actions.push(PageAction::Navigate(Route::PostView(post_id.to_string())));
                        } else {
                            actions.push(PageAction::Navigate(Route::Home));
                        }
                    }
                    PendingDiscard::SwitchVersion(version) => {
                        self.editor_apply_version(&version);
                    }
                }
            } else if !(cancel || !open) {
                self.editor.pending_discard = Some(pending);
            }
        }
    }

    fn editor_main_ui(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        settings: &mut Settings,
        editor_key: &str,
        id: Option<&str>,
        is_owner: bool,
        cannot_save: bool,
    ) {
        let ctx = ui.ctx().clone();
        let is_new = id.is_none();
        let mut changed = false;

        ui.add_enabled_ui(is_owner && !self.editor.saving, |ui| {
            ui.label(RichText::new("Title").size(14.0).color(theme.text_primary).strong());
            if singleline(
                ui,
                theme,
                &mut self.editor.title,
                "Enter a title for your calculation post",
                f32::INFINITY,
            )
            .changed()
            {
                changed = true;
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Visibility").size(14.0).color(theme.text_primary).strong());
            if segmented(
                ui,
                theme,
                &[(false, "Private"), (true, "Public")],
                &mut self.editor.visibility_public,
            ) {
                changed = true;
            }
        });

        if let Some(version) = self
            .editor
            .version_id
            .as_ref()
            .and_then(|vid| self.editor.versions.iter().find(|v| &v.id == vid))
        {
            if version.source_type == SourceType::Generated {
                if let Some(module) = &version.source_module {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Generated from {} calculator",
                            get_source_module_label(Some(module))
                        ))
                        .size(12.5)
                        .color(theme.text_muted),
                    );
                }
            }
        }

        ui.add_space(8.0);
        ui.label(RichText::new("Content").size(14.0).color(theme.text_primary).strong());
        ui.add_enabled_ui(is_owner && !self.editor.saving, |ui| {
            let content_id = egui::Id::new("post-editor-content");
            let formatted = editor_toolbar(
                ui,
                theme,
                &mut self.editor.text,
                content_id,
                &mut self.editor_toolbar,
            );
            ui.add_space(4.0);
            let resp = ui.add(
                egui::TextEdit::multiline(&mut self.editor.text)
                    .id(content_id)
                    .hint_text(ui::hint("Write your calculation..."))
                    .desired_rows(20)
                    .desired_width(f32::INFINITY)
                    .text_color(theme.text_primary)
                    .background_color(theme.input_bg),
            );
            if formatted || resp.changed() {
                changed = true;
            }
        });

        if changed {
            self.editor.dirty = true;
            self.editor.autosave_at = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(800));
        }

        ui.add_space(8.0);
        let mut save_clicked = false;
        let mut cancel_clicked = false;
        ui.horizontal(|ui| {
            let disabled = self.editor.saving || cannot_save;
            ui.add_enabled_ui(!disabled, |ui| {
                let label = if self.editor.saving {
                    "Saving...".to_string()
                } else if is_new {
                    "Create Post".to_string()
                } else {
                    "Save New Version".to_string()
                };
                if ui::primary_button(ui, theme, &label).clicked() {
                    save_clicked = true;
                }
            });
            ui.add_enabled_ui(!self.editor.saving, |ui| {
                if ui::secondary_button(ui, theme, "Cancel").clicked() {
                    cancel_clicked = true;
                }
            });
        });

        if cancel_clicked && !self.editor.saving {
            self.editor_leave(actions, settings, id);
        }

        if save_clicked && !self.editor.saving && !cannot_save {
            let title = self.editor.title.trim().to_string();
            if title.is_empty() {
                self.editor.error = Some("Title is required".to_string());
            } else if !is_new && self.editor.calc.is_none() {
                self.editor.error = Some(
                    "This post could not be loaded, so it cannot be saved. Reload the page and try again."
                        .to_string(),
                );
            } else if let Some(client) = self.make_client() {
                self.editor_flush_pending_autosave(settings, editor_key);
                let visibility = if self.editor.visibility_public { Visibility::Public } else { Visibility::Private };
                let text = self.editor.text.clone();
                let original_document = self.editor.original_document.clone();
                let original_text = self.editor.original_text.clone();
                let target_id = id.map(str::to_string);
                let loaded_calc = self.editor.calc.clone();
                let source = self
                    .editor
                    .version_id
                    .as_ref()
                    .and_then(|vid| self.editor.versions.iter().find(|v| &v.id == vid))
                    .and_then(|version| {
                        version.source_snapshot.as_ref().map(|snap| {
                            (version.source_type, version.source_module.clone(), snap.clone())
                        })
                    });
                let request_id = self.alloc_request_id();
                self.editor.saving = true;
                self.editor.error = None;
                self.editor.save_request_id = Some(request_id);
                let rx = self.spawn_oneshot(&ctx, move || {
                    let result: Result<EditorSaved, String> = (|| {
                        let document =
                            document_for_save(&text, original_document.as_ref(), original_text.as_deref());
                        if let Some(calc_id) = target_id {
                            let calc = loaded_calc.ok_or_else(|| {
                                "This post could not be loaded, so it cannot be saved. Reload the page and try again."
                                    .to_string()
                            })?;
                            if title != calc.title || visibility != calc.visibility {
                                let mut update = CalcUpdate::new();
                                if title != calc.title {
                                    update = update.with_title(title.clone());
                                }
                                if visibility != calc.visibility {
                                    update = update.with_visibility(visibility);
                                }
                                client.update_calc(&calc_id, &update).map_err(|e| e.message)?;
                            }
                            let (source_type, source_module, snapshot) = match source {
                                Some((source_type, source_module, snapshot)) if !snapshot.is_null() => {
                                    (source_type, source_module, Some(snapshot))
                                }
                                _ => (SourceType::Manual, None, None),
                            };
                            client
                                .create_version(
                                    &calc_id,
                                    &document,
                                    source_type,
                                    source_module.as_deref(),
                                    snapshot.as_ref(),
                                )
                                .map_err(|e| e.message)?;
                            let calc = client.get_calc(&calc_id).map_err(|e| e.message)?;
                            let versions = client.get_versions(&calc_id).map_err(|e| e.message)?;
                            Ok(EditorSaved { calc, versions })
                        } else {
                            let doc = if text.trim().is_empty() {
                                json!({ "type": "doc", "content": [] })
                            } else {
                                document
                            };
                            let created = client
                                .create_calc_with_version(&title, visibility, &doc, SourceType::Manual, None, None)
                                .map_err(|e| e.message)?;
                            let versions = client
                                .get_versions(&created.calc.id)
                                .unwrap_or_else(|_| vec![created.version.clone()]);
                            Ok(EditorSaved { calc: created.calc, versions })
                        }
                    })();
                    (request_id, result)
                });
                self.editor.save_rx = Some(rx);
            } else {
                self.editor.error = Some(OFFLINE_MSG.to_string());
            }
        }
        if self.editor.saving {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn editor_versions_ui(&mut self, ui: &mut Ui, theme: &Theme, settings: &mut Settings, editor_key: &str) {
        ui::h3(ui, theme, "Versions");
        ui.add_space(2.0);
        let versions = self.editor.versions.clone();
        let mut clicked_version: Option<CalcVersion> = None;
        for (index, version) in versions.iter().enumerate() {
            let active = self.editor.version_id.as_ref() == Some(&version.id);
            let fill = if active { tint(theme.accent_primary, if theme.dark { 60 } else { 30 }) } else { theme.panel_sub };
            let stroke = if active { theme.accent_primary } else { theme.panel_border };
            let resp = egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, stroke))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("v{}", version.version_number))
                                .size(14.0)
                                .color(if active { theme.accent_primary } else { theme.text_primary })
                                .strong(),
                        );
                        if index == 0 {
                            badge(ui, theme, "Latest", theme.accent_success);
                        }
                        if version.source_type == SourceType::Generated {
                            badge(ui, theme, "Generated", theme.accent_primary);
                        }
                    });
                    ui.label(
                        RichText::new(format_short_date_time(&version.created_at))
                            .size(12.0)
                            .color(theme.text_muted),
                    );
                });
            let click_id = ui.next_auto_id();
            let r = ui.interact(resp.response.rect, click_id, Sense::click());
            if r.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() && !active {
                clicked_version = Some(version.clone());
            }
            ui.add_space(4.0);
        }
        if let Some(version) = clicked_version {
            if self.editor.dirty {
                self.editor.pending_discard = Some(PendingDiscard::SwitchVersion(version));
            } else {
                clear_draft(settings, editor_key);
                self.editor_apply_version(&version);
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Dashboard (port of Dashboard.tsx)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    pub fn ui_dashboard(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
    ) {
        let ctx = ui.ctx().clone();
        // Poll posts + delete result.
        poll_slot(
            &mut self.dashboard.key,
            &mut self.dashboard.data,
            &mut self.dashboard.rx,
            "Failed to load posts",
        );
        if let Some(rx) = &self.dashboard.delete_rx {
            match rx.try_recv() {
                Ok((_id, result)) => {
                    self.dashboard.delete_rx = None;
                    self.dashboard.deleting = false;
                    match result {
                        Ok(()) => {
                            self.dashboard.delete_target = None;
                            self.dashboard.action_error = None;
                            self.invalidate_caches(false);
                            self.pending_toasts.push("Post deleted.".to_string());
                        }
                        Err(msg) => {
                            self.dashboard.delete_target = None;
                            self.dashboard.action_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.dashboard.delete_rx = None;
                    self.dashboard.deleting = false;
                    self.dashboard.delete_target = None;
                    self.dashboard.action_error = Some("Failed to delete post. Please try again.".to_string());
                }
            }
        }
        self.flush_pending(actions);

        ui.horizontal(|ui| {
            ui::h1(ui, theme, "My Posts");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::primary_button(ui, theme, "Create New Post").clicked() {
                    actions.push(PageAction::Navigate(Route::PostEdit(None)));
                }
            });
        });
        ui.add_space(8.0);

        if self.config.is_none() {
            offline_panel(ui, theme);
            return;
        }
        let Some(uid) = self.user_id() else {
            ui::muted(ui, theme, "Sign in to view your posts.");
            return;
        };
        if let Some(err) = self.dashboard.action_error.clone() {
            ui::error_box(ui, theme, &err);
            ui.add_space(4.0);
        }

        let desired = format!("dash|{uid}");
        if self.dashboard.key.as_deref() != Some(desired.as_str()) && self.dashboard.rx.is_none() {
            if let Some(client) = self.make_client() {
                let rx = self.start_slot(&ctx, desired.clone(), move || {
                    let calcs = client.get_user_calcs().map_err(|e| e.message)?;
                    let public_ids: Vec<String> = calcs
                        .iter()
                        .filter(|c| c.calc.visibility == Visibility::Public)
                        .map(|c| c.calc.id.clone())
                        .collect();
                    let reviews = match client.get_calc_review_summaries(&public_ids) {
                        Ok(map) => map,
                        Err(_) => {
                            let mut map = HashMap::new();
                            for id in &public_ids {
                                if let Ok(summary) = client.get_calc_review_summary(id) {
                                    map.insert(id.clone(), summary);
                                }
                            }
                            map
                        }
                    };
                    Ok(DashboardData { calcs, reviews })
                });
                self.dashboard.key = Some(desired);
                keep_loaded_on_refetch(&mut self.dashboard.data);
                self.dashboard.rx = Some(rx);
            }
        }

        let data = self.dashboard.data.clone();
        let mut retry = false;
        match data {
            None => {
                loading_panel(ui, theme, "Loading your posts...");
            }
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Failed to load posts", &msg) {
                    retry = true;
                }
            }
            Some(Ok(data)) => {
                if data.calcs.is_empty() {
                    empty_card(
                        ui,
                        theme,
                        "No posts yet",
                        "Create your first calculation post to document and share your calculations.",
                    );
                    ui.add_space(8.0);
                    if ui::primary_button(ui, theme, "Create your first post").clicked() {
                        actions.push(PageAction::Navigate(Route::PostEdit(None)));
                    }
                } else {
                    for item in &data.calcs {
                        let calc = &item.calc;
                        let version_count = item.version_count();
                        let review_summary = data.reviews.get(&calc.id);
                        let review_status = review_summary.and_then(|s| s.latest_status);
                        let mut title_clicked = false;
                        let mut copy_clicked = false;
                        let mut edit_clicked = false;
                        let mut delete_clicked = false;
                        ui::card_frame(theme).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                let actions_w = 170.0;
                                let info_w = (ui.available_width() - actions_w).max(180.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(info_w, 0.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                                        ui.set_width(info_w);
                                        let title_resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(clean_post_title(&calc.title))
                                                    .size(17.0)
                                                    .color(theme.text_link)
                                                    .strong(),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        if title_resp.clicked() {
                                            title_clicked = true;
                                        }
                                        if title_resp.hovered() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        ui.add_space(2.0);
                                        ui.horizontal_wrapped(|ui| {
                                            visibility_badge(ui, theme, calc.visibility);
                                            if calc.visibility == Visibility::Public {
                                                let copied = self
                                                    .dashboard
                                                    .copied_id
                                                    .as_ref()
                                                    .map(|(id, at)| {
                                                        id == &calc.id
                                                            && at.elapsed() < Duration::from_secs(2)
                                                    })
                                                    .unwrap_or(false);
                                                if ui::link_button(
                                                    ui,
                                                    theme,
                                                    if copied { "Copied!" } else { "Copy Link" },
                                                )
                                                .clicked()
                                                {
                                                    copy_clicked = true;
                                                }
                                                review_badge(ui, theme, review_status, "Pending review");
                                                if review_summary
                                                    .map(|s| s.edited_after_approval)
                                                    .unwrap_or(false)
                                                {
                                                    badge(ui, theme, "Edited after review", theme.accent_warning);
                                                }
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{version_count} version{}",
                                                    if version_count == 1 { "" } else { "s" }
                                                ))
                                                .size(12.0)
                                                .color(theme.text_muted),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "Updated {}",
                                                    format_short_date(&calc.updated_at)
                                                ))
                                                .size(12.0)
                                                .color(theme.text_muted),
                                            );
                                        });
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                    if ui::secondary_button(ui, theme, "Delete").clicked() {
                                        delete_clicked = true;
                                    }
                                    if ui::secondary_button(ui, theme, "Edit").clicked() {
                                        edit_clicked = true;
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                        if title_clicked {
                            actions.push(PageAction::Navigate(Route::PostView(calc.id.clone())));
                        }
                        if edit_clicked {
                            actions.push(PageAction::Navigate(Route::PostEdit(Some(calc.id.clone()))));
                        }
                        if copy_clicked {
                            ctx.copy_text(public_post_url(&calc.id));
                            self.dashboard.copied_id = Some((calc.id.clone(), Instant::now()));
                        }
                        if delete_clicked {
                            self.dashboard.delete_target =
                                Some((calc.id.clone(), clean_post_title(&calc.title)));
                        }
                    }
                }
            }
        }
        if retry {
            self.dashboard.key = None;
            self.dashboard.data = None;
            self.dashboard.rx = None;
            ui.ctx().request_repaint();
        }
        if self
            .dashboard
            .copied_id
            .as_ref()
            .map(|(_, at)| at.elapsed() < Duration::from_secs(2))
            .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(400));
        }

        // Delete confirmation modal.
        if let Some((id, title)) = self.dashboard.delete_target.clone() {
            let deleting = self.dashboard.deleting;
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("Delete Post")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Are you sure you want to delete \"{title}\"?"))
                                .size(14.0)
                                .color(theme.text_primary),
                        )
                        .wrap(),
                    );
                    ui.label(
                        RichText::new("This action cannot be undone.")
                            .size(13.5)
                            .color(theme.text_secondary),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!deleting, |ui| {
                            if ui::danger_button(ui, theme, if deleting { "Processing..." } else { "Delete" })
                                .clicked()
                            {
                                confirm = true;
                            }
                            if ui::secondary_button(ui, theme, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
                });
            if (cancel || !open) && !deleting {
                self.dashboard.delete_target = None;
            }
            if confirm && !deleting {
                if let Some(client) = self.make_client() {
                    let id_clone = id.clone();
                    self.dashboard.deleting = true;
                    let rx = self.spawn_oneshot(&ctx, move || {
                        let result = client.delete_calc(&id_clone).map_err(|e| e.message);
                        (id_clone, result)
                    });
                    self.dashboard.delete_rx = Some(rx);
                } else {
                    self.dashboard.action_error = Some(OFFLINE_MSG.to_string());
                    self.dashboard.delete_target = None;
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// My Profile (port of MyProfile.tsx)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    fn poll_profile_page(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.profile_page.save_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.profile_page.save_rx = None;
                    self.profile_page.saving = false;
                    match result {
                        Ok(profile) => {
                            self.profile_page.display_name = profile.display_name.clone();
                            self.profile_page.bio = profile.bio.clone().unwrap_or_default();
                            self.profile_page.avatar_url = profile.avatar_url.clone().unwrap_or_default();
                            self.profile_page.website_url = profile.website_url.clone().unwrap_or_default();
                            self.profile_page.banner_url = profile.banner_url.clone().unwrap_or_default();
                            self.profile = Some(profile);
                            self.profile_page.form_touched = false;
                            self.profile_page.saved_at = Some(Instant::now());
                            self.profile_page.error = None;
                        }
                        Err(msg) => {
                            self.profile_page.error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.profile_page.save_rx = None;
                    self.profile_page.saving = false;
                    self.profile_page.error = Some(
                        "Could not save your profile. Check your connection and try again.".to_string(),
                    );
                }
            }
        }
        poll_slot(
            &mut self.profile_page.saved_key,
            &mut self.profile_page.saved,
            &mut self.profile_page.saved_rx,
            "Could not load saved posts.",
        );
    }

    fn profile_sync_from_cache(&mut self, uid: &str) {
        if self.profile_page.form_user.as_deref() != Some(uid) {
            self.profile_page = ProfilePageState::default();
            self.profile_page.form_user = Some(uid.to_string());
        }
        if !self.profile_page.form_touched {
            if let Some(profile) = &self.profile {
                let bio = profile.bio.clone().unwrap_or_default();
                let avatar = profile.avatar_url.clone().unwrap_or_default();
                let website = profile.website_url.clone().unwrap_or_default();
                let banner = profile.banner_url.clone().unwrap_or_default();
                if self.profile_page.display_name != profile.display_name {
                    self.profile_page.display_name = profile.display_name.clone();
                }
                if self.profile_page.bio != bio {
                    self.profile_page.bio = bio;
                }
                if self.profile_page.avatar_url != avatar {
                    self.profile_page.avatar_url = avatar;
                }
                if self.profile_page.website_url != website {
                    self.profile_page.website_url = website;
                }
                if self.profile_page.banner_url != banner {
                    self.profile_page.banner_url = banner;
                }
            }
        }
    }

    pub fn ui_my_profile(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
    ) {
        let ctx = ui.ctx().clone();
        self.poll_profile_page(&ctx);
        let now = Instant::now();
        if self.profile_page.saved_at.is_some()
            && !saved_confirmation_visible(self.profile_page.saved_at, PROFILE_SAVED_TTL, now)
        {
            self.profile_page.saved_at = None;
        }
        if let Some(remaining) =
            saved_confirmation_repaint(self.profile_page.saved_at, PROFILE_SAVED_TTL, now)
        {
            ctx.request_repaint_after(remaining);
        }
        self.flush_pending(actions);
        ui::h1(ui, theme, "My Profile");
        ui.add_space(4.0);

        let Some(uid) = self.user_id() else {
            ui::muted(ui, theme, "Sign in to view your profile.");
            return;
        };
        if self.config.is_none() {
            offline_panel(ui, theme);
            return;
        }
        self.profile_sync_from_cache(&uid);
        if !self.account_loaded {
            ui::muted(ui, theme, "Loading profile...");
        }

        // Load saved posts once per user.
        let saved_desired = format!("saved|{uid}");
        if self.profile_page.saved_key.as_deref() != Some(saved_desired.as_str())
            && self.profile_page.saved_rx.is_none()
        {
            if let Some(client) = self.make_client() {
                let rx = self.start_slot(&ctx, saved_desired.clone(), move || {
                    client.get_user_favorite_calcs().map_err(|e| e.message)
                });
                self.profile_page.saved_key = Some(saved_desired);
                keep_loaded_on_refetch(&mut self.profile_page.saved);
                self.profile_page.saved_rx = Some(rx);
            }
        }
        let saved_list: Vec<PublicCalcSummary> = match &self.profile_page.saved {
            Some(Ok(list)) => list.clone(),
            _ => Vec::new(),
        };
        let saved_total = saved_list.len();
        let approved_saved = saved_list
            .iter()
            .filter(|post| post.review_status == Some(ReviewStatus::Approved))
            .count();

        // Live preview hero.
        let preview_name = if self.profile_page.display_name.trim().is_empty() {
            "User".to_string()
        } else {
            self.profile_page.display_name.trim().to_string()
        };
        let preview_bio = self.profile_page.bio.trim().to_string();
        let preview_website = self.profile_page.website_url.trim().to_string();
        // While an address is being typed keep the saved image, so half-typed URLs are not fetched.
        let typing = ui.memory(|m| m.focused().is_some());
        let pick = |typed: &str, saved: Option<String>| {
            if typing { saved } else { Some(typed.trim().to_string()) }
        };
        let saved = self.profile.as_ref();
        let preview_avatar = pick(
            &self.profile_page.avatar_url,
            saved.and_then(|p| p.avatar_url.clone()),
        );
        let preview_banner = pick(
            &self.profile_page.banner_url,
            saved.and_then(|p| p.banner_url.clone()),
        );
        let joined = self
            .profile
            .as_ref()
            .map(|p| p.created_at.clone())
            .filter(|c| !c.is_empty());
        let email = self.user_email();
        let mut hero_share = false;
        let mut hero_public = false;
        let mut toggle_editing = false;
        let account_loaded = self.account_loaded;
        let editing = self.profile_page.editing;
        egui::Frame::new()
            .fill(theme.panel_sub)
            .stroke(Stroke::new(1.0_f32, theme.panel_border))
            .corner_radius(CornerRadius::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                profile_cover(ui, &uid, preview_banner.as_deref());
                egui::Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        avatar_square(ui, &preview_name, preview_avatar.as_deref(), &uid, 64.0);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&preview_name).size(24.0).color(theme.text_primary).strong());
                            if let Some(email) = &email {
                                ui.label(RichText::new(email).size(13.0).color(theme.text_muted));
                            }
                            if !preview_bio.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&preview_bio).size(14.0).color(theme.text_secondary),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.horizontal_wrapped(|ui| {
                                if let Some(joined) = &joined {
                                    ui.label(
                                        RichText::new(format!("Joined {}", format_short_date(joined)))
                                            .size(12.5)
                                            .color(theme.text_muted),
                                    );
                                }
                                if let Some(site) = normalize_optional_url(&preview_website) {
                                    let label = strip_http_prefix(&preview_website);
                                    if ui::link_button(ui, theme, &label).clicked() {
                                        let _ = open::that(&site);
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        // Stats.
                        let stat = |ui: &mut Ui, value: String, label: &str| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(value).size(20.0).color(theme.label_strong).strong());
                                ui.label(RichText::new(label).size(12.0).color(theme.text_muted));
                            });
                            ui.add_space(10.0);
                        };
                        stat(ui, saved_total.to_string(), "Saved");
                        stat(ui, approved_saved.to_string(), "Approved saved");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui::secondary_button(ui, theme, "Open Settings").clicked() {
                                actions.push(PageAction::Navigate(Route::Settings));
                            }
                            let copied = self
                                .profile_page
                                .copied_at
                                .map(|t| t.elapsed() < Duration::from_secs(2))
                                .unwrap_or(false);
                            if ui::secondary_button(ui, theme, if copied { "Copied!" } else { "Share" }).clicked() {
                                hero_share = true;
                            }
                            if ui::secondary_button(ui, theme, "Public profile").clicked() {
                                hero_public = true;
                            }
                            ui.add_enabled_ui(account_loaded, |ui| {
                                if ui::secondary_button(
                                    ui,
                                    theme,
                                    if editing { "Close editor" } else { "Edit profile" },
                                )
                                .clicked()
                                {
                                    toggle_editing = true;
                                }
                            });
                        });
                    });
                });
            });
        if hero_share {
            ctx.copy_text(public_profile_url(&uid));
            self.profile_page.copied_at = Some(Instant::now());
        }
        if hero_public {
            actions.push(PageAction::Navigate(Route::PublicAuthor(uid.clone())));
        }
        if toggle_editing {
            self.profile_page.editing = !self.profile_page.editing;
        }
        if self
            .profile_page
            .copied_at
            .map(|t| t.elapsed() < Duration::from_secs(2))
            .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(400));
        }
        ui.add_space(12.0);

        // Editor.
        if self.profile_page.editing && self.account_loaded {
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::h3(ui, theme, "Public identity");
            ui::muted(
                ui,
                theme,
                "This is what other users see on posts and your public profile page.",
            );
            ui.add_space(6.0);

            let mut changed = false;
            ui.label(RichText::new("Display name").size(14.0).color(theme.text_primary).strong());
            if singleline(ui, theme, &mut self.profile_page.display_name, "Display name", f32::INFINITY).changed() {
                changed = true;
            }
            ui.label(
                RichText::new(format!("{}/50", self.profile_page.display_name.trim().chars().count()))
                    .size(11.5)
                    .color(theme.text_muted),
            );

            ui.add_space(4.0);
            ui.label(RichText::new("Bio").size(14.0).color(theme.text_primary).strong());
            if multiline(
                ui,
                theme,
                &mut self.profile_page.bio,
                "Short note about your calculation interests...",
                4,
            )
            .changed()
            {
                changed = true;
            }
            clamp_chars(&mut self.profile_page.bio, 500);
            ui.label(
                RichText::new(format!("{}/500", self.profile_page.bio.trim().chars().count()))
                    .size(11.5)
                    .color(theme.text_muted),
            );

            ui.add_space(4.0);
            ui.label(RichText::new("Avatar URL").size(14.0).color(theme.text_primary).strong());
            if singleline(ui, theme, &mut self.profile_page.avatar_url, "https://...", f32::INFINITY).changed() {
                changed = true;
            }
            clamp_chars(&mut self.profile_page.avatar_url, 300);

            ui.add_space(4.0);
            ui.label(RichText::new("Banner URL").size(14.0).color(theme.text_primary).strong());
            if singleline(
                ui,
                theme,
                &mut self.profile_page.banner_url,
                "https://... (wide image works best)",
                f32::INFINITY,
            )
            .changed()
            {
                changed = true;
            }
            clamp_chars(&mut self.profile_page.banner_url, 300);

            ui.add_space(4.0);
            ui.label(RichText::new("Website").size(14.0).color(theme.text_primary).strong());
            if singleline(ui, theme, &mut self.profile_page.website_url, "https://...", f32::INFINITY).changed() {
                changed = true;
            }
            clamp_chars(&mut self.profile_page.website_url, 300);

            if changed {
                self.profile_page.form_touched = true;
                self.profile_page.saved_at = None;
                self.profile_page.error = None;
            }
            ui.add_space(4.0);
            ui::small_muted(ui, theme, "Changes above preview live in the header before you save.");
            ui.add_space(6.0);

            let mut save_clicked = false;
            let saving = self.profile_page.saving;
            ui.horizontal(|ui| {
                if let Some(err) = &self.profile_page.error {
                    ui::error_box(ui, theme, err);
                } else if self.profile_page.saved_at.is_some() {
                    ui.label(
                        RichText::new("Profile saved.")
                            .size(13.5)
                            .color(theme.accent_success)
                            .strong(),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!saving, |ui| {
                        if ui::primary_button(ui, theme, if saving { "Saving..." } else { "Save profile" }).clicked() {
                            save_clicked = true;
                        }
                    });
                });
            });

            if save_clicked && !saving {
                let trimmed_name = self.profile_page.display_name.trim().to_string();
                let trimmed_bio = self.profile_page.bio.trim().to_string();
                let normalized_avatar = normalize_optional_url(&self.profile_page.avatar_url);
                let normalized_website = normalize_optional_url(&self.profile_page.website_url);
                let normalized_banner = normalize_optional_url(&self.profile_page.banner_url);
                let validation = if trimmed_name.is_empty() {
                    Some("Display name cannot be empty.".to_string())
                } else if trimmed_name.chars().count() > 50 {
                    Some("Display name must be 50 characters or less.".to_string())
                } else if trimmed_bio.chars().count() > 500 {
                    Some("Bio must be 500 characters or less.".to_string())
                } else if normalized_website.as_ref().map(|u| u.chars().count() > 300).unwrap_or(false)
                    || normalized_avatar.as_ref().map(|u| u.chars().count() > 300).unwrap_or(false)
                    || normalized_banner.as_ref().map(|u| u.chars().count() > 300).unwrap_or(false)
                {
                    Some("URLs must be 300 characters or less.".to_string())
                } else {
                    None
                };
                if let Some(err) = validation {
                    self.profile_page.error = Some(err);
                } else if let Some(client) = self.make_client() {
                    let current_banner = self.profile.as_ref().and_then(|p| p.banner_url.clone());
                    let banner_changed = normalized_banner.is_some() || current_banner.is_some();
                    let mut update = ProfileUpdate::new()
                        .with_display_name(trimmed_name)
                        .with_bio(if trimmed_bio.is_empty() { None } else { Some(trimmed_bio.as_str()) })
                        .with_avatar_url(normalized_avatar.as_deref())
                        .with_website_url(normalized_website.as_deref());
                    if banner_changed {
                        update = update.with_banner_url(normalized_banner.as_deref());
                    }
                    self.profile_page.saving = true;
                    self.profile_page.error = None;
                    self.profile_page.saved_at = None;
                    let rx = self.spawn_oneshot(&ctx, move || {
                        client.update_profile(&update).map_err(|e| e.message)
                    });
                    self.profile_page.save_rx = Some(rx);
                } else {
                    self.profile_page.error = Some(OFFLINE_MSG.to_string());
                }
            }
        });
        ui.add_space(12.0);
        }

        // Saved posts.
        if !self.profile_page.editing {
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui::h3(ui, theme, "Saved Posts");
                ui.label(RichText::new(saved_list.len().to_string()).size(13.0).color(theme.text_muted));
            });
            ui.add_space(4.0);
            let mut retry_saved = false;
            match &self.profile_page.saved {
                None => {
                    ui::muted(ui, theme, "Loading saved posts...");
                }
                Some(Err(msg)) => {
                    ui::error_box(ui, theme, &format!("Could not load saved posts. ({msg})"));
                    if ui::secondary_button(ui, theme, "Try again").clicked() {
                        retry_saved = true;
                    }
                }
                Some(Ok(list)) if list.is_empty() => {
                    empty_card(
                        ui,
                        theme,
                        "No saved posts yet",
                        "Posts you save from the HUB will show up here.",
                    );
                    ui.add_space(6.0);
                    if ui::primary_button(ui, theme, "Browse public posts").clicked() {
                        actions.push(PageAction::Navigate(Route::Posts));
                    }
                }
                Some(Ok(_)) => {
                    if let Some(post_id) = post_card_grid(ui, theme, &saved_list, false, "profile-saved-grid") {
                        actions.push(PageAction::Navigate(Route::PostView(post_id)));
                    }
                }
            }
            if retry_saved {
                self.profile_page.saved_key = None;
                self.profile_page.saved = None;
                self.profile_page.saved_rx = None;
                ui.ctx().request_repaint();
            }
        });
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Activity (port of Activity.tsx)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    fn poll_activity(&mut self, ctx: &egui::Context) {
        poll_slot(
            &mut self.activity.key,
            &mut self.activity.data,
            &mut self.activity.rx,
            "Failed to load activity.",
        );
        if let Some(rx) = &self.activity.mark_rx {
            match rx.try_recv() {
                Ok((_key, notification_id, result)) => {
                    self.activity.mark_rx = None;
                    self.activity.marking_id = None;
                    match result {
                        Ok(()) => {
                            if let Some(Ok(data)) = &mut self.activity.data {
                                for notification in &mut data.notifications {
                                    if notification.id == notification_id && notification.read_at.is_none() {
                                        notification.read_at = Some(now_iso());
                                    }
                                }
                            }
                        }
                        Err(msg) => self.pending_toasts.push(msg),
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.activity.mark_rx = None;
                    self.activity.marking_id = None;
                    self.pending_toasts.push("Could not mark notification as read.".to_string());
                }
            }
        }
    }

    pub fn ui_activity(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
    ) {
        let ctx = ui.ctx().clone();
        self.poll_activity(&ctx);
        self.flush_pending(actions);

        let unread = match &self.activity.data {
            Some(Ok(data)) => data.notifications.iter().filter(|n| n.read_at.is_none()).count(),
            _ => 0,
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui::h1(ui, theme, "Updates");
                ui.label(
                    RichText::new(format!(
                        "{unread} unread notification{}",
                        if unread == 1 { "" } else { "s" }
                    ))
                    .size(14.0)
                    .color(theme.text_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::primary_button(ui, theme, "New post").clicked() {
                    actions.push(PageAction::Navigate(Route::PostEdit(None)));
                }
            });
        });
        ui.add_space(8.0);

        if self.config.is_none() {
            offline_panel(ui, theme);
            return;
        }
        let Some(uid) = self.user_id() else {
            ui::muted(ui, theme, "Sign in to view your activity.");
            return;
        };

        let desired = format!("activity|{uid}");
        if self.activity.key.as_deref() != Some(desired.as_str()) && self.activity.rx.is_none() {
            if let Some(client) = self.make_client() {
                let rx = self.start_slot(&ctx, desired.clone(), move || {
                    let notifications = client.get_user_notifications(30).map_err(|e| e.message)?;
                    let my_posts = client.get_user_calcs().map_err(|e| e.message)?;
                    let saved_posts = client.get_user_favorite_calcs().unwrap_or_default();
                    let recent_posts = client.get_recent_public_calcs(10).unwrap_or_default();
                    Ok(ActivityData { notifications, my_posts, saved_posts, recent_posts })
                });
                self.activity.key = Some(desired);
                keep_loaded_on_refetch(&mut self.activity.data);
                self.activity.rx = Some(rx);
            }
        }

        let data = self.activity.data.clone();
        let mut retry = false;
        match data {
            None => {
                loading_panel(ui, theme, "Loading activity...");
            }
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Could not load activity", &msg) {
                    retry = true;
                }
            }
            Some(Ok(data)) => {
                let mut tab = self.activity.tab;
                let notif_label = if unread > 0 {
                    format!("Notifications ({unread})")
                } else {
                    "Notifications".to_string()
                };
                let tab_items: Vec<(ActivityTab, &str)> = vec![
                    (ActivityTab::Notifications, notif_label.as_str()),
                    (ActivityTab::Recent, "Recent public posts"),
                ];
                if ui::tabs(ui, theme, &tab_items, &mut tab) {
                    self.activity.tab = tab;
                }
                ui.add_space(6.0);

                self.activity_body_ui(ui, theme, actions, &data, tab);
            }
        }
        if retry {
            self.activity.key = None;
            self.activity.data = None;
            self.activity.rx = None;
            ui.ctx().request_repaint();
        }
    }

    fn activity_body_ui(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        data: &ActivityData,
        tab: ActivityTab,
    ) {
        let ctx = ui.ctx().clone();
        let total_w = ui.available_width();
        if total_w >= 880.0 {
            let aside_w = 310.0;
            let main_w = (total_w - aside_w - 18.0).max(300.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(main_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(main_w);
                    self.activity_main_ui(ui, theme, actions, data, tab, &ctx);
                });
                ui.add_space(18.0);
                ui.allocate_ui_with_layout(egui::vec2(aside_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                    ui.set_width(aside_w);
                    self.activity_aside_ui(ui, theme, actions, data);
                });
            });
        } else {
            self.activity_main_ui(ui, theme, actions, data, tab, &ctx);
            ui.add_space(14.0);
            self.activity_aside_ui(ui, theme, actions, data);
        }
    }

    fn activity_main_ui(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        data: &ActivityData,
        tab: ActivityTab,
        ctx: &egui::Context,
    ) {
        match tab {
            ActivityTab::Notifications => {
                if data.notifications.is_empty() {
                    empty_card(ui, theme, "No notifications yet.", "Updates about your posts will show up here.");
                    return;
                }
                for notification in &data.notifications {
                    let is_unread = notification.read_at.is_none();
                    let fill = if is_unread {
                        tint(theme.accent_primary, if theme.dark { 34 } else { 18 })
                    } else {
                        theme.panel_sub
                    };
                    let border = if is_unread { theme.accent_primary } else { theme.panel_border };
                    let mut open_post = false;
                    let mut mark_read = false;
                    let marking = self.activity.marking_id.as_deref() == Some(notification.id.as_str());
                    let any_marking = self.activity.marking_id.is_some();
                    egui::Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                if is_unread {
                                    ui.label(RichText::new("●").size(10.0).color(theme.accent_primary));
                                }
                                ui.label(
                                    RichText::new(&notification.title)
                                        .size(15.0)
                                        .color(theme.text_primary)
                                        .strong(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format_short_date_time(&notification.created_at))
                                            .size(12.0)
                                            .color(theme.text_muted),
                                    );
                                });
                            });
                            if let Some(body) = notification.body.as_deref().filter(|b| !b.trim().is_empty()) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(body).size(13.5).color(theme.text_secondary),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if notification.calc_id.is_some()
                                    && ui::link_button(ui, theme, "Open post →").clicked()
                                {
                                    open_post = true;
                                }
                                if is_unread {
                                    ui.add_enabled_ui(!any_marking, |ui| {
                                        if ui::secondary_button(
                                            ui,
                                            theme,
                                            if marking { "Marking..." } else { "Mark read" },
                                        )
                                        .clicked()
                                        {
                                            mark_read = true;
                                        }
                                    });
                                }
                            });
                        });
                    ui.add_space(6.0);
                    if open_post {
                        if let Some(calc_id) = &notification.calc_id {
                            actions.push(PageAction::Navigate(Route::PostView(calc_id.clone())));
                        }
                    }
                    if mark_read {
                        if let Some(client) = self.make_client() {
                            let nid = notification.id.clone();
                            let key = self.activity.key.clone().unwrap_or_default();
                            self.activity.marking_id = Some(nid.clone());
                            let rx = self.spawn_oneshot(ctx, move || {
                                let result = client.mark_notification_read(&nid).map_err(|e| e.message);
                                (key, nid, result)
                            });
                            self.activity.mark_rx = Some(rx);
                        } else {
                            self.pending_toasts.push(OFFLINE_MSG.to_string());
                        }
                    }
                }
            }
            ActivityTab::Recent => {
                if data.recent_posts.is_empty() {
                    empty_card(ui, theme, "No public posts yet.", "Shared calculation posts will appear here.");
                } else if let Some(post_id) = activity_recent_grid(ui, theme, &data.recent_posts) {
                    actions.push(PageAction::Navigate(Route::PostView(post_id)));
                }
            }
        }
    }

    fn activity_aside_ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, data: &ActivityData) {
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::h3(ui, theme, "Your Posts");
            ui.add_space(2.0);
            if data.my_posts.is_empty() {
                ui::muted(ui, theme, "No posts yet.");
            } else {
                for post in data.my_posts.iter().take(4) {
                    let resp = ui::card_frame(theme).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(clean_post_title(&post.calc.title))
                                    .size(13.5)
                                    .color(theme.text_link)
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.label(
                            RichText::new(post.calc.visibility.as_str())
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                    });
                    let click_id = ui.next_auto_id();
                    let r = ui.interact(resp.response.rect, click_id, Sense::click());
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        actions.push(PageAction::Navigate(Route::PostView(post.calc.id.clone())));
                    }
                    ui.add_space(4.0);
                }
                if data.my_posts.len() > 4 {
                    if ui::link_button(ui, theme, "All your posts →").clicked() {
                        actions.push(PageAction::Navigate(Route::Dashboard));
                    }
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
            ui::h3(ui, theme, "Saved");
            ui.add_space(2.0);
            if data.saved_posts.is_empty() {
                ui::muted(ui, theme, "No saved posts.");
            } else {
                for post in data.saved_posts.iter().take(4) {
                    let resp = ui::card_frame(theme).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(clean_post_title(&post.title))
                                    .size(13.5)
                                    .color(theme.text_link)
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.label(
                            RichText::new(get_source_module_label(
                                post.latest_version.as_ref().and_then(|v| v.source_module.as_deref()),
                            ))
                            .size(12.0)
                            .color(theme.text_muted),
                        );
                    });
                    let click_id = ui.next_auto_id();
                    let r = ui.interact(resp.response.rect, click_id, Sense::click());
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        actions.push(PageAction::Navigate(Route::PostView(post.id.clone())));
                    }
                    ui.add_space(4.0);
                }
                if data.saved_posts.len() > 4 {
                    if ui::link_button(ui, theme, "All saved posts →").clicked() {
                        actions.push(PageAction::Navigate(Route::MyProfile));
                    }
                }
            }
        });
    }
}

fn activity_recent_grid(ui: &mut Ui, theme: &Theme, posts: &[PublicCalcSummary]) -> Option<String> {
    let cols = if ui.available_width() >= 660.0 { 2 } else { 1 };
    let gap = 12.0;
    let total = ui.available_width();
    let card_w = ((total - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    let mut clicked = None;
    for row in posts.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, post) in row.iter().enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(card_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                        ui.set_width(card_w);
                        let module = get_source_module_label(
                            post.latest_version.as_ref().and_then(|v| v.source_module.as_deref()),
                        );
                        let author = post
                            .owner_profile
                            .as_ref()
                            .map(|p| p.display_name.clone())
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| "Unknown user".to_string());
                        let resp = ui::card_frame(theme).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(70.0);
                            ui.label(RichText::new(module).size(11.5).color(theme.accent_primary).strong());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(clean_post_title(&post.title))
                                        .size(15.0)
                                        .color(theme.text_link)
                                        .strong(),
                                )
                                .wrap(),
                            );
                            ui.label(
                                RichText::new(format!("By {author}"))
                                    .size(12.0)
                                    .color(theme.text_muted),
                            );
                        });
                        let click_id = ui.next_auto_id();
                        let r = ui.interact(resp.response.rect, click_id, Sense::click());
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if r.clicked() {
                            clicked = Some(post.id.clone());
                        }
                    },
                );
            }
        });
        ui.add_space(gap);
    }
    clicked
}

// ─────────────────────────────────────────────────────────────────────────────
// Admin panel (port of AdminPanel.tsx)
// ─────────────────────────────────────────────────────────────────────────────

fn timestamp_millis(value: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(value.trim())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or(0)
}

impl SocialState {
    fn poll_admin(&mut self, ctx: &egui::Context) {
        poll_slot(
            &mut self.admin.reports_key,
            &mut self.admin.reports,
            &mut self.admin.reports_rx,
            "Could not load the reports queue.",
        );
        poll_slot(
            &mut self.admin.staff_key,
            &mut self.admin.staff,
            &mut self.admin.staff_rx,
            "Could not load the staff list.",
        );
        poll_slot(
            &mut self.admin.pending_key,
            &mut self.admin.pending,
            &mut self.admin.pending_rx,
            "Could not load pending posts.",
        );
        poll_slot(
            &mut self.admin.search_key,
            &mut self.admin.search_results,
            &mut self.admin.search_rx,
            "Search failed",
        );
        if let Some(rx) = &self.admin.mutation_rx {
            match rx.try_recv() {
                Ok(mutation) => {
                    self.admin.mutation_rx = None;
                    match mutation {
                        AdminMutation::ReportStatus { result } => {
                            self.admin.updating_report_id = None;
                            match result {
                                Ok(()) => {
                                    self.admin.action_error = None;
                                    self.admin.reports_key = None;
                                    self.admin.reports = None;
                                    self.admin.reports_rx = None;
                                    self.pending_toasts.push("Report status updated.".to_string());
                                }
                                Err(msg) => self.admin.action_error = Some(msg),
                            }
                        }
                        AdminMutation::Grant { user_id, result } => {
                            self.admin.granting_id = None;
                            match result {
                                Ok(()) => {
                                    self.admin.action_error = None;
                                    if let Some(Ok(list)) = &mut self.admin.search_results {
                                        list.retain(|r| r.id != user_id);
                                    }
                                    self.admin.staff_key = None;
                                    self.admin.staff = None;
                                    self.admin.staff_rx = None;
                                    self.pending_toasts.push("Staff role granted.".to_string());
                                }
                                Err(msg) => self.admin.action_error = Some(msg),
                            }
                        }
                        AdminMutation::Revoke { result } => {
                            self.admin.revoking = false;
                            self.admin.pending_revoke = None;
                            match result {
                                Ok(()) => {
                                    self.admin.action_error = None;
                                    self.admin.staff_key = None;
                                    self.admin.staff = None;
                                    self.admin.staff_rx = None;
                                    self.pending_toasts.push("Staff role revoked.".to_string());
                                }
                                Err(msg) => {
                                    self.admin.pending_revoke = None;
                                    self.admin.action_error = Some(msg);
                                }
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.admin.mutation_rx = None;
                    self.admin.updating_report_id = None;
                    self.admin.granting_id = None;
                    self.admin.revoking = false;
                    self.admin.pending_revoke = None;
                    self.admin.action_error = Some("Action failed. Please try again.".to_string());
                }
            }
        }
    }

    pub fn ui_admin(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
    ) {
        let ctx = ui.ctx().clone();
        self.poll_admin(&ctx);
        self.flush_pending(actions);

        if self.config.is_none() {
            ui::h1(ui, theme, "Staff Management");
            ui.add_space(6.0);
            offline_panel(ui, theme);
            return;
        }
        if !self.account_loaded {
            loading_panel(ui, theme, "Checking access...");
            return;
        }
        if !self.is_staff() {
            egui::Frame::new()
                .fill(theme.panel_sub)
                .stroke(Stroke::new(1.0_f32, theme.panel_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Access Denied").size(24.0).color(theme.text_primary).strong());
                        ui.label(
                            RichText::new("This page is restricted to staff members.")
                                .size(14.0)
                                .color(theme.text_secondary),
                        );
                        ui.add_space(8.0);
                        if ui::primary_button(ui, theme, "Back to Home").clicked() {
                            actions.push(PageAction::Navigate(Route::Home));
                        }
                    });
                });
            return;
        }

        ui::h1(ui, theme, "Staff Management");
        ui.add_space(4.0);
        if let Some(err) = self.admin.action_error.clone() {
            ui::error_box(ui, theme, &err);
            ui.add_space(4.0);
        }

        let mut tab = self.admin.tab;
        if ui::tabs(
            ui,
            theme,
            &[
                (AdminTab::Reports, "Reports queue"),
                (AdminTab::Staff, "Current staff"),
                (AdminTab::Grant, "Grant role"),
                (AdminTab::Pending, "Pending posts"),
            ],
            &mut tab,
        ) {
            self.admin.tab = tab;
        }
        ui.add_space(6.0);

        match self.admin.tab {
            AdminTab::Reports => self.admin_reports_ui(ui, theme, actions, &ctx),
            AdminTab::Staff => self.admin_staff_ui(ui, theme, &ctx),
            AdminTab::Grant => self.admin_grant_ui(ui, theme, &ctx),
            AdminTab::Pending => self.admin_pending_ui(ui, theme, actions, &ctx),
        }

        // Revoke confirmation modal.
        if let Some((user_id, name)) = self.admin.pending_revoke.clone() {
            let revoking = self.admin.revoking;
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("Revoke staff role")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "Remove the staff role from {name}? They will lose access to the review and admin tools."
                            ))
                            .size(14.0)
                            .color(theme.text_primary),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!revoking, |ui| {
                            if ui::danger_button(ui, theme, if revoking { "Processing..." } else { "Revoke role" })
                                .clicked()
                            {
                                confirm = true;
                            }
                            if ui::secondary_button(ui, theme, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
                });
            if (cancel || !open) && !revoking {
                self.admin.pending_revoke = None;
            }
            if confirm && !revoking {
                if let Some(client) = self.make_client() {
                    let uid = user_id.clone();
                    self.admin.revoking = true;
                    let rx = self.spawn_oneshot(&ctx, move || {
                        let result = client.revoke_staff_role(&uid).map_err(|e| e.message);
                        AdminMutation::Revoke { result }
                    });
                    self.admin.mutation_rx = Some(rx);
                } else {
                    self.admin.pending_revoke = None;
                    self.admin.action_error = Some(OFFLINE_MSG.to_string());
                }
            }
        }
    }

    fn admin_reports_ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            ui::h3(ui, theme, "Reports Queue");
            let filter_options: Vec<(ReportStatusFilter, String)> = vec![
                (ReportStatusFilter::Open, "Open".to_string()),
                (ReportStatusFilter::Reviewed, "Reviewed".to_string()),
                (ReportStatusFilter::Dismissed, "Dismissed".to_string()),
                (ReportStatusFilter::All, "All".to_string()),
            ];
            if combo_owned(
                ui,
                "admin-report-filter",
                140.0,
                &mut self.admin.report_filter,
                &filter_options,
            ) {
                self.admin.reports_key = None;
                self.admin.reports = None;
                self.admin.reports_rx = None;
            }
        });
        ui.add_space(4.0);

        let desired = format!("reports|{:?}", self.admin.report_filter);
        if self.admin.reports_key.as_deref() != Some(desired.as_str()) && self.admin.reports_rx.is_none() {
            if let Some(client) = self.make_client() {
                let filter = self.admin.report_filter;
                let rx = self.start_slot(ctx, desired.clone(), move || {
                    client.get_staff_reports(filter).map_err(|e| e.message)
                });
                self.admin.reports_key = Some(desired);
                self.admin.reports = None;
                self.admin.reports_rx = Some(rx);
            }
        }

        let reports = self.admin.reports.clone();
        match reports {
            None => loading_panel(ui, theme, "Loading reports..."),
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Could not load the reports queue.", &msg) {
                    self.admin.reports_key = None;
                    self.admin.reports = None;
                    self.admin.reports_rx = None;
                    ctx.request_repaint();
                }
            }
            Some(Ok(list)) if list.is_empty() => {
                empty_card(ui, theme, "No reports in this queue.", "Reports submitted by users will appear here.");
            }
            Some(Ok(list)) => {
                let updating = self.admin.updating_report_id.is_some();
                for report in &list {
                    let status_color = report_status_color(theme, report.status);
                    let calc_title = report
                        .calc
                        .as_ref()
                        .map(|c| clean_post_title(&c.title))
                        .unwrap_or_else(|| "Deleted post".to_string());
                    let reporter = report
                        .reporter_profile
                        .as_ref()
                        .map(|p| p.display_name.clone())
                        .filter(|n| !n.is_empty());
                    let mut open_post = false;
                    let mut set_status: Option<ReportStatus> = None;
                    ui::card_frame(theme).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            badge(ui, theme, report_status_label(report.status), status_color);
                            let title_resp = ui.add(
                                egui::Label::new(
                                    RichText::new(&calc_title)
                                        .size(16.0)
                                        .color(theme.text_link)
                                        .strong(),
                                )
                                .sense(Sense::click()),
                            );
                            if title_resp.clicked() {
                                open_post = true;
                            }
                            if title_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            ui.label(
                                RichText::new(format_short_date(&report.created_at))
                                    .size(12.0)
                                    .color(theme.text_muted),
                            );
                        });
                        let mut meta = report_reason_label(report.reason).to_string();
                        if let Some(reporter) = &reporter {
                            meta.push_str(&format!(" by {reporter}"));
                        }
                        ui.label(RichText::new(meta).size(13.0).color(theme.text_secondary));
                        if let Some(details) = report.details.as_deref().filter(|d| !d.trim().is_empty()) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(details).size(13.5).color(theme.text_primary),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui::link_button(ui, theme, "Open post →").clicked() {
                                open_post = true;
                            }
                            if report.status == ReportStatus::Open {
                                let busy = updating && self.admin.updating_report_id.as_deref() == Some(report.id.as_str());
                                ui.add_enabled_ui(!updating, |ui| {
                                    if ui::primary_button(
                                        ui,
                                        theme,
                                        if busy { "Updating..." } else { "Mark reviewed" },
                                    )
                                    .clicked()
                                    {
                                        set_status = Some(ReportStatus::Reviewed);
                                    }
                                    if ui::secondary_button(ui, theme, "Dismiss").clicked() {
                                        set_status = Some(ReportStatus::Dismissed);
                                    }
                                });
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if open_post {
                        actions.push(PageAction::Navigate(Route::PostView(report.calc_id.clone())));
                    }
                    if let Some(next_status) = set_status {
                        if !updating {
                            if let Some(client) = self.make_client() {
                                let report_id = report.id.clone();
                                self.admin.updating_report_id = Some(report_id.clone());
                                let rx = self.spawn_oneshot(ctx, move || {
                                    let result = client
                                        .update_staff_report_status(&report_id, next_status)
                                        .map(|_| ())
                                        .map_err(|e| e.message);
                                    AdminMutation::ReportStatus { result }
                                });
                                self.admin.mutation_rx = Some(rx);
                            } else {
                                self.admin.action_error = Some(OFFLINE_MSG.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    fn admin_staff_ui(&mut self, ui: &mut Ui, theme: &Theme, ctx: &egui::Context) {
        // Ensure staff list is loaded.
        if self.admin.staff_key.as_deref() != Some("staff") && self.admin.staff_rx.is_none() {
            if let Some(client) = self.make_client() {
                let key = "staff".to_string();
                let rx = self.start_slot(ctx, key.clone(), move || {
                    client.get_all_staff().map_err(|e| e.message)
                });
                self.admin.staff_key = Some(key);
                self.admin.staff = None;
                self.admin.staff_rx = Some(rx);
            }
        }
        let staff = self.admin.staff.clone();
        let count = match &staff {
            Some(Ok(list)) => list.len(),
            _ => 0,
        };
        ui::h3(ui, theme, &format!("Current Staff ({count})"));
        ui.add_space(4.0);
        match staff {
            None => loading_panel(ui, theme, "Loading..."),
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Could not load the staff list.", &msg) {
                    self.admin.staff_key = None;
                    self.admin.staff = None;
                    self.admin.staff_rx = None;
                    ctx.request_repaint();
                }
            }
            Some(Ok(list)) if list.is_empty() => {
                empty_card(ui, theme, "No staff members yet.", "Staff roles granted to users will appear here.");
            }
            Some(Ok(list)) => {
                let my_id = self.user_id();
                let revoking = self.admin.revoking;
                let mut request_revoke: Option<(String, String)> = None;
                for member in &list {
                    let is_self = my_id.as_deref() == Some(member.user_id.as_str());
                    let name = member
                        .profile
                        .as_ref()
                        .map(|p| p.display_name.clone())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| "Unknown".to_string());
                    ui::card_frame(theme).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            let info_w = (ui.available_width() - 110.0).max(160.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(info_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                                    ui.set_width(info_w);
                                    ui.horizontal_wrapped(|ui| {
                                        avatar_square(
                                            ui,
                                            &name,
                                            member.profile.as_ref().and_then(|p| p.avatar_url.as_deref()),
                                            &member.user_id,
                                            28.0,
                                        );
                                        ui.label(
                                            RichText::new(if is_self {
                                                format!("{name} (you)")
                                            } else {
                                                name.clone()
                                            })
                                            .size(15.0)
                                            .color(theme.text_primary)
                                            .strong(),
                                        );
                                        badge(ui, theme, &member.role_name, theme.accent_primary);
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "Since {}",
                                            format_short_date(&member.created_at)
                                        ))
                                        .size(12.0)
                                        .color(theme.text_muted),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                let btn = ui.add_enabled_ui(!is_self && !revoking, |ui| {
                                    ui::secondary_button(ui, theme, "Revoke")
                                });
                                let resp = btn.inner;
                                if resp.clicked() && !is_self && !revoking {
                                    request_revoke = Some((member.user_id.clone(), name.clone()));
                                }
                                if is_self {
                                    resp.on_hover_text("You can't revoke your own staff role");
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
                if let Some(target) = request_revoke {
                    self.admin.pending_revoke = Some(target);
                }
            }
        }
    }

    fn admin_grant_ui(&mut self, ui: &mut Ui, theme: &Theme, ctx: &egui::Context) {
        ui::h3(ui, theme, "Grant Staff Role");
        ui.add_space(4.0);
        let mut submit = false;
        ui.horizontal_wrapped(|ui| {
            let resp = singleline(
                ui,
                theme,
                &mut self.admin.search_input,
                "Search by display name...",
                280.0,
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            let searching = self.admin.search_rx.is_some();
            ui.add_enabled_ui(!searching, |ui| {
                if ui::primary_button(ui, theme, if searching { "Searching..." } else { "Search" }).clicked() {
                    submit = true;
                }
            });
        });
        if submit && self.admin.search_rx.is_none() {
            let query = self.admin.search_input.trim().to_string();
            if !query.is_empty() {
                self.admin.search_query = query;
                self.admin.search_key = None;
                self.admin.search_results = None;
                self.admin.search_rx = None;
            }
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Role name:").size(13.5).color(theme.text_primary));
            let role_options: Vec<(String, String)> = STAFF_ROLE_NAMES
                .iter()
                .map(|role| (role.to_string(), role.to_string()))
                .collect();
            combo_owned(ui, "admin-role-name", 220.0, &mut self.admin.role_name, &role_options);
        });
        ui.add_space(4.0);

        if !self.admin.search_query.is_empty() {
            let desired = format!("search|{}", self.admin.search_query);
            if self.admin.search_key.as_deref() != Some(desired.as_str()) && self.admin.search_rx.is_none() {
                if let Some(client) = self.make_client() {
                    let query = self.admin.search_query.clone();
                    let rx = self.start_slot(ctx, desired.clone(), move || {
                        client.search_profiles(&query).map_err(|e| e.message)
                    });
                    self.admin.search_key = Some(desired);
                    self.admin.search_results = None;
                    self.admin.search_rx = Some(rx);
                }
            }
        }

        let staff_ids: HashSet<String> = match &self.admin.staff {
            Some(Ok(list)) => list.iter().map(|m| m.user_id.clone()).collect(),
            _ => HashSet::new(),
        };
        // Make sure the staff list is available for filtering results.
        if self.admin.staff_key.as_deref() != Some("staff") && self.admin.staff_rx.is_none() {
            if let Some(client) = self.make_client() {
                let key = "staff".to_string();
                let rx = self.start_slot(ctx, key.clone(), move || {
                    client.get_all_staff().map_err(|e| e.message)
                });
                self.admin.staff_key = Some(key);
                self.admin.staff = None;
                self.admin.staff_rx = Some(rx);
            }
        }

        if self.admin.search_query.is_empty() {
            ui::muted(ui, theme, "Search for a user by display name to grant a staff role.");
            return;
        }
        let results = self.admin.search_results.clone();
        match results {
            None => loading_panel(ui, theme, "Searching..."),
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Search failed", &msg) {
                    self.admin.search_key = None;
                    self.admin.search_results = None;
                    self.admin.search_rx = None;
                    ctx.request_repaint();
                }
            }
            Some(Ok(list)) => {
                let filtered: Vec<ProfileSearchResult> = list
                    .into_iter()
                    .filter(|r| !staff_ids.contains(&r.id))
                    .collect();
                if filtered.is_empty() {
                    ui::muted(ui, theme, "No matching profiles.");
                } else {
                    let granting = self.admin.granting_id.is_some();
                    for profile in filtered {
                        let name = if profile.display_name.trim().is_empty() {
                            "Unknown user".to_string()
                        } else {
                            profile.display_name.clone()
                        };
                        let mut grant_clicked = false;
                        ui::card_frame(theme).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                avatar_square(ui, &name, profile.avatar_url.as_deref(), &profile.id, 28.0);
                                ui.label(RichText::new(&name).size(14.5).color(theme.text_primary).strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let busy = granting
                                        && self.admin.granting_id.as_deref() == Some(profile.id.as_str());
                                    ui.add_enabled_ui(!granting, |ui| {
                                        if ui::primary_button(
                                            ui,
                                            theme,
                                            if busy { "Granting..." } else { "Grant" },
                                        )
                                        .clicked()
                                        {
                                            grant_clicked = true;
                                        }
                                    });
                                });
                            });
                        });
                        ui.add_space(4.0);
                        if grant_clicked && !granting {
                            if let Some(client) = self.make_client() {
                                let user_id = profile.id.clone();
                                let role = self.admin.role_name.clone();
                                let default_role = STAFF_ROLE_NAMES.first().copied().unwrap_or("");
                                self.admin.granting_id = Some(user_id.clone());
                                let rx = self.spawn_oneshot(ctx, move || {
                                    let result = if role == default_role {
                                        client.grant_default_staff_role(&user_id).map_err(|e| e.message)
                                    } else {
                                        client.grant_staff_role(&user_id, &role).map_err(|e| e.message)
                                    };
                                    AdminMutation::Grant { user_id, result }
                                });
                                self.admin.mutation_rx = Some(rx);
                            } else {
                                self.admin.action_error = Some(OFFLINE_MSG.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    fn admin_pending_ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, ctx: &egui::Context) {
        ui::h3(ui, theme, "Pending public posts");
        ui.add_space(4.0);
        if self.admin.pending_key.as_deref() != Some("pending") && self.admin.pending_rx.is_none() {
            if let Some(client) = self.make_client() {
                let key = "pending".to_string();
                let rx = self.start_slot(ctx, key.clone(), move || {
                    let page = client
                        .get_public_calcs(&PublicCalcQuery {
                            page: Some(1),
                            page_size: Some(30),
                            review_status: Some(ReviewStatus::Pending),
                            sort: Some(PublicCalcSort::UpdatedDesc),
                            ..Default::default()
                        })
                        .map_err(|e| e.message)?;
                    Ok(page.items)
                });
                self.admin.pending_key = Some(key);
                self.admin.pending = None;
                self.admin.pending_rx = Some(rx);
            }
        }
        let pending = self.admin.pending.clone();
        match pending {
            None => loading_panel(ui, theme, "Loading pending posts..."),
            Some(Err(msg)) => {
                if error_panel(ui, theme, "Could not load pending posts", &msg) {
                    self.admin.pending_key = None;
                    self.admin.pending = None;
                    self.admin.pending_rx = None;
                    ctx.request_repaint();
                }
            }
            Some(Ok(list)) if list.is_empty() => {
                empty_card(ui, theme, "No pending posts", "Public posts awaiting review will appear here.");
            }
            Some(Ok(list)) => {
                if let Some(post_id) = post_card_grid(ui, theme, &list, false, "admin-pending-grid") {
                    actions.push(PageAction::Navigate(Route::PostView(post_id)));
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Settings (port of Settings.tsx + desktop cloud configuration)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    pub fn ui_settings(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        settings: &mut Settings,
        toast: &mut Option<(String, Instant)>,
    ) {
        let ctx = ui.ctx().clone();

        // Poll display-name save.
        if let Some(rx) = &self.settings_page.name_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.settings_page.name_rx = None;
                    self.settings_page.saving_name = false;
                    match result {
                        Ok(profile) => {
                            self.settings_page.display_name = profile.display_name.clone();
                            self.profile = Some(profile);
                            self.settings_page.name_touched = false;
                            self.settings_page.name_saved_at = Some(Instant::now());
                            self.settings_page.name_error = None;
                        }
                        Err(msg) => {
                            self.settings_page.name_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.settings_page.name_rx = None;
                    self.settings_page.saving_name = false;
                    self.settings_page.name_error = Some(
                        "Could not save your display name. Check your connection and try again.".to_string(),
                    );
                }
            }
        }

        // Poll export.
        if let Some(rx) = &self.settings_page.export_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.settings_page.export_rx = None;
                    self.settings_page.exporting = false;
                    match result {
                        Ok(value) => match serde_json::to_string_pretty(&value) {
                            Ok(json_text) => {
                                self.settings_page.export_error = None;
                                self.settings_page.export_json = Some(json_text.clone());
                                let file = rfd::FileDialog::new()
                                    .set_file_name("vs-calc-data.json")
                                    .add_filter("JSON", &["json"])
                                    .save_file();
                                match file {
                                    Some(path) => match std::fs::write(&path, json_text.as_bytes()) {
                                        Ok(()) => {
                                            self.settings_page.export_path_message =
                                                Some(format!("Exported to {}", path.display()));
                                        }
                                        Err(err) => {
                                            self.settings_page.export_error =
                                                Some(format!("Could not write export file: {err}"));
                                        }
                                    },
                                    None => {
                                        self.settings_page.export_path_message = Some(
                                            "Export ready. Use \"Copy JSON\" below or export again to save it."
                                                .to_string(),
                                        );
                                    }
                                }
                            }
                            Err(err) => {
                                self.settings_page.export_error =
                                    Some(format!("Could not encode export: {err}"));
                            }
                        },
                        Err(msg) => {
                            self.settings_page.export_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.settings_page.export_rx = None;
                    self.settings_page.exporting = false;
                    self.settings_page.export_error =
                        Some("Failed to export your data. Please try again later.".to_string());
                }
            }
        }

        // Poll account deletion.
        if let Some(rx) = &self.settings_page.delete_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.settings_page.delete_rx = None;
                    self.settings_page.deleting = false;
                    match result {
                        Ok(()) => {
                            self.session = None;
                            self.profile = None;
                            self.staff_role = None;
                            self.account_loaded = false;
                            self.account_in_flight = false;
                            self.account_rx = None;
                            self.settings_page = SettingsState::default();
                            self.dashboard = DashboardState::default();
                            self.profile_page = ProfilePageState::default();
                            self.activity = ActivityState::default();
                            self.admin = AdminState::default();
                            persist_session(settings, None);
                            *toast = Some(("Account deleted.".to_string(), Instant::now()));
                            self.pending_routes.push(Route::Home);
                        }
                        Err(msg) => {
                            self.settings_page.delete_modal_open = false;
                            self.settings_page.delete_error = Some(msg);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(TryRecvError::Disconnected) => {
                    self.settings_page.delete_rx = None;
                    self.settings_page.deleting = false;
                    self.settings_page.delete_modal_open = false;
                    self.settings_page.delete_error =
                        Some("Failed to delete account. Please try again later.".to_string());
                }
            }
        }

        let now = Instant::now();
        if self.settings_page.name_saved_at.is_some()
            && !saved_confirmation_visible(self.settings_page.name_saved_at, SETTINGS_SAVED_TTL, now)
        {
            self.settings_page.name_saved_at = None;
        }
        if let Some(remaining) =
            saved_confirmation_repaint(self.settings_page.name_saved_at, SETTINGS_SAVED_TTL, now)
        {
            ctx.request_repaint_after(remaining);
        }

        self.flush_pending(actions);
        ui::h1(ui, theme, "Settings");
        ui.add_space(6.0);

        let logged_in = self.is_logged_in();
        if !logged_in {
            ui::muted(
                ui,
                theme,
                "Sign in from the header to manage your account.",
            );
            ui.add_space(10.0);
        }

        if logged_in {
        // ── Account ──────────────────────────────────────────────────────────
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::h2(ui, theme, "Profile");
            ui::muted(
                ui,
                theme,
                "Public profile details such as bio, avatar, website, and saved posts are available on your profile page.",
            );
            if ui::link_button(ui, theme, "Open My Profile").clicked() {
                actions.push(PageAction::Navigate(Route::MyProfile));
            }
            ui.add_space(6.0);

            if let Some(profile) = &self.profile {
                if !self.settings_page.name_touched
                    && self.settings_page.name_sync.as_deref() != Some(profile.display_name.as_str())
                {
                    self.settings_page.name_sync = Some(profile.display_name.clone());
                    self.settings_page.display_name = profile.display_name.clone();
                }
            }
            ui.label(RichText::new("Display Name").size(14.0).color(theme.text_primary).strong());
            let mut save_name = false;
            let mut name_unchanged = false;
            ui.horizontal_wrapped(|ui| {
                let resp = singleline(
                    ui,
                    theme,
                    &mut self.settings_page.display_name,
                    "Your display name",
                    280.0,
                );
                if resp.changed() {
                    self.settings_page.name_touched = true;
                    self.settings_page.name_saved_at = None;
                    self.settings_page.name_error = None;
                }
                name_unchanged = trimmed_name_unchanged(
                    &self.settings_page.display_name,
                    self.profile.as_ref().map(|profile| profile.display_name.as_str()),
                );
                let saving = self.settings_page.saving_name;
                let save_label = if self.settings_page.name_saved_at.is_some() {
                    "Saved!"
                } else if saving {
                    "Saving..."
                } else {
                    "Save"
                };
                ui.add_enabled_ui(!saving && !name_unchanged, |ui| {
                    if ui::primary_button(ui, theme, save_label).clicked() {
                        save_name = true;
                    }
                });
            });
            ui.label(
                RichText::new(format!(
                    "{}/50 characters",
                    self.settings_page.display_name.trim().chars().count()
                ))
                .size(12.0)
                .color(theme.text_muted),
            );
            if let Some(err) = &self.settings_page.name_error {
                ui::error_box(ui, theme, err);
            }
            if save_name && !self.settings_page.saving_name && !name_unchanged {
                let trimmed = self.settings_page.display_name.trim().to_string();
                if trimmed.is_empty() {
                    self.settings_page.name_error = Some("Display name cannot be empty.".to_string());
                } else if trimmed.chars().count() > 50 {
                    self.settings_page.name_error =
                        Some("Display name must be 50 characters or less.".to_string());
                } else if let Some(client) = self.make_client() {
                    let update = ProfileUpdate::new().with_display_name(trimmed);
                    self.settings_page.saving_name = true;
                    self.settings_page.name_error = None;
                    self.settings_page.name_saved_at = None;
                    let rx = self.spawn_oneshot(&ctx, move || {
                        client.update_profile(&update).map_err(|e| e.message)
                    });
                    self.settings_page.name_rx = Some(rx);
                } else {
                    self.settings_page.name_error = Some(OFFLINE_MSG.to_string());
                }
            }

            ui.add_space(6.0);
            ui.label(RichText::new("Email").size(14.0).color(theme.text_primary).strong());
            ui.label(
                RichText::new(self.user_email().unwrap_or_else(|| "-".to_string()))
                    .size(14.0)
                    .color(theme.text_secondary),
            );
            if let Some(role) = self.staff_role_name() {
                ui.add_space(4.0);
                ui.label(RichText::new("Staff Role").size(14.0).color(theme.text_primary).strong());
                badge(ui, theme, &role, theme.accent_primary);
            }
            ui.add_space(8.0);
            let mut sign_out_clicked = false;
            if ui::secondary_button(ui, theme, "Sign Out").clicked() {
                sign_out_clicked = true;
            }
            if sign_out_clicked {
                self.sign_out(settings);
                *toast = Some(("Signed out.".to_string(), Instant::now()));
                actions.push(PageAction::Navigate(Route::Home));
            }
        });
        } // end logged-in account section
        ui.add_space(12.0);

        if logged_in {
        // ── Data export ──────────────────────────────────────────────────────
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::h2(ui, theme, "Your Data");
            ui::muted(
                ui,
                theme,
                "Download all data linked to your logged-in profile as a JSON file.",
            );
            ui.add_space(4.0);
            let exporting = self.settings_page.exporting;
            let mut export_clicked = false;
            ui.add_enabled_ui(!exporting, |ui| {
                if ui::primary_button(ui, theme, if exporting { "Exporting..." } else { "Export My Data" }).clicked() {
                    export_clicked = true;
                }
            });
            if let Some(err) = &self.settings_page.export_error {
                ui.add_space(2.0);
                ui::error_box(ui, theme, err);
            }
            if let Some(msg) = &self.settings_page.export_path_message {
                ui.add_space(2.0);
                ui.label(RichText::new(msg).size(13.0).color(theme.accent_success).strong());
            }
            if let Some(json_text) = self.settings_page.export_json.clone() {
                ui.add_space(6.0);
                let mut display = json_text.clone();
                egui::ScrollArea::vertical()
                    .id_salt("settings-export-json")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut display)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(10)
                                .text_color(theme.text_primary)
                                .background_color(theme.input_bg),
                        );
                    });
                ui.add_space(4.0);
                if ui::secondary_button(ui, theme, "Copy JSON").clicked() {
                    ctx.copy_text(json_text.clone());
                    *toast = Some(("Export JSON copied to clipboard.".to_string(), Instant::now()));
                }
            }
            if export_clicked && !exporting {
                if let Some(client) = self.make_client() {
                    self.settings_page.exporting = true;
                    self.settings_page.export_error = None;
                    self.settings_page.export_path_message = None;
                    let rx = self.spawn_oneshot(&ctx, move || {
                        client.export_user_data().map_err(|e| e.message)
                    });
                    self.settings_page.export_rx = Some(rx);
                } else {
                    self.settings_page.export_error = Some(OFFLINE_MSG.to_string());
                }
            }
        });
        ui.add_space(12.0);

        // ── Danger Zone ──────────────────────────────────────────────────────
        egui::Frame::new()
            .fill(tint(theme.accent_danger, if theme.dark { 26 } else { 14 }))
            .stroke(Stroke::new(1.0_f32, theme.accent_danger))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui::h2(ui, theme, "Danger Zone");
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Deleting your account is permanent. All your data (calculations, posts, comments) will be wiped out immediately and you won't be able to undo this action.",
                        )
                        .size(14.0)
                        .color(theme.text_primary),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                let deleting = self.settings_page.deleting;
                ui.add_enabled_ui(!deleting, |ui| {
                    if ui::danger_button(ui, theme, "Delete Account").clicked() {
                        self.settings_page.delete_error = None;
                        self.settings_page.delete_modal_open = true;
                    }
                });
                if let Some(err) = &self.settings_page.delete_error {
                    ui.add_space(4.0);
                    ui::error_box(ui, theme, err);
                }
            });
        ui.add_space(12.0);
        } // end logged-in data / danger sections

        // ── Appearance ───────────────────────────────────────────────────────
        panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui::h2(ui, theme, "Appearance");
            let mut dark = settings.dark();
            if ui.checkbox(&mut dark, "Dark mode").changed() {
                settings.theme = Some(if dark { "dark" } else { "light" }.to_string());
                settings.save();
            }
        });

        // Delete account confirmation modal.
        if self.settings_page.delete_modal_open {
            let deleting = self.settings_page.deleting;
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("Delete Account")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(440.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Are you sure you want to delete your account? This action cannot be undone and all your data will be permanently lost.",
                            )
                            .size(14.0)
                            .color(theme.text_primary),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!deleting, |ui| {
                            if ui::danger_button(
                                ui,
                                theme,
                                if deleting { "Deleting..." } else { "Delete Account" },
                            )
                            .clicked()
                            {
                                confirm = true;
                            }
                            if ui::secondary_button(ui, theme, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
                });
            if (cancel || !open) && !deleting {
                self.settings_page.delete_modal_open = false;
            }
            if confirm && !deleting {
                let token = self.session.as_ref().map(|s| s.access_token.clone()).filter(|t| !t.is_empty());
                let Some(access_token) = token else {
                    self.settings_page.delete_modal_open = false;
                    self.settings_page.delete_error =
                        Some("Session expired. Please sign in again and retry.".to_string());
                    return;
                };
                let account_api = settings.account_api();
                self.settings_page.deleting = true;
                let rx = self.spawn_oneshot(&ctx, move || {
                    cloud::delete_account(&account_api, &access_token).map_err(|e| e.message)
                });
                self.settings_page.delete_rx = Some(rx);
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Public author profile (port of PublicAuthor.tsx)
// ─────────────────────────────────────────────────────────────────────────────

impl SocialState {
    fn poll_author(&mut self) {
        poll_slot(
            &mut self.author.key,
            &mut self.author.data,
            &mut self.author.rx,
            "Something went wrong while loading the posts.",
        );
    }

    pub fn ui_public_author(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        actions: &mut Actions,
        _settings: &mut Settings,
        id: &str,
    ) {
        let ctx = ui.ctx().clone();
        if self.author.author_id.as_deref() != Some(id) {
            self.author = AuthorState::default();
            self.author.author_id = Some(id.to_string());
        }
        self.poll_author();
        self.flush_pending(actions);

        if self.config.is_none() {
            offline_panel(ui, theme);
            return;
        }
        let desired = format!("author|{id}");
        if self.author.key.as_deref() != Some(desired.as_str()) && self.author.rx.is_none() {
            if let Some(client) = self.make_client() {
                let author_id = id.to_string();
                let rx = self.start_slot(&ctx, desired.clone(), move || {
                    client
                        .get_profile_with_public_calcs(&author_id)
                        .map_err(|e| e.message)
                });
                self.author.key = Some(desired);
                keep_loaded_on_refetch(&mut self.author.data);
                self.author.rx = Some(rx);
            }
        }

        let data = self.author.data.clone();
        let mut retry = false;
        match data {
            None => {
                loading_panel(ui, theme, "Loading author profile...");
            }
            Some(Err(msg)) => {
                egui::Frame::new()
                    .fill(theme.panel_sub)
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Could not load this author").size(22.0).color(theme.text_primary).strong());
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Something went wrong while loading the posts. Try again in a moment.")
                                        .size(14.0)
                                        .color(theme.text_secondary),
                                )
                                .wrap(),
                            );
                            ui.label(RichText::new(msg).size(12.0).color(theme.text_muted));
                            ui.add_space(8.0);
                            if ui::secondary_button(ui, theme, "Try again").clicked() {
                                retry = true;
                            }
                        });
                    });
            }
            Some(Ok(pwc)) => {
                let Some(profile) = pwc.profile.clone() else {
                    egui::Frame::new()
                        .fill(theme.panel_sub)
                        .stroke(Stroke::new(1.0_f32, theme.panel_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Author not found").size(22.0).color(theme.text_primary).strong());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("This profile does not exist or is no longer available.")
                                            .size(14.0)
                                            .color(theme.text_secondary),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                if ui::primary_button(ui, theme, "Back to posts").clicked() {
                                    actions.push(PageAction::Navigate(Route::Posts));
                                }
                            });
                        });
                    return;
                };

                let calcs = pwc.calcs.clone();
                let name = if profile.display_name.trim().is_empty() {
                    "Unknown user".to_string()
                } else {
                    profile.display_name.clone()
                };
                let approved_count = calcs
                    .iter()
                    .filter(|c| c.review_status == Some(ReviewStatus::Approved))
                    .count();
                let saved_total: i64 = calcs.iter().map(|c| c.favorite_count).sum();
                let comment_total: i64 = calcs.iter().map(|c| c.comment_count).sum();
                let website_url = safe_http_url(profile.website_url.as_deref());
                let bio = profile.bio.clone().unwrap_or_default();

                // Hero.
                let mut share_clicked = false;
                let mut all_posts_clicked = false;
                let mut website_clicked = false;
                egui::Frame::new()
                    .fill(theme.panel_sub)
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        profile_cover(ui, id, profile.banner_url.as_deref());
                        egui::Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                avatar_square(ui, &name, profile.avatar_url.as_deref(), id, 64.0);
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).size(25.0).color(theme.text_primary).strong());
                                    if !bio.trim().is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(bio.trim()).size(14.0).color(theme.text_secondary),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if let Some(created_at) = profile.created_at.as_deref().filter(|c| !c.is_empty()) {
                                            ui.label(
                                                RichText::new(format!("Joined {}", format_short_date(created_at)))
                                                    .size(12.5)
                                                    .color(theme.text_muted),
                                            );
                                        }
                                        if let Some(url) = &website_url {
                                            if ui::link_button(ui, theme, &strip_http_prefix(url)).clicked() {
                                                website_clicked = true;
                                            }
                                        }
                                    });
                                });
                            });
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                let stat = |ui: &mut Ui, value: String, label: &str| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(value).size(20.0).color(theme.label_strong).strong());
                                        ui.label(RichText::new(label).size(12.0).color(theme.text_muted));
                                    });
                                    ui.add_space(12.0);
                                };
                                stat(ui, calcs.len().to_string(), if calcs.len() == 1 { "Post" } else { "Posts" });
                                stat(ui, approved_count.to_string(), "Approved");
                                stat(ui, saved_total.to_string(), "Saves");
                                stat(ui, comment_total.to_string(), "Comments");
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui::secondary_button(ui, theme, "All posts").clicked() {
                                        all_posts_clicked = true;
                                    }
                                    let copied = self
                                        .author
                                        .copied_at
                                        .map(|t| t.elapsed() < Duration::from_secs(2))
                                        .unwrap_or(false);
                                    if ui::secondary_button(ui, theme, if copied { "Copied!" } else { "Share" }).clicked() {
                                        share_clicked = true;
                                    }
                                });
                            });
                        });
                    });
                if share_clicked {
                    ctx.copy_text(public_profile_url(id));
                    self.author.copied_at = Some(Instant::now());
                }
                if all_posts_clicked {
                    actions.push(PageAction::Navigate(Route::Posts));
                }
                if website_clicked {
                    if let Some(url) = &website_url {
                        let _ = open::that(url);
                    }
                }
                if self
                    .author
                    .copied_at
                    .map(|t| t.elapsed() < Duration::from_secs(2))
                    .unwrap_or(false)
                {
                    ctx.request_repaint_after(Duration::from_millis(400));
                }
                ui.add_space(12.0);

                let posts_label = format!("Posts ({})", calcs.len());
                let tab_items: Vec<(AuthorTab, &str)> = vec![
                    (AuthorTab::Posts, posts_label.as_str()),
                    (AuthorTab::About, "About"),
                ];
                let mut tab = self.author.tab;
                if ui::tabs(ui, theme, &tab_items, &mut tab) {
                    self.author.tab = tab;
                }
                ui.add_space(6.0);

                // Module breakdown.
                let mut modules: Vec<String> = Vec::new();
                for calc in &calcs {
                    if let Some(module) = calc
                        .latest_version
                        .as_ref()
                        .and_then(|v| v.source_module.clone())
                        .filter(|m| !m.is_empty())
                    {
                        if !modules.contains(&module) {
                            modules.push(module);
                        }
                    }
                }
                let mut breakdown: Vec<(String, usize)> = modules
                    .iter()
                    .map(|module| {
                        let count = calcs
                            .iter()
                            .filter(|c| {
                                c.latest_version.as_ref().and_then(|v| v.source_module.as_deref())
                                    == Some(module.as_str())
                            })
                            .count();
                        (module.clone(), count)
                    })
                    .collect();
                breakdown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

                match self.author.tab {
                    AuthorTab::About => {
                        let mut about_website_clicked = false;
                        panel_frame(theme).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui::h3(ui, theme, "Bio");
                            if bio.trim().is_empty() {
                                ui::muted(ui, theme, "This author has not written a bio yet.");
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(bio.trim()).size(14.0).color(theme.text_secondary),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                if let Some(created_at) =
                                    profile.created_at.as_deref().filter(|c| !c.is_empty())
                                {
                                    ui.label(
                                        RichText::new(format!("Joined {}", format_short_date(created_at)))
                                            .size(12.5)
                                            .color(theme.text_muted),
                                    );
                                }
                                if let Some(url) = &website_url {
                                    if ui::link_button(ui, theme, &strip_http_prefix(url)).clicked() {
                                        about_website_clicked = true;
                                    }
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{comment_total} comment{} received across posts",
                                        if comment_total == 1 { "" } else { "s" }
                                    ))
                                    .size(12.5)
                                    .color(theme.text_muted),
                                );
                            });
                        });
                        if about_website_clicked {
                            if let Some(url) = &website_url {
                                let _ = open::that(url);
                            }
                        }
                        ui.add_space(12.0);
                        if !breakdown.is_empty() {
                            panel_frame(theme).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui::h3(ui, theme, "Top calculation types");
                                ui.add_space(2.0);
                                for (module, count) in breakdown.iter().take(6) {
                                    let active = self.author.type_filter == *module;
                                    let mut clicked = false;
                                    let resp = egui::Frame::new()
                                        .fill(if active {
                                            tint(theme.accent_primary, if theme.dark { 50 } else { 24 })
                                        } else {
                                            theme.panel_bg
                                        })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if active { theme.accent_primary } else { theme.panel_border },
                                        ))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(get_source_module_label(Some(module)))
                                                        .size(13.5)
                                                        .color(theme.text_primary)
                                                        .strong(),
                                                );
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(
                                                        RichText::new(count.to_string())
                                                            .size(13.0)
                                                            .color(theme.label_strong)
                                                            .strong(),
                                                    );
                                                });
                                            });
                                        });
                                    let click_id = ui.next_auto_id();
                                    let r = ui.interact(resp.response.rect, click_id, Sense::click());
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        clicked = true;
                                    }
                                    ui.add_space(4.0);
                                    if clicked {
                                        self.author.type_filter = module.clone();
                                        self.author.page = 1;
                                        self.author.tab = AuthorTab::Posts;
                                    }
                                }
                            });
                            ui.add_space(12.0);
                        }
                    }
                    AuthorTab::Posts => {
                // Filters.
                let mut filters_changed = false;
                let mut type_options: Vec<(String, String)> =
                    vec![("all".to_string(), "All types".to_string())];
                for module in &modules {
                    type_options.push((module.clone(), get_source_module_label(Some(module))));
                }
                if !modules.contains(&self.author.type_filter) {
                    self.author.type_filter = "all".to_string();
                }
                ui.horizontal_wrapped(|ui| {
                    if combo_owned(
                        ui,
                        "author-type-filter",
                        170.0,
                        &mut self.author.type_filter,
                        &type_options,
                    ) {
                        filters_changed = true;
                    }
                    if segmented(
                        ui,
                        theme,
                        &[
                            (ReviewFilter::All, "All"),
                            (ReviewFilter::Approved, "Approved"),
                            (ReviewFilter::Pending, "Pending"),
                            (ReviewFilter::Rejected, "Rejected"),
                        ],
                        &mut self.author.review_filter,
                    ) {
                        filters_changed = true;
                    }
                    let sort_options: Vec<(AuthorSort, String)> = vec![
                        (AuthorSort::BestMatch, "Best match".to_string()),
                        (AuthorSort::UpdatedDesc, "Most recent".to_string()),
                        (AuthorSort::CreatedDesc, "Newest created".to_string()),
                        (AuthorSort::TitleAsc, "A-Z".to_string()),
                    ];
                    if combo_owned(ui, "author-sort", 150.0, &mut self.author.sort, &sort_options) {
                        filters_changed = true;
                    }
                });
                if filters_changed {
                    self.author.page = 1;
                }
                ui.add_space(6.0);

                // Filtered + sorted list.
                let mut filtered: Vec<PublicCalcSummary> = calcs
                    .iter()
                    .filter(|calc| {
                        let module = calc.latest_version.as_ref().and_then(|v| v.source_module.as_deref());
                        let matches_type = self.author.type_filter == "all"
                            || module == Some(self.author.type_filter.as_str());
                        let matches_review = self.author.review_filter == ReviewFilter::All
                            || calc.review_status == self.author.review_filter.status();
                        matches_type && matches_review
                    })
                    .cloned()
                    .collect();
                match self.author.sort {
                    AuthorSort::BestMatch => filtered.sort_by(|a, b| {
                        let score = |status: Option<ReviewStatus>| match status {
                            Some(ReviewStatus::Approved) => 0,
                            Some(ReviewStatus::Pending) => 1,
                            _ => 2,
                        };
                        score(a.review_status)
                            .cmp(&score(b.review_status))
                            .then_with(|| timestamp_millis(&b.updated_at).cmp(&timestamp_millis(&a.updated_at)))
                    }),
                    AuthorSort::UpdatedDesc => filtered.sort_by(|a, b| {
                        timestamp_millis(&b.updated_at).cmp(&timestamp_millis(&a.updated_at))
                    }),
                    AuthorSort::CreatedDesc => filtered.sort_by(|a, b| {
                        timestamp_millis(&b.created_at).cmp(&timestamp_millis(&a.created_at))
                    }),
                    AuthorSort::TitleAsc => filtered.sort_by(|a, b| {
                        clean_post_title(&a.title)
                            .to_lowercase()
                            .cmp(&clean_post_title(&b.title).to_lowercase())
                    }),
                }

                if filtered.is_empty() {
                    empty_card(
                        ui,
                        theme,
                        "No matching public posts",
                        "This author does not have public calculation posts for the selected filter.",
                    );
                } else {
                    let total = filtered.len() as i64;
                    let ps = PAGE_SIZE as usize;
                    let page_count = (((total as usize) + ps - 1) / ps).max(1) as u32;
                    let current = self.author.page.clamp(1, page_count);
                    if self.author.page != current {
                        self.author.page = current;
                    }
                    let start = ((current - 1) as usize * ps).min(filtered.len());
                    let end = (start + ps).min(filtered.len());
                    let visible = &filtered[start..end];
                    if let Some(post_id) = post_card_grid(ui, theme, visible, true, "author-posts-grid") {
                        actions.push(PageAction::Navigate(Route::PostView(post_id)));
                    }
                    ui.add_space(8.0);
                    let first = start as i64 + 1;
                    let last = end as i64;
                    let label = format!(
                        "{first}–{last} of {total} post{}",
                        if total == 1 { "" } else { "s" }
                    );
                    let mut new_page: Option<u32> = None;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).size(13.0).color(theme.text_secondary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            new_page = pager_ui(ui, theme, current, page_count);
                        });
                    });
                    if let Some(next_page) = new_page {
                        self.author.page = next_page;
                        ui.ctx().request_repaint();
                    }
                }
                    }
                }
            }
        }
        if retry {
            self.author.key = None;
            self.author.data = None;
            self.author.rx = None;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::PublicCalcVersion;
    use crate::pages::home::HomePage;
    use crate::wiki::{CalculationStep, WikiConversion, WikiFinalResult, WikiInput};

    fn sample_summary(id: &str, status: Option<ReviewStatus>) -> PublicCalcSummary {
        PublicCalcSummary {
            id: id.to_string(),
            title: format!("# **Calculation {id}**"),
            owner_id: "u1".to_string(),
            created_at: "2026-05-01T00:00:00.000Z".to_string(),
            updated_at: "2026-05-02T00:00:00.000Z".to_string(),
            owner_profile: Some(ProfileSummary {
                id: "u1".to_string(),
                display_name: "Tester".to_string(),
                ..Default::default()
            }),
            latest_version: Some(PublicCalcVersion {
                id: format!("v-{id}"),
                version_number: 2,
                source_type: SourceType::Generated,
                source_module: Some("energy".to_string()),
                source_snapshot: Some(json!({
                    "calculatorType": "energy",
                    "finalResult": { "primaryValue": "4.2e15", "primaryUnit": "J", "tier": "7-B" }
                })),
                created_at: "2026-05-02T00:00:00.000Z".to_string(),
                document: Some(markdown_to_tiptap(
                    "# Title\n\nHello **world**\n\n- one\n- two\n\n## Result\n\nResult: 42 J - 7-B",
                )),
            }),
            review_status: status,
            favorite_count: 3,
            comment_count: 2,
        }
    }

    fn run_frames(mut f: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1360.0, 900.0),
            ));
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let width = ui.available_width();
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = COLUMN_SPACING;
                                    ui.set_width(width);
                                    f(ui);
                                },
                            );
                        });
                    });
                });
            });
        }
    }

    #[test]
    fn offline_pages_and_home_render_without_panicking() {
        let theme = Theme::dark();
        let mut settings = Settings::default();
        settings.supabase_url = None;
        settings.supabase_anon_key = None;
        let mut social = SocialState::new(&settings);
        let mut actions: Actions = Vec::new();
        let mut home = HomePage::default();
        run_frames(|ui| {
            home.ui(ui, &theme, &mut actions, &mut social);
            actions.clear();
            social.ui_posts(ui, &theme, &mut actions, &mut settings);
            actions.clear();
            social.ui_post_view(ui, &theme, &mut actions, &mut settings, "post-1");
            actions.clear();
            social.ui_post_editor(ui, &theme, &mut actions, &mut settings, None);
            actions.clear();
            social.ui_public_author(ui, &theme, &mut actions, &mut settings, "author-1");
            actions.clear();
            social.ui_dashboard(ui, &theme, &mut actions, &mut settings);
            actions.clear();
            social.ui_my_profile(ui, &theme, &mut actions, &mut settings);
            actions.clear();
            social.ui_activity(ui, &theme, &mut actions, &mut settings);
            actions.clear();
            social.ui_admin(ui, &theme, &mut actions, &mut settings);
            actions.clear();
            let mut toast = None;
            social.ui_settings(ui, &theme, &mut actions, &mut settings, &mut toast);
            actions.clear();
        });
        assert!(!social.is_logged_in());
        assert!(!social.has_pending());
    }

    #[test]
    fn posts_hub_renders_cards_with_injected_data() {
        let theme = Theme::light();
        let settings = Settings::default();
        let mut social = SocialState::new(&settings);
        social.config = Some(CloudConfig::new("https://demo.supabase.co", "anon"));
        social.posts.modules_loaded = true;
        social.posts.modules = vec!["energy".to_string()];
        social.posts.page_key = Some("all||all|0|updated_desc|1".to_string());
        social.posts.page_data = Some(Ok(PublicCalcPage {
            items: vec![
                sample_summary("a", Some(ReviewStatus::Approved)),
                sample_summary("b", Some(ReviewStatus::Pending)),
                sample_summary("c", None),
            ],
            total: 3,
            page: 1,
            page_size: 9,
            has_more: false,
        }));
        let mut settings_mut = settings;
        let mut actions = Vec::new();
        run_frames(|ui| {
            social.ui_posts(ui, &theme, &mut actions, &mut settings_mut);
            actions.clear();
        });
        assert!(social.posts.page_rx.is_none());
        assert!(!social.has_pending());
    }

    #[test]
    fn post_view_renders_document_reviews_and_comments_with_injected_data() {
        let theme = Theme::dark();
        let settings = Settings::default();
        let mut social = SocialState::new(&settings);
        social.config = Some(CloudConfig::new("https://demo.supabase.co", "anon"));
        let doc = markdown_to_tiptap(
            "# Sample Post\n\nSome **bold** text and `code`.\n\n- first\n- second\n\n```\nE = mc^2\n```\n\n## Result\n\n**4.2e15 J** - 7-B",
        );
        let version = CalcVersion {
            id: "v1".to_string(),
            calc_id: "p1".to_string(),
            version_number: 1,
            source_type: SourceType::Generated,
            source_module: Some("energy".to_string()),
            source_snapshot: Some(json!({
                "inputs": [{ "label": "Mass", "value": "1000", "unit": "kg" }],
                "finalResult": { "primaryValue": "4.2e15", "primaryUnit": "J", "tier": "7-B" }
            })),
            document: doc,
            created_by: "u1".to_string(),
            created_at: "2026-05-02T00:00:00.000Z".to_string(),
        };
        let calc = Calc {
            id: "p1".to_string(),
            owner_id: "u1".to_string(),
            title: "Sample Post".to_string(),
            visibility: Visibility::Public,
            created_at: "2026-05-01T00:00:00.000Z".to_string(),
            updated_at: "2026-05-02T00:00:00.000Z".to_string(),
        };
        let main = PostMain {
            calc,
            versions: vec![version],
            owner_profile: Some(ProfileSummary {
                id: "u1".to_string(),
                display_name: "Tester".to_string(),
                ..Default::default()
            }),
            review_summary: Some(CalcReviewSummary {
                latest_version_id: Some("v1".to_string()),
                latest_version_number: Some(1),
                latest_status: Some(ReviewStatus::Pending),
                approved_version_number: None,
                edited_after_approval: false,
            }),
            related: vec![sample_summary("r1", Some(ReviewStatus::Approved))],
        };
        let mut pv = PostViewState::new("p1");
        pv.main_key = Some("postmain|p1".to_string());
        pv.main = Some(Ok(main));
        pv.version_id = Some("v1".to_string());
        pv.comments_key = Some("comments|p1".to_string());
        pv.comments = Some(Ok(vec![]));
        pv.fav_key = Some("fav|p1|anon".to_string());
        pv.fav_state = Some(Ok(FavoriteState { is_favorited: false, count: 2 }));
        pv.reviews_key = Some("reviews|v1".to_string());
        pv.reviews = Some(Ok(vec![]));
        social.post_view = pv;
        let mut settings_mut = settings;
        let mut actions = Vec::new();
        run_frames(|ui| {
            social.ui_post_view(ui, &theme, &mut actions, &mut settings_mut, "p1");
            actions.clear();
        });
        assert!(!social.has_pending());
    }

    #[test]
    fn markdown_roundtrips_headings_lists_and_code() {
        let text = "# Title\n\nIntro with **bold** text.\n\n- one\n- two\n\n```\ncode line\n```\n\n## Result\n\nResult: 42 J - 9-B";
        let doc = markdown_to_tiptap(text);
        let content = doc["content"].as_array().expect("doc content");
        assert!(content.iter().any(|node| node["type"] == "bulletList"));
        assert!(content.iter().any(|node| node["type"] == "codeBlock"));
        assert!(content
            .iter()
            .any(|node| node["type"] == "heading" && node["attrs"]["level"] == 1));
        let back = tiptap_to_markdown(&doc);
        assert!(back.contains("# Title"));
        assert!(back.contains("- one"));
        assert!(back.contains("- two"));
        assert!(back.contains("```"));
        let summary = crate::cloud::summarize_calc_result_from_document(Some(&doc));
        assert_eq!(summary.result.as_deref(), Some("42 J"));
        assert_eq!(summary.tier.as_deref(), Some("9-B"));
    }

    #[test]
    fn markdown_blank_lines_terminate_and_roundtrip() {
        // Blank-only text used to loop forever.
        assert_eq!(markdown_to_tiptap("\n")["content"], json!([{ "type": "paragraph" }]));
        for text in ["a\n\nb", "\n\na\n\n\nb\n   \nc", "# T\n\n- x\n\n> q\n\n```\n\n```"] {
            let doc = markdown_to_tiptap(text);
            let blocks = doc["content"].as_array().expect("doc content").len();
            assert!(blocks <= text.lines().count(), "{text:?} produced {blocks} blocks");
            let back = tiptap_to_markdown(&doc);
            assert_eq!(markdown_to_tiptap(&back), doc, "unstable roundtrip for {text:?}");
        }
    }

    #[test]
    fn orphan_list_item_does_not_recurse_forever() {
        let doc = json!({ "type": "doc", "content": [{
            "type": "listItem",
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "solo" }] }]
        }] });
        assert_eq!(markdown_to_tiptap(&tiptap_to_markdown(&doc)), doc);
    }

    #[test]
    fn draft_keys_include_user_and_post_or_new() {
        assert_eq!(draft_key(Some("u1"), None), "u1:new");
        assert_eq!(draft_key(Some("u1"), Some("p1")), "u1:p1");
        assert_eq!(draft_key(None, None), "anonymous:new");
        assert_eq!(draft_key(Some("  "), Some(" ")), "anonymous:new");
    }

    #[test]
    fn legacy_drafts_migrate_once_to_user_namespace() {
        let mut drafts = std::collections::BTreeMap::new();
        drafts.insert("new".to_string(), "legacy-new".to_string());
        drafts.insert("p1".to_string(), "legacy-p1".to_string());
        drafts.insert("u1:p2".to_string(), "existing".to_string());
        drafts.insert("u1:p1".to_string(), "per-user".to_string());
        assert!(migrate_legacy_drafts_in_map(&mut drafts, "u1"));
        assert_eq!(drafts.get("u1:new").map(|s| s.as_str()), Some("legacy-new"));
        assert_eq!(drafts.get("u1:p1").map(|s| s.as_str()), Some("per-user"));
        assert_eq!(drafts.get("u1:p2").map(|s| s.as_str()), Some("existing"));
        assert!(!drafts.contains_key("new"));
        assert!(!drafts.contains_key("p1"));
        assert!(!migrate_legacy_drafts_in_map(&mut drafts, "u1"));
    }

    #[test]
    fn document_for_save_reuses_original_json_when_text_is_unchanged() {
        let original = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Hello", "marks": [{ "type": "bold" }] }] }
            ]
        });
        let loaded_text = tiptap_to_markdown(&original);
        assert_eq!(
            document_for_save(&loaded_text, Some(&original), Some(&loaded_text)),
            original
        );
        let changed = document_for_save("Changed", Some(&original), Some(&loaded_text));
        assert_ne!(changed, original);
        assert!(tiptap_to_markdown(&changed).contains("Changed"));
    }

    #[test]
    fn refetch_keeps_loaded_data_and_drops_stale_error() {
        let mut loaded: Option<Result<u8, String>> = Some(Ok(3u8));
        keep_loaded_on_refetch(&mut loaded);
        assert_eq!(loaded, Some(Ok(3u8)));
        let mut failed: Option<Result<u8, String>> = Some(Err("failed".to_string()));
        keep_loaded_on_refetch(&mut failed);
        assert!(failed.is_none());
    }

    #[test]
    fn wiki_export_converts_to_tiptap_and_snapshot() {
        let data = WikiExportData {
            title: "Kinetic Energy".to_string(),
            calculator_type: "energy".to_string(),
            mode: Some("kinetic".to_string()),
            inputs: vec![WikiInput {
                label: "Mass".to_string(),
                value: "10".to_string(),
                unit: Some("kg".to_string()),
            }],
            steps: vec![CalculationStep {
                label: "Square velocity".to_string(),
                formula: None,
                substitution: Some("v² = 10 × 10".to_string()),
                result: "100".to_string(),
                note: None,
            }],
            final_result: WikiFinalResult {
                primary_value: "500".to_string(),
                primary_unit: "J".to_string(),
                tier: Some("9-B".to_string()),
                tier_type: TierType::AttackPotency,
                speed_tier: None,
                conversions: vec![WikiConversion {
                    label: "Joules".to_string(),
                    value: "500".to_string(),
                }],
            },
        };
        let doc = wiki_data_to_tiptap_doc(&data);
        let content = doc["content"].as_array().expect("doc content");
        assert!(content.iter().any(|node| node["type"] == "bulletList"));
        assert!(content.iter().any(|node| node["type"] == "codeBlock"));
        let snap = wiki_data_to_snapshot(&data);
        assert_eq!(snap["calculatorType"], "energy");
        assert_eq!(snap["finalResult"]["primaryValue"], "500");
        assert_eq!(snap["finalResult"]["tier"], "9-B");
        assert_eq!(snap["finalResult"]["tierType"], "attackPotency");
        let back = tiptap_to_markdown(&doc);
        assert!(back.contains("# Kinetic Energy"));
        assert!(back.contains("- **Mass:** 10 kg"));
        assert!(back.contains("## Result"));
    }

    #[test]
    fn saved_confirmations_expire_at_their_ttl() {
        let base = Instant::now();
        let profile_at = Some(base);
        assert!(saved_confirmation_visible(
            profile_at,
            PROFILE_SAVED_TTL,
            base + Duration::from_millis(2199)
        ));
        assert!(!saved_confirmation_visible(
            profile_at,
            PROFILE_SAVED_TTL,
            base + Duration::from_millis(2200)
        ));
        assert_eq!(
            saved_confirmation_repaint(
                profile_at,
                PROFILE_SAVED_TTL,
                base + Duration::from_millis(700)
            ),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(
            saved_confirmation_repaint(
                profile_at,
                PROFILE_SAVED_TTL,
                base + Duration::from_millis(2200)
            ),
            None
        );

        let settings_at = Some(base);
        assert!(saved_confirmation_visible(
            settings_at,
            SETTINGS_SAVED_TTL,
            base + Duration::from_millis(1999)
        ));
        assert!(!saved_confirmation_visible(
            settings_at,
            SETTINGS_SAVED_TTL,
            base + Duration::from_millis(2000)
        ));
        assert_eq!(
            saved_confirmation_repaint(
                settings_at,
                SETTINGS_SAVED_TTL,
                base + Duration::from_millis(500)
            ),
            Some(Duration::from_millis(1500))
        );
        assert!(!saved_confirmation_visible(None, SETTINGS_SAVED_TTL, base));
        assert_eq!(saved_confirmation_repaint(None, SETTINGS_SAVED_TTL, base), None);
    }

    #[test]
    fn settings_save_compares_trimmed_name_to_profile_name() {
        assert!(trimmed_name_unchanged("Tester", Some("Tester")));
        assert!(trimmed_name_unchanged("  Tester  ", Some("Tester")));
        assert!(!trimmed_name_unchanged("Tester 2", Some("Tester")));
        assert!(!trimmed_name_unchanged("Tester", Some("Tester 2")));
        assert!(!trimmed_name_unchanged("Tester", None));
        assert!(!trimmed_name_unchanged("", None));
    }
}

