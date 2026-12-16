//! Design tokens for the "Wiki evoluída" look, ported from `src/index.css`.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub page_bg: Color32,
    pub on_page: Color32,
    pub on_page_muted: Color32,
    pub panel_bg: Color32,
    pub panel_sub: Color32,
    pub panel_border: Color32,
    pub rule: Color32,
    pub table_head_bg: Color32,
    pub table_head_fg: Color32,
    pub table_cell_bg: Color32,
    pub label_strong: Color32,
    pub accent_primary: Color32,
    /// Text/foreground colour used on `accent_primary` fills (`.btn-primary`).
    pub accent_primary_fg: Color32,
    pub accent_primary_dark: Color32,
    pub accent_primary_light: Color32,
    pub accent_secondary: Color32,
    pub accent_success: Color32,
    pub accent_warning: Color32,
    pub accent_danger: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_link: Color32,
    pub text_link_hover: Color32,
    pub input_bg: Color32,
    pub visualizer_top: Color32,
    pub visualizer_bottom: Color32,
    pub header_bg: Color32,
}

fn c(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            page_bg: c(0x006CB0),
            on_page: Color32::WHITE,
            on_page_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 217),
            panel_bg: c(0xD4E6F7),
            panel_sub: c(0xF4F9FE),
            panel_border: c(0xA7C7E7),
            rule: c(0xB5D0EA),
            table_head_bg: c(0x046FB2),
            table_head_fg: Color32::WHITE,
            table_cell_bg: c(0xEEF2F5),
            label_strong: c(0x006CB0),
            accent_primary: c(0x006CB0),
            accent_primary_fg: Color32::WHITE,
            accent_primary_dark: c(0x00548A),
            accent_primary_light: c(0x2E8BD0),
            accent_secondary: c(0x0B2E8C),
            accent_success: c(0x1E7B34),
            accent_warning: c(0x8A6100),
            accent_danger: c(0xB3261E),
            text_primary: c(0x3A3A3A),
            text_secondary: c(0x5F6B76),
            text_muted: c(0x6B7782),
            text_link: c(0x0246CE),
            text_link_hover: c(0x0B2E8C),
            input_bg: Color32::WHITE,
            visualizer_top: c(0xF4F9FE),
            visualizer_bottom: c(0xD4E6F7),
            // Header uses --page-bg, like the web header.
            header_bg: c(0x006CB0),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            page_bg: c(0x0B1E33),
            on_page: c(0xE6EDF3),
            on_page_muted: Color32::from_rgba_unmultiplied(230, 237, 243, 204),
            panel_bg: c(0x13283F),
            panel_sub: c(0x1A3350),
            panel_border: c(0x2E4D70),
            rule: c(0x264261),
            table_head_bg: c(0x0F5E98),
            table_head_fg: Color32::WHITE,
            table_cell_bg: c(0x1F3A5A),
            label_strong: c(0x7CB8FF),
            accent_primary: c(0x4DA3E8),
            accent_primary_fg: c(0x0B1E33),
            accent_primary_dark: c(0x2E8BD0),
            accent_primary_light: c(0x7CB8FF),
            accent_secondary: c(0xA9CEFF),
            accent_success: c(0x5CC27A),
            accent_warning: c(0xE0B84D),
            accent_danger: c(0xF2837B),
            text_primary: c(0xE6EDF3),
            text_secondary: c(0xA9B6C3),
            text_muted: c(0x93A1AF),
            text_link: c(0x7CB8FF),
            text_link_hover: c(0xA9CEFF),
            input_bg: c(0x0F2238),
            visualizer_top: c(0x1A3350),
            visualizer_bottom: c(0x13283F),
            // Header uses --page-bg, like the web header.
            header_bg: c(0x0B1E33),
        }
    }

    pub fn for_dark(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(self.text_primary);
        visuals.panel_fill = self.panel_bg;
        visuals.window_fill = self.panel_sub;
        visuals.window_stroke = Stroke::new(1.0_f32, self.panel_border);
        visuals.extreme_bg_color = self.input_bg;
        visuals.faint_bg_color = self.panel_bg;
        visuals.code_bg_color = self.table_cell_bg;
        visuals.selection.bg_fill = self.accent_primary.gamma_multiply(0.45);
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent_primary);
        visuals.hyperlink_color = self.text_link;
        visuals.widgets.noninteractive.bg_fill = self.panel_sub;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.panel_border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.bg_fill = self.input_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.panel_border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.hovered.bg_fill = if self.dark { c(0x24466B) } else { c(0xE3F0FC) };
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent_primary);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.active.bg_fill = self.accent_primary;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent_primary_dark);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.accent_primary_fg);
        visuals.widgets.open.bg_fill = self.input_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, self.accent_primary);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(8);
        ctx.set_visuals(visuals);

        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 7.0);
            style.spacing.window_margin = egui::Margin::same(14);
            style
                .text_styles
                .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
            style.text_styles.insert(
                TextStyle::Button,
                FontId::new(15.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Heading,
                FontId::new(26.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            );
        });
    }
}

/// Loads the bundled Rubik font into egui (with the default fonts kept as fallback).
/// Reads the first available system font of each group (symbols, then CJK).
///
/// The bytes are leaked on purpose: they live as long as the app, and egui copies owned font data
/// several times but borrows static data.
fn system_fallback_fonts() -> Vec<&'static [u8]> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let win = |name: &str| format!("{windir}\\Fonts\\{name}");
    let groups: [Vec<String>; 3] = [
        vec![
            win("segoeui.ttf"),
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf".to_owned(),
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".to_owned(),
            "/usr/share/fonts/TTF/DejaVuSans.ttf".to_owned(),
        ],
        vec![win("seguisym.ttf")],
        vec![
            win("YuGothR.ttc"),
            win("msgothic.ttc"),
            win("msyh.ttc"),
            "/System/Library/Fonts/Hiragino Sans GB.ttc".to_owned(),
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_owned(),
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".to_owned(),
        ],
    ];
    groups
        .iter()
        .filter_map(|paths| paths.iter().find_map(|path| std::fs::read(path).ok()))
        .map(|bytes| &*bytes.leak())
        .collect()
}

pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let data = egui::FontData::from_static(include_bytes!("../assets/fonts/Rubik.ttf"));
    fonts
        .font_data
        .insert("Rubik".to_owned(), std::sync::Arc::new(data));
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "Rubik".to_owned());
    }
    // Rubik has no arrows, superscript minus, primes or CJK. Fall back to the system fonts so
    // formulas and post text never show empty boxes.
    for (index, bytes) in system_fallback_fonts().into_iter().enumerate() {
        let name = format!("system-fallback-{index}");
        fonts
            .font_data
            .insert(name.clone(), std::sync::Arc::new(egui::FontData::from_static(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_matches_page_bg_and_primary_text_tokens() {
        let light = Theme::light();
        assert_eq!(light.header_bg, light.page_bg);
        assert_eq!(light.accent_primary_fg, Color32::WHITE);

        let dark = Theme::dark();
        assert_eq!(dark.header_bg, dark.page_bg);
        assert_eq!(dark.accent_primary_fg, c(0x0B1E33));
    }
}
