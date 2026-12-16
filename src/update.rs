//! Automatic updates through Velopack and GitHub Releases.
//!
//! Only builds installed by the Velopack installer can update themselves. Anywhere else (portable
//! copy, `cargo run`, tests) creating the manager fails and the updater stays idle.

use eframe::egui;
use std::sync::mpsc::{self, Receiver};
use velopack::{sources::GithubSource, UpdateCheck, UpdateInfo, UpdateManager};

/// Repository whose releases feed the updater. Forks can point to their own at build time.
pub const UPDATE_REPO: &str = match option_env!("VS_CALC_UPDATE_REPO") {
    Some(url) if !url.is_empty() => url,
    _ => "https://github.com/Matheus2250/VS-CALC-Rust",
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Must be the first thing `main` runs: handles the installer hooks and applies an update that was
/// already downloaded in a previous session.
pub fn handle_startup() {
    velopack::VelopackApp::build().run();
}

#[derive(Default)]
pub struct Updater {
    rx: Option<Receiver<Box<UpdateInfo>>>,
    ready: Option<Box<UpdateInfo>>,
    dismissed: bool,
    error: Option<String>,
}

impl Updater {
    /// Checks for and downloads a newer version in the background. Failures are silent: being
    /// offline must never get in the way of using the calculators.
    pub fn start(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("updater".to_string())
            .spawn(move || {
                if let Some(info) = download_newer_version() {
                    let _ = tx.send(info);
                    ctx.request_repaint();
                }
            });
        Self {
            rx: spawned.ok().map(|_| rx),
            ..Self::default()
        }
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(info) => {
                self.ready = Some(info);
                self.rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => self.rx = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    /// Version that is downloaded and waiting for a restart, unless the user chose "Later".
    pub fn ready_version(&self) -> Option<&str> {
        if self.dismissed {
            return None;
        }
        self.ready
            .as_ref()
            .map(|info| info.TargetFullRelease.Version.as_str())
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Hides the notice. The update is applied the next time the app opens.
    pub fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Starts the Velopack helper, which waits for this process to exit, installs the update and
    /// opens the app again. Returns true when the caller should close the window.
    pub fn install_after_exit(&mut self) -> bool {
        let Some(info) = &self.ready else { return false };
        let result = manager().and_then(|manager| {
            manager.wait_exit_then_apply_updates(&**info, false, true, Vec::<String>::new())
        });
        match result {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(format!("The update could not be installed: {e}"));
                false
            }
        }
    }
}

fn manager() -> Result<UpdateManager, velopack::Error> {
    UpdateManager::new(GithubSource::new(UPDATE_REPO, None, false), None, None)
}

fn download_newer_version() -> Option<Box<UpdateInfo>> {
    let manager = manager().ok()?;
    match manager.check_for_updates().ok()? {
        UpdateCheck::UpdateAvailable(info) => {
            manager.download_updates(&info, None).ok()?;
            Some(info)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_repo_is_a_valid_url() {
        assert!(url::Url::parse(UPDATE_REPO).is_ok());
    }

    #[test]
    fn idle_updater_never_asks_to_close_the_app() {
        let mut updater = Updater::default();
        updater.poll();
        assert!(updater.ready_version().is_none());
        assert!(!updater.install_after_exit());
    }

    #[test]
    fn uninstalled_builds_do_not_update() {
        assert!(manager().is_err());
    }
}
