//! Destruction Calculator Step Generators.
//! Generates WikiExportData for destruction energy calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};
use std::collections::HashMap;

const TNT_JOULES: f64 = TNT_JOULES_PER_TON;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DestructionStepsInput {
    pub volume_m3: f64,
    pub jcc: f64,
    pub material: String,
    pub destruction_type: String,
    pub volume_method: Option<String>,
    pub volume_params: Option<HashMap<String, f64>>,
}

/// Parameters of volume and the label shown under "Inputs".
const VOLUME_PARAM_LABELS: &[(&str, &str)] = &[
    ("radius", "Radius"),
    ("height", "Height"),
    ("length", "Length"),
    ("width", "Width"),
    ("outerRadius", "Outer Radius"),
    ("innerRadius", "Inner Radius"),
    ("topRadius", "Top Radius"),
    ("bottomRadius", "Bottom Radius"),
    ("a", "Semi-axis a"),
    ("b", "Semi-axis b"),
    ("c", "Semi-axis c"),
];

/// Text of the volume formula for each shape (same formulas as `formulas::volume`).
/// Missing parameter appears as 0. Unknown format returns an empty string.
fn volume_substitution(method: &str, p: &HashMap<String, f64>) -> String {
    let f = |key: &str| format_wiki_number(p.get(key).copied().unwrap_or(0.0));

    match method {
        "sphere" => format!("V = (4/3) × π × {}³", f("radius")),
        "hemisphere" => format!("V = (2/3) × π × {}³", f("radius")),
        "cylinder" => format!("V = π × {}² × {}", f("radius"), f("height")),
        "cone" => format!("V = (1/3) × π × {}² × {}", f("radius"), f("height")),
        "box" => format!("V = {} × {} × {}", f("length"), f("width"), f("height")),
        "ellipsoid" => format!("V = (4/3) × π × {} × {} × {}", f("a"), f("b"), f("c")),
        "frustum" => format!(
            "V = (1/3) × π × {} × ({}² + {} × {} + {}²)",
            f("height"),
            f("topRadius"),
            f("topRadius"),
            f("bottomRadius"),
            f("bottomRadius")
        ),
        "hollowCylinder" => format!(
            "V = π × {} × ({}² − {}²)",
            f("height"),
            f("outerRadius"),
            f("innerRadius")
        ),
        "hollowSphere" => format!(
            "V = (4/3) × π × ({}³ − {}³)",
            f("outerRadius"),
            f("innerRadius")
        ),
        _ => String::new(),
    }
}

fn make_step(label: String, substitution: Option<String>, result: String) -> CalculationStep {
    CalculationStep {
        label,
        formula: None,
        substitution,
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

/// Generate steps for Destruction Energy calculation. Formula: E = Volume (cm³) × J/cc
pub fn generate_destruction_steps(input: DestructionStepsInput) -> WikiExportData {
    let DestructionStepsInput {
        volume_m3,
        jcc,
        material,
        destruction_type,
        volume_method,
        volume_params,
    } = input;
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Step 1: Volume calculation (if using quick volume)
    let use_volume_method = match (volume_method.as_deref(), volume_params.as_ref()) {
        (Some(method), Some(params)) if !method.is_empty() && method != "none" => {
            Some((method, params))
        }
        _ => None,
    };
    if let Some((method, params)) = use_volume_method {
        steps.push(make_step(
            format!("Calculate Volume ({})", method),
            Some(volume_substitution(method, params)),
            format!("{} m³", format_wiki_number(volume_m3)),
        ));
    } else {
        steps.push(make_step(
            "Input Volume".to_string(),
            Some(format!("Volume = {} m³", format_wiki_number(volume_m3))),
            format!("{} m³", format_wiki_number(volume_m3)),
        ));
    }

    // Step 2: Convert m³ to cm³
    let volume_cm3 = volume_m3 * 1e6;
    steps.push(make_step(
        "Convert Volume to cm³".to_string(),
        Some(format!("{} m³ × 10⁶", format_wiki_number(volume_m3))),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    // Step 3: Identify destruction value
    let destruction_type_lower = destruction_type.to_lowercase();
    steps.push(make_step(
        format!("{} value for {}", destruction_type, material),
        Some(format!(
            "VS Battles Wiki standard: {} {}",
            material, destruction_type_lower
        )),
        format!("{} J/cc", format_wiki_number(jcc)),
    ));

    // Step 4: Calculate energy
    let joules = volume_cm3 * jcc;
    steps.push(make_step(
        "Calculate Destruction Energy".to_string(),
        Some(format!(
            "E = {} cm³ × {} J/cc",
            format_wiki_number(volume_cm3),
            format_wiki_number(jcc)
        )),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    // Step 5: Convert to TNT
    let tons_of_tnt = joules / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT".to_string(),
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    // Build inputs array
    let mut inputs = vec![
        make_input("Volume", format_wiki_number(volume_m3), Some("m³")),
        make_input("Material", material.clone(), None),
        make_input("Destruction Type", destruction_type.clone(), None),
        make_input("J/cc Value", format_wiki_number(jcc), Some("J/cc")),
    ];

    // Add volume parameters that were given
    if let Some(params) = volume_params.as_ref() {
        for (key, label) in VOLUME_PARAM_LABELS {
            if let Some(value) = params.get(*key) {
                inputs.push(make_input(label, format_wiki_number(*value), Some("m")));
            }
        }
    }

    WikiExportData {
        title: format!("{} {} Calculation", material, destruction_type),
        calculator_type: "destruction".to_string(),
        mode: Some(destruction_type_lower),
        inputs,
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Kilojoules", format_wiki_number(joules / 1e3)),
                conversion("Megajoules", format_wiki_number(joules / 1e6)),
                conversion("Gigajoules", format_wiki_number(joules / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
                conversion("Teratons", format_wiki_number(tons_of_tnt / 1e12)),
            ],
        },
    }
}
