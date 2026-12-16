//! Storm & Cloud Energy Step Generators.
//! Generates WikiExportData for CAPE and Condensation calculations.

use super::tier_from_joules;
use crate::constants::{LATENT_HEAT_VAPORIZATION_WATER, TNT_JOULES_PER_TON};
use crate::formulas::storm::{
    calculate_cape_energy, calculate_cloud_mass, calculate_condensation_energy, calculate_rain_mass,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CAPEInput {
    pub radius: f64,
    pub height: f64,
    pub density: f64,
    pub cape_value: f64,
    pub cape_name: Option<String>,
}

/// Alias kept for idiomatic Rust naming.
pub type CapeInput = CAPEInput;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CondensationInput {
    pub radius: f64,
    pub rainfall_cm: f64,
}

fn make_step(label: &str, substitution: String, result: String) -> CalculationStep {
    CalculationStep {
        label: label.to_string(),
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

fn storm_result(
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

/// Generate steps for CAPE (Convective Available Potential Energy) calculation.
pub fn generate_storm_cape_steps(input: CAPEInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Volume (cylinder)
    let volume = std::f64::consts::PI * input.radius * input.radius * input.height;
    steps.push(make_step(
        "Calculate Storm Volume (Cylinder)",
        format!(
            "V = π × {}² m × {} m",
            format_wiki_number(input.radius),
            format_wiki_number(input.height)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    // Mass
    let mass = calculate_cloud_mass(input.radius, input.height, input.density);
    steps.push(make_step(
        "Calculate Air Mass",
        format!(
            "M = {} kg/m³ × {} m³",
            format_wiki_number(input.density),
            format_wiki_number(volume)
        ),
        format!("{} kg", format_wiki_number(mass)),
    ));

    // Energy
    let joules = calculate_cape_energy(mass, input.cape_value);
    steps.push(make_step(
        "Calculate Total Energy",
        format!(
            "E = {} kg × {} J/kg",
            format_wiki_number(mass),
            format_wiki_number(input.cape_value)
        ),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    let mut inputs = vec![
        make_input("Storm Radius", format_wiki_number(input.radius), Some("m")),
        make_input(
            "Cloud Thickness",
            format_wiki_number(input.height),
            Some("m"),
        ),
        make_input(
            "Air Density",
            format_wiki_number(input.density),
            Some("kg/m³"),
        ),
        make_input(
            "CAPE Value",
            format_wiki_number(input.cape_value),
            Some("J/kg"),
        ),
    ];
    if let Some(cape_name) = input.cape_name.as_deref().filter(|s| !s.is_empty()) {
        inputs.push(make_input("CAPE Category", cape_name.to_string(), None));
    }

    WikiExportData {
        title: "Storm Energy Calculation (CAPE)".to_string(),
        calculator_type: "storm".to_string(),
        mode: Some("cape".to_string()),
        inputs,
        steps,
        final_result: storm_result(
            format_wiki_number(joules),
            tier,
            vec![
                conversion("Air Mass", format!("{} kg", format_wiki_number(mass))),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    }
}

/// Generate steps for Condensation (latent heat of rain) calculation.
pub fn generate_storm_condensation_steps(input: CondensationInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let latent_heat = LATENT_HEAT_VAPORIZATION_WATER;
    let water_density = 1000.0;

    // Convert rainfall to meters
    let rainfall_m = input.rainfall_cm / 100.0;
    steps.push(make_step(
        "Convert Rainfall to Meters",
        format!("{} cm / 100", format_wiki_number(input.rainfall_cm)),
        format!("{} m", format_wiki_number(rainfall_m)),
    ));

    // Volume of rain
    let rain_volume = std::f64::consts::PI * input.radius * input.radius * rainfall_m;
    steps.push(make_step(
        "Calculate Rain Volume",
        format!(
            "V = π × {}² × {}",
            format_wiki_number(input.radius),
            format_wiki_number(rainfall_m)
        ),
        format!("{} m³", format_wiki_number(rain_volume)),
    ));

    // Mass of rain
    let mass = calculate_rain_mass(input.radius, rainfall_m);
    steps.push(make_step(
        "Calculate Rain Mass",
        format!(
            "M = {} m³ × {} kg/m³",
            format_wiki_number(rain_volume),
            water_density
        ),
        format!("{} kg", format_wiki_number(mass)),
    ));

    // Energy
    let joules = calculate_condensation_energy(mass);
    steps.push(make_step(
        "Calculate Condensation Energy",
        format!(
            "E = {} kg × {} J/kg",
            format_wiki_number(mass),
            format_wiki_number(latent_heat)
        ),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Storm Condensation Energy Calculation".to_string(),
        calculator_type: "storm".to_string(),
        mode: Some("condensation".to_string()),
        inputs: vec![
            make_input("Storm Radius", format_wiki_number(input.radius), Some("m")),
            make_input(
                "Rainfall",
                format_wiki_number(input.rainfall_cm),
                Some("cm"),
            ),
        ],
        steps,
        final_result: storm_result(
            format_wiki_number(joules),
            tier,
            vec![
                conversion("Rain Mass", format!("{} kg", format_wiki_number(mass))),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
            ],
        ),
    }
}
