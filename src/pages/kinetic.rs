//! Kinetic Impact / Meteor Impact page (port of `src/pages/KineticImpact.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, kinetic_energy, JoulesToTnt};
use crate::formulas::meteor_entry::{calculate_meteor_entry, MeteorEntryInput};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

const SPEED_PRESETS: &[(&str, f64)] = &[
    ("Custom", 0.0),
    ("Minimum Meteor Impact (11 km/s)", 11000.0),
    ("Average Meteor (17 km/s)", 17000.0),
    ("Ablation Speed Low (2 km/s)", 2000.0),
    ("Ablation Speed High (4 km/s)", 4000.0),
    ("Earth Escape Velocity (11.2 km/s)", 11200.0),
    ("Orbital Speed LEO (7.8 km/s)", 7800.0),
    ("Speed of Sound (343 m/s)", 343.0),
    ("Mach 5 (1.7 km/s)", 1715.0),
    ("Mach 10 (3.4 km/s)", 3430.0),
];

const DENSITY_PRESETS: &[(&str, f64)] = &[
    ("Custom", 0.0),
    ("Stone/Rock (2700)", 2700.0),
    ("Iron Meteor (7874)", 7874.0),
    ("Stony-Iron Meteor (5000)", 5000.0),
    ("Nickel-Iron (8000)", 8000.0),
    ("Concrete (2400)", 2400.0),
    ("Steel (7850)", 7850.0),
    ("Water/Ice (1000)", 1000.0),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputMode {
    MassVelocity,
    VolumeDensityVelocity,
}

#[derive(Clone)]
struct KineticResult {
    joules: f64,
    tnt: JoulesToTnt,
    tier: String,
    mass_kg: f64,
    velocity_ms: f64,
    entry_velocity_ms: Option<f64>,
    surface_joules: Option<f64>,
    airburst_altitude_m: Option<f64>,
}

pub struct KineticPage {
    input_mode: InputMode,
    mass: String,
    mass_unit: usize,
    radius: String,
    radius_unit: usize,
    density_idx: usize,
    custom_density: String,
    speed_idx: usize,
    custom_speed: String,
    entry_angle: String,
    calc: CalcState<KineticResult>,
}

impl Default for KineticPage {
    fn default() -> Self {
        Self {
            input_mode: InputMode::MassVelocity,
            mass: String::new(),
            mass_unit: 0,
            radius: String::new(),
            radius_unit: 0,
            density_idx: 1,
            custom_density: "2700".into(),
            speed_idx: 1,
            custom_speed: "11000".into(),
            entry_angle: "45".into(),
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
const ENTRY_ANGLE: NumericRules = NumericRules {
    min: Some(0.0),
    max: Some(90.0),
    exclusive_min: true,
    exclusive_max: false,
};
const MASS_UNITS: &[(&str, &str)] = &[("kg", "kg"), ("tons", "tons"), ("megatons", "megatons")];
const RADIUS_UNITS: &[(&str, &str)] = &[("m", "meters"), ("km", "km")];

fn format_mass(kg: f64) -> String {
    if kg >= 1e9 {
        format!("{} megatons", fmt(kg / 1e9))
    } else if kg >= 1000.0 {
        format!("{} tons", fmt(kg / 1000.0))
    } else {
        format!("{} kg", fmt(kg))
    }
}

impl KineticPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.input_mode as u8,
            self.mass,
            self.mass_unit,
            self.radius,
            self.radius_unit,
            self.density_idx,
            self.custom_density,
            self.speed_idx,
            self.custom_speed,
            self.entry_angle
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let (title, description) = match self.input_mode {
            InputMode::MassVelocity => (
                "Kinetic Impact",
                "Kinetic energy of an impact from mass and velocity.",
            ),
            InputMode::VolumeDensityVelocity => (
                "Meteor Impact",
                "Meteor impact energy using an atmospheric entry model (breakup and drag).",
            ),
        };
        if ui::calculator_header(ui, theme, "Destruction", title, description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (InputMode::MassVelocity, "Mass + velocity"),
            (InputMode::VolumeDensityVelocity, "Sphere + density"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.input_mode);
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
                        tier_display(ui, theme, "Attack Potency", &res.tier);
                        ui.add_space(8.0);
                        let mut rows: Vec<(&str, String)> =
                            vec![("Mass", format_mass(res.mass_kg))];
                        if self.input_mode == InputMode::VolumeDensityVelocity {
                            rows.push((
                                "Entry velocity",
                                format!(
                                    "{} m/s",
                                    fmt(res.entry_velocity_ms.unwrap_or(res.velocity_ms))
                                ),
                            ));
                            rows.push((
                                "Surface velocity",
                                format!("{} m/s", fmt(res.velocity_ms)),
                            ));
                            if let Some(alt) = res.airburst_altitude_m {
                                if alt > 0.0 {
                                    rows.push((
                                        "Airburst altitude",
                                        format!("{} km", fmt(alt / 1000.0)),
                                    ));
                                }
                            }
                            if let Some(surface) = res.surface_joules {
                                rows.push(("Surface KE", format!("{} J", fmt(surface))));
                            }
                        } else {
                            rows.push(("Velocity", format!("{} m/s", fmt(res.velocity_ms))));
                        }
                        let energy_label = if self.input_mode == InputMode::VolumeDensityVelocity {
                            if res.airburst_altitude_m.unwrap_or(0.0) > 0.0 {
                                "Airburst energy"
                            } else {
                                "Impact energy"
                            }
                        } else {
                            "Energy"
                        };
                        rows.push((energy_label, format!("{} J", fmt(res.joules))));
                        rows.push(("Tons of TNT", fmt(res.tnt.tons_of_tnt)));
                        rows.push(("Kilotons", fmt(res.tnt.kilotons_of_tnt)));
                        rows.push(("Megatons", fmt(res.tnt.megatons_of_tnt)));
                        results_grid(ui, theme, &rows);
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.input_mode {
                    InputMode::MassVelocity => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
                            "Mass",
                            "e.g. 1000",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Mass unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = MASS_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l))| (i, *l))
                            .collect();
                        ui::select(ui, "kinetic-mass-unit", &mut self.mass_unit, &items);
                    }
                    InputMode::VolumeDensityVelocity => {
                        number_field(
                            ui,
                            theme,
                            &mut self.radius,
                            "Meteor / object radius",
                            "e.g. 50",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Radius unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = RADIUS_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l))| (i, *l))
                            .collect();
                        ui::select(ui, "kinetic-radius-unit", &mut self.radius_unit, &items);
                        ui.label(
                            egui::RichText::new("Material density")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        let items: Vec<(usize, &str)> = DENSITY_PRESETS
                            .iter()
                            .enumerate()
                            .map(|(i, (n, _))| (i, *n))
                            .collect();
                        ui::select(ui, "kinetic-density", &mut self.density_idx, &items);
                        if DENSITY_PRESETS[self.density_idx].0 == "Custom" {
                            number_field(
                                ui,
                                theme,
                                &mut self.custom_density,
                                "Custom density (kg/m³)",
                                "",
                                POSITIVE,
                                show_errors,
                                None,
                                None,
                            );
                        }
                    }
                }
                ui.label(
                    egui::RichText::new("Impact velocity")
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                );
                let items: Vec<(usize, &str)> = SPEED_PRESETS
                    .iter()
                    .enumerate()
                    .map(|(i, (n, _))| (i, *n))
                    .collect();
                ui::select(ui, "kinetic-speed", &mut self.speed_idx, &items);
                if SPEED_PRESETS[self.speed_idx].0 == "Custom" {
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_speed,
                        "Custom velocity (m/s)",
                        "",
                        POSITIVE,
                        show_errors,
                        None,
                        None,
                    );
                }
                if self.input_mode == InputMode::VolumeDensityVelocity {
                    number_field(
                        ui,
                        theme,
                        &mut self.entry_angle,
                        "Entry angle (° from horizontal)",
                        "e.g. 45",
                        ENTRY_ANGLE,
                        show_errors,
                        None,
                        Some("Greater than 0° and at most 90°."),
                    );
                }
                ui::info_box(
                    ui,
                    theme,
                    "VS Battles Wiki meteor speeds\n• Minimum impact: 11,000 m/s (11 km/s)\n• Average meteor: 17,000 m/s (17 km/s)\n• Ablation range: 2,000–4,000 m/s",
                );

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                match self.input_mode {
                    InputMode::MassVelocity => {
                        ui::formula_display_titled(ui, theme, "Formula", "KE = ½ · m · v²", None);
                    }
                    InputMode::VolumeDensityVelocity => {
                        ui::formula_display_titled(
                            ui,
                            theme,
                            "Model",
                            "ImpactEffects entry model (Collins et al. 2005)",
                            Some("Breakup and drag give the surface velocity; KE_surface = ½ · m · v_surface². Sphere volume V = 4/3 · π · r³, mass = volume · density."),
                        );
                    }
                }
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Ok((res, export)) => self.calc.set_ok(k, res, Some(export)),
                Err(()) => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Result<(KineticResult, wiki::WikiExportData), ()> {
        let speed_preset = SPEED_PRESETS
            .get(self.speed_idx)
            .copied()
            .unwrap_or(("Custom", 0.0));
        let velocity_ms = if speed_preset.1 > 0.0 {
            speed_preset.1
        } else {
            read_number(&self.custom_speed, POSITIVE).ok().ok_or(())?
        };
        let speed_preset_name: Option<String> = if speed_preset.0 != "Custom" {
            Some(speed_preset.0.to_string())
        } else {
            None
        };

        if self.input_mode == InputMode::MassVelocity {
            let m = read_number(&self.mass, POSITIVE).ok().ok_or(())?;
            let unit = MASS_UNITS.get(self.mass_unit).map(|u| u.0).unwrap_or("kg");
            let mass_kg = match unit {
                "tons" => m * 1000.0,
                "megatons" => m * 1e9,
                _ => m,
            };
            let joules = kinetic_energy(mass_kg, velocity_ms);
            let export =
                wiki::generate_kinetic_impact_mass_steps(wiki::KineticImpactMassVelocityInput {
                    mass: mass_kg,
                    mass_unit: unit.to_string(),
                    velocity: velocity_ms,
                    velocity_preset: speed_preset_name,
                });
            return Ok((
                KineticResult {
                    joules,
                    tnt: joules_to_tnt(joules),
                    tier: get_tier_from_joules(joules).unwrap_or_else(|| "—".into()),
                    mass_kg,
                    velocity_ms,
                    entry_velocity_ms: None,
                    surface_joules: None,
                    airburst_altitude_m: None,
                },
                export,
            ));
        }

        let radius_read = read_number(&self.radius, POSITIVE).ok().ok_or(())?;
        let r_unit = RADIUS_UNITS
            .get(self.radius_unit)
            .map(|u| u.0)
            .unwrap_or("m");
        let r = if r_unit == "km" {
            radius_read * 1000.0
        } else {
            radius_read
        };
        let density_preset = DENSITY_PRESETS
            .get(self.density_idx)
            .copied()
            .unwrap_or(("Custom", 0.0));
        let density = if density_preset.0 != "Custom" {
            density_preset.1
        } else {
            read_number(&self.custom_density, POSITIVE).ok().ok_or(())?
        };
        let angle = read_number(&self.entry_angle, ENTRY_ANGLE).ok().ok_or(())?;
        let entry = calculate_meteor_entry(MeteorEntryInput {
            diameter_m: r * 2.0,
            density_kg_m3: density,
            velocity_ms,
            angle_deg_from_horizontal: angle,
        });
        let joules = entry.airblast_energy_j;
        let export = wiki::generate_kinetic_impact_sphere_steps(wiki::KineticImpactSphereInput {
            radius: radius_read,
            radius_unit: r_unit.to_string(),
            density,
            density_name: density_preset.0.to_string(),
            velocity: velocity_ms,
            velocity_preset: speed_preset_name,
            entry_angle_deg: angle,
        });
        Ok((
            KineticResult {
                joules,
                tnt: joules_to_tnt(joules),
                tier: get_tier_from_joules(joules).unwrap_or_else(|| "—".into()),
                mass_kg: entry.mass_kg,
                velocity_ms: entry.v_surface_ms,
                entry_velocity_ms: Some(velocity_ms),
                surface_joules: Some(entry.kinetic_energy_surface_j),
                airburst_altitude_m: Some(entry.airburst_altitude_m),
            },
            export,
        ))
    }
}
