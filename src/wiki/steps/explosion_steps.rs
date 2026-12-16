//! Explosion Yield Calculator Step Generators.
//! Generates WikiExportData for explosion calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::formulas::explosion::{
    calculate_air_burst_yield_kilotons, calculate_ground_burst_yield, ground_burst_bracket,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

const TNT_JOULES: f64 = TNT_JOULES_PER_TON;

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

/// Generate steps for Air Burst explosion calculation.
pub fn generate_air_burst_steps(radius_km: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let yield_kilotons = calculate_air_burst_yield_kilotons(radius_km);
    steps.push(make_step(
        "Calculate Yield in Kilotons",
        format!("Y = ({} km / 0.28)³", format_wiki_number(radius_km)),
        format!("{} kilotons", format_wiki_number(yield_kilotons)),
    ));

    let yield_tons = yield_kilotons * 1000.0;
    steps.push(make_step(
        "Convert to Tons",
        format!("{} kt × 1000", format_wiki_number(yield_kilotons)),
        format!("{} tons of TNT", format_wiki_number(yield_tons)),
    ));

    let joules = yield_tons * TNT_JOULES;
    steps.push(make_step(
        "Convert to Joules",
        format!("{} tons × 4.184×10⁹", format_wiki_number(yield_tons)),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Air Burst Explosion Yield Calculation".to_string(),
        calculator_type: "explosion".to_string(),
        mode: Some("air".to_string()),
        inputs: vec![make_input(
            "Blast Radius",
            format_wiki_number(radius_km),
            Some("km"),
        )],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Tons of TNT", format_wiki_number(yield_tons)),
                conversion("Kilotons", format_wiki_number(yield_kilotons)),
                conversion("Megatons", format_wiki_number(yield_kilotons / 1000.0)),
                conversion("Gigajoules", format_wiki_number(joules / 1e9)),
                conversion("Terajoules", format_wiki_number(joules / 1e12)),
            ],
        },
    }
}

/// Generate steps for Ground Burst explosion calculation.
pub fn generate_ground_burst_steps(
    radius_m: f64,
    pressure_bars: f64,
    pressure_name: impl AsRef<str>,
) -> WikiExportData {
    let pressure_name = pressure_name.as_ref();
    let mut steps: Vec<CalculationStep> = Vec::new();

    let term1 = (27136.0 * pressure_bars + 8649.0).sqrt();
    steps.push(make_step(
        "Solve Pressure Term",
        format!("√(27136 × {} + 8649)", format_wiki_number(pressure_bars)),
        format_wiki_number(term1),
    ));

    let term2 = term1 / 13568.0;
    let term3 = 93.0 / 13568.0;
    let bracket = ground_burst_bracket(pressure_bars);
    steps.push(make_step(
        "Compute Bracket",
        format!(
            "({} − {})²",
            format_wiki_number(term2),
            format_wiki_number(term3)
        ),
        format_wiki_number(bracket),
    ));

    let yield_tons = calculate_ground_burst_yield(radius_m, pressure_bars);
    steps.push(make_step(
        "Calculate Yield",
        format!(
            "{}³ × {}",
            format_wiki_number(radius_m),
            format_wiki_number(bracket)
        ),
        format!("{} tons of TNT", format_wiki_number(yield_tons)),
    ));

    let joules = yield_tons * TNT_JOULES;
    steps.push(make_step(
        "Convert to Joules",
        format!("{} tons × 4.184×10⁹", format_wiki_number(yield_tons)),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tier = tier_from_joules(joules);

    WikiExportData {
        title: "Ground Burst Explosion Yield Calculation".to_string(),
        calculator_type: "explosion".to_string(),
        mode: Some("ground".to_string()),
        inputs: vec![
            make_input("Blast Radius", format_wiki_number(radius_m), Some("m")),
            make_input("Pressure Level", pressure_name.to_string(), None),
            make_input("Pressure", format_wiki_number(pressure_bars), Some("bars")),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Tons of TNT", format_wiki_number(yield_tons)),
                conversion("Kilotons", format_wiki_number(yield_tons / 1000.0)),
                conversion("Megatons", format_wiki_number(yield_tons / 1e6)),
                conversion("Gigajoules", format_wiki_number(joules / 1e9)),
            ],
        },
    }
}
