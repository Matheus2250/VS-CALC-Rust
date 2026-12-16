//! Inverse Square Law page (port of `src/pages/InverseSquare.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalcMode {
    ExplosionEnergy,
    Durability,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExplosionShape {
    Sphere,
    Hemisphere,
}

impl ExplosionShape {
    fn key(self) -> &'static str {
        match self {
            Self::Sphere => "sphere",
            Self::Hemisphere => "hemisphere",
        }
    }
}

const ENERGY_UNITS: &[(&str, &str, f64)] = &[
    ("joules", "Joules", 1.0),
    ("megajoules", "Megajoules", 1e6),
    ("tons", "Tons TNT", 4.184e9),
    ("kilotons", "Kilotons", 4.184e12),
    ("megatons", "Megatons", 4.184e15),
    ("gigatons", "Gigatons", 4.184e18),
    ("teratons", "Teratons", 4.184e21),
    ("petatons", "Petatons", 4.184e24),
    ("exatons", "Exatons", 4.184e27),
];

fn to_joules(value: f64, unit_idx: usize) -> f64 {
    value * ENERGY_UNITS.get(unit_idx).map(|u| u.2).unwrap_or(1.0)
}

#[derive(Clone)]
struct InverseSquareResult {
    energy: f64,
    tier: String,
    tnt: JoulesToTnt,
    intensity: Option<f64>,
}

pub struct InverseSquarePage {
    mode: CalcMode,
    explosion_radius: String,
    explosion_shape: ExplosionShape,
    object_area: String,
    object_energy: String,
    object_energy_unit: usize,
    explosion_yield: String,
    yield_unit: usize,
    distance: String,
    target_area: String,
    calc: CalcState<InverseSquareResult>,
}

impl Default for InverseSquarePage {
    fn default() -> Self {
        Self {
            mode: CalcMode::ExplosionEnergy,
            explosion_radius: String::new(),
            explosion_shape: ExplosionShape::Hemisphere,
            object_area: String::new(),
            object_energy: String::new(),
            object_energy_unit: 0,
            explosion_yield: String::new(),
            yield_unit: 2,
            distance: String::new(),
            target_area: "0.68".into(),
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
const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};

impl InverseSquarePage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.mode as u8,
            self.explosion_radius,
            self.explosion_shape.key(),
            self.object_area,
            self.object_energy,
            self.object_energy_unit,
            self.explosion_yield,
            self.yield_unit,
            self.distance,
            self.target_area
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Physics",
            "Inverse Square Law",
            "Explosion energy from an object it destroyed, or a character's durability from their distance to an explosion.",
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (CalcMode::ExplosionEnergy, "Explosion energy"),
            (CalcMode::Durability, "Durability"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.mode);
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;
        let energy_unit_items: Vec<(usize, &str)> = ENERGY_UNITS
            .iter()
            .enumerate()
            .map(|(i, (_, l, _))| (i, *l))
            .collect();

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(res) = &result {
                        let label = match self.mode {
                            CalcMode::ExplosionEnergy => "Attack Potency",
                            CalcMode::Durability => "Durability",
                        };
                        tier_display(ui, theme, label, &res.tier);
                        ui.add_space(8.0);
                        let mut rows: Vec<(&str, String)> = vec![
                            ("Joules", fmt(res.energy)),
                            ("Megajoules", fmt(res.tnt.megajoules)),
                            ("Tons of TNT", fmt(res.tnt.tons_of_tnt)),
                            ("Kilotons", fmt(res.tnt.kilotons_of_tnt)),
                            ("Megatons", fmt(res.tnt.megatons_of_tnt)),
                            ("Gigatons", fmt(res.tnt.gigatons_of_tnt)),
                            ("Teratons", fmt(res.tnt.teratons_of_tnt)),
                            ("Petatons", fmt(res.tnt.petatons_of_tnt)),
                            ("Exatons", fmt(res.tnt.exatons_of_tnt)),
                        ];
                        if let Some(intensity) = res.intensity {
                            rows.push((
                                "Intensity at distance",
                                format!("{} J/m²", fmt(intensity)),
                            ));
                        }
                        results_grid(ui, theme, &rows);
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.mode {
                    CalcMode::ExplosionEnergy => {
                        ui.label(
                            egui::RichText::new("Explosion shape")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        let shape_items = [
                            (ExplosionShape::Hemisphere, "Hemisphere (ground)"),
                            (ExplosionShape::Sphere, "Sphere (air)"),
                        ];
                        ui::select(
                            ui,
                            "inverse-square-shape",
                            &mut self.explosion_shape,
                            &shape_items,
                        );
                        ui.label(
                            egui::RichText::new(
                                "Ground explosions are hemispheres, mid-air ones are spheres.",
                            )
                            .size(12.0)
                            .color(theme.text_muted),
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.explosion_radius,
                            "Explosion radius (m)",
                            "Radius of the explosion",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.object_area,
                            "Object surface area (m²)",
                            "Area of the destroyed object",
                            POSITIVE,
                            show_errors,
                            None,
                            Some("Cross-sectional area facing the explosion."),
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.object_energy,
                            "Energy to destroy the object",
                            "Energy required",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            Some("For example, the vaporization energy of the object."),
                        );
                        ui.label(
                            egui::RichText::new("Energy unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(
                            ui,
                            "inverse-object-energy-unit",
                            &mut self.object_energy_unit,
                            &energy_unit_items,
                        );
                    }
                    CalcMode::Durability => {
                        number_field(
                            ui,
                            theme,
                            &mut self.explosion_yield,
                            "Explosion yield",
                            "Total yield",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Yield unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        ui::select(
                            ui,
                            "inverse-yield-unit",
                            &mut self.yield_unit,
                            &energy_unit_items,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.distance,
                            "Distance from epicenter (m)",
                            "Distance from the explosion",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.target_area,
                            "Target cross-section area (m²)",
                            "0.68 for a human",
                            POSITIVE,
                            show_errors,
                            None,
                            Some("A human is about 0.68 m², facing the explosion."),
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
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

    fn compute(&self) -> Option<(InverseSquareResult, wiki::WikiExportData)> {
        if self.mode == CalcMode::ExplosionEnergy {
            let r = read_number(&self.explosion_radius, POSITIVE).ok()?;
            let obj_area = read_number(&self.object_area, POSITIVE).ok()?;
            let obj_energy = read_number(&self.object_energy, NON_NEGATIVE).ok()?;
            let explosion_area = match self.explosion_shape {
                ExplosionShape::Sphere => 4.0 * std::f64::consts::PI * r * r,
                ExplosionShape::Hemisphere => 2.0 * std::f64::consts::PI * r * r,
            };
            let total_energy =
                (explosion_area / obj_area) * to_joules(obj_energy, self.object_energy_unit);
            let unit_key = ENERGY_UNITS
                .get(self.object_energy_unit)
                .map(|u| u.0)
                .unwrap_or("joules")
                .to_string();
            let export =
                wiki::generate_inverse_square_explosion_steps(wiki::ExplosionEnergyInput {
                    explosion_radius: r,
                    explosion_shape: match self.explosion_shape {
                        ExplosionShape::Sphere => wiki::ExplosionShape::Sphere,
                        ExplosionShape::Hemisphere => wiki::ExplosionShape::Hemisphere,
                    },
                    object_area: obj_area,
                    object_energy: obj_energy,
                    object_energy_unit: unit_key,
                });
            return Some((
                InverseSquareResult {
                    energy: total_energy,
                    tier: get_tier_from_joules(total_energy).unwrap_or_else(|| "—".into()),
                    tnt: joules_to_tnt(total_energy),
                    intensity: None,
                },
                export,
            ));
        }
        let yield_value = read_number(&self.explosion_yield, NON_NEGATIVE).ok()?;
        let dist = read_number(&self.distance, POSITIVE).ok()?;
        let area = read_number(&self.target_area, POSITIVE).ok()?;
        let yield_joules = to_joules(yield_value, self.yield_unit);
        let intensity = yield_joules / (4.0 * std::f64::consts::PI * dist * dist);
        let energy_hit = intensity * area;
        let unit_key = ENERGY_UNITS
            .get(self.yield_unit)
            .map(|u| u.0)
            .unwrap_or("joules")
            .to_string();
        let export = wiki::generate_inverse_square_durability_steps(wiki::DurabilityInput {
            explosion_yield: yield_value,
            yield_unit: unit_key,
            distance: dist,
            target_area: area,
        });
        Some((
            InverseSquareResult {
                energy: energy_hit,
                tier: get_tier_from_joules(energy_hit).unwrap_or_else(|| "—".into()),
                tnt: joules_to_tnt(energy_hit),
                intensity: Some(intensity),
            },
            export,
        ))
    }
}
