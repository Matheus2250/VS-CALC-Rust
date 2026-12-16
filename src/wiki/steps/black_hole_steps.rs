//! Black Hole Step Generators.
//! Generates WikiExportData for Schwarzschild mass and AP estimation.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::formulas::black_hole::{
    BlackHoleEstimate, BlackHoleReferenceBody, BlackHoleScalingMode, PhysicsConstants,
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

pub fn generate_black_hole_steps(estimate: BlackHoleEstimate) -> WikiExportData {
    let c_squared = PhysicsConstants::SPEED_OF_LIGHT * PhysicsConstants::SPEED_OF_LIGHT;
    let tier = tier_from_joules(estimate.estimated_energy_joules);
    let tons_of_tnt = estimate.estimated_energy_joules / TNT_JOULES_PER_TON;
    let reference_label = estimate.reference_body.label();

    // Same rule as formulas::black_hole: linear below Earth and above Sun,
    // log interpolation between the two baselines in the middle.
    let energy_steps: Vec<CalculationStep> = match (estimate.scaling_mode, estimate.interpolation_t)
    {
        (BlackHoleScalingMode::LogInterpolated, Some(interpolation_t)) => vec![
            make_step(
                "Log-interpolate energy between Earth and Sun baselines",
                format!(
                    "t = (log10({}) - log10({})) / (log10({}) - log10({}))",
                    format_wiki_number(estimate.mass_kg),
                    format_wiki_number(PhysicsConstants::EARTH_MASS_KG),
                    format_wiki_number(PhysicsConstants::SUN_MASS_KG),
                    format_wiki_number(PhysicsConstants::EARTH_MASS_KG)
                ),
                format_wiki_number(interpolation_t),
            ),
            make_step(
                "Estimate Attack Potency energy",
                format!(
                    "E = 10^(log10({}) + t × (log10({}) - log10({})))",
                    format_wiki_number(PhysicsConstants::PLANET_BASELINE_JOULES),
                    format_wiki_number(PhysicsConstants::STAR_BASELINE_JOULES),
                    format_wiki_number(PhysicsConstants::PLANET_BASELINE_JOULES)
                ),
                format!(
                    "{} Joules",
                    format_wiki_number(estimate.estimated_energy_joules)
                ),
            ),
        ],
        _ => vec![make_step(
            "Estimate Attack Potency energy",
            format!(
                "E = x * E_ref = {} * {} J",
                format_wiki_number(estimate.mass_ratio),
                format_wiki_number(estimate.reference_baseline_joules)
            ),
            format!(
                "{} Joules",
                format_wiki_number(estimate.estimated_energy_joules)
            ),
        )],
    };

    let mut steps: Vec<CalculationStep> = vec![
        make_step(
            "Square the speed of light",
            format!(
                "c^2 = ({})^2",
                format_wiki_number(PhysicsConstants::SPEED_OF_LIGHT)
            ),
            format!("{} m^2/s^2", format_wiki_number(c_squared)),
        ),
        make_step(
            "Solve for mass from Schwarzschild radius",
            format!(
                "M = ({} * {}) / (2 * {})",
                format_wiki_number(estimate.schwarzschild_radius_m),
                format_wiki_number(c_squared),
                format_wiki_number(PhysicsConstants::GRAVITATIONAL_CONSTANT)
            ),
            format!("{} kg", format_wiki_number(estimate.mass_kg)),
        ),
        make_step(
            "Select nearest reference mass",
            format!("Reference = {} (closest by |M - M_ref|)", reference_label),
            format!(
                "{} mass = {} kg",
                reference_label,
                format_wiki_number(estimate.reference_mass_kg)
            ),
        ),
        make_step(
            "Calculate mass ratio",
            format!(
                "x = {} / {}",
                format_wiki_number(estimate.mass_kg),
                format_wiki_number(estimate.reference_mass_kg)
            ),
            format!(
                "{}x {} mass",
                format_wiki_number(estimate.mass_ratio),
                reference_label
            ),
        ),
    ];
    steps.extend(energy_steps);
    steps.push(make_step(
        "Convert to TNT equivalent",
        format!(
            "{} J / 4.184x10^9",
            format_wiki_number(estimate.estimated_energy_joules)
        ),
        format!("{} tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let mode = match estimate.reference_body {
        BlackHoleReferenceBody::Earth => "earth",
        BlackHoleReferenceBody::Sun => "sun",
    };

    WikiExportData {
        title: "Black Hole Mass and Attack Potency Estimate".to_string(),
        calculator_type: "blackHole".to_string(),
        mode: Some(mode.to_string()),
        inputs: vec![
            make_input(
                "Schwarzschild Radius",
                format_wiki_number(estimate.schwarzschild_radius_m),
                Some("m"),
            ),
            make_input("Reference Body", reference_label.to_string(), None),
            make_input(
                "Reference Baseline",
                format_wiki_number(estimate.reference_baseline_joules),
                Some("J"),
            ),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(estimate.estimated_energy_joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Mass (kg)", format_wiki_number(estimate.mass_kg)),
                conversion("Earth Masses", format_wiki_number(estimate.mass_in_earths)),
                conversion("Solar Masses", format_wiki_number(estimate.mass_in_suns)),
                conversion("Megatons TNT", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons TNT", format_wiki_number(tons_of_tnt / 1e9)),
                conversion("Teratons TNT", format_wiki_number(tons_of_tnt / 1e12)),
                conversion("Exatons TNT", format_wiki_number(tons_of_tnt / 1e18)),
            ],
        },
    }
}
