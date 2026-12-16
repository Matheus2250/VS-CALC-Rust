//! Speed calculator page (port of `src/pages/SpeedCalc.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::energy::{get_speed_tier, speed_conversions, SpeedConversions};
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalcMode {
    Basic,
    ProjectileDodge,
    Slowmo,
    Throwing,
}

const MODES: &[(CalcMode, &str)] = &[
    (CalcMode::Basic, "Basic"),
    (CalcMode::ProjectileDodge, "Projectile dodge"),
    (CalcMode::Slowmo, "Slow motion"),
    (CalcMode::Throwing, "Throwing"),
];

fn mode_copy(mode: CalcMode) -> (&'static str, &'static str) {
    match mode {
        CalcMode::Basic => ("Speed from distance and time.", "v = d / t"),
        CalcMode::ProjectileDodge => (
            "Reaction speed from dodging a projectile.",
            "v = (character distance × projectile speed) / projectile distance",
        ),
        CalcMode::Slowmo => (
            "Real speed from slow-motion footage, using a reference object.",
            "v = target apparent speed × (reference real speed / reference apparent speed)",
        ),
        CalcMode::Throwing => (
            "Throwing speed from distance and launch angle.",
            "v = √(R · g / sin 2θ)",
        ),
    }
}

const PROJ_OPTIONS: &[(&str, &str, &str)] = &[
    ("343", "Speed of sound (343 m/s)", "343"),
    ("299792458", "Speed of light (~3 × 10⁸ m/s)", "299792458"),
    ("940", "Rifle bullet (940 m/s)", "940"),
    ("440000", "Lightning (440,000 m/s)", "440000"),
    ("custom", "Custom", ""),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum DistanceUnit {
    Cm,
    M,
    Km,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum TimeUnit {
    Ms,
    S,
    Min,
}

impl DistanceUnit {
    fn key(self) -> &'static str {
        match self {
            Self::Cm => "cm",
            Self::M => "m",
            Self::Km => "km",
        }
    }
    fn factor(self) -> f64 {
        match self {
            Self::Cm => 1.0 / 100.0,
            Self::M => 1.0,
            Self::Km => 1000.0,
        }
    }
}
impl TimeUnit {
    fn key(self) -> &'static str {
        match self {
            Self::Ms => "ms",
            Self::S => "s",
            Self::Min => "min",
        }
    }
    fn factor(self) -> f64 {
        match self {
            Self::Ms => 1.0 / 1000.0,
            Self::S => 1.0,
            Self::Min => 60.0,
        }
    }
}

const DIST_OPTIONS: &[(DistanceUnit, &str)] = &[
    (DistanceUnit::Cm, "cm"),
    (DistanceUnit::M, "m"),
    (DistanceUnit::Km, "km"),
];
const TIME_OPTIONS: &[(TimeUnit, &str)] = &[
    (TimeUnit::Ms, "ms"),
    (TimeUnit::S, "s"),
    (TimeUnit::Min, "min"),
];

const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};
const POSITIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: true,
    exclusive_max: false,
};
const LAUNCH_ANGLE: NumericRules = NumericRules {
    min: Some(0.0),
    max: Some(90.0),
    exclusive_min: true,
    exclusive_max: true,
};

#[derive(Clone)]
struct SpeedResult {
    speed_ms: f64,
    conversions: SpeedConversions,
    tier: String,
    multiplier: Option<f64>,
}

pub struct SpeedPage {
    mode: CalcMode,
    distance: String,
    distance_unit: DistanceUnit,
    time: String,
    time_unit: TimeUnit,
    char_dist: String,
    proj_speed: String,
    proj_dist: String,
    proj_speed_idx: usize,
    is_custom_proj: bool,
    real_ref_speed: String,
    apparent_ref_speed: String,
    apparent_target_speed: String,
    throw_distance: String,
    throw_angle: String,
    calc: CalcState<SpeedResult>,
}

impl Default for SpeedPage {
    fn default() -> Self {
        Self {
            mode: CalcMode::Basic,
            distance: String::new(),
            distance_unit: DistanceUnit::M,
            time: String::new(),
            time_unit: TimeUnit::S,
            char_dist: String::new(),
            proj_speed: "343".into(),
            proj_dist: String::new(),
            proj_speed_idx: 0,
            is_custom_proj: false,
            real_ref_speed: "940".into(),
            apparent_ref_speed: String::new(),
            apparent_target_speed: "1.4".into(),
            throw_distance: String::new(),
            throw_angle: "45".into(),
            calc: CalcState::new(),
        }
    }
}

impl SpeedPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.mode as u8,
            self.distance,
            self.distance_unit.key(),
            self.time,
            self.time_unit.key(),
            self.char_dist,
            self.proj_speed,
            self.proj_dist,
            self.real_ref_speed,
            self.apparent_ref_speed,
            self.apparent_target_speed,
            self.throw_distance,
            self.throw_angle,
            0
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let (description, formula) = mode_copy(self.mode);
        if ui::calculator_header(ui, theme, "Physics", "Speed", description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        ui::tabs(ui, theme, MODES, &mut self.mode);
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(res) = &result {
                        tier_display(ui, theme, "Speed", &res.tier);
                        ui.add_space(8.0);
                        let mut rows: Vec<(&str, String)> = vec![
                            ("m/s", fmt(res.speed_ms)),
                            ("km/h", fmt(res.conversions.kmh)),
                            ("Mach", fmt(res.conversions.mach)),
                            (
                                "Speed of light",
                                format!("{}%", fmt(res.conversions.percent_c)),
                            ),
                        ];
                        if let Some(m) = res.multiplier {
                            rows.push(("Time multiplier", format!("{}×", fmt(m))));
                        }
                        results_grid(ui, theme, &rows);
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.mode {
                    CalcMode::Basic => {
                        number_field(
                            ui,
                            theme,
                            &mut self.distance,
                            "Distance",
                            "",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Distance unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(
                            ui,
                            "speed-distance-unit",
                            &mut self.distance_unit,
                            DIST_OPTIONS,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.time,
                            "Time",
                            "",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Time unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(ui, "speed-time-unit", &mut self.time_unit, TIME_OPTIONS);
                    }
                    CalcMode::ProjectileDodge => {
                        number_field(
                            ui,
                            theme,
                            &mut self.char_dist,
                            "Distance the character moved (m)",
                            "e.g. 1",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Projectile speed")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        let items: Vec<(usize, &str)> = PROJ_OPTIONS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, label, _))| (i, *label))
                            .collect();
                        let current = if self.is_custom_proj {
                            PROJ_OPTIONS.len() - 1
                        } else {
                            self.proj_speed_idx
                        };
                        let mut sel = current;
                        let label = items
                            .iter()
                            .find(|(i, _)| *i == sel)
                            .map(|(_, l)| *l)
                            .unwrap_or("");
                        egui::ComboBox::from_id_salt("dodge-projectile-speed")
                            .selected_text(label)
                            .width(ui.available_width().min(540.0))
                            .show_ui(ui, |ui| {
                                for (idx, l) in &items {
                                    if ui.selectable_value(&mut sel, *idx, *l).changed() {
                                        if *idx == PROJ_OPTIONS.len() - 1 {
                                            self.is_custom_proj = true;
                                            self.proj_speed.clear();
                                        } else {
                                            self.is_custom_proj = false;
                                            self.proj_speed_idx = *idx;
                                            self.proj_speed = PROJ_OPTIONS[*idx].2.to_string();
                                        }
                                    }
                                }
                            });
                        if self.is_custom_proj {
                            number_field(
                                ui,
                                theme,
                                &mut self.proj_speed,
                                "Custom projectile speed (m/s)",
                                "",
                                NON_NEGATIVE,
                                show_errors,
                                None,
                                None,
                            );
                        }
                        number_field(
                            ui,
                            theme,
                            &mut self.proj_dist,
                            "Distance the projectile was away (m)",
                            "Initial distance",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    CalcMode::Slowmo => {
                        number_field(
                            ui,
                            theme,
                            &mut self.real_ref_speed,
                            "Reference object real speed (m/s)",
                            "",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.apparent_ref_speed,
                            "Reference object apparent speed (m/s)",
                            "",
                            POSITIVE,
                            show_errors,
                            None,
                            Some("How fast it appears to move in the slow-motion footage."),
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.apparent_target_speed,
                            "Target apparent speed (m/s)",
                            "",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            Some("Walk 1.4 · jog 3.71 · run 7.7 · snail 0.00275"),
                        );
                    }
                    CalcMode::Throwing => {
                        number_field(
                            ui,
                            theme,
                            &mut self.throw_distance,
                            "Distance thrown (m)",
                            "",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.throw_angle,
                            "Launch angle (°)",
                            "",
                            LAUNCH_ANGLE,
                            show_errors,
                            None,
                            Some("Between 0° and 90°. 45° gives the minimum speed estimate."),
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                formula_display(ui, theme, formula);
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Ok((res, export)) => self.calc.set_ok(k, res, Some(export)),
                Err(msg) => match msg {
                    Some(m) => self.calc.set_error(k, m),
                    None => self.calc.invalid(k),
                },
            }
        }
    }

    fn compute(&self) -> Result<(SpeedResult, wiki::WikiExportData), Option<String>> {
        let mut multiplier = None;
        let (speed_ms, export) = match self.mode {
            CalcMode::Basic => {
                let d = read_number(&self.distance, NON_NEGATIVE).ok().ok_or(None)?;
                let t = read_number(&self.time, POSITIVE).ok().ok_or(None)?;
                let speed = (d * self.distance_unit.factor()) / (t * self.time_unit.factor());
                (
                    speed,
                    wiki::generate_basic_speed_steps(
                        d,
                        self.distance_unit.key(),
                        t,
                        self.time_unit.key(),
                    ),
                )
            }
            CalcMode::ProjectileDodge => {
                let d_moved = read_number(&self.char_dist, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let v_proj = read_number(&self.proj_speed, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let d_away = read_number(&self.proj_dist, POSITIVE).ok().ok_or(None)?;
                (
                    d_moved * v_proj / d_away,
                    wiki::generate_projectile_dodge_steps(d_moved, v_proj, d_away),
                )
            }
            CalcMode::Slowmo => {
                let real_ref = read_number(&self.real_ref_speed, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let app_ref = read_number(&self.apparent_ref_speed, POSITIVE)
                    .ok()
                    .ok_or(None)?;
                let app_target = read_number(&self.apparent_target_speed, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let m = real_ref / app_ref;
                multiplier = Some(m);
                (
                    app_target * m,
                    wiki::generate_slow_mo_steps(real_ref, app_ref, app_target),
                )
            }
            CalcMode::Throwing => {
                let r = read_number(&self.throw_distance, POSITIVE)
                    .ok()
                    .ok_or(None)?;
                let angle = read_number(&self.throw_angle, LAUNCH_ANGLE)
                    .ok()
                    .ok_or(None)?;
                let angle_rad = angle * (std::f64::consts::PI / 180.0);
                let speed = ((r * 9.81) / (2.0 * angle_rad).sin()).sqrt();
                (speed, wiki::generate_throwing_steps(r, angle))
            }
        };
        if !speed_ms.is_finite() {
            return Err(Some(
                "Enter valid values to calculate the speed.".to_string(),
            ));
        }
        Ok((
            SpeedResult {
                speed_ms,
                conversions: speed_conversions(speed_ms),
                tier: get_speed_tier(speed_ms).unwrap_or("—").to_string(),
                multiplier,
            },
            export,
        ))
    }
}
