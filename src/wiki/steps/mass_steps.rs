//! Mass Calculator Step Generators.
//! Generates WikiExportData for mass calculations.

use crate::formulas::mass::mass_from_volume;
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};
use std::collections::HashMap;

fn or_zero(value: Option<f64>) -> f64 {
    match value {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 0.0,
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

/// Generate steps for Mass from Volume calculation.
pub fn generate_mass_from_volume_steps(
    volume_m3: f64,
    density: f64,
    material_name: &str,
    volume_method: Option<&str>,
    volume_params: Option<&HashMap<String, f64>>,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Volume calculation step (if using shape)
    let use_shape = match (volume_method, volume_params) {
        (Some(method), Some(params)) if !method.is_empty() && method != "from_volume" => {
            Some((method, params))
        }
        _ => None,
    };

    if let Some((method, params)) = use_shape {
        let get = |key: &str| format_wiki_number(or_zero(params.get(key).copied()));
        let volume_substitution = match method {
            "quick_sphere" => format!("V = (4/3) × π × {}³", get("radius")),
            "quick_cylinder" => format!("V = π × {}² × {}", get("radius"), get("height")),
            "quick_box" => format!(
                "V = {} × {} × {}",
                get("length"),
                get("width"),
                get("height")
            ),
            _ => String::new(),
        };

        if !volume_substitution.is_empty() {
            steps.push(make_step(
                "Calculate Volume",
                volume_substitution,
                format!("{} m³", format_wiki_number(volume_m3)),
            ));
        }
    } else {
        steps.push(make_step(
            "Input Volume",
            format!("Volume = {} m³", format_wiki_number(volume_m3)),
            format!("{} m³", format_wiki_number(volume_m3)),
        ));
    }

    steps.push(make_step(
        &format!("Material Density ({})", material_name),
        format!("ρ = {} kg/m³", format_wiki_number(density)),
        format!("{} kg/m³", format_wiki_number(density)),
    ));

    let mass_kg = mass_from_volume(volume_m3, density);
    steps.push(make_step(
        "Calculate Mass",
        format!(
            "M = {} kg/m³ × {} m³",
            format_wiki_number(density),
            format_wiki_number(volume_m3)
        ),
        format!("{} kg", format_wiki_number(mass_kg)),
    ));

    let tons = mass_kg / 1000.0;
    steps.push(make_step(
        "Convert to tons",
        format!("{} kg / 1000", format_wiki_number(mass_kg)),
        format!("{} tons", format_wiki_number(tons)),
    ));

    // Build inputs
    let mut inputs = vec![
        make_input("Volume", format_wiki_number(volume_m3), Some("m³")),
        make_input("Material", material_name.to_string(), None),
        make_input("Density", format_wiki_number(density), Some("kg/m³")),
    ];

    if let Some(params) = volume_params {
        if let Some(v) = params.get("radius").copied().filter(|v| !v.is_nan()) {
            inputs.push(make_input("Radius", format_wiki_number(v), Some("m")));
        }
        if let Some(v) = params.get("height").copied().filter(|v| !v.is_nan()) {
            inputs.push(make_input("Height", format_wiki_number(v), Some("m")));
        }
        if let Some(v) = params.get("length").copied().filter(|v| !v.is_nan()) {
            inputs.push(make_input("Length", format_wiki_number(v), Some("m")));
        }
        if let Some(v) = params.get("width").copied().filter(|v| !v.is_nan()) {
            inputs.push(make_input("Width", format_wiki_number(v), Some("m")));
        }
    }

    let mode = volume_method
        .filter(|m| !m.is_empty())
        .unwrap_or("from_volume");

    WikiExportData {
        title: "Mass Calculation".to_string(),
        calculator_type: "mass".to_string(),
        mode: Some(mode.to_string()),
        inputs,
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(mass_kg),
            primary_unit: "kg".to_string(),
            tier: None,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Grams", format_wiki_number(mass_kg * 1000.0)),
                conversion("Metric Tons", format_wiki_number(tons)),
                conversion("Kilotons", format_wiki_number(tons / 1000.0)),
                conversion("Pounds", format_wiki_number(mass_kg * 2.205)),
            ],
        },
    }
}
