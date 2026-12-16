//! Earthquake Calculator Step Generators.
//! Generates WikiExportData for earthquake energy calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::formulas::energy::{
    earthquake_meteor_energy, earthquake_radiated_energy, earthquake_total_energy,
    get_richter_magnitude_at_origin, get_richter_magnitude_correction,
    RichterMagnitudeCorrectionCase,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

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

fn magnitude_inputs(magnitude: f64) -> Vec<WikiInput> {
    vec![make_input(
        "Richter Magnitude",
        format_wiki_number(magnitude),
        None,
    )]
}

fn tnt_conversions(tons_of_tnt: f64) -> Vec<WikiConversion> {
    vec![
        conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
        conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
        conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
    ]
}

fn energy_result(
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

/// Generate steps for Earthquake Radiated Energy calculation.
pub fn generate_earthquake_radiated_steps(magnitude: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let exponent = 1.5 * magnitude + 4.8;
    steps.push(make_step(
        "Calculate Exponent",
        format!("exponent = 1.5 × {} + 4.8", format_wiki_number(magnitude)),
        format_wiki_number(exponent),
    ));

    let joules = earthquake_radiated_energy(magnitude);
    steps.push(make_step(
        "Calculate Energy",
        format!("E = 10^{}", format_wiki_number(exponent)),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to Tons of TNT",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Earthquake Radiated Energy Calculation".to_string(),
        calculator_type: "earthquake".to_string(),
        mode: Some("radiated".to_string()),
        inputs: magnitude_inputs(magnitude),
        steps,
        final_result: energy_result(
            format_wiki_number(joules),
            tier,
            tnt_conversions(tons_of_tnt),
        ),
    }
}

/// Generate steps for Earthquake Total Energy calculation.
pub fn generate_earthquake_total_steps(magnitude: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Same formula as the calculator: E_total = 10^(1.5 * M + 9.091)
    let exponent = 1.5 * magnitude + 9.091;
    steps.push(make_step(
        "Calculate Total Seismic Energy Exponent",
        format!("exponent = 1.5 × {} + 9.091", format_wiki_number(magnitude)),
        format_wiki_number(exponent),
    ));

    let joules = earthquake_total_energy(magnitude);
    steps.push(make_step(
        "Calculate Total Seismic Energy",
        format!("E_total = 10^{}", format_wiki_number(exponent)),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let radiated_joules = earthquake_radiated_energy(magnitude);

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to Tons of TNT",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Earthquake Total Seismic Energy Calculation".to_string(),
        calculator_type: "earthquake".to_string(),
        mode: Some("total".to_string()),
        inputs: magnitude_inputs(magnitude),
        steps,
        final_result: energy_result(
            format_wiki_number(joules),
            tier,
            vec![
                conversion(
                    "Radiated Energy",
                    format!("{} J", format_wiki_number(radiated_joules)),
                ),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    }
}

/// Generate steps for Meteor Impact Energy calculation.
pub fn generate_earthquake_meteor_steps(magnitude: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Same formula as the calculator: E = 10^((M + 5.87) / 0.67)
    let exponent = (magnitude + 5.87) / 0.67;
    steps.push(make_step(
        "Calculate Impact Energy Exponent",
        format!(
            "exponent = ({} + 5.87) ÷ 0.67",
            format_wiki_number(magnitude)
        ),
        format_wiki_number(exponent),
    ));

    let joules = earthquake_meteor_energy(magnitude);
    steps.push(make_step(
        "Calculate Total Impact Energy",
        format!("E_impact = 10^{}", format_wiki_number(exponent)),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to Tons of TNT",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Meteor Impact Energy Calculation".to_string(),
        calculator_type: "earthquake".to_string(),
        mode: Some("meteor".to_string()),
        inputs: magnitude_inputs(magnitude),
        steps,
        final_result: energy_result(
            format_wiki_number(joules),
            tier,
            tnt_conversions(tons_of_tnt),
        ),
    }
}

/// Generate steps for Magnitude at Source calculation.
pub fn generate_magnitude_at_source_steps(
    masked_magnitude: f64,
    distance_km: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let distance_correction = get_richter_magnitude_correction(distance_km);
    let correction = distance_correction.correction;

    match distance_correction.case {
        RichterMagnitudeCorrectionCase::Short => {
            steps.push(make_step(
                "Distance Correction (r < 60 km)",
                format!("correction = 0.0238 × {}", format_wiki_number(distance_km)),
                format_wiki_number(correction),
            ));
        }
        RichterMagnitudeCorrectionCase::Medium => {
            steps.push(make_step(
                "Distance Correction (60 ≤ r < 700 km)",
                format!(
                    "correction = 1.1644 + (0.0048 × {})",
                    format_wiki_number(distance_km)
                ),
                format_wiki_number(correction),
            ));
        }
        RichterMagnitudeCorrectionCase::Long => {
            let log_term = distance_correction.log_term.unwrap_or(0.0);
            steps.push(make_step(
                "Calculate log10((r / 110) * ((2*pi) / 360))",
                format!(
                    "log10(({} / 110) * ((2*pi) / 360))",
                    format_wiki_number(distance_km)
                ),
                format_wiki_number(log_term),
            ));
            steps.push(make_step(
                "Distance Correction (r ≥ 700 km)",
                format!(
                    "correction = 6.399 + (1.66 × {})",
                    format_wiki_number(log_term)
                ),
                format_wiki_number(correction),
            ));
        }
    }

    let source_magnitude = get_richter_magnitude_at_origin(masked_magnitude, distance_km);
    steps.push(make_step(
        "Calculate Source Magnitude",
        format!(
            "M_source = {} + {}",
            format_wiki_number(masked_magnitude),
            format_wiki_number(correction)
        ),
        format_wiki_number(source_magnitude),
    ));

    WikiExportData {
        title: "Magnitude at Source Calculation".to_string(),
        calculator_type: "earthquake".to_string(),
        mode: Some("magnitudeAtSource".to_string()),
        inputs: vec![
            make_input(
                "Measured Magnitude",
                format_wiki_number(masked_magnitude),
                None,
            ),
            make_input(
                "Distance to Epicenter",
                format_wiki_number(distance_km),
                Some("km"),
            ),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(source_magnitude),
            primary_unit: "Richter Magnitude".to_string(),
            tier: None,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Measured Magnitude", format_wiki_number(masked_magnitude)),
                conversion(
                    "Distance Correction",
                    format!("+{}", format_wiki_number(correction)),
                ),
            ],
        },
    }
}
