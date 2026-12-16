//! Application shell: persistence, header/navigation, routing, modals and shared state.

use crate::catalog;
use crate::cloud::{get_source_module_label, PublicCalcQuery, PublicCalcSort, PublicCalcSummary};
use crate::pages::{
    self,
    black_hole::BlackHolePage,
    conversions::ConversionsPage,
    destruction::DestructionPage,
    energy::EnergyPage,
    explosion::ExplosionPage,
    force::ForcePage,
    gbe::GbePage,
    home::HomePage,
    image_scaling::ImageScalingPage,
    inverse_square::InverseSquarePage,
    kinetic::KineticPage,
    mass::MassPage,
    pixel_scaling::PixelScalingPage,
    social::{SavePostModal, SocialState},
    speed::SpeedPage,
    storm::StormPage,
    thermal::ThermalPage,
    volume::VolumePage,
    Actions, PageAction,
};
use crate::route::Route;
use crate::state::Settings;
use crate::theme::{self, Theme};
use crate::ui;
use crate::wiki::{self, WikiExportData};
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, RichText, Stroke};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub struct Pages {
    pub home: HomePage,
    pub energy: EnergyPage,
    pub thermal: ThermalPage,
    pub explosion: ExplosionPage,
    pub destruction: DestructionPage,
    pub earthquake: pages::earthquake::EarthquakePage,
    pub storm: StormPage,
    pub kinetic: KineticPage,
    pub gbe: GbePage,
    pub black_hole: BlackHolePage,
    pub pixel_scaling: PixelScalingPage,
    pub image_scaling: ImageScalingPage,
    pub volume: VolumePage,
    pub mass: MassPage,
    pub speed: SpeedPage,
    pub force: ForcePage,
    pub inverse_square: InverseSquarePage,
    pub conversions: ConversionsPage,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            home: HomePage::default(),
            energy: EnergyPage::default(),
            thermal: ThermalPage::default(),
            explosion: ExplosionPage::default(),
            destruction: DestructionPage::default(),
            earthquake: Default::default(),
            storm: StormPage::default(),
            kinetic: KineticPage::default(),
            gbe: GbePage::default(),
            black_hole: BlackHolePage::default(),
            pixel_scaling: PixelScalingPage::default(),
            image_scaling: ImageScalingPage::default(),
            volume: VolumePage::default(),
            mass: MassPage::default(),
            speed: SpeedPage::default(),
            force: ForcePage::default(),
            inverse_square: InverseSquarePage::default(),
            conversions: ConversionsPage::default(),
        }
    }
}

pub struct WikiModal {
    pub data: WikiExportData,
    pub text: String,
    pub copied_at: Option<Instant>,
}

#[derive(Default)]
struct GlobalSearchState {
    last_trimmed: String,
    changed_at: Option<Instant>,
    debounced: String,
    in_flight: Option<(u64, String)>,
    next_id: u64,
    rx: Option<Receiver<(u64, String, Result<Vec<PublicCalcSummary>, String>)>>,
    result: Option<(String, Result<Vec<PublicCalcSummary>, String>)>,
}

impl GlobalSearchState {
    fn clear(&mut self) {
        self.last_trimmed.clear();
        self.changed_at = None;
        self.debounced.clear();
        self.result = None;
    }
}

fn cloud_configured(settings: &Settings) -> bool {
    settings.effective_supabase_url().is_some() && settings.effective_supabase_key().is_some()
}

fn global_search_accepts_result(result_query: &str, trimmed: &str, debounced: &str) -> bool {
    catalog::global_search_visible(trimmed)
        && result_query == trimmed
        && debounced == trimmed
}

fn global_search_is_searching(
    debounced: &str,
    trimmed: &str,
    has_result: bool,
    in_flight: bool,
) -> bool {
    debounced != trimmed || in_flight || !has_result
}

/// Unique authors among post results (with a profile), max 4, like GlobalSearch.tsx.
fn global_search_authors(posts: &[PublicCalcSummary]) -> Vec<&PublicCalcSummary> {
    let mut seen: Vec<&str> = Vec::new();
    let mut authors: Vec<&PublicCalcSummary> = Vec::new();
    for post in posts {
        if post.owner_profile.is_none() || seen.contains(&post.owner_id.as_str()) {
            continue;
        }
        seen.push(post.owner_id.as_str());
        authors.push(post);
        if authors.len() >= 4 {
            break;
        }
    }
    authors
}

fn route_guard_blocks(route: &Route, logged_in: bool) -> bool {
    route.requires_auth() && !logged_in
}

pub struct App {
    pub settings: Settings,
    pub theme: Theme,
    pub route: Route,
    pub history: Vec<Route>,
    pub pages: Pages,
    pub social: SocialState,
    pub wiki_modal: Option<WikiModal>,
    pub save_post_modal: Option<SavePostModal>,
    pub auth_modal_open: bool,
    pub toast: Option<(String, Instant)>,
    pub search_query: String,
    global_search: GlobalSearchState,
    logo: Option<egui::TextureHandle>,
    /// Optional self-test screenshot: `VS_CALC_SCREENSHOT=<png path>` renders a few frames,
    /// saves the framebuffer and exits. `VS_CALC_SCREENSHOT_ROUTE` picks the initial route and
    /// `VS_CALC_SCREENSHOT_DELAY` the number of frames to wait (default 25).
    screenshot_path: Option<String>,
    screenshot_route: Option<Route>,
    screenshot_delay: u32,
    frames_rendered: u32,
    updater: crate::update::Updater,
    screenshot_requested: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::configure_fonts(&cc.egui_ctx);
        let mut settings = Settings::load();
        let mut startup_route = std::env::args()
            .skip(1)
            .find(|a| !a.starts_with('-'))
            .map(|a| Route::from_path(&a))
            .unwrap_or(Route::Home);
        if let Ok(route) = std::env::var("VS_CALC_SCREENSHOT_ROUTE") {
            if !route.trim().is_empty() {
                startup_route = Route::from_path(&route);
            }
        }
        let theme = Theme::for_dark(settings.dark());
        theme.apply(&cc.egui_ctx);
        let social = SocialState::new(&settings);
        let logo = load_logo(&cc.egui_ctx);
        // Re-apply the saved theme (font setup may reset styles).
        theme.apply(&cc.egui_ctx);
        let _ = &mut settings;
        Self {
            settings,
            theme,
            route: startup_route,
            history: Vec::new(),
            pages: Pages::default(),
            social,
            wiki_modal: None,
            save_post_modal: None,
            auth_modal_open: false,
            toast: None,
            search_query: String::new(),
            global_search: GlobalSearchState::default(),
            logo,
            screenshot_path: std::env::var("VS_CALC_SCREENSHOT")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            screenshot_route: std::env::var("VS_CALC_SCREENSHOT_ROUTE")
                .ok()
                .map(|r| Route::from_path(&r)),
            screenshot_delay: std::env::var("VS_CALC_SCREENSHOT_DELAY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(25),
            frames_rendered: 0,
            screenshot_requested: false,
            updater: if std::env::var_os("VS_CALC_SCREENSHOT").is_some() {
                crate::update::Updater::default()
            } else {
                crate::update::Updater::start(&cc.egui_ctx)
            },
        }
    }

    pub fn navigate(&mut self, route: Route) {
        if route == self.route {
            return;
        }
        if route.requires_auth() && !self.social.is_logged_in() {
            // ProtectedRoute redirects to home; we additionally open the sign-in modal.
            self.history.push(self.route.clone());
            self.route = Route::Home;
            self.auth_modal_open = true;
            return;
        }
        self.history.push(self.route.clone());
        self.route = route;
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn enforce_route_guard(&mut self) {
        // The stored session is restored synchronously at startup, so is_logged_in() stays
        // true while account loading / token refresh are in flight; only bounce when absent.
        if route_guard_blocks(&self.route, self.social.is_logged_in()) {
            self.history.push(self.route.clone());
            self.route = Route::Home;
            self.auth_modal_open = true;
        }
    }

    fn step_global_search(&mut self, ctx: &egui::Context) {
        let trimmed = self.search_query.trim().to_string();
        let now = Instant::now();
        let cloud_ready = cloud_configured(&self.settings);

        if trimmed != self.global_search.last_trimmed {
            self.global_search.last_trimmed = trimmed.clone();
            self.global_search.changed_at = Some(now);
            self.global_search.result = None;
        }

        if let Some(changed_at) = self.global_search.changed_at {
            let elapsed = now.saturating_duration_since(changed_at);
            let delay = Duration::from_millis(catalog::GLOBAL_SEARCH_DEBOUNCE_MS);
            if elapsed >= delay {
                self.global_search.debounced = trimmed.clone();
                self.global_search.changed_at = None;
            } else {
                ctx.request_repaint_after(delay.saturating_sub(elapsed));
            }
        }

        if !cloud_ready {
            self.global_search.result = None;
        }

        // Poll the single in-flight background request, discarding stale responses.
        let mut received: Option<(u64, String, Result<Vec<PublicCalcSummary>, String>)> = None;
        let mut disconnected = false;
        if let Some(rx) = &self.global_search.rx {
            match rx.try_recv() {
                Ok(msg) => received = Some(msg),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if let Some((id, query, result)) = received {
            let in_flight = self.global_search.in_flight.take();
            self.global_search.rx = None;
            let matches_request = in_flight
                .map(|(request_id, request_query)| request_id == id && request_query == query)
                .unwrap_or(false);
            if matches_request
                && cloud_ready
                && global_search_accepts_result(&query, &trimmed, &self.global_search.debounced)
            {
                self.global_search.result = Some((query, result));
            }
        } else if disconnected {
            let in_flight = self.global_search.in_flight.take();
            self.global_search.rx = None;
            if let Some((_, query)) = in_flight {
                if cloud_ready
                    && global_search_accepts_result(&query, &trimmed, &self.global_search.debounced)
                {
                    self.global_search.result = Some((
                        query,
                        Err("Posts could not be searched right now.".to_string()),
                    ));
                }
            }
        }

        // Debounce elapsed and no result/request yet: search public posts in the background.
        if cloud_ready
            && self.global_search.changed_at.is_none()
            && self.global_search.rx.is_none()
            && self.global_search.result.is_none()
            && catalog::global_search_visible(&trimmed)
            && self.global_search.debounced == trimmed
        {
            if let Some(client) = self.social.cloud_client() {
                let id = self.global_search.next_id;
                self.global_search.next_id = self.global_search.next_id.wrapping_add(1);
                let (tx, rx) = mpsc::channel();
                let query = trimmed.clone();
                let worker_query = query.clone();
                let worker_ctx = ctx.clone();
                self.global_search.rx = Some(rx);
                self.global_search.in_flight = Some((id, query));
                std::thread::spawn(move || {
                    let result = client
                        .get_public_calcs(&PublicCalcQuery {
                            page: Some(1),
                            page_size: Some(5),
                            search: Some(worker_query.clone()),
                            sort: Some(PublicCalcSort::UpdatedDesc),
                            ..Default::default()
                        })
                        .map(|page| page.items)
                        .map_err(|e| e.message);
                    let _ = tx.send((id, worker_query, result));
                    worker_ctx.request_repaint();
                });
            }
        }
        if self.global_search.rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn toggle_theme(&mut self) {
        self.settings.theme = Some(if self.theme.dark {
            "light".into()
        } else {
            "dark".into()
        });
        self.settings.save();
        self.theme = Theme::for_dark(self.settings.dark());
    }

    fn header(&mut self, ctx: &egui::Context, actions: &mut Actions) {
        let theme = self.theme;
        let header_bg = theme.header_bg;
        let on_page = theme.on_page;
        let on_page_muted = theme.on_page_muted;
        let (sign_in_bg, sign_in_fg) = if theme.dark {
            (theme.accent_primary, theme.accent_primary_fg)
        } else {
            (Color32::WHITE, theme.accent_primary)
        };
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(header_bg)
                    .inner_margin(Margin::symmetric(18, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Brand / logo.
                    let logo_clicked = ui
                        .horizontal(|ui| {
                            let mut clicked = false;
                            if let Some(logo) = &self.logo {
                                let img = egui::Image::new((logo.id(), egui::vec2(42.0, 42.0)));
                                let resp = ui.add(img.sense(egui::Sense::click()));
                                clicked = resp.clicked();
                            }
                            ui.vertical(|ui| {
                                ui.add_space(3.0);
                                let r = ui.add(
                                    egui::Label::new(
                                        RichText::new("VS Calc")
                                            .size(21.0)
                                            .color(on_page)
                                            .strong(),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                ui.label(
                                    RichText::new("Calculators for the VS Battles Wiki")
                                        .size(11.0)
                                        .color(on_page_muted),
                                );
                                if r.clicked() {
                                    clicked = true;
                                }
                            });
                            clicked
                        })
                        .inner;
                    if logo_clicked {
                        actions.push(PageAction::Navigate(Route::Home));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Theme toggle.
                        let label = if theme.dark { "Light" } else { "Dark" };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{label} mode"))
                                        .size(13.0)
                                        .color(on_page),
                                )
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                .stroke(Stroke::new(1.0_f32, on_page_muted)),
                            )
                            .on_hover_text(if theme.dark {
                                "Switch to light mode"
                            } else {
                                "Switch to dark mode"
                            })
                            .clicked()
                        {
                            self.toggle_theme();
                        }

                        // Auth button.
                        if self.social.is_logged_in() {
                            let name = self.social.display_name();
                            ui.menu_button(
                                RichText::new(name.clone()).size(13.0).color(on_page),
                                |ui| {
                                    if ui.button("My Profile").clicked() {
                                        actions.push(PageAction::Navigate(Route::MyProfile));
                                        ui.close();
                                    }
                                    if ui.button("My Posts").clicked() {
                                        actions.push(PageAction::Navigate(Route::Dashboard));
                                        ui.close();
                                    }
                                    if ui.button("Activity").clicked() {
                                        actions.push(PageAction::Navigate(Route::Activity));
                                        ui.close();
                                    }
                                    if self.social.is_staff() && ui.button("Admin").clicked() {
                                        actions.push(PageAction::Navigate(Route::Admin));
                                        ui.close();
                                    }
                                    if ui.button("Settings").clicked() {
                                        actions.push(PageAction::Navigate(Route::Settings));
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Sign Out").clicked() {
                                        self.social.sign_out(&mut self.settings);
                                        self.toast("Signed out.");
                                        ui.close();
                                    }
                                },
                            );
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Sign In")
                                        .size(13.0)
                                        .color(sign_in_fg)
                                        .strong(),
                                )
                                .fill(sign_in_bg)
                                .stroke(Stroke::new(1.0_f32, sign_in_bg))
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            self.auth_modal_open = true;
                        }

                        // Global search.
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .hint_text(ui::hint("Search calculators, posts, authors…"))
                                .desired_width(230.0)
                                .text_color(theme.text_primary)
                                .background_color(theme.input_bg),
                        );
                        let search_rect = resp.rect;
                        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
                        if escape && (resp.has_focus() || resp.lost_focus()) {
                            self.search_query.clear();
                            self.global_search.clear();
                        }

                        let query = self.search_query.trim().to_string();
                        if catalog::global_search_visible(&query) {
                            let clicked_route = {
                                let calculator_results =
                                    catalog::search_calculator_catalog(&query);
                                let cloud_ready = cloud_configured(&self.settings);
                                let post_result = if cloud_ready
                                    && self.global_search.debounced == query
                                {
                                    self.global_search
                                        .result
                                        .as_ref()
                                        .filter(|(result_query, _)| result_query == &query)
                                        .map(|(_, result)| result)
                                } else {
                                    None
                                };
                                let post_items: Vec<&PublicCalcSummary> = match post_result {
                                    Some(Ok(items)) => items.iter().take(5).collect(),
                                    _ => Vec::new(),
                                };
                                let authors: Vec<&PublicCalcSummary> = match post_result {
                                    Some(Ok(items)) => global_search_authors(items),
                                    _ => Vec::new(),
                                };
                                let post_error = matches!(post_result, Some(Err(_)));
                                let has_results =
                                    !calculator_results.is_empty() || !post_items.is_empty();
                                let searching = cloud_ready
                                    && global_search_is_searching(
                                        &self.global_search.debounced,
                                        &query,
                                        post_result.is_some(),
                                        self.global_search.rx.is_some(),
                                    );
                                let mut clicked_route: Option<Route> = None;
                                egui::Area::new(egui::Id::new("global-search-results"))
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(egui::pos2(
                                        search_rect.left(),
                                        search_rect.bottom() + 4.0,
                                    ))
                                    .show(ctx, |ui| {
                                        egui::Frame::new()
                                            .fill(theme.panel_sub)
                                            .stroke(Stroke::new(1.0_f32, theme.panel_border))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::same(10))
                                            .show(ui, |ui| {
                                                ui.set_min_width(320.0);
                                                if !calculator_results.is_empty() {
                                                    ui.label(
                                                        RichText::new("Calculators")
                                                            .size(11.0)
                                                            .color(theme.text_muted)
                                                            .strong(),
                                                    );
                                                    for item in &calculator_results {
                                                        let label = format!(
                                                            "{}  ·  {}",
                                                            item.title, item.group
                                                        );
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(label)
                                                                        .size(13.0)
                                                                        .color(theme.text_primary),
                                                                )
                                                                .frame(false),
                                                            )
                                                            .clicked()
                                                        {
                                                            clicked_route = Some(
                                                                Route::from_path(item.path),
                                                            );
                                                        }
                                                    }
                                                }
                                                if !post_items.is_empty() {
                                                    if !calculator_results.is_empty() {
                                                        ui.separator();
                                                    }
                                                    ui.label(
                                                        RichText::new("Posts")
                                                            .size(11.0)
                                                            .color(theme.text_muted)
                                                            .strong(),
                                                    );
                                                    for post in &post_items {
                                                        let module = get_source_module_label(
                                                            post.latest_version
                                                                .as_ref()
                                                                .and_then(|v| {
                                                                    v.source_module.as_deref()
                                                                }),
                                                        );
                                                        let label = format!(
                                                            "{}  ·  {}",
                                                            post.title, module
                                                        );
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(label)
                                                                        .size(13.0)
                                                                        .color(theme.text_primary),
                                                                )
                                                                .frame(false),
                                                            )
                                                            .clicked()
                                                        {
                                                            clicked_route = Some(Route::PostView(
                                                                post.id.clone(),
                                                            ));
                                                        }
                                                    }
                                                }
                                                if !authors.is_empty() {
                                                    if !calculator_results.is_empty()
                                                        || !post_items.is_empty()
                                                    {
                                                        ui.separator();
                                                    }
                                                    ui.label(
                                                        RichText::new("Authors")
                                                            .size(11.0)
                                                            .color(theme.text_muted)
                                                            .strong(),
                                                    );
                                                    for post in &authors {
                                                        let name = post
                                                            .owner_profile
                                                            .as_ref()
                                                            .map(|p| p.display_name.as_str())
                                                            .unwrap_or("");
                                                        let label = format!(
                                                            "{name}  ·  Public profile"
                                                        );
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(label)
                                                                        .size(13.0)
                                                                        .color(theme.text_primary),
                                                                )
                                                                .frame(false),
                                                            )
                                                            .clicked()
                                                        {
                                                            clicked_route = Some(
                                                                Route::PublicAuthor(
                                                                    post.owner_id.clone(),
                                                                ),
                                                            );
                                                        }
                                                    }
                                                }
                                                if cloud_ready {
                                                    if !has_results {
                                                        if searching {
                                                            ui.label(
                                                                RichText::new("Searching...")
                                                                    .size(13.0)
                                                                    .color(theme.text_muted),
                                                            );
                                                        } else if post_error {
                                                            ui.label(
                                                                RichText::new(
                                                                    "Posts could not be searched right now.",
                                                                )
                                                                .size(13.0)
                                                                .color(theme.accent_danger),
                                                            );
                                                        } else {
                                                            ui.label(
                                                                RichText::new("No results found.")
                                                                    .size(13.0)
                                                                    .color(theme.text_muted),
                                                            );
                                                        }
                                                    }
                                                } else if calculator_results.is_empty() {
                                                    ui.label(
                                                        RichText::new("No calculators found")
                                                            .size(13.0)
                                                            .color(theme.text_muted),
                                                    );
                                                }
                                            });
                                    });
                                clicked_route
                            };
                            if let Some(route) = clicked_route {
                                self.search_query.clear();
                                self.global_search.clear();
                                actions.push(PageAction::Navigate(route));
                            }
                        }
                    });
                });

                // Second row: navigation + groups. Buttons are flat text links on the blue header.
                ui.add_space(2.0);
                ui.scope(|ui| {
                    let transparent = Color32::TRANSPARENT;
                    let hover = Color32::from_rgba_unmultiplied(255, 255, 255, 28);
                    let active_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 46);
                    {
                        let w = &mut ui.visuals_mut().widgets;
                        w.inactive.weak_bg_fill = transparent;
                        w.inactive.bg_fill = transparent;
                        w.hovered.weak_bg_fill = hover;
                        w.hovered.bg_fill = hover;
                        w.active.weak_bg_fill = active_fill;
                        w.active.bg_fill = active_fill;
                        w.open.weak_bg_fill = hover;
                        w.open.bg_fill = hover;
                        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                            state.bg_stroke = Stroke::NONE;
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        let nav_btn = |ui: &mut egui::Ui, text: &str, active: bool| -> bool {
                            let rt = if active {
                                RichText::new(text)
                                    .size(14.0)
                                    .color(on_page)
                                    .strong()
                                    .underline()
                            } else {
                                RichText::new(text).size(14.0).color(on_page).strong()
                            };
                            ui.add(egui::Button::new(rt)).clicked()
                        };
                        if nav_btn(ui, "Home", self.route == Route::Home) {
                            actions.push(PageAction::Navigate(Route::Home));
                        }
                        if nav_btn(ui, "Posts", self.route.is_active("/posts")) {
                            actions.push(PageAction::Navigate(Route::Posts));
                        }
                        let groups: [(&str, &[(&str, &str)]); 4] = [
                            (
                                "Scaling",
                                &[
                                    ("/pixelscaling", "Pixel Scaling"),
                                    ("/imagescaling", "Image Scaling"),
                                    ("/volume", "Volume"),
                                    ("/mass", "Mass"),
                                ],
                            ),
                            (
                                "Energy",
                                &[
                                    ("/energy", "Kinetic/Potential"),
                                    ("/thermal", "Thermal"),
                                    ("/explosion", "Explosion"),
                                ],
                            ),
                            (
                                "Destruction",
                                &[
                                    ("/destruction", "Destruction Values"),
                                    ("/earthquake", "Earthquake"),
                                    ("/storm", "Storm / Clouds"),
                                    ("/kinetic", "Meteor Impact"),
                                    ("/gbe", "GBE"),
                                    ("/black-hole", "Black Hole"),
                                ],
                            ),
                            (
                                "Physics",
                                &[
                                    ("/speed", "Speed"),
                                    ("/force", "Force"),
                                    ("/inverse-square", "Inverse Square"),
                                    ("/conversions", "Conversions"),
                                ],
                            ),
                        ];
                        for (group, items) in groups {
                            let active = items.iter().any(|(path, _)| self.route.is_active(path));
                            let rt = if active {
                                RichText::new(group.to_string())
                                    .size(14.0)
                                    .color(on_page)
                                    .strong()
                                    .underline()
                            } else {
                                RichText::new(group.to_string())
                                    .size(14.0)
                                    .color(on_page)
                                    .strong()
                            };
                            ui.menu_button(rt, |ui| {
                                for (path, label) in items {
                                    if ui.button(*label).clicked() {
                                        actions.push(PageAction::Navigate(Route::from_path(path)));
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
            });
    }

    fn wiki_modal(&mut self, ctx: &egui::Context) {
        let Some(modal) = &mut self.wiki_modal else {
            return;
        };
        let theme = self.theme;
        let mut open = true;
        let mut close = false;
        let mut copy = false;
        egui::Window::new("FANDOM Wiki Markup")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Edit the generated markup before copying if you want.")
                        .size(12.0)
                        .color(theme.text_muted),
                );
                egui::ScrollArea::vertical()
                    .max_height(430.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut modal.text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(20)
                                .text_color(theme.text_primary)
                                .background_color(theme.input_bg),
                        );
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let copied = modal
                        .copied_at
                        .map(|t| t.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);
                    if ui::primary_button(
                        ui,
                        &theme,
                        if copied {
                            "Copied!"
                        } else {
                            "Copy to Clipboard"
                        },
                    )
                    .clicked()
                    {
                        copy = true;
                    }
                    if ui::secondary_button(ui, &theme, "Close").clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(&modal.data.title)
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                    });
                });
            });
        if copy {
            ctx.copy_text(modal.text.clone());
            modal.copied_at = Some(Instant::now());
            ctx.request_repaint();
        }
        if let Some(copied_at) = modal.copied_at {
            let elapsed = copied_at.elapsed();
            if elapsed < Duration::from_secs(2) {
                ctx.request_repaint_after(Duration::from_secs(2).saturating_sub(elapsed));
            }
        }
        if close || !open {
            self.wiki_modal = None;
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        if let Some((msg, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
                return;
            }
            let theme = self.theme;
            egui::Area::new(egui::Id::new("toast-area"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0])
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(if theme.dark {
                            Color32::from_rgb(0x1B, 0x3A, 0x5C)
                        } else {
                            Color32::from_rgb(0x0B, 0x2E, 0x8C)
                        })
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(14.0).color(Color32::WHITE));
                        });
                });
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn render_route(&mut self, ui: &mut egui::Ui, actions: &mut Actions) {
        let theme = self.theme;
        match self.route.clone() {
            Route::Home => self.pages.home.ui(ui, &theme, actions, &mut self.social),
            Route::Energy => self.pages.energy.ui(ui, &theme, actions),
            Route::Thermal => self.pages.thermal.ui(ui, &theme, actions),
            Route::Explosion => self.pages.explosion.ui(ui, &theme, actions),
            Route::Destruction => self.pages.destruction.ui(ui, &theme, actions),
            Route::Earthquake => self.pages.earthquake.ui(ui, &theme, actions),
            Route::Storm => self.pages.storm.ui(ui, &theme, actions),
            Route::Kinetic => self.pages.kinetic.ui(ui, &theme, actions),
            Route::Gbe => self.pages.gbe.ui(ui, &theme, actions),
            Route::BlackHole => self.pages.black_hole.ui(ui, &theme, actions),
            Route::PixelScaling => self.pages.pixel_scaling.ui(ui, &theme, actions),
            Route::ImageScaling => self.pages.image_scaling.ui(ui, &theme, actions),
            Route::Volume => self.pages.volume.ui(ui, &theme, actions),
            Route::Mass => self.pages.mass.ui(ui, &theme, actions),
            Route::Speed => self.pages.speed.ui(ui, &theme, actions),
            Route::Force => self.pages.force.ui(ui, &theme, actions),
            Route::InverseSquare => self.pages.inverse_square.ui(ui, &theme, actions),
            Route::Conversions => self.pages.conversions.ui(ui, &theme, actions),
            Route::Posts => self
                .social
                .ui_posts(ui, &theme, actions, &mut self.settings),
            Route::PostView(id) => {
                self.social
                    .ui_post_view(ui, &theme, actions, &mut self.settings, &id)
            }
            Route::PostEdit(id) => {
                self.social
                    .ui_post_editor(ui, &theme, actions, &mut self.settings, id.as_deref())
            }
            Route::PublicAuthor(id) => {
                self.social
                    .ui_public_author(ui, &theme, actions, &mut self.settings, &id)
            }
            Route::Dashboard => self
                .social
                .ui_dashboard(ui, &theme, actions, &mut self.settings),
            Route::MyProfile => self
                .social
                .ui_my_profile(ui, &theme, actions, &mut self.settings),
            Route::Activity => self
                .social
                .ui_activity(ui, &theme, actions, &mut self.settings),
            Route::Admin => self
                .social
                .ui_admin(ui, &theme, actions, &mut self.settings),
            Route::Settings => {
                self.social
                    .ui_settings(ui, &theme, actions, &mut self.settings, &mut self.toast)
            }
            Route::NotFound => self.not_found(ui, &theme, actions),
        }
    }

    fn update_banner(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let Some(version) = self.updater.ready_version().map(str::to_string) else {
            return;
        };
        let error = self.updater.error().map(str::to_string);
        egui::Frame::new()
            .fill(theme.panel_sub)
            .stroke(Stroke::new(1.0_f32, theme.accent_success))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("VS Calc {version} is ready to install."))
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    if ui::primary_button(ui, theme, "Restart and update").clicked()
                        && self.updater.install_after_exit()
                    {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui::secondary_button(ui, theme, "Later").clicked() {
                        self.updater.dismiss();
                    }
                });
                if let Some(error) = error {
                    ui::error_box(ui, theme, &error);
                }
            });
        ui.add_space(8.0);
    }

    fn not_found(&mut self, ui: &mut egui::Ui, theme: &Theme, actions: &mut Actions) {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(
                RichText::new("404")
                    .size(72.0)
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Page not found")
                    .size(22.0)
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new("The page you are looking for does not exist or has moved.")
                        .size(15.0)
                        .color(theme.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            ui.allocate_ui(egui::vec2(208.0, 34.0), |ui| ui.horizontal(|ui| {
                if ui::primary_button(ui, theme, "Go home").clicked() {
                    actions.push(PageAction::Navigate(Route::Home));
                }
                if ui::secondary_button(ui, theme, "Browse posts").clicked() {
                    actions.push(PageAction::Navigate(Route::Posts));
                }
            }));
        });
    }

    fn process_actions(&mut self, ctx: &egui::Context, actions: Vec<PageAction>) {
        for action in actions {
            match action {
                PageAction::Navigate(route) => self.navigate(route),
                PageAction::OpenWiki(data) => {
                    let text = wiki::generate_wiki_markup(&data);
                    self.wiki_modal = Some(WikiModal {
                        data,
                        text,
                        copied_at: None,
                    });
                }
                PageAction::SavePost(data) => {
                    if self.social.is_logged_in() {
                        self.save_post_modal = Some(SavePostModal::new(data));
                    } else {
                        self.auth_modal_open = true;
                    }
                }
                PageAction::Toast(msg) => self.toast(msg),
            }
        }
        let _ = ctx;
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.social.flush_on_exit(&mut self.settings);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.theme.apply(ctx);
        crate::pages::set_logged_in(self.social.is_logged_in());
        // Poll background work / token refresh.
        self.social.update(ctx, &mut self.settings);
        self.updater.poll();
        self.step_global_search(ctx);

        let mut actions: Actions = Vec::new();
        self.header(ctx, &mut actions);
        self.process_actions(ctx, actions);
        self.enforce_route_guard();

        let theme = self.theme;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme.page_bg)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                self.update_banner(ui, &theme);
                let mut actions: Actions = Vec::new();
                let route_key = self.route.path();
                egui::ScrollArea::vertical()
                    .id_salt(route_key)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Constrain content to a comfortable max width and center it.
                        let avail = ui.available_width();
                        let max_w = 1560.0_f32.min(avail);
                        let left_pad = ((avail - max_w) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            if left_pad > 1.0 {
                                ui.add_space(left_pad);
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(max_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(max_w);
                                    // Light-blue wiki content panel on the saturated blue page frame.
                                    egui::Frame::new()
                                        .fill(theme.panel_bg)
                                        .stroke(Stroke::new(1.0_f32, theme.panel_border))
                                        .corner_radius(CornerRadius::same(10))
                                        .inner_margin(Margin::same(20))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            self.render_route(ui, &mut actions);
                                        });
                                },
                            );
                        });
                    });
                self.process_actions(ctx, actions);
            });

        // Modals.
        if self.auth_modal_open {
            let mut open = true;
            self.social.auth_modal(
                ctx,
                &self.theme,
                &mut self.settings,
                &mut open,
                &mut self.toast,
            );
            if !open || self.social.is_logged_in() {
                self.auth_modal_open = false;
            }
        }
        if let Some(modal) = &mut self.save_post_modal {
            let mut created: Option<String> = None;
            let mut open = true;
            self.social.save_post_modal(
                ctx,
                &self.theme,
                modal,
                &self.settings,
                &mut open,
                &mut self.toast,
                &mut created,
            );
            if !open {
                self.save_post_modal = None;
            }
            if let Some(id) = created {
                self.save_post_modal = None;
                self.navigate(Route::PostEdit(Some(id)));
            }
        }
        self.wiki_modal(ctx);
        self.toast_ui(ctx);

        // Repaint periodically while background requests may be in flight.
        if self.social.has_pending() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        // Optional self-test screenshot (used for automated UI smoke checks; inert otherwise).
        if self.screenshot_path.is_some() {
            self.frames_rendered += 1;
            if let Some(route) = &self.screenshot_route {
                if self.frames_rendered == 1 && *route != self.route {
                    self.route = route.clone();
                }
            }
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = shot {
                if let Some(path) = &self.screenshot_path {
                    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
                    for p in &image.pixels {
                        bytes.extend_from_slice(&p.to_array());
                    }
                    let _ = image::save_buffer(
                        path,
                        &bytes,
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                    );
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !self.screenshot_requested && self.frames_rendered >= self.screenshot_delay {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                self.screenshot_requested = true;
            }
            ctx.request_repaint();
        }
    }
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/app-icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("vs-calc-logo", image, egui::TextureOptions::LINEAR))
}

/// Native window icon (decoded from the bundled PNG).
pub fn window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/app-icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData {
        rgba: img.as_raw().clone(),
        width: img.width(),
        height: img.height(),
    })
}

#[allow(dead_code)]
fn _unused_font(_: FontId) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::ProfileSummary;

    fn summary(id: &str, owner_id: &str, owner_name: Option<&str>) -> PublicCalcSummary {
        PublicCalcSummary {
            id: id.to_string(),
            title: format!("Post {id}"),
            owner_id: owner_id.to_string(),
            created_at: String::new(),
            updated_at: String::new(),
            owner_profile: owner_name.map(|name| ProfileSummary {
                id: owner_id.to_string(),
                display_name: name.to_string(),
                ..Default::default()
            }),
            latest_version: None,
            review_status: None,
            favorite_count: 0,
            comment_count: 0,
        }
    }

    #[test]
    fn route_guard_only_blocks_protected_routes_when_logged_out() {
        assert!(route_guard_blocks(&Route::Dashboard, false));
        assert!(route_guard_blocks(&Route::Admin, false));
        assert!(route_guard_blocks(&Route::PostEdit(None), false));
        assert!(!route_guard_blocks(&Route::Dashboard, true));
        assert!(!route_guard_blocks(&Route::Home, false));
        assert!(!route_guard_blocks(&Route::Settings, false));
        assert!(!route_guard_blocks(&Route::Posts, false));
    }

    #[test]
    fn global_search_discards_stale_results_and_tracks_loading() {
        assert!(global_search_accepts_result("ab", "ab", "ab"));
        assert!(!global_search_accepts_result("ab", "abc", "abc"));
        assert!(!global_search_accepts_result("ab", "abc", "ab"));
        assert!(!global_search_accepts_result("a", "a", "a"));

        assert!(global_search_is_searching("ab", "abc", true, false));
        assert!(global_search_is_searching("ab", "ab", false, false));
        assert!(global_search_is_searching("ab", "ab", true, true));
        assert!(!global_search_is_searching("ab", "ab", true, false));
    }

    #[test]
    fn global_search_authors_deduplicates_and_limits() {
        let posts = vec![
            summary("p1", "u1", Some("Alice")),
            summary("p2", "u1", Some("Alice")),
            summary("p3", "u2", None),
            summary("p4", "u3", Some("Cara")),
            summary("p5", "u4", Some("Dan")),
            summary("p6", "u5", Some("Eve")),
            summary("p7", "u6", Some("Frank")),
        ];
        let authors = global_search_authors(&posts);
        assert_eq!(authors.len(), 4);
        assert_eq!(authors[0].owner_id, "u1");
        assert_eq!(authors[1].owner_id, "u3");
        assert_eq!(authors[2].owner_id, "u4");
        assert_eq!(authors[3].owner_id, "u5");
    }

    #[test]
    fn cloud_configured_requires_url_and_key() {
        let mut settings = Settings::default();
        assert!(!cloud_configured(&settings));
        settings.supabase_url = Some("https://demo.supabase.co".to_string());
        assert!(!cloud_configured(&settings));
        settings.supabase_anon_key = Some("anon".to_string());
        assert!(cloud_configured(&settings));
        settings.supabase_anon_key = Some("   ".to_string());
        assert!(!cloud_configured(&settings));
    }
}
