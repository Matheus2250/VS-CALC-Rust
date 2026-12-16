//! Inverse Square Law Step Generators.
//! Generates WikiExportData for explosion energy and durability calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplosionShape {
    Sphere,
    Hemisphere,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExplosionEnergyInput {
    pub explosion_radius: f64,
    pub explosion_shape: ExplosionShape,
    pub object_area: f64,
    pub object_energy: f64,
    pub object_energy_unit: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DurabilityInput {
    pub explosion_yield: f64,
    pub yield_unit: String,
    pub distance: f64,
    pub target_area: f64,
}

fn convert_to_joules(value: f64, unit: &str) -> f64 {
    match unit {
        "joules" => value,
        "kilojoules" => value * 1e3,
        "megajoules" => value * 1e6,
        "gigajoules" => value * 1e9,
        "tons" => value * TNT_JOULES_PER_TON,
        "kilotons" => value * TNT_JOULES_PER_TON * 1e3,
        "megatons" => value * TNT_JOULES_PER_TON * 1e6,
        "gigatons" => value * TNT_JOULES_PER_TON * 1e9,
        "teratons" => value * TNT_JOULES_PER_TON * 1e12,
        "petatons" => value * TNT_JOULES_PER_TON * 1e15,
        "exatons" => value * TNT_JOULES_PER_TON * 1e18,
        _ => f64::NAN,
    }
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

/// Generate steps for Explosion Energy calculation (from destroyed objects).
pub fn generate_inverse_square_explosion_steps(input: ExplosionEnergyInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Calculate explosion surface area
    let explosion_area = match input.explosion_shape {
        ExplosionShape::Sphere => {
            let area = 4.0 * std::f64::consts::PI * input.explosion_radius * input.explosion_radius;
            steps.push(make_step(
                "Calculate Sphere Surface Area",
                format!("A = 4π × {}²", format_wiki_number(input.explosion_radius)),
                format!("{} m²", format_wiki_number(area)),
            ));
            area
        }
        ExplosionShape::Hemisphere => {
            let area = 2.0 * std::f64::consts::PI * input.explosion_radius * input.explosion_radius;
            steps.push(make_step(
                "Calculate Hemisphere Surface Area",
                format!("A = 2π × {}²", format_wiki_number(input.explosion_radius)),
                format!("{} m²", format_wiki_number(area)),
            ));
            area
        }
    };

    // Convert object energy to joules
    let object_energy_joules = convert_to_joules(input.object_energy, &input.object_energy_unit);
    if input.object_energy_unit != "joules" {
        steps.push(make_step(
            "Convert Object Energy to Joules",
            format!(
                "{} {} = {} J",
                format_wiki_number(input.object_energy),
                input.object_energy_unit,
                format_wiki_number(object_energy_joules)
            ),
            format!("{} J", format_wiki_number(object_energy_joules)),
        ));
    }

    // Calculate area ratio
    let area_ratio = explosion_area / input.object_area;
    steps.push(make_step(
        "Calculate Area Ratio",
        format!(
            "{} / {}",
            format_wiki_number(explosion_area),
            format_wiki_number(input.object_area)
        ),
        format_wiki_number(area_ratio),
    ));

    // Calculate total energy
    let total_energy = area_ratio * object_energy_joules;
    steps.push(make_step(
        "Calculate Total Explosion Energy",
        format!(
            "{} × {}",
            format_wiki_number(area_ratio),
            format_wiki_number(object_energy_joules)
        ),
        format!("{} Joules", format_wiki_number(total_energy)),
    ));

    let tons_of_tnt = total_energy / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(total_energy)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(total_energy);

    let shape_label = match input.explosion_shape {
        ExplosionShape::Sphere => "Sphere (Air)",
        ExplosionShape::Hemisphere => "Hemisphere (Ground)",
    };

    WikiExportData {
        title: "Inverse Square Law - Explosion Energy Calculation".to_string(),
        calculator_type: "inverseSquare".to_string(),
        mode: Some("explosionEnergy".to_string()),
        inputs: vec![
            make_input("Explosion Shape", shape_label.to_string(), None),
            make_input(
                "Explosion Radius",
                format_wiki_number(input.explosion_radius),
                Some("m"),
            ),
            make_input(
                "Object Area",
                format_wiki_number(input.object_area),
                Some("m²"),
            ),
            make_input(
                "Energy to Destroy",
                format_wiki_number(input.object_energy),
                Some(&input.object_energy_unit),
            ),
        ],
        steps,
        final_result: energy_result(
            format_wiki_number(total_energy),
            tier,
            vec![
                conversion(
                    "Explosion Area",
                    format!("{} m²", format_wiki_number(explosion_area)),
                ),
                conversion("Area Ratio", format!("{}×", format_wiki_number(area_ratio))),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    }
}

/// Generate steps for Durability calculation (energy hitting target at distance).
pub fn generate_inverse_square_durability_steps(input: DurabilityInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Convert yield to joules
    let yield_joules = convert_to_joules(input.explosion_yield, &input.yield_unit);
    if input.yield_unit != "joules" {
        steps.push(make_step(
            "Convert Explosion Yield to Joules",
            format!(
                "{} {} = {} J",
                format_wiki_number(input.explosion_yield),
                input.yield_unit,
                format_wiki_number(yield_joules)
            ),
            format!("{} J", format_wiki_number(yield_joules)),
        ));
    }

    // Calculate sphere surface area at distance
    let sphere_area = 4.0 * std::f64::consts::PI * input.distance * input.distance;
    steps.push(make_step(
        "Calculate Sphere Area at Distance",
        format!("4π × {}²", format_wiki_number(input.distance)),
        format!("{} m²", format_wiki_number(sphere_area)),
    ));

    // Calculate intensity
    let intensity = yield_joules / sphere_area;
    steps.push(make_step(
        "Calculate Energy Intensity",
        format!(
            "{} / {}",
            format_wiki_number(yield_joules),
            format_wiki_number(sphere_area)
        ),
        format!("{} J/m²", format_wiki_number(intensity)),
    ));

    // Calculate energy hitting target
    let energy_hit = intensity * input.target_area;
    steps.push(make_step(
        "Calculate Energy Absorbed",
        format!(
            "{} × {}",
            format_wiki_number(intensity),
            format_wiki_number(input.target_area)
        ),
        format!("{} Joules", format_wiki_number(energy_hit)),
    ));

    let tons_of_tnt = energy_hit / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(energy_hit)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(energy_hit);

    WikiExportData {
        title: "Inverse Square Law - Durability Calculation".to_string(),
        calculator_type: "inverseSquare".to_string(),
        mode: Some("durability".to_string()),
        inputs: vec![
            make_input(
                "Explosion Yield",
                format_wiki_number(input.explosion_yield),
                Some(&input.yield_unit),
            ),
            make_input("Distance", format_wiki_number(input.distance), Some("m")),
            make_input(
                "Target Area",
                format_wiki_number(input.target_area),
                Some("m²"),
            ),
        ],
        steps,
        final_result: energy_result(
            format_wiki_number(energy_hit),
            tier,
            vec![
                conversion(
                    "Energy Intensity",
                    format!("{} J/m²", format_wiki_number(intensity)),
                ),
                conversion("Megajoules", format_wiki_number(energy_hit / 1e6)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
            ],
        ),
    }
}
