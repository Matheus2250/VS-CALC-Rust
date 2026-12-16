//! GBE Calculator Step Generators.
//! Generates WikiExportData for Gravitational Binding Energy calculations.

use super::tier_from_joules;
use crate::constants::{G, TNT_JOULES_PER_TON};
use crate::formulas::gbe::{calculate_gbe_polytropic, calculate_gbe_uniform, PREM_NUM_STEPS};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

fn make_step(label: &str, substitution: &str, result: String) -> CalculationStep {
    CalculationStep {
        label: label.to_string(),
        formula: None,
        substitution: Some(substitution.to_string()),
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

fn gbe_result(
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

/// Generate steps for Uniform Density GBE calculation.
pub fn generate_gbe_uniform_steps(
    mass_kg: f64,
    radius_m: f64,
    body_name: Option<&str>,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let mass_squared = mass_kg * mass_kg;
    steps.push(make_step(
        "Calculate M²",
        &format!(
            "M² = {} × {}",
            format_wiki_number(mass_kg),
            format_wiki_number(mass_kg)
        ),
        format!("{} kg²", format_wiki_number(mass_squared)),
    ));

    let numerator = 3.0 * G * mass_squared;
    steps.push(make_step(
        "Calculate Numerator (3 × G × M²)",
        &format!("3 × 6.6743×10⁻¹¹ × {}", format_wiki_number(mass_squared)),
        format_wiki_number(numerator),
    ));

    let denominator = 5.0 * radius_m;
    steps.push(make_step(
        "Calculate Denominator (5 × R)",
        &format!("5 × {}", format_wiki_number(radius_m)),
        format!("{} m", format_wiki_number(denominator)),
    ));

    let gbe = calculate_gbe_uniform(mass_kg, radius_m);
    steps.push(make_step(
        "Calculate GBE",
        &format!(
            "GBE = {} / {}",
            format_wiki_number(numerator),
            format_wiki_number(denominator)
        ),
        format!("{} Joules", format_wiki_number(gbe)),
    ));

    let tons_of_tnt = gbe / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        &format!("{} J ÷ 4.184×10⁹", format_wiki_number(gbe)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(gbe);
    let suffix = body_name
        .filter(|name| !name.is_empty())
        .map(|name| format!(" - {}", name))
        .unwrap_or_default();

    WikiExportData {
        title: format!("GBE Calculation (Uniform Density){}", suffix),
        calculator_type: "gbe".to_string(),
        mode: Some("uniform".to_string()),
        inputs: vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Radius", format_wiki_number(radius_m), Some("m")),
        ],
        steps,
        final_result: gbe_result(
            format_wiki_number(gbe),
            tier,
            vec![
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
                conversion("Teratons", format_wiki_number(tons_of_tnt / 1e12)),
                conversion("Petatons", format_wiki_number(tons_of_tnt / 1e15)),
                conversion("Exatons", format_wiki_number(tons_of_tnt / 1e18)),
            ],
        ),
    }
}

/// Generate steps for PREM Model GBE calculation (Earth).
pub fn generate_gbe_prem_steps(gbe_result_j: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    steps.push(make_step(
        "PREM Model (11 density layers)",
        "Inner Core → Outer Core → Mantle → Crust",
        format!("Numerical integration with {} steps", PREM_NUM_STEPS),
    ));

    steps.push(make_step(
        "Mass Enclosed Integration",
        "M(r) = 4π ∫₀ʳ ρ(r′)r′² dr′",
        "Mass profile computed".to_string(),
    ));

    steps.push(make_step(
        "GBE Integration Result",
        "U = 4πG ∫₀ᴿ ρ(r)M(r)r dr",
        format!("{} Joules", format_wiki_number(gbe_result_j)),
    ));

    let tons_of_tnt = gbe_result_j / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        &format!("{} J ÷ 4.184×10⁹", format_wiki_number(gbe_result_j)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(gbe_result_j);
    let wiki_reference = "2.487×10³² J";

    WikiExportData {
        title: "GBE Calculation (PREM Model) - Earth".to_string(),
        calculator_type: "gbe".to_string(),
        mode: Some("prem".to_string()),
        inputs: vec![
            make_input("Body", "Earth".to_string(), None),
            make_input("Mass", "5.972×10²⁴".to_string(), Some("kg")),
            make_input("Radius", "6.371×10⁶".to_string(), Some("m")),
        ],
        steps,
        final_result: gbe_result(
            format_wiki_number(gbe_result_j),
            tier,
            vec![
                conversion("Wikipedia Reference", wiki_reference.to_string()),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
                conversion("Teratons", format_wiki_number(tons_of_tnt / 1e12)),
                conversion("Exatons", format_wiki_number(tons_of_tnt / 1e18)),
            ],
        ),
    }
}

/// Generate steps for Polytropic GBE calculation (Stars).
pub fn generate_gbe_polytropic_steps(
    mass_kg: f64,
    radius_m: f64,
    polytropic_index: f64,
    star_name: Option<&str>,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let mass_squared = mass_kg * mass_kg;
    steps.push(make_step(
        "Calculate M²",
        &format!(
            "M² = {} × {}",
            format_wiki_number(mass_kg),
            format_wiki_number(mass_kg)
        ),
        format!("{} kg²", format_wiki_number(mass_squared)),
    ));

    let numerator = 3.0 * G * mass_squared;
    steps.push(make_step(
        "Calculate Numerator (3 × G × M²)",
        &format!("3 × 6.6743×10⁻¹¹ × {}", format_wiki_number(mass_squared)),
        format_wiki_number(numerator),
    ));

    let index_raw = crate::format::js_number_to_string(polytropic_index);
    let denominator = radius_m * (5.0 - polytropic_index);
    steps.push(make_step(
        "Calculate Denominator (R × (5 - n))",
        &format!("{} × (5 - {})", format_wiki_number(radius_m), index_raw),
        format_wiki_number(denominator),
    ));

    // Validates n in [0, 5) and computes the final value with the formula.
    let gbe = match calculate_gbe_polytropic(mass_kg, radius_m, polytropic_index) {
        Ok(value) => value,
        Err(_) => f64::NAN,
    };
    steps.push(make_step(
        "Calculate GBE",
        &format!(
            "GBE = {} / {}",
            format_wiki_number(numerator),
            format_wiki_number(denominator)
        ),
        format!("{} Joules", format_wiki_number(gbe)),
    ));

    let tons_of_tnt = gbe / TNT_JOULES_PER_TON;
    let foe = gbe / 1e44;
    steps.push(make_step(
        "Convert to Energy Units",
        &format!("Foe = {} J / 10⁴⁴", format_wiki_number(gbe)),
        format!(
            "{} Tons TNT | {} Foe",
            format_wiki_number(tons_of_tnt),
            format_wiki_number(foe)
        ),
    ));

    let tier = tier_from_joules(gbe);
    let suffix = star_name
        .filter(|name| !name.is_empty())
        .map(|name| format!(" - {}", name))
        .unwrap_or_default();

    WikiExportData {
        title: format!("GBE Calculation (Polytropic){}", suffix),
        calculator_type: "gbe".to_string(),
        mode: Some("polytropic".to_string()),
        inputs: vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Radius", format_wiki_number(radius_m), Some("m")),
            make_input("Polytropic Index", index_raw, None),
        ],
        steps,
        final_result: gbe_result(
            format_wiki_number(gbe),
            tier,
            vec![
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
                conversion("Teratons", format_wiki_number(tons_of_tnt / 1e12)),
                conversion("Exatons", format_wiki_number(tons_of_tnt / 1e18)),
                conversion("Foe (10⁴⁴ J)", format_wiki_number(foe)),
            ],
        ),
    }
}
