//! Force, Torque & Work page (port of `src/pages/Force.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::force::{
    force_from_mass_acceleration, force_to_mass, get_lifting_strength_tier, torque_from_force,
    work_from_force,
};
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForceCalcType {
    Force,
    Torque,
    Work,
}

const TABS: &[(ForceCalcType, &str)] = &[
    (ForceCalcType::Force, "Force"),
    (ForceCalcType::Torque, "Torque"),
    (ForceCalcType::Work, "Work"),
];

fn tab_info(t: ForceCalcType) -> (&'static str, &'static str) {
    match t {
        ForceCalcType::Force => ("Calculate force from mass and acceleration.", "F = m · a"),
        ForceCalcType::Torque => (
            "Calculate torque from lever arm, force, and angle.",
            "τ = r · F · sin θ",
        ),
        ForceCalcType::Work => (
            "Calculate work from force, distance, and angle.",
            "W = F · d · cos θ",
        ),
    }
}

#[derive(Clone)]
struct ForceResult {
    label: &'static str,
    value: f64,
    unit: &'static str,
    tier: Option<&'static str>,
    equivalent_kg: Option<f64>,
    metric_tons: Option<f64>,
}

pub struct ForcePage {
    calc_type: ForceCalcType,
    mass_kg: String,
    accel_ms2: String,
    lever_arm_m: String,
    torque_force_n: String,
    torque_angle_deg: String,
    work_force_n: String,
    distance_m: String,
    work_angle_deg: String,
    calc: CalcState<ForceResult>,
}

impl Default for ForcePage {
    fn default() -> Self {
        Self {
            calc_type: ForceCalcType::Force,
            mass_kg: String::new(),
            accel_ms2: String::new(),
            lever_arm_m: String::new(),
            torque_force_n: String::new(),
            torque_angle_deg: "90".into(),
            work_force_n: String::new(),
            distance_m: String::new(),
            work_angle_deg: "0".into(),
            calc: CalcState::new(),
        }
    }
}

const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};

fn normalize_angle(degrees: f64) -> f64 {
    ((degrees % 360.0) + 360.0) % 360.0
}

impl ForcePage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.calc_type as u8,
            self.mass_kg,
            self.accel_ms2,
            self.lever_arm_m,
            self.torque_force_n,
            self.torque_angle_deg,
            self.work_force_n,
            self.distance_m,
            self.work_angle_deg
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let (description, formula) = tab_info(self.calc_type);
        if ui::calculator_header(ui, theme, "Physics", "Force, Torque & Work", description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        ui::tabs(ui, theme, TABS, &mut self.calc_type);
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
                        if self.calc_type == ForceCalcType::Force {
                            if let Some(tier) = res.tier {
                                tier_display(ui, theme, "Lifting Strength", tier);
                                ui.add_space(8.0);
                            }
                        }
                        let mut rows: Vec<(&str, String)> =
                            vec![(res.label, format!("{} {}", fmt(res.value), res.unit))];
                        if let (Some(kg), Some(t)) = (res.equivalent_kg, res.metric_tons) {
                            rows.push(("Equivalent Mass", format!("{} kg", fmt(kg))));
                            rows.push(("Metric Tons", format!("{} t", fmt(t))));
                        }
                        results_grid(ui, theme, &rows);
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.calc_type {
                    ForceCalcType::Force => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass_kg,
                            "Mass (kg)",
                            "e.g. 1000",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.accel_ms2,
                            "Acceleration (m/s²)",
                            "e.g. 9.81",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    ForceCalcType::Torque => {
                        number_field(
                            ui,
                            theme,
                            &mut self.lever_arm_m,
                            "Lever Arm (m)",
                            "e.g. 0.5",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.torque_force_n,
                            "Force (N)",
                            "e.g. 100",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.torque_angle_deg,
                            "Angle (deg)",
                            "e.g. 90",
                            NumericRules::NONE,
                            show_errors,
                            None,
                            Some("Any angle; values outside 0–360° wrap around."),
                        );
                    }
                    ForceCalcType::Work => {
                        number_field(
                            ui,
                            theme,
                            &mut self.work_force_n,
                            "Force (N)",
                            "e.g. 200",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.distance_m,
                            "Distance (m)",
                            "e.g. 10",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.work_angle_deg,
                            "Angle (deg)",
                            "e.g. 0",
                            NumericRules::NONE,
                            show_errors,
                            None,
                            Some("Any angle; values outside 0–360° wrap around."),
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
                Some((res, export)) => self.calc.set_ok(k, res, Some(export)),
                None => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Option<(ForceResult, wiki::WikiExportData)> {
        match self.calc_type {
            ForceCalcType::Force => {
                let m = read_number(&self.mass_kg, NON_NEGATIVE).ok()?;
                let a = read_number(&self.accel_ms2, NON_NEGATIVE).ok()?;
                let force = force_from_mass_acceleration(m, a);
                let mass_eq = force_to_mass(force);
                Some((
                    ForceResult {
                        label: "Force",
                        value: force,
                        unit: "N",
                        tier: Some(get_lifting_strength_tier(force)),
                        equivalent_kg: Some(mass_eq.kg),
                        metric_tons: Some(mass_eq.metric_tons),
                    },
                    wiki::generate_force_steps(wiki::ForceInput {
                        mass_kg: m,
                        acceleration_ms2: a,
                    }),
                ))
            }
            ForceCalcType::Torque => {
                let r = read_number(&self.lever_arm_m, NON_NEGATIVE).ok()?;
                let f = read_number(&self.torque_force_n, NON_NEGATIVE).ok()?;
                let angle = read_number(&self.torque_angle_deg, NumericRules::NONE).ok()?;
                let theta = normalize_angle(angle);
                Some((
                    ForceResult {
                        label: "Torque",
                        value: torque_from_force(r, f, theta),
                        unit: "N*m",
                        tier: None,
                        equivalent_kg: None,
                        metric_tons: None,
                    },
                    wiki::generate_torque_steps(wiki::TorqueInput {
                        lever_arm_m: r,
                        force_n: f,
                        angle_deg: theta,
                    }),
                ))
            }
            ForceCalcType::Work => {
                let f = read_number(&self.work_force_n, NON_NEGATIVE).ok()?;
                let d = read_number(&self.distance_m, NON_NEGATIVE).ok()?;
                let angle = read_number(&self.work_angle_deg, NumericRules::NONE).ok()?;
                let theta = normalize_angle(angle);
                Some((
                    ForceResult {
                        label: "Work",
                        value: work_from_force(f, d, theta),
                        unit: "J",
                        tier: None,
                        equivalent_kg: None,
                        metric_tons: None,
                    },
                    wiki::generate_work_steps(wiki::WorkInput {
                        force_n: f,
                        distance_m: d,
                        angle_deg: theta,
                    }),
                ))
            }
        }
    }
}
