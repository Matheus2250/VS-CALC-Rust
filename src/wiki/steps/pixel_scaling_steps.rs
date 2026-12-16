//! Pixel Scaling Step Generators.
//! Generates WikiExportData for angsize calculations.

use crate::formulas::pixel_scaling::{ang_size_distance, ang_size_object};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

const LIGHT_YEAR_METERS: f64 = 9_460_730_472_580_800.0;

fn distance_unit_to_meters(value: f64, unit: &str) -> f64 {
    match unit {
        "m" => value,
        "cm" => value / 100.0,
        "mm" => value / 1000.0,
        "km" => value * 1000.0,
        "ly" => value * LIGHT_YEAR_METERS,
        _ => f64::NAN,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AngSizeDistanceInput {
    pub object_size: f64,
    pub object_size_unit: String,
    pub object_px: f64,
    pub panel_px: f64,
    pub fov: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AngSizeObjectInput {
    pub distance: f64,
    pub distance_unit: String,
    pub object_px: f64,
    pub panel_px: f64,
    pub fov: f64,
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

fn size_conversions(meters: f64) -> Vec<WikiConversion> {
    vec![
        conversion(
            "Centimeters",
            format!("{} cm", format_wiki_number(meters * 100.0)),
        ),
        conversion("Meters", format!("{} m", format_wiki_number(meters))),
        conversion(
            "Kilometers",
            format!("{} km", format_wiki_number(meters / 1000.0)),
        ),
        conversion(
            "Light-years",
            format!("{} ly", format_wiki_number(meters / LIGHT_YEAR_METERS)),
        ),
    ]
}

fn pixel_result(primary_value: String, conversions: Vec<WikiConversion>) -> WikiFinalResult {
    WikiFinalResult {
        primary_value,
        primary_unit: "meters".to_string(),
        tier: None,
        tier_type: TierType::AttackPotency,
        speed_tier: None,
        conversions,
    }
}

/// Generate steps for Angsize → Distance calculation.
pub fn generate_ang_size_distance_steps(input: AngSizeDistanceInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Convert size to meters
    let object_size_m = distance_unit_to_meters(input.object_size, &input.object_size_unit);

    if input.object_size_unit != "m" {
        steps.push(make_step(
            "Convert Object Size to Meters",
            format!(
                "{} {} = {} m",
                format_wiki_number(input.object_size),
                input.object_size_unit,
                format_wiki_number(object_size_m)
            ),
            format!("{} m", format_wiki_number(object_size_m)),
        ));
    }

    // Calculate FOV in radians
    let fov_rad = input.fov * (std::f64::consts::PI / 180.0);
    let tan_half_fov = (fov_rad / 2.0).tan();
    steps.push(make_step(
        "Calculate tan(FOV/2)",
        format!(
            "tan({}°/2) = tan({}°)",
            format_wiki_number(input.fov),
            format_wiki_number(input.fov / 2.0)
        ),
        format_wiki_number(tan_half_fov),
    ));

    // Calculate numerator
    let numerator = object_size_m * input.panel_px;
    steps.push(make_step(
        "Calculate Numerator (ObjectSize × PanelPx)",
        format!(
            "{} × {}",
            format_wiki_number(object_size_m),
            format_wiki_number(input.panel_px)
        ),
        format_wiki_number(numerator),
    ));

    // Calculate denominator
    let denominator = input.object_px * 2.0 * tan_half_fov;
    steps.push(make_step(
        "Calculate Denominator (ObjectPx × 2 × tan(FOV/2))",
        format!(
            "{} × 2 × {}",
            format_wiki_number(input.object_px),
            format_wiki_number(tan_half_fov)
        ),
        format_wiki_number(denominator),
    ));

    // Calculate distance
    let distance_m = ang_size_distance(object_size_m, input.object_px, input.panel_px, input.fov);
    steps.push(make_step(
        "Calculate Distance",
        format!(
            "{} / {}",
            format_wiki_number(numerator),
            format_wiki_number(denominator)
        ),
        format!("{} meters", format_wiki_number(distance_m)),
    ));

    WikiExportData {
        title: "Pixel Scaling - Distance Calculation".to_string(),
        calculator_type: "pixelScaling".to_string(),
        mode: Some("angsize_distance".to_string()),
        inputs: vec![
            make_input(
                "Object Size",
                format_wiki_number(input.object_size),
                Some(&input.object_size_unit),
            ),
            make_input(
                "Object Height",
                format_wiki_number(input.object_px),
                Some("px"),
            ),
            make_input(
                "Panel Height",
                format_wiki_number(input.panel_px),
                Some("px"),
            ),
            make_input("Field of View", format_wiki_number(input.fov), Some("°")),
        ],
        steps,
        final_result: pixel_result(format_wiki_number(distance_m), size_conversions(distance_m)),
    }
}

/// Generate steps for Angsize → Object Size calculation.
pub fn generate_ang_size_object_steps(input: AngSizeObjectInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Convert distance to meters
    let distance_m = distance_unit_to_meters(input.distance, &input.distance_unit);

    if input.distance_unit != "m" {
        steps.push(make_step(
            "Convert Distance to Meters",
            format!(
                "{} {} = {} m",
                format_wiki_number(input.distance),
                input.distance_unit,
                format_wiki_number(distance_m)
            ),
            format!("{} m", format_wiki_number(distance_m)),
        ));
    }

    // Calculate FOV in radians
    let fov_rad = input.fov * (std::f64::consts::PI / 180.0);
    let tan_half_fov = (fov_rad / 2.0).tan();
    steps.push(make_step(
        "Calculate tan(FOV/2)",
        format!(
            "tan({}°/2) = tan({}°)",
            format_wiki_number(input.fov),
            format_wiki_number(input.fov / 2.0)
        ),
        format_wiki_number(tan_half_fov),
    ));

    // Calculate pixel ratio
    let pixel_ratio = input.object_px / input.panel_px;
    steps.push(make_step(
        "Calculate Pixel Ratio (ObjectPx / PanelPx)",
        format!(
            "{} / {}",
            format_wiki_number(input.object_px),
            format_wiki_number(input.panel_px)
        ),
        format_wiki_number(pixel_ratio),
    ));

    // Calculate object size
    let object_size_m = ang_size_object(distance_m, input.object_px, input.panel_px, input.fov);
    steps.push(make_step(
        "Calculate Object Size",
        format!(
            "2 × {} × {} × {}",
            format_wiki_number(tan_half_fov),
            format_wiki_number(distance_m),
            format_wiki_number(pixel_ratio)
        ),
        format!("{} meters", format_wiki_number(object_size_m)),
    ));

    WikiExportData {
        title: "Pixel Scaling - Object Size Calculation".to_string(),
        calculator_type: "pixelScaling".to_string(),
        mode: Some("angsize_object".to_string()),
        inputs: vec![
            make_input(
                "Distance",
                format_wiki_number(input.distance),
                Some(&input.distance_unit),
            ),
            make_input(
                "Object Height",
                format_wiki_number(input.object_px),
                Some("px"),
            ),
            make_input(
                "Panel Height",
                format_wiki_number(input.panel_px),
                Some("px"),
            ),
            make_input("Field of View", format_wiki_number(input.fov), Some("°")),
        ],
        steps,
        final_result: pixel_result(
            format_wiki_number(object_size_m),
            size_conversions(object_size_m),
        ),
    }
}
