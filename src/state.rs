//! Local persistence: settings, theme and auth session, stored in the user's app data folder.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// Cloud project this build connects to, set at compile time by the release workflow or by
/// `.env.local` (see `build.rs`). The publishable key is meant to be public; the server enforces
/// every permission. Unit tests never use it, so they cannot reach the live project.
const BUILTIN_SUPABASE_URL: Option<&str> =
    if cfg!(test) { None } else { option_env!("VS_CALC_BUILTIN_SUPABASE_URL") };
const BUILTIN_SUPABASE_KEY: Option<&str> =
    if cfg!(test) { None } else { option_env!("VS_CALC_BUILTIN_SUPABASE_KEY") };

fn builtin_cloud_available() -> bool {
    BUILTIN_SUPABASE_URL.is_some_and(|v| !v.is_empty())
        && BUILTIN_SUPABASE_KEY.is_some_and(|v| !v.is_empty())
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty()).map(str::to_string)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Settings {
    /// "light" or "dark"
    pub theme: Option<String>,
    /// Development override from the environment; never saved.
    #[serde(skip)]
    pub supabase_url: Option<String>,
    #[serde(skip)]
    pub supabase_anon_key: Option<String>,
    pub account_api_url: Option<String>,
    /// Raw Supabase session JSON (access_token / refresh_token / expires_at / user).
    pub session: Option<serde_json::Value>,
    /// Local drafts for post editing, keyed by calc id ("new" for new posts).
    #[serde(default)]
    pub drafts: std::collections::BTreeMap<String, String>,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("vs-calc-rust");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

struct SettingsWriter {
    pending: Mutex<Option<Settings>>,
    wake: Condvar,
    alive: AtomicBool,
    /// Serialises disk writes between the worker and the final blocking save.
    disk: Mutex<()>,
    /// Set by the final save so a late worker job cannot overwrite it with older data.
    closed: AtomicBool,
}

fn settings_writer() -> &'static Arc<SettingsWriter> {
    static WRITER: OnceLock<Arc<SettingsWriter>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let writer = Arc::new(SettingsWriter {
            pending: Mutex::new(None),
            wake: Condvar::new(),
            alive: AtomicBool::new(true),
            disk: Mutex::new(()),
            closed: AtomicBool::new(false),
        });
        let worker = writer.clone();
        let spawned = std::thread::Builder::new()
            .name("settings-writer".to_string())
            .spawn(move || loop {
                let job = {
                    let mut guard = worker.pending.lock().unwrap_or_else(|e| e.into_inner());
                    while guard.is_none() {
                        guard = worker.wake.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                    guard.take()
                };
                if let Some(settings) = job {
                    let _disk = worker.disk.lock().unwrap_or_else(|e| e.into_inner());
                    if !worker.closed.load(Ordering::SeqCst) {
                        write_settings_atomic(&settings);
                    }
                }
            });
        if spawned.is_err() {
            writer.alive.store(false, Ordering::SeqCst);
        }
        writer
    })
}

fn write_settings_atomic(settings: &Settings) {
    let Ok(text) = serde_json::to_string_pretty(settings) else { return; };
    let path = settings_path();
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, text).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Settings = fs::read_to_string(settings_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.apply_env_overrides();
        s
    }

    pub fn save(&self) {
        let writer = settings_writer();
        if !writer.alive.load(Ordering::SeqCst) {
            write_settings_atomic(self);
            return;
        }
        {
            let mut guard = writer.pending.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(self.clone());
        }
        writer.wake.notify_one();
    }

    /// Final save on application exit: waits for the disk and supersedes any queued write.
    pub fn save_blocking(&self) {
        let writer = settings_writer();
        let _disk = writer.disk.lock().unwrap_or_else(|e| e.into_inner());
        writer.closed.store(true, Ordering::SeqCst);
        write_settings_atomic(self);
    }

    fn apply_env_overrides(&mut self) {
        if let Some(v) = env_non_empty(&["VS_CALC_SUPABASE_URL", "VITE_SUPABASE_URL"]) {
            self.supabase_url = Some(v);
        }
        if let Some(v) = env_non_empty(&["VS_CALC_SUPABASE_ANON_KEY", "VITE_SUPABASE_ANON_KEY"]) {
            self.supabase_anon_key = Some(v);
        }
        if let Some(v) = env_non_empty(&["VS_CALC_ACCOUNT_API", "VITE_ACCOUNT_API"]) {
            self.account_api_url = Some(v);
        }
    }

    pub fn effective_supabase_url(&self) -> Option<String> {
        if self.uses_builtin_cloud() {
            return BUILTIN_SUPABASE_URL.map(str::to_string);
        }
        non_empty(self.supabase_url.as_deref())
    }

    pub fn effective_supabase_key(&self) -> Option<String> {
        if self.uses_builtin_cloud() {
            return BUILTIN_SUPABASE_KEY.map(str::to_string);
        }
        non_empty(self.supabase_anon_key.as_deref())
    }

    /// True when this build ships with a cloud project and the environment does not override it.
    /// URL and key are only ever used as a pair, never one built in and the other custom.
    pub fn uses_builtin_cloud(&self) -> bool {
        builtin_cloud_available()
            && (non_empty(self.supabase_url.as_deref()).is_none()
                || non_empty(self.supabase_anon_key.as_deref()).is_none())
    }

    pub fn account_api(&self) -> String {
        self.account_api_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "https://vs-calc.vercel.app/api/delete-account".to_string())
    }

    pub fn dark(&self) -> bool {
        self.theme.as_deref() == Some("dark")
    }
}

fn env_non_empty(names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(v) = std::env::var(name) {
            if !v.trim().is_empty() {
                return Some(v);
            }
        }
    }
    None
}
