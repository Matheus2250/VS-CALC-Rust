//! Thermal Energy calculator page (port of `src/pages/ThermalEnergy.tsx`).

use crate::format::{fmt, read_number, to_exponential, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::pages::{
    calculate_button, calculator_actions, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy)]
struct MaterialThermal {
    name: &'static str,
    specific_heat: f64,
    latent_fusion: Option<f64>,
    latent_vaporization: Option<f64>,
    melting_point: f64,
    boiling_point: Option<f64>,
    #[allow(dead_code)]
    density: f64,
}

const MATERIALS: &[MaterialThermal] = &[
    MaterialThermal {
        name: "Water",
        specific_heat: 4186.0,
        latent_fusion: Some(334000.0),
        latent_vaporization: Some(2264705.7),
        melting_point: 0.0,
        boiling_point: Some(100.0),
        density: 1000.0,
    },
    MaterialThermal {
        name: "Ice",
        specific_heat: 2090.0,
        latent_fusion: Some(334000.0),
        latent_vaporization: Some(2264705.7),
        melting_point: 0.0,
        boiling_point: Some(100.0),
        density: 917.0,
    },
    MaterialThermal {
        name: "Iron",
        specific_heat: 460.0,
        latent_fusion: Some(247112.54),
        latent_vaporization: Some(6213627.0),
        melting_point: 1538.0,
        boiling_point: Some(2861.0),
        density: 7874.0,
    },
    MaterialThermal {
        name: "Steel",
        specific_heat: 466.0,
        latent_fusion: Some(247000.0),
        latent_vaporization: Some(6000000.0),
        melting_point: 1510.0,
        boiling_point: Some(2750.0),
        density: 7850.0,
    },
    MaterialThermal {
        name: "Aluminum",
        specific_heat: 870.0,
        latent_fusion: Some(396567.46),
        latent_vaporization: Some(10859277.0),
        melting_point: 660.32,
        boiling_point: Some(2519.0),
        density: 2700.0,
    },
    MaterialThermal {
        name: "Copper",
        specific_heat: 390.0,
        latent_fusion: Some(206137.0),
        latent_vaporization: Some(4720692.0),
        melting_point: 1084.62,
        boiling_point: Some(2927.0),
        density: 8960.0,
    },
    MaterialThermal {
        name: "Gold",
        specific_heat: 130.0,
        latent_fusion: Some(63463.0),
        latent_vaporization: Some(1675127.0),
        melting_point: 1064.18,
        boiling_point: Some(2856.0),
        density: 19300.0,
    },
    MaterialThermal {
        name: "Silver",
        specific_heat: 230.0,
        latent_fusion: Some(104726.6),
        latent_vaporization: Some(5327260.0),
        melting_point: 962.0,
        boiling_point: Some(1950.0),
        density: 10490.0,
    },
    MaterialThermal {
        name: "Titanium",
        specific_heat: 470.0,
        latent_fusion: Some(390666.0),
        latent_vaporization: Some(8878768.0),
        melting_point: 1668.0,
        boiling_point: Some(3287.0),
        density: 4506.0,
    },
    MaterialThermal {
        name: "Granite",
        specific_heat: 821.46,
        latent_fusion: Some(947657.98),
        latent_vaporization: Some(6077872.0),
        melting_point: 1215.0,
        boiling_point: Some(2500.0),
        density: 2750.0,
    },
    MaterialThermal {
        name: "Human Body",
        specific_heat: 3470.0,
        latent_fusion: None,
        latent_vaporization: Some(2260000.0),
        melting_point: 0.0,
        boiling_point: Some(100.0),
        density: 1010.0,
    },
    MaterialThermal {
        name: "Custom (Free Input)",
        specific_heat: 0.0,
        latent_fusion: Some(0.0),
        latent_vaporization: Some(0.0),
        melting_point: 0.0,
        boiling_point: Some(0.0),
        density: 0.0,
    },
];

const CUSTOM_INDEX: usize = MATERIALS.len() - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThermalProcess {
    Heating,
    Melting,
    FullVaporization,
}

const PROCESS_OPTIONS: &[(ThermalProcess, &str)] = &[
    (ThermalProcess::Heating, "Heating only"),
    (ThermalProcess::Melting, "Heat and melt"),
    (
        ThermalProcess::FullVaporization,
        "Full vaporization (from the start temperature)",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum MassUnit {
    Kg,
    G,
    Tons,
}

impl MassUnit {
    fn key(self) -> &'static str {
        match self {
            MassUnit::Kg => "kg",
            MassUnit::G => "g",
            MassUnit::Tons => "tons",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CustomUnit {
    JCc,
    Jkg,
}

impl CustomUnit {
    fn key(self) -> &'static str {
        match self {
            CustomUnit::JCc => "j_cc",
            CustomUnit::Jkg => "j_kg",
        }
    }
}

#[derive(Clone)]
pub struct ThermalResult {
    joules: f64,
    tnt: JoulesToTnt,
    tier: String,
    breakdown: Vec<String>,
}

pub struct ThermalPage {
    material_idx: usize,
    process: ThermalProcess,
    mass: String,
    mass_unit: MassUnit,
    start_temp: String,
    end_temp: String,
    custom_val: String,
    custom_unit: CustomUnit,
    custom_amount: String,
    calc: CalcState<ThermalResult>,
}

impl Default for ThermalPage {
    fn default() -> Self {
        Self {
            material_idx: 0,
            process: ThermalProcess::Heating,
            mass: String::new(),
            mass_unit: MassUnit::Kg,
            start_temp: "20".into(),
            end_temp: "100".into(),
            custom_val: String::new(),
            custom_unit: CustomUnit::JCc,
            custom_amount: String::new(),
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
const POSITIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: true,
    exclusive_max: false,
};

fn group_locale_integer(digits: &str) -> String {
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

/// JS `Number.prototype.toLocaleString('en-US')` for the material constants:
/// comma grouping and up to 3 fractional digits with trailing zeros removed.
fn format_locale_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "∞".to_string()
        } else {
            "-∞".to_string()
        };
    }
    let negative = value < 0.0;
    let rounded = (value.abs() * 1000.0 + 0.5).floor() / 1000.0;
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    let grouped = match text.split_once('.') {
        Some((int_part, frac)) => format!("{}.{}", group_locale_integer(int_part), frac),
        None => group_locale_integer(&text),
    };
    if negative && rounded != 0.0 {
        format!("-{grouped}")
    } else {
        grouped
    }
}

impl ThermalPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.material_idx,
            self.process as u8,
            self.mass,
            self.mass_unit.key(),
            self.start_temp,
            self.end_temp,
            self.custom_val,
            self.custom_unit.key(),
            self.custom_amount,
            0
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Energy",
            "Thermal Energy",
            "Energy to heat, melt or vaporize a material.",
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
        let mat = MATERIALS[self.material_idx];
        let is_custom = self.material_idx == CUSTOM_INDEX;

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
                                ("Total energy", format!("{} J", fmt(res.joules))),
                                ("Megajoules", fmt(res.tnt.megajoules)),
                                ("Tons of TNT", fmt(res.tnt.tons_of_tnt)),
                                ("Kilotons", fmt(res.tnt.kilotons_of_tnt)),
                            ],
                        );
                        ui.add_space(8.0);
                        ui::h3(ui, theme, "Energy breakdown");
                        for line in &res.breakdown {
                            ui.label(
                                egui::RichText::new(format!("• {line}"))
                                    .size(13.0)
                                    .color(theme.text_primary),
                            );
                        }
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                ui.label(
                    egui::RichText::new("Material")
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                );
                let mat_items: Vec<(usize, &str)> = MATERIALS
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.name))
                    .collect();
                ui::select(ui, "thermal-material", &mut self.material_idx, &mat_items);

                if is_custom {
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_val,
                        "Destruction value",
                        "Value",
                        NON_NEGATIVE,
                        show_errors,
                        None,
                        None,
                    );
                    ui.label(
                        egui::RichText::new("Custom unit")
                            .size(12.0)
                            .color(theme.text_muted),
                    );
                    let unit_items = [
                        (CustomUnit::JCc, "J/cc (joules per cm³)"),
                        (CustomUnit::Jkg, "J/kg (joules per kg)"),
                    ];
                    ui::select(
                        ui,
                        "thermal-custom-unit",
                        &mut self.custom_unit,
                        &unit_items,
                    );
                    let (label, ph) = if self.custom_unit == CustomUnit::JCc {
                        ("Volume (cm³)", "e.g. 500")
                    } else {
                        ("Mass (kg)", "e.g. 70")
                    };
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_amount,
                        label,
                        ph,
                        NON_NEGATIVE,
                        show_errors,
                        None,
                        None,
                    );
                } else {
                    ui.label(
                        egui::RichText::new("Process")
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui::select(ui, "thermal-process", &mut self.process, PROCESS_OPTIONS);
                    number_field(
                        ui,
                        theme,
                        &mut self.mass,
                        "Mass",
                        "e.g. 70",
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
                    let unit_items = [
                        (MassUnit::G, "grams"),
                        (MassUnit::Kg, "kg"),
                        (MassUnit::Tons, "tons"),
                    ];
                    ui::select(ui, "thermal-mass-unit", &mut self.mass_unit, &unit_items);
                    number_field(
                        ui,
                        theme,
                        &mut self.start_temp,
                        "Starting temperature (°C)",
                        "20",
                        NumericRules::NONE,
                        show_errors,
                        None,
                        None,
                    );
                    if self.process == ThermalProcess::Heating {
                        number_field(
                            ui,
                            theme,
                            &mut self.end_temp,
                            "End temperature (°C)",
                            "100",
                            NumericRules::NONE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    let fusion = mat
                        .latent_fusion
                        .map(format_locale_number)
                        .unwrap_or_else(|| "N/A".to_string());
                    let boiling = mat
                        .boiling_point
                        .map(|b| format!("{b}"))
                        .unwrap_or_else(|| "N/A".to_string());
                    ui::info_box(
                        ui,
                        theme,
                        &format!(
                            "Material properties\nSpecific heat: {} J/(kg·K)\nMelting point: {} °C\nLatent heat of fusion: {} J/kg\nBoiling point: {} °C",
                            mat.specific_heat, mat.melting_point, fusion, boiling
                        ),
                    );
                }

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                ui::formula_display_titled(
                    ui,
                    theme,
                    "Formulas",
                    "Heating: E = m · c · ΔT  ·  State change: E = m · L",
                    None,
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

    fn compute(&self) -> Result<(ThermalResult, wiki::WikiExportData), ()> {
        let mat = MATERIALS[self.material_idx];
        if self.material_idx == CUSTOM_INDEX {
            let val = read_number(&self.custom_val, NON_NEGATIVE).ok().ok_or(())?;
            let amt = read_number(&self.custom_amount, NON_NEGATIVE)
                .ok()
                .ok_or(())?;
            let total = val * amt;
            let msg = if self.custom_unit == CustomUnit::JCc {
                format!(
                    "Custom: {} J/cc × {} cm³ = {} J",
                    val,
                    amt,
                    to_exponential(total, 4)
                )
            } else {
                format!(
                    "Custom: {} J/kg × {} kg = {} J",
                    val,
                    amt,
                    to_exponential(total, 4)
                )
            };
            let export = wiki::generate_thermal_custom_steps(wiki::CustomThermalInput {
                value: val,
                unit: match self.custom_unit {
                    CustomUnit::JCc => wiki::ThermalCustomUnit::JCc,
                    CustomUnit::Jkg => wiki::ThermalCustomUnit::JKg,
                },
                amount: amt,
            });
            return Ok((
                ThermalResult {
                    joules: total,
                    tnt: joules_to_tnt(total),
                    tier: get_tier_from_joules(total).unwrap_or_else(|| "—".into()),
                    breakdown: vec![msg],
                },
                export,
            ));
        }

        let mass_read = read_number(&self.mass, POSITIVE).ok().ok_or(())?;
        let start_read = read_number(&self.start_temp, NumericRules::NONE)
            .ok()
            .ok_or(())?;
        let mass = match self.mass_unit {
            MassUnit::G => mass_read / 1000.0,
            MassUnit::Tons => mass_read * 1000.0,
            MassUnit::Kg => mass_read,
        };
        let t1 = start_read;
        let mut breakdown = Vec::new();
        let mut total_energy = 0.0;
        let export;

        match self.process {
            ThermalProcess::Heating => {
                let t2 = read_number(&self.end_temp, NumericRules::NONE)
                    .ok()
                    .ok_or(())?;
                let delta_t = t2 - t1;
                total_energy = mass * mat.specific_heat * delta_t;
                breakdown.push(format!(
                    "Heating: {:.2} kg × {} J/(kg·K) × {}°C = {} J",
                    mass,
                    mat.specific_heat,
                    delta_t,
                    to_exponential(total_energy, 4)
                ));
                export = wiki::generate_thermal_heating_steps(wiki::ThermalHeatingInput {
                    mass,
                    mass_unit: self.mass_unit.key().to_string(),
                    specific_heat: mat.specific_heat,
                    start_temp: t1,
                    end_temp: t2,
                    material_name: mat.name.to_string(),
                });
            }
            ThermalProcess::Melting => {
                if t1 <= mat.melting_point {
                    let heating = mass * mat.specific_heat * (mat.melting_point - t1);
                    total_energy += heating;
                    breakdown.push(format!(
                        "Heating to {}°C: {} J",
                        mat.melting_point,
                        to_exponential(heating, 4)
                    ));
                    if let Some(lf) = mat.latent_fusion {
                        if lf != 0.0 {
                            let fusion = mass * lf;
                            total_energy += fusion;
                            breakdown.push(format!(
                                "Melting (Latent Heat): {} J",
                                to_exponential(fusion, 4)
                            ));
                        }
                    }
                } else {
                    breakdown.push(
                        "Already above the melting point: no fusion energy is added.".to_string(),
                    );
                }
                export = wiki::generate_thermal_melting_steps(wiki::ThermalMeltingInput {
                    mass,
                    mass_unit: self.mass_unit.key().to_string(),
                    specific_heat: mat.specific_heat,
                    latent_fusion: mat.latent_fusion.unwrap_or(0.0),
                    start_temp: t1,
                    melting_point: mat.melting_point,
                    material_name: mat.name.to_string(),
                });
            }
            ThermalProcess::FullVaporization => {
                if t1 <= mat.melting_point {
                    let heating = mass * mat.specific_heat * (mat.melting_point - t1);
                    total_energy += heating;
                    breakdown.push(format!(
                        "Heating to {}°C: {} J",
                        mat.melting_point,
                        to_exponential(heating, 4)
                    ));
                    if let Some(lf) = mat.latent_fusion {
                        if lf != 0.0 {
                            let fusion = mass * lf;
                            total_energy += fusion;
                            breakdown.push(format!("Melting: {} J", to_exponential(fusion, 4)));
                        }
                    }
                }
                if let Some(bp) = mat.boiling_point {
                    if t1 <= bp {
                        let liquid_start = t1.max(mat.melting_point);
                        if bp > liquid_start {
                            let heating = mass * mat.specific_heat * (bp - liquid_start);
                            total_energy += heating;
                            breakdown.push(format!(
                                "Heating to {}°C: {} J",
                                bp,
                                to_exponential(heating, 4)
                            ));
                        }
                        if let Some(lv) = mat.latent_vaporization {
                            if lv != 0.0 {
                                let vap = mass * lv;
                                total_energy += vap;
                                breakdown
                                    .push(format!("Vaporization: {} J", to_exponential(vap, 4)));
                            }
                        }
                    } else {
                        breakdown.push(
                            "Already above the boiling point: no vaporization energy is added."
                                .to_string(),
                        );
                    }
                }
                export =
                    wiki::generate_thermal_vaporization_steps(wiki::ThermalVaporizationInput {
                        mass,
                        mass_unit: self.mass_unit.key().to_string(),
                        specific_heat: mat.specific_heat,
                        latent_fusion: mat.latent_fusion,
                        latent_vaporization: mat.latent_vaporization.unwrap_or(0.0),
                        start_temp: t1,
                        melting_point: mat.melting_point,
                        boiling_point: mat.boiling_point.unwrap_or(100.0),
                        material_name: mat.name.to_string(),
                    });
            }
        }

        Ok((
            ThermalResult {
                joules: total_energy,
                tnt: joules_to_tnt(total_energy),
                tier: get_tier_from_joules(total_energy).unwrap_or_else(|| "—".into()),
                breakdown,
            },
            export,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latent_heat_uses_locale_grouping_and_precision() {
        assert_eq!(format_locale_number(247112.54), "247,112.54");
        assert_eq!(format_locale_number(947657.98), "947,657.98");
        assert_eq!(format_locale_number(334000.0), "334,000");
        assert_eq!(format_locale_number(2264705.7), "2,264,705.7");
        assert_eq!(format_locale_number(104726.6), "104,726.6");
        assert_eq!(format_locale_number(206137.0), "206,137");
    }

    #[test]
    fn locale_number_handles_small_and_negative_values() {
        assert_eq!(format_locale_number(0.0), "0");
        assert_eq!(format_locale_number(-1234.5), "-1,234.5");
        assert_eq!(format_locale_number(1.23456), "1.235");
    }
}
