//! Pixel Scaling page (port of `src/pages/PixelScaling.tsx`).

use crate::format::to_exponential;
use crate::formulas::pixel_scaling::{ang_size_distance, ang_size_object};
use crate::pages::{calculate_button, calculator_actions, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, result_infobox, results_grid, tier_display};
use crate::wiki;
use eframe::egui::Ui;

const LIGHT_YEAR_METERS: f64 = 9_460_730_472_580_800.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalculatorType {
    AngsizeDistance,
    AngsizeObject,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnitType {
    Cm,
    M,
    Km,
    Ly,
}

impl UnitType {
    fn key(self) -> &'static str {
        match self {
            UnitType::Cm => "cm",
            UnitType::M => "m",
            UnitType::Km => "km",
            UnitType::Ly => "ly",
        }
    }
    fn to_meters(self) -> f64 {
        match self {
            UnitType::Cm => 0.01,
            UnitType::M => 1.0,
            UnitType::Km => 1000.0,
            UnitType::Ly => LIGHT_YEAR_METERS,
        }
    }
}

const UNIT_OPTIONS: &[(UnitType, &str)] = &[
    (UnitType::Cm, "cm"),
    (UnitType::M, "m"),
    (UnitType::Km, "km"),
    (UnitType::Ly, "ly"),
];

fn parse_float(s: &str) -> f64 {
    // Matches JS parseFloat semantics used by the web page (empty/trailing text, Infinity, etc.).
    crate::image_scaling::parse_float_js(s)
}

fn validate_angsize(
    size: f64,
    object_px: f64,
    panel_px: f64,
    fov: f64,
    size_label: &str,
) -> Option<String> {
    if [size, object_px, panel_px, fov].iter().any(|v| v.is_nan()) {
        return Some("Fill in every field.".to_string());
    }
    if !size.is_finite() || size <= 0.0 {
        return Some(format!("{size_label} must be a positive number."));
    }
    if !object_px.is_finite() || object_px <= 0.0 {
        return Some("Object height must be a positive number of pixels.".to_string());
    }
    if !panel_px.is_finite() || panel_px <= 0.0 {
        return Some("Panel height must be a positive number of pixels.".to_string());
    }
    if !fov.is_finite() || fov <= 0.0 || fov >= 180.0 {
        return Some("Field of view must be between 0 and 180 degrees.".to_string());
    }
    None
}

fn group_commas(digits: &str) -> String {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = String::new();
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*ch);
    }
    out
}

/// Page-local number format (port of the `formatNumber` inside PixelScaling.tsx).
fn format_px(num: f64) -> String {
    if num.is_nan() {
        return "NaN".into();
    }
    if !num.is_finite() {
        return if num > 0.0 {
            "∞".into()
        } else {
            "-∞".into()
        };
    }
    if num != 0.0 && num.abs() < 0.0001 {
        return to_exponential(num, 4);
    }
    if num.abs() >= 1e12 {
        return to_exponential(num, 4);
    }
    if num >= 1000.0 {
        // en-US with maximumFractionDigits: 2 (round half away from zero)
        let cents = (num * 100.0 + 0.5).floor();
        let whole = (cents / 100.0).floor();
        let frac = cents - whole * 100.0;
        let grouped = group_commas(&format!("{whole:.0}"));
        if frac > 0.0 {
            let frac_text = format!("{frac:02.0}");
            let frac_text = frac_text.trim_end_matches('0');
            if !frac_text.is_empty() {
                return format!("{grouped}.{frac_text}");
            }
        }
        return grouped;
    }
    format!("{num:.4}")
}

pub struct PixelScalingPage {
    selected_calc: CalculatorType,
    ad_object_size: String,
    ad_object_px: String,
    ad_panel_px: String,
    ad_fov: String,
    ad_unit: UnitType,
    ao_distance: String,
    ao_object_px: String,
    ao_panel_px: String,
    ao_fov: String,
    ao_unit: UnitType,
    result: Option<f64>,
    wiki_export: Option<wiki::WikiExportData>,
    error: Option<String>,
}

impl Default for PixelScalingPage {
    fn default() -> Self {
        Self {
            selected_calc: CalculatorType::AngsizeDistance,
            ad_object_size: String::new(),
            ad_object_px: String::new(),
            ad_panel_px: String::new(),
            ad_fov: "70".into(),
            ad_unit: UnitType::M,
            ao_distance: String::new(),
            ao_object_px: String::new(),
            ao_panel_px: String::new(),
            ao_fov: "70".into(),
            ao_unit: UnitType::M,
            result: None,
            wiki_export: None,
            error: None,
        }
    }
}

impl PixelScalingPage {
    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let (description, formula) = match self.selected_calc {
            CalculatorType::AngsizeDistance => (
                "Find distance when object size is known",
                "Distance = (ObjectSize × PanelPx) / (ObjectPx × 2 × tan(FOV/2))",
            ),
            CalculatorType::AngsizeObject => (
                "Find object size when distance is known",
                "ObjectSize = 2 × tan(FOV/2) × Distance × ObjectPx / PanelPx",
            ),
        };
        if ui::calculator_header(ui, theme, "Scaling", "Pixel Scaling", description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (CalculatorType::AngsizeDistance, "Angsize → Distance"),
            (CalculatorType::AngsizeObject, "Angsize → Object Size"),
        ];
        if ui::tabs_with_click(ui, theme, &tabs, &mut self.selected_calc) {
            self.result = None;
            self.wiki_export = None;
            self.error = None;
        }
        ui.add_space(8.0);

        let result = self.result;
        let wiki_data = self.wiki_export.clone();
        let error = self.error.clone();
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(value) = result {
                        let label = match self.selected_calc {
                            CalculatorType::AngsizeDistance => "Distance",
                            CalculatorType::AngsizeObject => "Size",
                        };
                        tier_display(ui, theme, label, &format!("{} m", format_px(value)));
                        ui.add_space(8.0);
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("Centimeters", format!("{} cm", format_px(value * 100.0))),
                                ("Meters", format!("{} m", format_px(value))),
                                ("Kilometers", format!("{} km", format_px(value / 1000.0))),
                                (
                                    "Light-years",
                                    format!("{} ly", format_px(value / LIGHT_YEAR_METERS)),
                                ),
                            ],
                        );
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.selected_calc {
                    CalculatorType::AngsizeDistance => {
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ad_object_size,
                            "Object Size (known)",
                            "e.g. 175",
                        );
                        ui.label(
                            egui::RichText::new("Object size unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(ui, "ad-unit", &mut self.ad_unit, UNIT_OPTIONS);
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ad_object_px,
                            "Object Height (pixels)",
                            "Height of object in pixels",
                        );
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ad_panel_px,
                            "Panel Height (pixels)",
                            "Total panel height in pixels",
                        );
                        ui::text_field_with_hint(
                            ui,
                            theme,
                            &mut self.ad_fov,
                            "Field of View (degrees)",
                            "70",
                            Some("Standard human FOV is 70°"),
                        );
                    }
                    CalculatorType::AngsizeObject => {
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ao_distance,
                            "Distance (known)",
                            "Distance from POV to object",
                        );
                        ui.label(
                            egui::RichText::new("Distance unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(ui, "ao-unit", &mut self.ao_unit, UNIT_OPTIONS);
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ao_object_px,
                            "Object Height (pixels)",
                            "Height of object in pixels",
                        );
                        ui::text_field(
                            ui,
                            theme,
                            &mut self.ao_panel_px,
                            "Panel Height (pixels)",
                            "Total panel height in pixels",
                        );
                        ui::text_field_with_hint(
                            ui,
                            theme,
                            &mut self.ao_fov,
                            "Field of View (degrees)",
                            "70",
                            Some("Standard human FOV is 70°"),
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                if let Some(err) = &error {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(err)
                            .size(14.0)
                            .color(theme.accent_danger),
                    );
                }
                ui.add_space(12.0);
                ui::info_box(ui, theme, &format!("Formula\n{formula}"));
            },
        );

        if calculate_clicked {
            match self.compute() {
                Ok((value, export)) => {
                    self.result = Some(value);
                    self.wiki_export = Some(export);
                    self.error = None;
                }
                Err(msg) => {
                    self.result = None;
                    self.wiki_export = None;
                    self.error = Some(msg);
                }
            }
        }
    }

    fn compute(&self) -> Result<(f64, wiki::WikiExportData), String> {
        match self.selected_calc {
            CalculatorType::AngsizeDistance => {
                let size = parse_float(&self.ad_object_size);
                let obj_px = parse_float(&self.ad_object_px);
                let panel_px = parse_float(&self.ad_panel_px);
                let fov = parse_float(&self.ad_fov);
                if let Some(problem) = validate_angsize(size, obj_px, panel_px, fov, "Object size")
                {
                    return Err(problem);
                }
                let size_m = size * self.ad_unit.to_meters();
                let value = ang_size_distance(size_m, obj_px, panel_px, fov);
                let export = wiki::generate_ang_size_distance_steps(wiki::AngSizeDistanceInput {
                    object_size: size,
                    object_size_unit: self.ad_unit.key().to_string(),
                    object_px: obj_px,
                    panel_px,
                    fov,
                });
                Ok((value, export))
            }
            CalculatorType::AngsizeObject => {
                let dist = parse_float(&self.ao_distance);
                let obj_px = parse_float(&self.ao_object_px);
                let panel_px = parse_float(&self.ao_panel_px);
                let fov = parse_float(&self.ao_fov);
                if let Some(problem) = validate_angsize(dist, obj_px, panel_px, fov, "Distance") {
                    return Err(problem);
                }
                let dist_m = dist * self.ao_unit.to_meters();
                let value = ang_size_object(dist_m, obj_px, panel_px, fov);
                let export = wiki::generate_ang_size_object_steps(wiki::AngSizeObjectInput {
                    distance: dist,
                    distance_unit: self.ao_unit.key().to_string(),
                    object_px: obj_px,
                    panel_px,
                    fov,
                });
                Ok((value, export))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_px_matches_web_rounding_and_separators() {
        assert_eq!(format_px(1234.56), "1,234.56");
        assert_eq!(format_px(1234.5), "1,234.5");
        assert_eq!(format_px(1234.05), "1,234.05");
        assert_eq!(format_px(1234.567), "1,234.57");
        assert_eq!(format_px(1_234_567.891), "1,234,567.89");
        assert_eq!(format_px(1000.0), "1,000");
        assert_eq!(format_px(1234.9999999999998), "1,235");
    }

    #[test]
    fn format_px_follows_web_branches() {
        assert_eq!(format_px(999.5), "999.5000");
        assert_eq!(format_px(-1234.5), "-1234.5000");
        assert_eq!(format_px(0.00001), "1.0000e-5");
        assert_eq!(format_px(1e12), "1.0000e+12");
        assert_eq!(format_px(f64::NAN), "NaN");
        assert_eq!(format_px(f64::INFINITY), "∞");
    }
}
