//! Home page (port of `src/pages/Home.tsx`).

use crate::catalog;
use crate::cloud::{clean_post_title, format_short_date, summarize_calc_result};
use crate::formulas::destruction::AP_TIERS;
use crate::pages::social::SocialState;
use crate::pages::{Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui;
use eframe::egui::{
    self, Align, CornerRadius, CursorIcon, Frame, Layout, Margin, RichText, Sense, Stroke, Ui,
};

#[derive(Default)]
pub struct HomePage {
    search: String,
}

/// Tiers shown in the side table: a spread from wall level to planet level.
const TIER_TABLE_CODES: [&str; 8] = ["5-B", "6-A", "6-C", "7-A", "7-C", "8-C", "9-A", "9-B"];

const VS_BATTLES_WIKI_URL: &str = "https://vsbattles.fandom.com/wiki/VS_Battles_Wiki";
const AUTHOR_WIKI_URL: &str = "https://vsbattles.fandom.com/wiki/User:M3X_2.0";

fn format_joules(joules: f64) -> String {
    format!("{:.2e}", joules).replace('+', "")
}

fn calc_link_row(ui: &mut Ui, theme: &Theme, title: &str, desc: &str) -> bool {
    let resp = Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(16.0).color(theme.text_link).strong());
            ui.add(
                egui::Label::new(RichText::new(desc).size(13.0).color(theme.text_secondary)).wrap(),
            );
        });
    let click_id = egui::Id::new(("home-calc-link", title));
    let r = ui.interact(resp.response.rect, click_id, Sense::click());
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r.clicked()
}

fn tier_table(ui: &mut Ui, theme: &Theme) {
    const PAD: f32 = 10.0;
    const LEVEL_X: f32 = 56.0;
    const ROW_H: f32 = 30.0;
    let row = |ui: &mut Ui, cells: [(&str, egui::Color32); 3], bg: egui::Color32, radius: CornerRadius| {
        let size = egui::vec2(ui.available_width(), ROW_H);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, radius, bg);
        let font = egui::FontId::proportional(13.0);
        let y = rect.center().y;
        let columns = [
            (rect.left() + PAD, egui::Align2::LEFT_CENTER),
            (rect.left() + LEVEL_X, egui::Align2::LEFT_CENTER),
            (rect.right() - PAD, egui::Align2::RIGHT_CENTER),
        ];
        for ((text, color), (x, align)) in cells.into_iter().zip(columns) {
            painter.text(egui::pos2(x, y), align, text, font.clone(), color);
        }
    };
    Frame::new()
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let head = theme.table_head_fg;
            row(
                ui,
                [("Tier", head), ("Level", head), ("From (J)", head)],
                theme.table_head_bg,
                CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 },
            );
            let tiers = AP_TIERS
                .iter()
                .rev()
                .filter(|tier| TIER_TABLE_CODES.contains(&tier.tier));
            for (index, tier) in tiers.enumerate() {
                let bg = if index % 2 == 0 { theme.panel_sub } else { theme.table_cell_bg };
                row(
                    ui,
                    [
                        (tier.tier, theme.label_strong),
                        (tier.name, theme.text_primary),
                        (&format_joules(tier.low), theme.text_primary),
                    ],
                    bg,
                    CornerRadius::ZERO,
                );
            }
        });
}

impl HomePage {
    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions, social: &mut SocialState) {
        let ctx = ui.ctx().clone();
        social.flush_pending(actions);

        let total_w = ui.available_width();
        let wide = total_w >= 900.0;
        let aside_w = 340.0;
        let main_w = if wide { (total_w - aside_w - 24.0).max(320.0) } else { total_w };

        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(main_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(main_w);
                    self.main_ui(ui, theme, actions);
                });
                ui.add_space(24.0);
                ui.allocate_ui_with_layout(egui::vec2(aside_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(aside_w);
                    home_aside_ui(ui, theme, actions, social, &ctx);
                });
            });
        } else {
            self.main_ui(ui, theme, actions);
            ui.add_space(18.0);
            home_aside_ui(ui, theme, actions, social, &ctx);
        }

        ui.add_space(20.0);
        ui.separator();
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.horizontal_centered(|ui| {
                ui.label(
                    RichText::new("Based on")
                        .size(13.0)
                        .color(theme.text_secondary),
                );
                if ui::link_button(ui, theme, "VS Battles Wiki").clicked() {
                    let _ = open::that(VS_BATTLES_WIKI_URL);
                }
                ui.label(
                    RichText::new("standards · Developed by")
                        .size(13.0)
                        .color(theme.text_secondary),
                );
                if ui::link_button(ui, theme, "M3X_2.0").clicked() {
                    let _ = open::that(AUTHOR_WIKI_URL);
                }
            });
        });
        ui.add_space(8.0);
    }

    fn main_ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        ui.label(RichText::new("Calculators").size(32.0).color(theme.text_primary).strong());
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Turn a feat into numbers the wiki accepts: energy in joules, speed in m/s, and the tier it reaches. Every result comes with the steps and ready-to-paste wiki markup.",
                )
                .size(15.0)
                .color(theme.text_secondary),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(ui::hint("Find a calculator by name or by what you know: mass, velocity, radius…"))
                .desired_width(f32::INFINITY)
                .text_color(theme.text_primary)
                .background_color(theme.input_bg),
        );
        ui.add_space(8.0);

        let query = self.search.trim().to_string();
        if !query.is_empty() {
            let results = catalog::home_search(&query);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} result{} for",
                        results.len(),
                        if results.len() == 1 { "" } else { "s" }
                    ))
                    .size(14.0)
                    .color(theme.text_secondary),
                );
                ui.label(
                    RichText::new(format!("“{query}”"))
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                );
            });
            ui.add_space(6.0);
            if results.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "No calculators found. Try an input name like mass, radius or distance.",
                        )
                        .size(14.0)
                        .color(theme.text_muted),
                    )
                    .wrap(),
                );
            } else {
                for (group, item) in results {
                    let desc = format!("{} · inputs: {}", group, item.inputs.join(", "));
                    if calc_link_row(ui, theme, item.title, &desc) {
                        actions.push(PageAction::Navigate(Route::from_path(item.path)));
                    }
                    ui.add_space(6.0);
                }
            }
        } else {
            for group in catalog::HOME_GROUPS {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(group.title)
                        .size(21.0)
                        .color(theme.text_primary)
                        .strong(),
                );
                ui.add_space(2.0);
                for item in group.items {
                    if calc_link_row(ui, theme, item.title, item.description) {
                        actions.push(PageAction::Navigate(Route::from_path(item.path)));
                    }
                    ui.add_space(6.0);
                }
            }
        }
    }
}

fn home_aside_ui(
    ui: &mut Ui,
    theme: &Theme,
    actions: &mut Actions,
    social: &mut SocialState,
    ctx: &egui::Context,
) {
    // Recent calcs.
    Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Recent calcs")
                    .size(19.0)
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.add_space(4.0);
            let recent = social.home_recent(ctx);
            if recent.offline {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Posts are not available in this version of the app.",
                        )
                        .size(13.5)
                        .color(theme.text_muted),
                    )
                    .wrap(),
                );
            } else if recent.loading {
                ui::muted(ui, theme, "Loading recent posts…");
            } else if let Some(err) = &recent.error {
                ui.label(
                    RichText::new("Could not load recent posts right now.")
                        .size(13.5)
                        .color(theme.text_muted),
                )
                .on_hover_text(err);
            } else if recent.items.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("No public posts yet. Be the first to share one.")
                            .size(13.5)
                            .color(theme.text_muted),
                    )
                    .wrap(),
                );
            } else {
                for calc in &recent.items {
                    let summary = summarize_calc_result(calc);
                    let title = clean_post_title(&calc.title);
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .size(14.5)
                                .color(theme.text_link)
                                .strong(),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        actions.push(PageAction::Navigate(Route::PostView(calc.id.clone())));
                    }
                    let author = calc
                        .owner_profile
                        .as_ref()
                        .map(|p| p.display_name.clone())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| "Unknown user".to_string());
                    let mut meta = String::new();
                    if let Some(tier) = &summary.tier {
                        meta.push_str(&format!("Tier: {tier} · "));
                    }
                    meta.push_str(&format!(
                        "by {author} · {}",
                        format_short_date(&calc.updated_at)
                    ));
                    ui.add(
                        egui::Label::new(RichText::new(meta).size(12.0).color(theme.text_muted))
                            .wrap(),
                    );
                    ui.add_space(6.0);
                }
            }
            ui.add_space(4.0);
            if ui::link_button(ui, theme, "All posts →").clicked() {
                actions.push(PageAction::Navigate(Route::Posts));
            }
        });

    ui.add_space(12.0);

    // Tier scale.
    Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Tier scale")
                    .size(19.0)
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.add_space(4.0);
            tier_table(ui, theme);
            ui.add_space(6.0);
            if ui::link_button(ui, theme, "Full scale on the wiki →").clicked() {
                let _ = open::that("https://vsbattles.fandom.com/wiki/Attack_Potency");
            }
        });
}
