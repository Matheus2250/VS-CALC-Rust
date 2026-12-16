//! Shared wiki-style widgets and the calculator shell.

use crate::format::{read_number, NumericRead, NumericRules};
use crate::theme::Theme;
use crate::wiki::WikiExportData;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Response, RichText, Stroke, Ui,
};

pub fn panel_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
}

pub fn card_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

pub fn h1(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text)
            .size(32.0)
            .color(theme.text_primary)
            .strong(),
    );
}

pub fn h2(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).size(22.0).color(theme.text_primary));
}

pub fn h3(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text)
            .size(18.0)
            .color(theme.text_primary)
            .strong(),
    );
}

pub fn muted(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).size(14.0).color(theme.text_muted));
}

pub fn small_muted(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme.text_muted));
}

pub fn wiki_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text)
            .size(14.0)
            .color(theme.label_strong)
            .strong(),
    );
}

/// Placeholder text. The theme overrides the text colour, so a plain hint looks like a typed value.
pub fn hint(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).weak()
}

pub fn primary_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(theme.accent_primary_fg).strong())
        .fill(theme.accent_primary)
        .stroke(Stroke::new(1.0_f32, theme.accent_primary_dark))
        .corner_radius(CornerRadius::same(8));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn secondary_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(theme.accent_primary).strong())
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.accent_primary))
        .corner_radius(CornerRadius::same(8));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn danger_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(theme.accent_danger)
        .corner_radius(CornerRadius::same(8));
    ui.add(btn)
}

pub fn link_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let resp = ui.add(
        egui::Label::new(RichText::new(text).color(theme.text_link)).sense(egui::Sense::click()),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn tabs_state<K: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    items: &[(K, &str)],
    active: &mut K,
) -> (bool, bool) {
    let mut changed = false;
    let mut clicked = false;
    ui.horizontal_wrapped(|ui| {
        for (key, label) in items {
            let selected = *key == *active;
            let text = RichText::new(*label)
                .size(15.0)
                .color(if selected {
                    theme.accent_primary
                } else {
                    theme.text_secondary
                })
                .strong();
            let resp = ui.add(egui::Button::new(text).frame(false));
            if resp.clicked() {
                clicked = true;
                if !selected {
                    *active = *key;
                    changed = true;
                }
            }
            if selected {
                let rect = resp.rect;
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left(), rect.bottom() + 1.0),
                        egui::pos2(rect.right(), rect.bottom() + 1.0),
                    ],
                    Stroke::new(2.0_f32, theme.accent_primary),
                );
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    });
    (changed, clicked)
}

/// Underlined tab row. Returns true when the active tab changed.
pub fn tabs<K: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    items: &[(K, &str)],
    active: &mut K,
) -> bool {
    tabs_state(ui, theme, items, active).0
}

/// Underlined tab row. Returns true when any tab was clicked (including the active one).
pub fn tabs_with_click<K: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    items: &[(K, &str)],
    active: &mut K,
) -> bool {
    tabs_state(ui, theme, items, active).1
}

/// Combo box selector. Returns true when changed.
pub fn select<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let selected_label = options
        .iter()
        .find(|(k, _)| *k == *current)
        .map(|(_, l)| *l)
        .unwrap_or("");
    egui::ComboBox::from_id_salt(id)
        .selected_text(selected_label)
        .width(ui.available_width().min(520.0))
        .show_ui(ui, |ui| {
            for (key, label) in options {
                if ui.selectable_value(current, *key, *label).changed() {
                    changed = true;
                }
            }
        });
    changed
}

pub struct NumberFieldResponse {
    pub changed: bool,
    pub read: NumericRead,
    pub shown_error: Option<String>,
}

fn validation_visible(has_text: bool, touched: bool, show_errors: bool) -> bool {
    has_text || touched || show_errors
}

/// Numeric field with label, validation and inline error (port of `NumberField.tsx`).
pub fn number_field(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    label: &str,
    placeholder: &str,
    rules: NumericRules,
    show_errors: bool,
    error_override: Option<&str>,
    hint: Option<&str>,
) -> NumberFieldResponse {
    let mut read = read_number(value, rules);
    let mut shown_error: Option<String> = None;
    let mut changed = false;
    ui.vertical(|ui| {
        ui.label(
            RichText::new(label)
                .size(14.0)
                .color(theme.text_primary)
                .strong(),
        );
        let edit = egui::TextEdit::singleline(value)
            .hint_text(self::hint(placeholder))
            .desired_width(f32::INFINITY)
            .text_color(theme.text_primary)
            .background_color(theme.input_bg);
        let resp = ui.add(edit);
        changed = resp.changed();
        read = read_number(value, rules);
        let validation_error = read.error().map(|s| s.to_string());
        let has_text = !value.trim().is_empty();
        let touched_id = egui::Id::new(("number-field-touched", resp.id, label));
        let was_touched = ui
            .ctx()
            .memory(|m| m.data.get_temp::<bool>(touched_id))
            .unwrap_or(false);
        let touched = was_touched || resp.changed() || resp.lost_focus();
        if touched && !was_touched {
            ui.ctx()
                .memory_mut(|m| m.data.insert_temp(touched_id, true));
        }
        if let Some(h) = hint {
            ui.label(RichText::new(h).size(12.0).color(theme.text_muted));
        }
        shown_error = match error_override {
            Some(e) => Some(e.to_string()),
            None => {
                if validation_visible(has_text, touched, show_errors) {
                    validation_error
                } else {
                    None
                }
            }
        };
        if let Some(err) = &shown_error {
            ui.label(RichText::new(err).size(12.0).color(theme.accent_danger));
        }
    });
    NumberFieldResponse {
        changed,
        read,
        shown_error,
    }
}

/// Simple labeled single-line text input with an optional hint. Returns true when changed.
pub fn text_field_with_hint(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    label: &str,
    placeholder: &str,
    hint: Option<&str>,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        if !label.is_empty() {
            ui.label(
                RichText::new(label)
                    .size(14.0)
                    .color(theme.text_primary)
                    .strong(),
            );
        }
        let resp = ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(self::hint(placeholder))
                .desired_width(f32::INFINITY)
                .text_color(theme.text_primary)
                .background_color(theme.input_bg),
        );
        changed = resp.changed();
        if let Some(h) = hint {
            ui.label(RichText::new(h).size(12.0).color(theme.text_muted));
        }
    });
    changed
}

/// Simple labeled single-line text input. Returns true when changed.
pub fn text_field(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    label: &str,
    placeholder: &str,
) -> bool {
    text_field_with_hint(ui, theme, value, label, placeholder, None)
}

fn infobox_texts<'a>(
    title: Option<&'a str>,
    empty_text: Option<&'a str>,
) -> (&'a str, &'a str) {
    (
        title.unwrap_or("Result"),
        empty_text.unwrap_or("Fill in the fields and press Calculate to see the result here."),
    )
}

/// Blue-headed wiki infobox used for results.
pub fn result_infobox(
    ui: &mut Ui,
    theme: &Theme,
    has_result: bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    result_infobox_with(ui, theme, has_result, None, None, add_contents);
}

/// Blue-headed wiki infobox with optional title and empty-state text.
pub fn result_infobox_with(
    ui: &mut Ui,
    theme: &Theme,
    has_result: bool,
    title: Option<&str>,
    empty_text: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let (title, empty_text) = infobox_texts(title, empty_text);
    Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new()
                .fill(theme.table_head_bg)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(title)
                            .size(18.0)
                            .color(theme.table_head_fg)
                            .strong(),
                    );
                });
            ui.add_space(10.0);
            Frame::new()
                .inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 12 })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if has_result {
                        add_contents(ui);
                    } else {
                        ui.label(
                            RichText::new(empty_text)
                                .size(14.0)
                                .color(theme.text_muted),
                        );
                    }
                });
        });
}

/// Formula block with a custom heading and optional small help text.
pub fn formula_display_titled(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    formula: &str,
    help: Option<&str>,
) {
    Frame::new()
        .fill(theme.panel_bg)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(12.0)
                    .color(theme.label_strong)
                    .strong(),
            );
            ui.label(
                RichText::new(formula)
                    .size(15.0)
                    .color(theme.text_primary),
            );
            if let Some(help) = help {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(help).size(12.0).color(theme.text_muted),
                    )
                    .wrap(),
                );
            }
        });
}

pub fn tier_display(ui: &mut Ui, theme: &Theme, label: &str, value: &str) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(label)
                .size(12.0)
                .color(theme.text_muted)
                .strong(),
        );
        ui.label(
            RichText::new(if value.is_empty() { "—" } else { value })
                .size(20.0)
                .color(theme.label_strong)
                .strong(),
        );
    });
}

/// Result grid: pairs of label/value cards (2 columns wide, wrapping like `.results-grid`).
pub fn results_grid(ui: &mut Ui, theme: &Theme, rows: &[(&str, String)]) {
    if rows.is_empty() {
        return;
    }
    let avail = ui.available_width();
    let pair_cols = if avail > 380.0 { 2 } else { 1 };
    let spacing = 10.0_f32;
    let cell_w = ((avail - spacing * (pair_cols as f32 - 1.0)) / pair_cols as f32).max(110.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(spacing, spacing);
        for (label, value) in rows {
            ui.allocate_ui_with_layout(
                egui::vec2(cell_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(cell_w);
                    ui.label(RichText::new(*label).size(12.0).color(theme.text_muted));
                    ui.add(
                        egui::Label::new(
                            RichText::new(value)
                                .size(15.0)
                                .color(theme.text_primary)
                                .strong(),
                        )
                        .wrap(),
                    );
                },
            );
        }
    });
}

pub fn info_box(ui: &mut Ui, theme: &Theme, text: &str) {
    Frame::new()
        .fill(if theme.dark {
            Color32::from_rgb(0x1B, 0x3A, 0x5C)
        } else {
            Color32::from_rgb(0xE6, 0xF2, 0xFD)
        })
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(14.0).color(theme.text_primary)).wrap(),
            );
        });
}

pub fn error_box(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).size(14.0).color(theme.accent_danger));
}

/// Table with wiki-style blue header.
pub fn wiki_table(ui: &mut Ui, theme: &Theme, headers: &[&str], rows: &[Vec<String>]) {
    Frame::new()
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            egui::Grid::new(ui.next_auto_id())
                .num_columns(headers.len())
                .spacing([16.0, 4.0])
                .striped(false)
                .show(ui, |ui| {
                    for h in headers {
                        ui.label(
                            RichText::new(*h)
                                .size(13.0)
                                .color(theme.table_head_fg)
                                .strong(),
                        );
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            ui.label(RichText::new(cell).size(13.0).color(theme.text_primary));
                        }
                        ui.end_row();
                    }
                });
        });
}

/// Heading for calculator pages: breadcrumb, title, description.
/// Returns true when the breadcrumb was clicked (navigate home).
pub fn calculator_header(
    ui: &mut Ui,
    theme: &Theme,
    section: &str,
    title: &str,
    description: &str,
) -> bool {
    let mut go_home = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("in:").size(13.0).color(theme.text_muted));
        if link_button(ui, theme, section).clicked() {
            go_home = true;
        }
    });
    h1(ui, theme, title);
    if !description.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(description)
                    .size(15.0)
                    .color(theme.text_secondary),
            )
            .wrap(),
        );
    }
    go_home
}

/// Holds the last calculation and its input key, hiding it automatically when inputs change
/// (port of the `useCalculation` hook).
pub struct CalcState<R> {
    key: String,
    outcome: Option<Result<R, String>>,
    wiki: Option<WikiExportData>,
}

impl<R> Default for CalcState<R> {
    fn default() -> Self {
        Self {
            key: String::new(),
            outcome: None,
            wiki: None,
        }
    }
}

impl<R> CalcState<R> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current<'a>(&'a self, key: &str) -> Option<&'a Result<R, String>> {
        if self.outcome.is_some() && self.key == key {
            self.outcome.as_ref()
        } else {
            None
        }
    }

    pub fn result<'a>(&'a self, key: &str) -> Option<&'a R> {
        self.current(key).and_then(|r| r.as_ref().ok())
    }

    pub fn wiki<'a>(&'a self, key: &str) -> Option<&'a WikiExportData> {
        if self.result(key).is_some() {
            self.wiki.as_ref()
        } else {
            None
        }
    }

    pub fn error<'a>(&'a self, key: &str) -> Option<&'a str> {
        match self.current(key) {
            Some(Err(e)) => Some(e.as_str()),
            _ => None,
        }
    }

    pub fn set_ok(&mut self, key: String, result: R, wiki: Option<WikiExportData>) {
        self.key = key;
        self.outcome = Some(Ok(result));
        self.wiki = wiki;
    }

    pub fn set_error(&mut self, key: String, error: impl Into<String>) {
        self.key = key;
        self.outcome = Some(Err(error.into()));
        self.wiki = None;
    }

    pub fn invalid(&mut self, key: String) {
        self.set_error(key, "Fix the highlighted fields to calculate.");
    }
}

/// Horizontal split: inputs on the left, result aside on the right (stacked on narrow panels).
pub fn calc_layout(ui: &mut Ui, aside: impl FnOnce(&mut Ui), main: impl FnOnce(&mut Ui)) {
    let total = ui.available_width();
    if total < 820.0 {
        main(ui);
        ui.add_space(16.0);
        aside(ui);
    } else {
        ui.horizontal_top(|ui| {
            let gap = 20.0;
            let main_w = (total * 0.56).clamp(360.0, 760.0);
            let aside_w = total - main_w - gap - ui.spacing().item_spacing.x;
            ui.allocate_ui_with_layout(
                egui::vec2(main_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(main_w);
                    main(ui);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                egui::vec2(aside_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(aside_w);
                    aside(ui);
                },
            );
        });
    }
}

/// Wraps a closure in a vertically scrolling area that fills the available height.
pub fn scroll_page(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            add_contents(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_empty_number_field_hides_validation() {
        assert!(!validation_visible(false, false, false));
        assert!(validation_visible(false, true, false));
        assert!(validation_visible(false, false, true));
        assert!(validation_visible(true, false, false));
    }

    #[test]
    fn infobox_defaults_and_overrides() {
        assert_eq!(
            infobox_texts(None::<&str>, None::<&str>),
            (
                "Result",
                "Fill in the fields and press Calculate to see the result here."
            )
        );
        assert_eq!(
            infobox_texts(Some("Title"), Some("Empty")),
            ("Title", "Empty")
        );
    }
}
