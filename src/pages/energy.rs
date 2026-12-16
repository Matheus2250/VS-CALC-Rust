//! Energy calculator page (port of `src/pages/Energy.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{
    joules_to_tnt, kinetic_energy, mass_energy, omnidirectional_case,
    omnidirectional_kinetic_energy, omnidirectional_relativistic_kinetic_energy,
    orbital_potential_energy, potential_energy_default, relativistic_kinetic_energy,
    rotational_kinetic_energy, JoulesToTnt, OmnidirectionalKEMode, OMNIDIRECTIONAL_KE_CASE_OPTIONS,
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
enum EnergyCalcType {
    MassEnergy,
    Kinetic,
    Rotational,
    Potential,
    Relativistic,
    Omnidirectional,
    OrbitalPotential,
}

const OPTIONS: &[(EnergyCalcType, &str)] = &[
    (EnergyCalcType::MassEnergy, "Mass-Energy"),
    (EnergyCalcType::Kinetic, "Kinetic Energy"),
    (EnergyCalcType::Rotational, "Rotational KE"),
    (EnergyCalcType::Potential, "Potential Energy"),
    (EnergyCalcType::Relativistic, "Relativistic"),
    (EnergyCalcType::Omnidirectional, "Omnidirectional KE"),
    (EnergyCalcType::OrbitalPotential, "Orbital Potential"),
];

fn option_info(t: EnergyCalcType) -> (&'static str, &'static str) {
    match t {
        EnergyCalcType::MassEnergy => ("Convert mass directly to energy with E = mc^2", "E = mc^2"),
        EnergyCalcType::Kinetic => (
            "Calculate the kinetic energy of a moving object",
            "KE = ½mv²",
        ),
        EnergyCalcType::Rotational => (
            "Calculate rotational kinetic energy from inertia and angular velocity",
            "KE = ½Iω²",
        ),
        EnergyCalcType::Potential => ("Calculate gravitational potential energy", "PE = mgh"),
        EnergyCalcType::Relativistic => {
            ("For speeds close to the speed of light", "KE = (γ - 1)mc²")
        }
        EnergyCalcType::Omnidirectional => (
            "2D/3D expansion or dispersing kinetic energy (classical and relativistic cases)",
            "KE = k * m * v^2 (auto uses relativistic version when v >= 0.1c)",
        ),
        EnergyCalcType::OrbitalPotential => (
            "Gravitational PE at large distances",
            "Ep = |GMm/r1 - GMm/r2|",
        ),
    }
}

const MIN_RELATIVISTIC_SPEED: f64 = 29_979_245.8; // 10% speed of light
const SPEED_OF_LIGHT: f64 = 299_792_458.0;
const KINETIC_LIMIT_ERROR: &str =
    "Velocity exceeds 0.1c. Use the Relativistic tab for speeds this high.";
const LIGHT_SPEED_ERROR: &str = "Velocity must be below the speed of light (299,792,458 m/s).";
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

pub struct EnergyPage {
    calc_type: EnergyCalcType,
    mass: String,
    velocity: String,
    moment_of_inertia: String,
    angular_velocity: String,
    height: String,
    r1: String,
    r2: String,
    planet_mass: String,
    omnidirectional_mode: OmnidirectionalKEMode,
    calc: CalcState<JoulesToTnt>,
}

impl Default for EnergyPage {
    fn default() -> Self {
        Self {
            calc_type: EnergyCalcType::MassEnergy,
            mass: String::new(),
            velocity: String::new(),
            moment_of_inertia: String::new(),
            angular_velocity: String::new(),
            height: String::new(),
            r1: String::new(),
            r2: String::new(),
            planet_mass: "5.972e24".to_string(),
            omnidirectional_mode: OmnidirectionalKEMode::D2Expansion,
            calc: CalcState::new(),
        }
    }
}

impl EnergyPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.calc_type as u8,
            self.mass,
            self.velocity,
            self.moment_of_inertia,
            self.angular_velocity,
            self.height,
            self.r1,
            self.r2,
            self.planet_mass,
            self.omnidirectional_mode.key(),
            0
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let (description, formula) = option_info(self.calc_type);
        if ui::calculator_header(
            ui,
            theme,
            "Energy",
            "Mass, Kinetic & Potential Energy",
            description,
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        if ui::tabs(ui, theme, OPTIONS, &mut self.calc_type) {}
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());

        let typed_velocity: f64 = self.velocity.trim().parse().unwrap_or(f64::NAN);
        let kinetic_too_fast = typed_velocity > MIN_RELATIVISTIC_SPEED;
        let exceeds_light_speed = typed_velocity >= SPEED_OF_LIGHT;
        let is_relativistic_branch =
            !typed_velocity.is_nan() && typed_velocity >= MIN_RELATIVISTIC_SPEED;

        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(tnt) = &result {
                        let tier =
                            get_tier_from_joules(tnt.joules).unwrap_or_else(|| "—".to_string());
                        tier_display(ui, theme, "Attack Potency", &tier);
                        ui.add_space(8.0);
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("Joules", fmt(tnt.joules)),
                                ("Megajoules", fmt(tnt.megajoules)),
                                ("Gigajoules", fmt(tnt.gigajoules)),
                                ("Tons of TNT", fmt(tnt.tons_of_tnt)),
                                ("Kilotons", fmt(tnt.kilotons_of_tnt)),
                                ("Megatons", fmt(tnt.megatons_of_tnt)),
                            ],
                        );
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.calc_type {
                    EnergyCalcType::MassEnergy => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
                            "Mass (kg)",
                            "e.g. 1",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    EnergyCalcType::Kinetic => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
                            "Mass (kg)",
                            "e.g. 70",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.velocity,
                            "Velocity (m/s)   (Max: 29,979,245.8 m/s [0.1c])",
                            "e.g. 100",
                            NON_NEGATIVE,
                            show_errors,
                            if kinetic_too_fast {
                                Some(KINETIC_LIMIT_ERROR)
                            } else {
                                None
                            },
                            None,
                        );
                    }
                    EnergyCalcType::Relativistic => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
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
                            &mut self.velocity,
                            "Velocity (m/s) - Min: 10% c",
                            "Min: 29,979,245.8",
                            NumericRules::min(MIN_RELATIVISTIC_SPEED),
                            show_errors,
                            if exceeds_light_speed {
                                Some(LIGHT_SPEED_ERROR)
                            } else {
                                None
                            },
                            None,
                        );
                    }
                    EnergyCalcType::Rotational => {
                        number_field(
                            ui,
                            theme,
                            &mut self.moment_of_inertia,
                            "Moment of Inertia (kg·m²)",
                            "e.g. 250",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.angular_velocity,
                            "Angular Velocity (rad/s)",
                            "e.g. 40",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    EnergyCalcType::Potential => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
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
                            &mut self.height,
                            "Height (meters)",
                            "e.g. 100",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    EnergyCalcType::Omnidirectional => {
                        let selected = omnidirectional_case(self.omnidirectional_mode);
                        let branch_hint: Option<&str> =
                            if !typed_velocity.is_nan() && !exceeds_light_speed {
                                Some(if is_relativistic_branch {
                                    "Relativistic branch active (v >= 0.1c)."
                                } else {
                                    "Classical branch active (v < 0.1c)."
                                })
                            } else {
                                None
                            };
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
                            "Total Mass-Equivalent (kg)",
                            "e.g. 1000",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.velocity,
                            "Top Speed (m/s)",
                            "e.g. 500",
                            NON_NEGATIVE,
                            show_errors,
                            if exceeds_light_speed {
                                Some(LIGHT_SPEED_ERROR)
                            } else {
                                None
                            },
                            branch_hint,
                        );
                        ui.label(
                            egui::RichText::new("Omnidirectional Case")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        let items: Vec<(OmnidirectionalKEMode, &str)> =
                            OMNIDIRECTIONAL_KE_CASE_OPTIONS
                                .iter()
                                .map(|o| (o.key, o.label))
                                .collect();
                        ui::select(
                            ui,
                            "omnidirectional-case",
                            &mut self.omnidirectional_mode,
                            &items,
                        );
                        ui.label(
                            egui::RichText::new(selected.description)
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                    }
                    EnergyCalcType::OrbitalPotential => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mass,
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
                            &mut self.r1,
                            "Initial Distance r1 (meters) - From planet center",
                            "e.g. 6371000 (Earth Surface)",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.r2,
                            "Final Distance r2 (meters) - From planet center",
                            "e.g. 7000000",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.planet_mass,
                            "Planet Mass (kg) - Default: Earth",
                            "5.972e24",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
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
                Ok((tnt, export)) => self.calc.set_ok(k, tnt, Some(export)),
                Err(Some(msg)) => self.calc.set_error(k, msg),
                Err(None) => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Result<(JoulesToTnt, wiki::WikiExportData), Option<String>> {
        match self.calc_type {
            EnergyCalcType::MassEnergy => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                Ok((
                    joules_to_tnt(mass_energy(m)),
                    wiki::generate_mass_energy_steps(m),
                ))
            }
            EnergyCalcType::Kinetic => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                let v = read_number(&self.velocity, NON_NEGATIVE).ok().ok_or(None)?;
                if v > MIN_RELATIVISTIC_SPEED {
                    return Err(None);
                }
                Ok((
                    joules_to_tnt(kinetic_energy(m, v)),
                    wiki::generate_kinetic_energy_steps(m, v),
                ))
            }
            EnergyCalcType::Rotational => {
                let i = read_number(&self.moment_of_inertia, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let w = read_number(&self.angular_velocity, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                Ok((
                    joules_to_tnt(rotational_kinetic_energy(i, w)),
                    wiki::generate_rotational_energy_steps(i, w),
                ))
            }
            EnergyCalcType::Potential => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, NON_NEGATIVE).ok().ok_or(None)?;
                Ok((
                    joules_to_tnt(potential_energy_default(m, h)),
                    wiki::generate_potential_energy_steps_default(m, h),
                ))
            }
            EnergyCalcType::Relativistic => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                let v = read_number(&self.velocity, NumericRules::min(MIN_RELATIVISTIC_SPEED))
                    .ok()
                    .ok_or(None)?;
                if v >= SPEED_OF_LIGHT {
                    return Err(None);
                }
                Ok((
                    joules_to_tnt(relativistic_kinetic_energy(m, v)),
                    wiki::generate_relativistic_energy_steps(m, v),
                ))
            }
            EnergyCalcType::Omnidirectional => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                let v = read_number(&self.velocity, NON_NEGATIVE).ok().ok_or(None)?;
                if v >= SPEED_OF_LIGHT {
                    return Err(None);
                }
                let use_rel = v >= MIN_RELATIVISTIC_SPEED;
                let ke = if use_rel {
                    omnidirectional_relativistic_kinetic_energy(m, v, self.omnidirectional_mode)
                } else {
                    omnidirectional_kinetic_energy(m, v, self.omnidirectional_mode)
                };
                Ok((
                    joules_to_tnt(ke),
                    wiki::generate_omnidirectional_energy_steps(
                        m,
                        v,
                        self.omnidirectional_mode,
                        use_rel,
                    ),
                ))
            }
            EnergyCalcType::OrbitalPotential => {
                let m = read_number(&self.mass, NON_NEGATIVE).ok().ok_or(None)?;
                let r1 = read_number(&self.r1, POSITIVE).ok().ok_or(None)?;
                let r2 = read_number(&self.r2, POSITIVE).ok().ok_or(None)?;
                let pm = read_number(&self.planet_mass, POSITIVE).ok().ok_or(None)?;
                Ok((
                    joules_to_tnt(orbital_potential_energy(m, r1, r2, pm)),
                    wiki::generate_orbital_potential_energy_steps(m, r1, r2, pm),
                ))
            }
        }
    }
}
