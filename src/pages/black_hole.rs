//! Black Hole Event Horizon page (port of `src/pages/BlackHole.tsx`).

use crate::format::{fmt, read_number, to_exponential, NumericRules};
use crate::formulas::black_hole::{
    estimate_black_hole_attack_potency, BlackHoleEstimate, PhysicsConstants,
};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone)]
struct BlackHoleResult {
    estimate: BlackHoleEstimate,
    tnt: JoulesToTnt,
    tier: String,
}

pub struct BlackHolePage {
    mantissa: String,
    exponent: String,
    calc: CalcState<BlackHoleResult>,
}

impl Default for BlackHolePage {
    fn default() -> Self {
        Self {
            mantissa: String::new(),
            exponent: String::new(),
            calc: CalcState::new(),
        }
    }
}

const POSITIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: true,
    exclusive_max: false,
};

impl BlackHolePage {
    fn key(&self) -> String {
        format!("{}|{}", self.mantissa, self.exponent)
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Destruction",
            "Black Hole Event Horizon",
            "Estimate a black hole's mass from its Schwarzschild radius and an approximate attack potency, scaled from Earth or Sun baselines.",
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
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
                        tier_display(ui, theme, "Estimated Attack Potency", &res.tier);
                        ui.add_space(8.0);
                        let e = &res.estimate;
                        results_grid(
                            ui,
                            theme,
                            &[
                                (
                                    "Schwarzschild radius",
                                    format!("{} m", fmt(e.schwarzschild_radius_m)),
                                ),
                                ("Mass", format!("{} kg", fmt(e.mass_kg))),
                                ("In Earths", fmt(e.mass_in_earths)),
                                ("In Suns", fmt(e.mass_in_suns)),
                                ("Reference", e.reference_body.label().to_string()),
                                ("Mass ratio", format!("{}×", fmt(e.mass_ratio))),
                                ("Energy", format!("{} J", fmt(e.estimated_energy_joules))),
                                ("Megatons", fmt(res.tnt.megatons_of_tnt)),
                                ("Gigatons", fmt(res.tnt.gigatons_of_tnt)),
                                ("Teratons", fmt(res.tnt.teratons_of_tnt)),
                                ("Exatons", fmt(res.tnt.exatons_of_tnt)),
                            ],
                        );
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                number_field(
                    ui,
                    theme,
                    &mut self.mantissa,
                    "Event horizon radius (m), scientific notation",
                    "e.g. 2.95",
                    POSITIVE,
                    show_errors,
                    None,
                    None,
                );
                ui::text_field(
                    ui,
                    theme,
                    &mut self.exponent,
                    "×10^ (power of ten)",
                    "3",
                );

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                ui::info_box(
                    ui,
                    theme,
                    &format!(
                        "Formulas\nr_s = 2GM / c²  ·  M = r_s·c² / 2G  ·  E = (M / M_ref) · E_ref\nG = 6.6743 × 10⁻¹¹ N·m²/kg², c = 299,792,458 m/s. Planet baseline = {} J, star baseline = {} J. Between Earth and Sun masses the energy is interpolated on a log scale.",
                        to_exponential(PhysicsConstants::PLANET_BASELINE_JOULES, 3),
                        to_exponential(PhysicsConstants::STAR_BASELINE_JOULES, 3)
                    ),
                );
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

    fn compute(&self) -> Result<(BlackHoleResult, wiki::WikiExportData), Option<String>> {
        let mantissa = read_number(&self.mantissa, POSITIVE).ok().ok_or(None)?;
        let mut exponent = 0.0;
        if !self.exponent.trim().is_empty() {
            match read_number(&self.exponent, NumericRules::NONE) {
                crate::format::NumericRead::Ok(v) => exponent = v,
                crate::format::NumericRead::Err(e) => {
                    return Err(Some(format!("Power of ten: {e}")))
                }
            }
        }
        let radius_m = mantissa * 10f64.powf(exponent);
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(Some(
                "The radius is out of range for this calculation.".to_string(),
            ));
        }
        let estimate = estimate_black_hole_attack_potency(radius_m);
        let tnt = joules_to_tnt(estimate.estimated_energy_joules);
        let tier =
            get_tier_from_joules(estimate.estimated_energy_joules).unwrap_or_else(|| "—".into());
        let export = wiki::generate_black_hole_steps(estimate);
        Ok((
            BlackHoleResult {
                estimate,
                tnt,
                tier,
            },
            export,
        ))
    }
}
