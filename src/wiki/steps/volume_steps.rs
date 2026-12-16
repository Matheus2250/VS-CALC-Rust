//! Volume Calculator Step Generators.
//! Generates WikiExportData for all volume shape calculations.

use crate::formulas::volume::{
    box_volume, cone, cylinder, ellipsoid, frustum, hemisphere, hollow_cylinder, hollow_sphere,
    sphere,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};
use std::collections::HashMap;

fn make_step(label: &str, substitution: String, result: String) -> CalculationStep {
    CalculationStep {
        label: label.to_string(),
        formula: None,
        substitution: Some(substitution),
        result,
        note: None,
    }
}

fn make_input(label: &str, value: String, unit: &str) -> WikiInput {
    WikiInput {
        label: label.to_string(),
        value,
        unit: Some(unit.to_string()),
    }
}

fn conversion(label: &str, value: String) -> WikiConversion {
    WikiConversion {
        label: label.to_string(),
        value,
    }
}

fn standard_conversions(volume: f64, volume_cm3: f64) -> Vec<WikiConversion> {
    vec![
        conversion("cm³", format_wiki_number(volume_cm3)),
        conversion("Liters", format_wiki_number(volume * 1000.0)),
    ]
}

fn export(
    title: &str,
    mode: &str,
    inputs: Vec<WikiInput>,
    steps: Vec<CalculationStep>,
    volume: f64,
    _volume_cm3: f64,
    conversions: Vec<WikiConversion>,
) -> WikiExportData {
    WikiExportData {
        title: title.to_string(),
        calculator_type: "volume".to_string(),
        mode: Some(mode.to_string()),
        inputs,
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(volume),
            primary_unit: "m³".to_string(),
            tier: None,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions,
        },
    }
}

/// Generate steps for Sphere volume calculation. Formula: V = (4/3)πr³
pub fn generate_sphere_steps(radius: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let r_cubed = radius.powi(3);
    steps.push(make_step(
        "Calculate r³",
        format!(
            "r³ = {} × {} × {}",
            format_wiki_number(radius),
            format_wiki_number(radius),
            format_wiki_number(radius)
        ),
        format!("{} m³", format_wiki_number(r_cubed)),
    ));

    let volume = sphere(radius);
    steps.push(make_step(
        "Calculate Volume",
        format!("V = (4/3) × π × {}", format_wiki_number(r_cubed)),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Sphere Volume Calculation",
        "sphere",
        vec![make_input("Radius", format_wiki_number(radius), "m")],
        steps,
        volume,
        volume_cm3,
        vec![
            conversion("cm³", format_wiki_number(volume_cm3)),
            conversion("Liters", format_wiki_number(volume * 1000.0)),
            conversion("km³", format_wiki_number(volume / 1e9)),
        ],
    )
}

/// Generate steps for Hemisphere volume calculation. Formula: V = (2/3)πr³
pub fn generate_hemisphere_steps(radius: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let r_cubed = radius.powi(3);
    steps.push(make_step(
        "Calculate r³",
        format!("r³ = {}³", format_wiki_number(radius)),
        format!("{} m³", format_wiki_number(r_cubed)),
    ));

    let volume = hemisphere(radius);
    steps.push(make_step(
        "Calculate Volume",
        format!("V = (2/3) × π × {}", format_wiki_number(r_cubed)),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Hemisphere Volume Calculation",
        "hemisphere",
        vec![make_input("Radius", format_wiki_number(radius), "m")],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Cylinder volume calculation. Formula: V = πr²h
pub fn generate_cylinder_steps(radius: f64, height: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let r_squared = radius.powi(2);
    steps.push(make_step(
        "Calculate r²",
        format!(
            "r² = {} × {}",
            format_wiki_number(radius),
            format_wiki_number(radius)
        ),
        format!("{} m²", format_wiki_number(r_squared)),
    ));

    let base_area = std::f64::consts::PI * r_squared;
    steps.push(make_step(
        "Calculate base area",
        format!("A = π × {}", format_wiki_number(r_squared)),
        format!("{} m²", format_wiki_number(base_area)),
    ));

    let volume = cylinder(radius, height);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = {} m² × {} m",
            format_wiki_number(base_area),
            format_wiki_number(height)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Cylinder Volume Calculation",
        "cylinder",
        vec![
            make_input("Radius", format_wiki_number(radius), "m"),
            make_input("Height", format_wiki_number(height), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Cone volume calculation. Formula: V = (1/3)πr²h
pub fn generate_cone_steps(radius: f64, height: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let r_squared = radius.powi(2);
    steps.push(make_step(
        "Calculate r²",
        format!("r² = {}²", format_wiki_number(radius)),
        format!("{} m²", format_wiki_number(r_squared)),
    ));

    let volume = cone(radius, height);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = (1/3) × π × {} × {}",
            format_wiki_number(r_squared),
            format_wiki_number(height)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Cone Volume Calculation",
        "cone",
        vec![
            make_input("Radius", format_wiki_number(radius), "m"),
            make_input("Height", format_wiki_number(height), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Ellipsoid volume calculation. Formula: V = (4/3)πabc
pub fn generate_ellipsoid_steps(a: f64, b: f64, c: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let abc = a * b * c;
    steps.push(make_step(
        "Calculate a × b × c",
        format!(
            "{} × {} × {}",
            format_wiki_number(a),
            format_wiki_number(b),
            format_wiki_number(c)
        ),
        format!("{} m³", format_wiki_number(abc)),
    ));

    let volume = ellipsoid(a, b, c);
    steps.push(make_step(
        "Calculate Volume",
        format!("V = (4/3) × π × {}", format_wiki_number(abc)),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Ellipsoid Volume Calculation",
        "ellipsoid",
        vec![
            make_input("Semi-axis A", format_wiki_number(a), "m"),
            make_input("Semi-axis B", format_wiki_number(b), "m"),
            make_input("Semi-axis C", format_wiki_number(c), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Box volume calculation. Formula: V = l × w × h
pub fn generate_box_steps(length: f64, width: f64, height: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let volume = box_volume(length, width, height);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = {} × {} × {}",
            format_wiki_number(length),
            format_wiki_number(width),
            format_wiki_number(height)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Box Volume Calculation",
        "box",
        vec![
            make_input("Length", format_wiki_number(length), "m"),
            make_input("Width", format_wiki_number(width), "m"),
            make_input("Height", format_wiki_number(height), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Frustum volume calculation. Formula: V = (1/3)πh(r₁² + r₁r₂ + r₂²)
pub fn generate_frustum_steps(top_radius: f64, bottom_radius: f64, height: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let r1_sq = top_radius.powi(2);
    let r2_sq = bottom_radius.powi(2);
    let r1r2 = top_radius * bottom_radius;
    steps.push(make_step(
        "Calculate radii terms",
        format!(
            "r₁² = {}, r₂² = {}, r₁×r₂ = {}",
            format_wiki_number(r1_sq),
            format_wiki_number(r2_sq),
            format_wiki_number(r1r2)
        ),
        format!("Sum = {} m²", format_wiki_number(r1_sq + r1r2 + r2_sq)),
    ));

    let volume = frustum(top_radius, bottom_radius, height);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = (1/3) × π × {} × {}",
            format_wiki_number(height),
            format_wiki_number(r1_sq + r1r2 + r2_sq)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Frustum Volume Calculation",
        "frustum",
        vec![
            make_input("Top Radius", format_wiki_number(top_radius), "m"),
            make_input("Bottom Radius", format_wiki_number(bottom_radius), "m"),
            make_input("Height", format_wiki_number(height), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Hollow Cylinder volume calculation. Formula: V = πh(R² - r²)
pub fn generate_hollow_cylinder_steps(
    outer_radius: f64,
    inner_radius: f64,
    height: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let outer_sq = outer_radius.powi(2);
    let inner_sq = inner_radius.powi(2);
    steps.push(make_step(
        "Calculate R² and r²",
        format!(
            "R² = {}, r² = {}",
            format_wiki_number(outer_sq),
            format_wiki_number(inner_sq)
        ),
        format!("R² - r² = {} m²", format_wiki_number(outer_sq - inner_sq)),
    ));

    let volume = hollow_cylinder(outer_radius, inner_radius, height);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = π × {} × {}",
            format_wiki_number(height),
            format_wiki_number(outer_sq - inner_sq)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Hollow Cylinder Volume Calculation",
        "hollowCylinder",
        vec![
            make_input("Outer Radius", format_wiki_number(outer_radius), "m"),
            make_input("Inner Radius", format_wiki_number(inner_radius), "m"),
            make_input("Height", format_wiki_number(height), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generate steps for Hollow Sphere volume calculation. Formula: V = (4/3)π(R³ - r³)
pub fn generate_hollow_sphere_steps(outer_radius: f64, inner_radius: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let outer_cubed = outer_radius.powi(3);
    let inner_cubed = inner_radius.powi(3);
    steps.push(make_step(
        "Calculate R³ and r³",
        format!(
            "R³ = {}, r³ = {}",
            format_wiki_number(outer_cubed),
            format_wiki_number(inner_cubed)
        ),
        format!(
            "R³ - r³ = {} m³",
            format_wiki_number(outer_cubed - inner_cubed)
        ),
    ));

    let volume = hollow_sphere(outer_radius, inner_radius);
    steps.push(make_step(
        "Calculate Volume",
        format!(
            "V = (4/3) × π × {}",
            format_wiki_number(outer_cubed - inner_cubed)
        ),
        format!("{} m³", format_wiki_number(volume)),
    ));

    let volume_cm3 = volume * 1e6;
    steps.push(make_step(
        "Convert to cm³",
        format!("{} m³ × 10⁶", format_wiki_number(volume)),
        format!("{} cm³", format_wiki_number(volume_cm3)),
    ));

    export(
        "Hollow Sphere Volume Calculation",
        "hollowSphere",
        vec![
            make_input("Outer Radius", format_wiki_number(outer_radius), "m"),
            make_input("Inner Radius", format_wiki_number(inner_radius), "m"),
        ],
        steps,
        volume,
        volume_cm3,
        standard_conversions(volume, volume_cm3),
    )
}

/// Generic function to generate volume steps based on type.
pub fn generate_volume_steps(
    volume_type: &str,
    params: &HashMap<String, f64>,
) -> Option<WikiExportData> {
    let get = |key: &str| params.get(key).copied().unwrap_or(f64::NAN);
    match volume_type {
        "sphere" => Some(generate_sphere_steps(get("radius"))),
        "hemisphere" => Some(generate_hemisphere_steps(get("radius"))),
        "cylinder" => Some(generate_cylinder_steps(get("radius"), get("height"))),
        "cone" => Some(generate_cone_steps(get("radius"), get("height"))),
        "ellipsoid" => Some(generate_ellipsoid_steps(
            get("semiA"),
            get("semiB"),
            get("semiC"),
        )),
        "box" => Some(generate_box_steps(
            get("length"),
            get("width"),
            get("height"),
        )),
        "frustum" => Some(generate_frustum_steps(
            get("topRadius"),
            get("bottomRadius"),
            get("height"),
        )),
        "hollowCylinder" => Some(generate_hollow_cylinder_steps(
            get("outerRadius"),
            get("innerRadius"),
            get("height"),
        )),
        "hollowSphere" => Some(generate_hollow_sphere_steps(
            get("outerRadius"),
            get("innerRadius"),
        )),
        _ => None,
    }
}
