//! Calculator and app pages.

pub mod black_hole;
pub mod conversions;
pub mod destruction;
pub mod earthquake;
pub mod energy;
pub mod explosion;
pub mod force;
pub mod gbe;
pub mod home;
pub mod image_scaling;
pub mod inverse_square;
pub mod kinetic;
pub mod mass;
pub mod pixel_scaling;
pub mod social;
pub mod speed;
pub mod storm;
pub mod thermal;
pub mod volume;

use crate::route::Route;
use crate::theme::Theme;
use crate::ui;
use crate::wiki::WikiExportData;
use eframe::egui::{self, Ui};

/// Actions a page can request from the app shell.
#[derive(Clone, Debug)]
pub enum PageAction {
    Navigate(Route),
    OpenWiki(WikiExportData),
    SavePost(WikiExportData),
    Toast(String),
}

pub type Actions = Vec<PageAction>;

/// Renders the "Print to FANDOM" / "Save as Post" buttons (port of `CalculatorActions.tsx`).
pub fn calculator_actions(
    ui: &mut Ui,
    theme: &Theme,
    export_data: Option<&WikiExportData>,
    actions: &mut Actions,
) {
    if let Some(data) = export_data {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui::secondary_button(ui, theme, "Print to FANDOM").clicked() {
                actions.push(PageAction::OpenWiki(data.clone()));
            }
            // SaveAsPostButton only renders for logged-in users in the web app.
            if is_logged_in() && ui::secondary_button(ui, theme, "Save as Post").clicked() {
                actions.push(PageAction::SavePost(data.clone()));
            }
        });
    }
}

/// The formula block shown at the foot of the inputs card.
pub fn formula_display(ui: &mut Ui, theme: &Theme, formula: &str) {
    egui::Frame::new()
        .fill(theme.panel_bg)
        .stroke(egui::Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Formula")
                    .size(12.0)
                    .color(theme.label_strong)
                    .strong(),
            );
            ui.label(
                egui::RichText::new(formula)
                    .size(15.0)
                    .color(theme.text_primary),
            );
        });
}

/// Shows the generic "Fix the highlighted fields to calculate." error.
pub fn show_calc_error(ui: &mut Ui, theme: &Theme, error: Option<&str>) {
    if let Some(e) = error {
        ui.add_space(4.0);
        ui::error_box(ui, theme, e);
    }
}

use std::sync::atomic::{AtomicBool, Ordering};

static LOGGED_IN: AtomicBool = AtomicBool::new(false);

pub fn set_logged_in(v: bool) {
    LOGGED_IN.store(v, Ordering::Relaxed);
}

pub fn is_logged_in() -> bool {
    LOGGED_IN.load(Ordering::Relaxed)
}

/// The "Calculate" button, styled like `.btn-primary.calc-submit`.
pub fn calculate_button(ui: &mut Ui, theme: &Theme, label: &str) -> bool {
    ui.add_space(6.0);
    ui.add_sized([ui.available_width().min(420.0), 40.0], {
        let btn = egui::Button::new(
            egui::RichText::new(label)
                .color(theme.accent_primary_fg)
                .strong(),
        )
        .fill(theme.accent_primary)
        .stroke(egui::Stroke::new(1.0_f32, theme.accent_primary_dark))
        .corner_radius(egui::CornerRadius::same(8));
        btn
    })
    .clicked()
}
