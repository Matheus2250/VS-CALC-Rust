//! Blocking Supabase data/cloud layer (PostgREST + GoTrue auth).
//!
//! 1:1 port of the web app's `src/lib/supabase.ts`, `calcs.ts`, `staff.ts`,
//! `postTitle.ts`, `formatTime.ts`, `AuthContext.tsx` account loading and the
//! extra Supabase calls found in Settings / MyProfile / pages.
//!
//! Run `cargo doc --open` for the API reference.

mod account;
mod auth;
mod calcs;
mod client;
mod error;
mod profiles;
mod query;
mod social;
mod staff;
mod text;
mod time;
mod types;

pub use account::{delete_account, export_user_data, DEFAULT_DELETE_ACCOUNT_URL};
pub use auth::{decode_jwt_payload, OAUTH_REDIRECT};
pub use client::CloudClient;
pub use error::CloudError;
pub use query::{
    build_postgrest_query, encode_query_pairs, parse_content_range_total, to_ilike_or_value,
    PostgrestQuery,
};
pub use staff::summarize_version_reviews;
pub use text::{
    clean_post_title, clean_post_title_opt, extract_document_lines, extract_tiptap_text_lines,
    get_calc_tags, get_source_module_label, summarize_calc_result,
    summarize_calc_result_from_document,
};
pub use time::{
    format_clock_time, format_full_date, format_relative_time, format_relative_time_with_now,
    format_short_date, format_short_date_time,
};
pub use types::*;
