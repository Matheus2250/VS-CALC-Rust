//! Thermal Energy Step Generators.
//! Generates WikiExportData for thermal energy calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::formulas::thermal::{
    thermal_melting_breakdown, thermal_vaporization_breakdown,
    ThermalMeltingInput as FormulaMeltingInput,
    ThermalVaporizationInput as FormulaVaporizationInput,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThermalHeatingInput {
    pub mass: f64,
    pub mass_unit: String,
    pub specific_heat: f64,
    pub start_temp: f64,
    pub end_temp: f64,
    pub material_name: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThermalMeltingInput {
    pub mass: f64,
    pub mass_unit: String,
    pub specific_heat: f64,
    pub latent_fusion: f64,
    pub start_temp: f64,
    pub melting_point: f64,
    pub material_name: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThermalVaporizationInput {
    pub mass: f64,
    pub mass_unit: String,
    pub specific_heat: f64,
    pub latent_fusion: Option<f64>,
    pub latent_vaporization: f64,
    pub start_temp: f64,
    pub melting_point: f64,
    pub boiling_point: f64,
    pub material_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalCustomUnit {
    JCc,
    JKg,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomThermalInput {
    pub value: f64,
    pub unit: ThermalCustomUnit,
    pub amount: f64,
}

impl Default for CustomThermalInput {
    fn default() -> Self {
        Self {
            value: 0.0,
            unit: ThermalCustomUnit::JKg,
            amount: 0.0,
        }
    }
}

fn make_step(label: String, substitution: String, result: String) -> CalculationStep {
    CalculationStep {
        label,
        formula: None,
        substitution: Some(substitution),
        result,
        note: None,
    }
}

fn make_input(label: &str, value: String, unit: Option<&str>) -> WikiInput {
    WikiInput {
        label: label.to_string(),
        value,
        unit: unit.map(str::to_string),
    }
}

fn conversion(label: &str, value: String) -> WikiConversion {
    WikiConversion {
        label: label.to_string(),
        value,
    }
}

fn thermal_result(
    primary_value: String,
    tier: Option<String>,
    conversions: Vec<WikiConversion>,
) -> WikiFinalResult {
    WikiFinalResult {
        primary_value,
        primary_unit: "Joules".to_string(),
        tier,
        tier_type: TierType::AttackPotency,
        speed_tier: None,
        conversions,
    }
}

/// Generate steps for Heating calculation.
pub fn generate_thermal_heating_steps(input: ThermalHeatingInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let delta_t = input.end_temp - input.start_temp;
    steps.push(make_step(
        "Calculate Temperature Change".to_string(),
        format!(
            "ΔT = {} - {}",
            format_wiki_number(input.end_temp),
            format_wiki_number(input.start_temp)
        ),
        format!("{} °C", format_wiki_number(delta_t)),
    ));

    let joules = input.mass * input.specific_heat * delta_t;
    steps.push(make_step(
        "Calculate Heating Energy".to_string(),
        format!(
            "E = {} kg × {} J/(kg·K) × {} °C",
            format_wiki_number(input.mass),
            format_wiki_number(input.specific_heat),
            format_wiki_number(delta_t)
        ),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tier = tier_from_joules(joules);
    let tons_of_tnt = joules / TNT_JOULES_PER_TON;

    WikiExportData {
        title: format!(
            "Thermal Energy Calculation - Heating {}",
            input.material_name
        ),
        calculator_type: "thermal".to_string(),
        mode: Some("heating".to_string()),
        inputs: vec![
            make_input("Material", input.material_name.clone(), None),
            make_input(
                "Mass",
                format_wiki_number(input.mass),
                Some(&input.mass_unit),
            ),
            make_input(
                "Specific Heat",
                format_wiki_number(input.specific_heat),
                Some("J/(kg·K)"),
            ),
            make_input(
                "Start Temperature",
                format_wiki_number(input.start_temp),
                Some("°C"),
            ),
            make_input(
                "End Temperature",
                format_wiki_number(input.end_temp),
                Some("°C"),
            ),
        ],
        steps,
        final_result: thermal_result(
            format_wiki_number(joules),
            tier,
            vec![
                conversion("Megajoules", format_wiki_number(joules / 1e6)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
            ],
        ),
    }
}

/// Generate steps for Melting calculation.
/// Fusion only applies if the material starts below its melting point (see `formulas::thermal`).
pub fn generate_thermal_melting_steps(input: ThermalMeltingInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let breakdown = thermal_melting_breakdown(&FormulaMeltingInput {
        mass_kg: input.mass,
        specific_heat: input.specific_heat,
        latent_fusion: Some(input.latent_fusion),
        start_temp_c: input.start_temp,
        melting_point_c: input.melting_point,
    });
    let below_melting = input.start_temp < input.melting_point;

    // Heating to melting point
    if below_melting {
        let delta_t = input.melting_point - input.start_temp;
        steps.push(make_step(
            "Calculate Heating Energy to Melting Point".to_string(),
            format!(
                "E = {} kg × {} × {} °C",
                format_wiki_number(input.mass),
                format_wiki_number(input.specific_heat),
                format_wiki_number(delta_t)
            ),
            format!("{} Joules", format_wiki_number(breakdown.heat_to_melting)),
        ));
    }

    // Latent heat of fusion
    if below_melting {
        steps.push(make_step(
            "Calculate Latent Heat of Fusion".to_string(),
            format!(
                "E = {} kg × {} J/kg",
                format_wiki_number(input.mass),
                format_wiki_number(input.latent_fusion)
            ),
            format!("{} Joules", format_wiki_number(breakdown.fusion)),
        ));
    } else {
        steps.push(make_step(
            "Latent Heat of Fusion (not included)".to_string(),
            format!(
                "T1 = {} °C ≥ T_melt = {} °C",
                format_wiki_number(input.start_temp),
                format_wiki_number(input.melting_point)
            ),
            "0 Joules".to_string(),
        ));
    }

    steps.push(make_step(
        "Calculate Total Energy".to_string(),
        "E_total = sum of all components".to_string(),
        format!("{} Joules", format_wiki_number(breakdown.total)),
    ));

    let tier = tier_from_joules(breakdown.total);
    let tons_of_tnt = breakdown.total / TNT_JOULES_PER_TON;

    WikiExportData {
        title: format!(
            "Thermal Energy Calculation - Melting {}",
            input.material_name
        ),
        calculator_type: "thermal".to_string(),
        mode: Some("melting".to_string()),
        inputs: vec![
            make_input("Material", input.material_name.clone(), None),
            make_input(
                "Mass",
                format_wiki_number(input.mass),
                Some(&input.mass_unit),
            ),
            make_input(
                "Specific Heat",
                format_wiki_number(input.specific_heat),
                Some("J/(kg·K)"),
            ),
            make_input(
                "Latent Fusion",
                format_wiki_number(input.latent_fusion),
                Some("J/kg"),
            ),
            make_input(
                "Start Temperature",
                format_wiki_number(input.start_temp),
                Some("°C"),
            ),
            make_input(
                "Melting Point",
                format_wiki_number(input.melting_point),
                Some("°C"),
            ),
        ],
        steps,
        final_result: thermal_result(
            format_wiki_number(breakdown.total),
            tier,
            vec![
                conversion("Megajoules", format_wiki_number(breakdown.total / 1e6)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
            ],
        ),
    }
}

/// Generate steps for Vaporization calculation.
/// Same rules as `formulas::thermal`: liquid heating starts at max(T1, T_melt),
/// fusion only if T1 < T_melt and vaporization only if T1 < boiling point.
pub fn generate_thermal_vaporization_steps(input: ThermalVaporizationInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let breakdown = thermal_vaporization_breakdown(&FormulaVaporizationInput {
        mass_kg: input.mass,
        specific_heat: input.specific_heat,
        latent_fusion: input.latent_fusion,
        latent_vaporization: input.latent_vaporization,
        start_temp_c: input.start_temp,
        melting_point_c: input.melting_point,
        boiling_point_c: input.boiling_point,
    });
    let below_melting = input.start_temp < input.melting_point;
    let below_boiling = input.start_temp < input.boiling_point;
    let liquid_start = if input.start_temp.is_nan() || input.melting_point.is_nan() {
        f64::NAN
    } else {
        input.start_temp.max(input.melting_point)
    };

    // Step 1: Heating to melting point
    if below_melting {
        let delta_t = input.melting_point - input.start_temp;
        steps.push(make_step(
            format!("Heat to {}°C", format_wiki_number(input.melting_point)),
            format!(
                "E = {} × {} × {}",
                format_wiki_number(input.mass),
                format_wiki_number(input.specific_heat),
                format_wiki_number(delta_t)
            ),
            format!("{} J", format_wiki_number(breakdown.heat_to_melting)),
        ));
    }

    // Step 2: Melting (fusion)
    if let Some(latent_fusion) = input.latent_fusion {
        if latent_fusion != 0.0 && !latent_fusion.is_nan() {
            if below_melting {
                steps.push(make_step(
                    "Melting (Latent Heat of Fusion)".to_string(),
                    format!(
                        "E = {} × {}",
                        format_wiki_number(input.mass),
                        format_wiki_number(latent_fusion)
                    ),
                    format!("{} J", format_wiki_number(breakdown.fusion)),
                ));
            } else {
                steps.push(make_step(
                    "Melting (Latent Heat of Fusion) (not included)".to_string(),
                    format!(
                        "T1 = {} °C ≥ T_melt = {} °C",
                        format_wiki_number(input.start_temp),
                        format_wiki_number(input.melting_point)
                    ),
                    "0 J".to_string(),
                ));
            }
        }
    }

    // Step 3: Heating the liquid from max(T1, T_melt) to the boiling point
    if liquid_start < input.boiling_point {
        steps.push(make_step(
            format!(
                "Heat liquid to {}°C",
                format_wiki_number(input.boiling_point)
            ),
            format!(
                "E = {} × {} × ({} − {})",
                format_wiki_number(input.mass),
                format_wiki_number(input.specific_heat),
                format_wiki_number(input.boiling_point),
                format_wiki_number(liquid_start)
            ),
            format!("{} J", format_wiki_number(breakdown.heat_liquid_to_boiling)),
        ));
    }

    // Step 4: Vaporization
    if below_boiling {
        steps.push(make_step(
            "Vaporization (Latent Heat of Vaporization)".to_string(),
            format!(
                "E = {} × {}",
                format_wiki_number(input.mass),
                format_wiki_number(input.latent_vaporization)
            ),
            format!("{} J", format_wiki_number(breakdown.vaporization)),
        ));
    } else {
        steps.push(make_step(
            "Vaporization (Latent Heat of Vaporization) (not included)".to_string(),
            format!(
                "T1 = {} °C ≥ T_boil = {} °C",
                format_wiki_number(input.start_temp),
                format_wiki_number(input.boiling_point)
            ),
            "0 J".to_string(),
        ));
    }

    // Total
    steps.push(make_step(
        "Calculate Total Energy".to_string(),
        "E_total = sum of all components".to_string(),
        format!("{} Joules", format_wiki_number(breakdown.total)),
    ));

    let tier = tier_from_joules(breakdown.total);
    let tons_of_tnt = breakdown.total / TNT_JOULES_PER_TON;

    WikiExportData {
        title: format!(
            "Thermal Energy Calculation - Vaporizing {}",
            input.material_name
        ),
        calculator_type: "thermal".to_string(),
        mode: Some("vaporization".to_string()),
        inputs: vec![
            make_input("Material", input.material_name.clone(), None),
            make_input("Mass", format_wiki_number(input.mass), Some("kg")),
            make_input(
                "Start Temperature",
                format_wiki_number(input.start_temp),
                Some("°C"),
            ),
        ],
        steps,
        final_result: thermal_result(
            format_wiki_number(breakdown.total),
            tier,
            vec![
                conversion("Megajoules", format_wiki_number(breakdown.total / 1e6)),
                conversion("Gigajoules", format_wiki_number(breakdown.total / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
            ],
        ),
    }
}

/// Generate steps for Custom Free Input calculation.
pub fn generate_thermal_custom_steps(input: CustomThermalInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let is_volumetric = input.unit == ThermalCustomUnit::JCc;
    let unit_label = if is_volumetric { "J/cc" } else { "J/kg" };
    let amount_label = if is_volumetric { "cm³" } else { "kg" };

    let joules = input.value * input.amount;
    steps.push(make_step(
        "Calculate Energy".to_string(),
        format!(
            "E = {} {} × {} {}",
            format_wiki_number(input.value),
            unit_label,
            format_wiki_number(input.amount),
            amount_label
        ),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tier = tier_from_joules(joules);
    let tons_of_tnt = joules / TNT_JOULES_PER_TON;

    WikiExportData {
        title: "Custom Thermal Energy Calculation".to_string(),
        calculator_type: "thermal".to_string(),
        mode: Some("custom".to_string()),
        inputs: vec![
            make_input(
                "Energy Density",
                format_wiki_number(input.value),
                Some(unit_label),
            ),
            make_input(
                if is_volumetric { "Volume" } else { "Mass" },
                format_wiki_number(input.amount),
                Some(amount_label),
            ),
        ],
        steps,
        final_result: thermal_result(
            format_wiki_number(joules),
            tier,
            vec![
                conversion("Megajoules", format_wiki_number(joules / 1e6)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
            ],
        ),
    }
}
