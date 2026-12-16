//! Gravitational Binding Energy page (port of `src/pages/GBE.tsx`).

use crate::format::{fmt, read_number, NumericRead, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::formulas::gbe::{
    calculate_gbe_polytropic, calculate_gbe_prem_default, calculate_gbe_uniform,
    calculate_gbe_with_prem, PREM_EARTH_LAYERS, PREM_NUM_STEPS,
};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyType {
    Planet,
    Star,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DensityMethod {
    Uniform,
    Prem,
}

#[derive(Clone, Copy)]
struct BodyPreset {
    name: &'static str,
    mass: f64,
    radius: f64,
    n: Option<f64>,
    supports_prem: bool,
}

const PLANET_PRESETS: &[BodyPreset] = &[
    BodyPreset {
        name: "Custom",
        mass: 0.0,
        radius: 0.0,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Moon",
        mass: 7.342e22,
        radius: 1.7374e6,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Mars",
        mass: 6.4171e23,
        radius: 3.3895e6,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Earth",
        mass: 5.972e24,
        radius: 6.371e6,
        n: None,
        supports_prem: true,
    },
    BodyPreset {
        name: "Neptune",
        mass: 1.024e26,
        radius: 2.4622e7,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Uranus",
        mass: 8.681e25,
        radius: 2.5362e7,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Saturn",
        mass: 5.683e26,
        radius: 5.8232e7,
        n: None,
        supports_prem: false,
    },
    BodyPreset {
        name: "Jupiter",
        mass: 1.898e27,
        radius: 6.9911e7,
        n: None,
        supports_prem: false,
    },
];

const STAR_PRESETS: &[BodyPreset] = &[
    BodyPreset {
        name: "Custom",
        mass: 0.0,
        radius: 0.0,
        n: Some(3.0),
        supports_prem: false,
    },
    BodyPreset {
        name: "Sun",
        mass: 1.989e30,
        radius: 6.96e8,
        n: Some(3.0),
        supports_prem: false,
    },
    BodyPreset {
        name: "Proxima Centauri (Red Dwarf)",
        mass: 2.446e29,
        radius: 1.07e8,
        n: Some(1.5),
        supports_prem: false,
    },
    BodyPreset {
        name: "Sirius A",
        mass: 4.137e30,
        radius: 1.19e9,
        n: Some(3.0),
        supports_prem: false,
    },
    BodyPreset {
        name: "Vega",
        mass: 4.257e30,
        radius: 1.643e9,
        n: Some(3.0),
        supports_prem: false,
    },
    BodyPreset {
        name: "Rigel (Blue Supergiant)",
        mass: 4.574e31,
        radius: 5.425e10,
        n: Some(3.0),
        supports_prem: false,
    },
    BodyPreset {
        name: "Betelgeuse (Red Supergiant)",
        mass: 3.28e31,
        radius: 6.17e11,
        n: Some(3.0),
        supports_prem: false,
    },
];

#[derive(Clone)]
struct GbeResult {
    gbe: f64,
    tnt: JoulesToTnt,
    tier: String,
    method: String,
}

pub struct GbePage {
    body_type: BodyType,
    selected_preset: String,
    density_method: DensityMethod,
    mass: String,
    mass_exp: String,
    radius: String,
    radius_exp: String,
    polytropic_idx: String,
    calc: CalcState<GbeResult>,
}

impl Default for GbePage {
    fn default() -> Self {
        Self {
            body_type: BodyType::Planet,
            selected_preset: "Custom".into(),
            density_method: DensityMethod::Uniform,
            mass: String::new(),
            mass_exp: String::new(),
            radius: String::new(),
            radius_exp: String::new(),
            polytropic_idx: "3".into(),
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
const POLYTROPIC_RULES: NumericRules = NumericRules {
    min: Some(0.0),
    max: Some(5.0),
    exclusive_min: false,
    exclusive_max: true,
};

fn read_scientific(mantissa: &str, exponent: &str, rules: NumericRules) -> NumericRead {
    let m = match read_number(mantissa, rules) {
        NumericRead::Ok(v) => v,
        err => return err,
    };
    let e = if exponent.trim().is_empty() {
        0.0
    } else {
        match read_number(exponent, NumericRules::NONE) {
            NumericRead::Ok(v) => v,
            NumericRead::Err(_) => f64::NAN,
        }
    };
    let value = m * 10f64.powf(e);
    if value.is_finite() {
        NumericRead::Ok(value)
    } else {
        NumericRead::Err("Enter a valid number.".into())
    }
}

fn to_si(mantissa: &str, exponent: &str) -> f64 {
    let m: f64 = mantissa.trim().parse().unwrap_or(f64::NAN);
    if !m.is_finite() {
        return f64::NAN;
    }
    if exponent.trim().is_empty() {
        return m;
    }
    let e: f64 = exponent.trim().parse().unwrap_or(f64::NAN);
    m * 10f64.powf(e)
}

fn is_close_to(value: f64, target: f64) -> bool {
    value.is_finite() && (value - target).abs() <= target.abs() * 1e-9
}

impl GbePage {
    fn active_presets(&self) -> &'static [BodyPreset] {
        match self.body_type {
            BodyType::Planet => PLANET_PRESETS,
            BodyType::Star => STAR_PRESETS,
        }
    }

    fn current_preset(&self) -> Option<BodyPreset> {
        self.active_presets()
            .iter()
            .copied()
            .find(|p| p.name == self.selected_preset)
    }

    fn preset_intact(&self) -> bool {
        match self.current_preset() {
            Some(p) if p.name != "Custom" => {
                is_close_to(to_si(&self.mass, &self.mass_exp), p.mass)
                    && is_close_to(to_si(&self.radius, &self.radius_exp), p.radius)
            }
            _ => false,
        }
    }

    fn prem_available(&self) -> bool {
        self.body_type == BodyType::Planet
            && self
                .current_preset()
                .map(|p| p.supports_prem)
                .unwrap_or(false)
            && self.preset_intact()
    }

    fn effective_density(&self) -> DensityMethod {
        if self.density_method == DensityMethod::Prem && self.prem_available() {
            DensityMethod::Prem
        } else {
            DensityMethod::Uniform
        }
    }

    fn handle_preset_change(&mut self, preset_name: &str) {
        self.selected_preset = preset_name.to_string();
        let preset = self
            .active_presets()
            .iter()
            .copied()
            .find(|p| p.name == preset_name);
        if let Some(p) = preset {
            if p.name != "Custom" {
                let mass_exp = p.mass.log10().floor();
                let mass_mantissa = p.mass / 10f64.powf(mass_exp);
                let radius_exp = p.radius.log10().floor();
                let radius_mantissa = p.radius / 10f64.powf(radius_exp);
                self.mass = format!("{mass_mantissa:.4}");
                self.mass_exp = format!("{}", mass_exp as i64);
                self.radius = format!("{radius_mantissa:.4}");
                self.radius_exp = format!("{}", radius_exp as i64);
                if self.body_type == BodyType::Star {
                    if let Some(n) = p.n {
                        self.polytropic_idx = format!("{n}");
                    }
                }
                self.density_method = if p.supports_prem {
                    DensityMethod::Prem
                } else {
                    DensityMethod::Uniform
                };
            }
        }
    }

    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            self.body_type as u8,
            self.selected_preset,
            self.density_method as u8,
            self.mass,
            self.mass_exp,
            self.radius,
            self.radius_exp,
            self.polytropic_idx
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Destruction",
            "Gravitational Binding Energy",
            "The energy needed to disassemble a celestial body against its own gravity.",
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (BodyType::Planet, "Planet / moon"),
            (BodyType::Star, "Star"),
        ];
        let mut selected_body = self.body_type;
        if ui::tabs(ui, theme, &tabs, &mut selected_body) {
            self.body_type = selected_body;
            self.selected_preset = "Custom".into();
            self.mass.clear();
            self.mass_exp.clear();
            self.radius.clear();
            self.radius_exp.clear();
            self.density_method = DensityMethod::Uniform;
            if self.body_type == BodyType::Star {
                self.polytropic_idx = "3".into();
            }
        }
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let effective_density = self.effective_density();
        let prem_available = self.prem_available();
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(res) = &result {
                        tier_display(ui, theme, "Attack Potency", &res.tier);
                        ui.add_space(8.0);
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("GBE", format!("{} J", fmt(res.gbe))),
                                ("Method", res.method.clone()),
                                ("Megatons", fmt(res.tnt.megatons_of_tnt)),
                                ("Gigatons", fmt(res.tnt.gigatons_of_tnt)),
                                ("Teratons", fmt(res.tnt.teratons_of_tnt)),
                                ("Petatons", fmt(res.tnt.petatons_of_tnt)),
                                ("Exatons", fmt(res.tnt.exatons_of_tnt)),
                                ("Foe (10⁴⁴ J)", fmt(res.tnt.foe)),
                            ],
                        );
                        if effective_density == DensityMethod::Prem {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("PREM reference: 2.487 × 10³² J for Earth (11 density layers, inner core to ocean).").size(12.0).color(theme.text_muted));
                        }
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                ui.label(
                    egui::RichText::new("Preset body")
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                );
                let preset_items: Vec<(String, &str)> = self
                    .active_presets()
                    .iter()
                    .map(|p| (p.name.to_string(), p.name))
                    .collect();
                let mut selected = self.selected_preset.clone();
                egui::ComboBox::from_id_salt("gbe-preset")
                    .selected_text(selected.clone())
                    .width(ui.available_width().min(540.0))
                    .show_ui(ui, |ui| {
                        for (value, label) in &preset_items {
                            if ui
                                .selectable_value(&mut selected, value.clone(), *label)
                                .changed()
                            {
                                self.handle_preset_change(value);
                            }
                        }
                    });

                if self.body_type == BodyType::Planet {
                    ui.label(
                        egui::RichText::new("Density model")
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.horizontal(|ui| {
                        let uniform = effective_density == DensityMethod::Uniform;
                        if ui.selectable_label(uniform, "Uniform density").clicked() {
                            self.density_method = DensityMethod::Uniform;
                        }
                        let prem_btn = ui.add_enabled(
                            prem_available,
                            egui::Button::new("PREM model")
                                .selected(effective_density == DensityMethod::Prem),
                        );
                        if prem_btn.clicked() {
                            self.density_method = DensityMethod::Prem;
                        }
                    });
                    let mut hint = if effective_density == DensityMethod::Uniform {
                        "Assumes the same density throughout. About 2.24 × 10³² J for Earth."
                            .to_string()
                    } else {
                        "Uses the 11-layer PREM density profile. About 2.49 × 10³² J for Earth."
                            .to_string()
                    };
                    if self.density_method == DensityMethod::Prem && !prem_available {
                        hint.push_str(
                            " PREM needs the unmodified Earth preset, so uniform density is used.",
                        );
                    }
                    ui.label(egui::RichText::new(hint).size(12.0).color(theme.text_muted));
                }

                number_field(
                    ui,
                    theme,
                    &mut self.mass,
                    "Mass (kg), scientific notation",
                    "e.g. 5.972",
                    POSITIVE,
                    show_errors,
                    None,
                    None,
                );
                ui::text_field(
                    ui,
                    theme,
                    &mut self.mass_exp,
                    "Mass ×10^ (power of ten)",
                    "24",
                );
                number_field(
                    ui,
                    theme,
                    &mut self.radius,
                    "Radius (m), scientific notation",
                    "e.g. 6.371",
                    POSITIVE,
                    show_errors,
                    None,
                    None,
                );
                ui::text_field(
                    ui,
                    theme,
                    &mut self.radius_exp,
                    "Radius ×10^ (power of ten)",
                    "6",
                );

                if self.body_type == BodyType::Star {
                    number_field(
                        ui,
                        theme,
                        &mut self.polytropic_idx,
                        "Polytropic index n",
                        "3",
                        POLYTROPIC_RULES,
                        show_errors,
                        None,
                        Some("Usually 3.0 for radiative (Sun-like) stars, 1.5 for convective stars such as red dwarfs. Must be below 5."),
                    );
                }

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                let formula = match self.body_type {
                    BodyType::Planet => {
                        if effective_density == DensityMethod::Prem {
                            "Formula (PREM)\nM(r) = 4π ∫₀ʳ ρ(r′) r′² dr′  ·  U = 4πG ∫₀ᴿ ρ(r) M(r) r dr"
                        } else {
                            "Formula (uniform)\nGBE = 3GM² / 5R"
                        }
                    }
                    BodyType::Star => "Formula (polytropic)\nGBE = 3GM² / R(5 − n)",
                };
                ui::info_box(
                    ui,
                    theme,
                    &format!(
                        "{formula}\nG = 6.674 × 10⁻¹¹ N·m²/kg²{}",
                        if self.body_type == BodyType::Star {
                            ", n = polytropic index"
                        } else {
                            ""
                        }
                    ),
                );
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

    fn compute(&self) -> Result<(GbeResult, wiki::WikiExportData), ()> {
        let mass_value = read_scientific(&self.mass, &self.mass_exp, POSITIVE)
            .ok()
            .ok_or(())?;
        let radius_value = read_scientific(&self.radius, &self.radius_exp, POSITIVE)
            .ok()
            .ok_or(())?;
        let preset_name = if self.selected_preset != "Custom" {
            Some(self.selected_preset.as_str())
        } else {
            None
        };
        let (gbe, method, export) = match self.body_type {
            BodyType::Planet => {
                if self.effective_density() == DensityMethod::Prem {
                    let gbe =
                        calculate_gbe_with_prem(radius_value, &PREM_EARTH_LAYERS, PREM_NUM_STEPS)
                            .unwrap_or_else(|_| calculate_gbe_prem_default());
                    (gbe, "PREM".to_string(), wiki::generate_gbe_prem_steps(gbe))
                } else {
                    let gbe = calculate_gbe_uniform(mass_value, radius_value);
                    (
                        gbe,
                        "Uniform".to_string(),
                        wiki::generate_gbe_uniform_steps(mass_value, radius_value, preset_name),
                    )
                }
            }
            BodyType::Star => {
                let n = read_number(&self.polytropic_idx, POLYTROPIC_RULES)
                    .ok()
                    .ok_or(())?;
                let gbe = calculate_gbe_polytropic(mass_value, radius_value, n).map_err(|_| ())?;
                (
                    gbe,
                    format!("Polytropic (n={n})"),
                    wiki::generate_gbe_polytropic_steps(mass_value, radius_value, n, preset_name),
                )
            }
        };
        Ok((
            GbeResult {
                gbe,
                tnt: joules_to_tnt(gbe),
                tier: get_tier_from_joules(gbe).unwrap_or_else(|| "—".into()),
                method,
            },
            export,
        ))
    }
}
