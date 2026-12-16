//! Speed Calculator Step Generators.
//! Generates WikiExportData for all speed calculation modes.

use crate::constants::MS_TO_MPH;
use crate::formulas::energy::{get_speed_tier, speed_conversions, throwing_speed_ms};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

const MACH: f64 = 343.0;

fn distance_to_meters(value: f64, unit: &str) -> f64 {
    match unit {
        "m" => value,
        "cm" => value / 100.0,
        "mm" => value / 1000.0,
        "km" => value * 1000.0,
        _ => f64::NAN,
    }
}

fn time_to_seconds(value: f64, unit: &str) -> f64 {
    match unit {
        "s" => value,
        "ms" => value / 1000.0,
        "min" => value * 60.0,
        "h" => value * 3600.0,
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

fn final_result(
    primary_value: String,
    speed_tier: Option<String>,
    conversions: Vec<WikiConversion>,
) -> WikiFinalResult {
    WikiFinalResult {
        primary_value,
        primary_unit: "m/s".to_string(),
        tier: None,
        tier_type: TierType::AttackPotency,
        speed_tier,
        conversions,
    }
}

/// Generate steps for Basic Speed calculation (distance/time).
pub fn generate_basic_speed_steps(
    distance: f64,
    distance_unit: impl AsRef<str>,
    time: f64,
    time_unit: impl AsRef<str>,
) -> WikiExportData {
    let distance_unit = distance_unit.as_ref();
    let time_unit = time_unit.as_ref();
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Convert to base units
    let distance_m = distance_to_meters(distance, distance_unit);
    let time_s = time_to_seconds(time, time_unit);

    if distance_unit != "m" {
        steps.push(make_step(
            "Convert distance to meters",
            format!(
                "{} {} = {} m",
                format_wiki_number(distance),
                distance_unit,
                format_wiki_number(distance_m)
            ),
            format!("{} m", format_wiki_number(distance_m)),
        ));
    }

    if time_unit != "s" {
        steps.push(make_step(
            "Convert time to seconds",
            format!(
                "{} {} = {} s",
                format_wiki_number(time),
                time_unit,
                format_wiki_number(time_s)
            ),
            format!("{} s", format_wiki_number(time_s)),
        ));
    }

    let speed_ms = distance_m / time_s;
    steps.push(make_step(
        "Calculate Speed",
        format!(
            "v = {} m / {} s",
            format_wiki_number(distance_m),
            format_wiki_number(time_s)
        ),
        format!("{} m/s", format_wiki_number(speed_ms)),
    ));

    let conv = speed_conversions(speed_ms);
    let (kmh, mach, percent_c) = (conv.kmh, conv.mach, conv.percent_c);

    steps.push(make_step(
        "Convert to other units",
        format!(
            "{} m/s × 3.6 = {} km/h",
            format_wiki_number(speed_ms),
            format_wiki_number(kmh)
        ),
        format!(
            "{} km/h | Mach {} | {}% c",
            format_wiki_number(kmh),
            format_wiki_number(mach),
            format_wiki_number(percent_c)
        ),
    ));

    let speed_tier = get_speed_tier(speed_ms).map(str::to_string);

    WikiExportData {
        title: "Speed Calculation".to_string(),
        calculator_type: "speed".to_string(),
        mode: Some("basic".to_string()),
        inputs: vec![
            make_input("Distance", format_wiki_number(distance), distance_unit),
            make_input("Time", format_wiki_number(time), time_unit),
        ],
        steps,
        final_result: final_result(
            format_wiki_number(speed_ms),
            speed_tier,
            vec![
                conversion("km/h", format_wiki_number(kmh)),
                conversion("mph", format_wiki_number(speed_ms * MS_TO_MPH)),
                conversion("Mach", format_wiki_number(mach)),
                conversion("% of light", format!("{}%", format_wiki_number(percent_c))),
            ],
        ),
    }
}

/// Generate steps for Projectile Dodge speed calculation.
pub fn generate_projectile_dodge_steps(
    char_dist_m: f64,
    proj_speed_ms: f64,
    proj_dist_m: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let speed_ms = (char_dist_m * proj_speed_ms) / proj_dist_m;
    steps.push(make_step(
        "Calculate Dodge Speed",
        format!(
            "v = ({} m × {} m/s) / {} m",
            format_wiki_number(char_dist_m),
            format_wiki_number(proj_speed_ms),
            format_wiki_number(proj_dist_m)
        ),
        format!("{} m/s", format_wiki_number(speed_ms)),
    ));

    let conv = speed_conversions(speed_ms);
    let (kmh, mach, percent_c) = (conv.kmh, conv.mach, conv.percent_c);
    let speed_tier = get_speed_tier(speed_ms).map(str::to_string);

    WikiExportData {
        title: "Projectile Dodge Speed Calculation".to_string(),
        calculator_type: "speed".to_string(),
        mode: Some("projectileDodge".to_string()),
        inputs: vec![
            make_input("Character Distance", format_wiki_number(char_dist_m), "m"),
            make_input("Projectile Speed", format_wiki_number(proj_speed_ms), "m/s"),
            make_input("Projectile Distance", format_wiki_number(proj_dist_m), "m"),
        ],
        steps,
        final_result: final_result(
            format_wiki_number(speed_ms),
            speed_tier,
            vec![
                conversion("km/h", format_wiki_number(kmh)),
                conversion("Mach", format_wiki_number(mach)),
                conversion("% of light", format!("{}%", format_wiki_number(percent_c))),
            ],
        ),
    }
}

/// Generate steps for Slow Motion speed calculation.
pub fn generate_slow_mo_steps(
    real_ref_speed_ms: f64,
    apparent_ref_speed_ms: f64,
    apparent_target_speed_ms: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let multiplier = real_ref_speed_ms / apparent_ref_speed_ms;
    steps.push(make_step(
        "Calculate Time Multiplier",
        format!(
            "multiplier = {} / {}",
            format_wiki_number(real_ref_speed_ms),
            format_wiki_number(apparent_ref_speed_ms)
        ),
        format!("{}× time dilation", format_wiki_number(multiplier)),
    ));

    let speed_ms = apparent_target_speed_ms * multiplier;
    steps.push(make_step(
        "Calculate Real Speed",
        format!(
            "v = {} × {}",
            format_wiki_number(apparent_target_speed_ms),
            format_wiki_number(multiplier)
        ),
        format!("{} m/s", format_wiki_number(speed_ms)),
    ));

    let speed_tier = get_speed_tier(speed_ms).map(str::to_string);

    WikiExportData {
        title: "Slow Motion Speed Calculation".to_string(),
        calculator_type: "speed".to_string(),
        mode: Some("slowmo".to_string()),
        inputs: vec![
            make_input(
                "Reference Real Speed",
                format_wiki_number(real_ref_speed_ms),
                "m/s",
            ),
            make_input(
                "Reference Apparent Speed",
                format_wiki_number(apparent_ref_speed_ms),
                "m/s",
            ),
            make_input(
                "Target Apparent Speed",
                format_wiki_number(apparent_target_speed_ms),
                "m/s",
            ),
        ],
        steps,
        final_result: final_result(
            format_wiki_number(speed_ms),
            speed_tier,
            vec![
                conversion(
                    "Time Multiplier",
                    format!("{}×", format_wiki_number(multiplier)),
                ),
                conversion("km/h", format_wiki_number(speed_ms * 3.6)),
                conversion("Mach", format_wiki_number(speed_ms / MACH)),
            ],
        ),
    }
}

/// Generate steps for Throwing Speed calculation.
pub fn generate_throwing_steps(distance_m: f64, angle_deg: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let g = 9.81;

    let angle_rad = angle_deg * (std::f64::consts::PI / 180.0);
    let sin2_theta = (2.0 * angle_rad).sin();
    steps.push(make_step(
        "Calculate sin(2θ)",
        format!(
            "sin(2 × {}°) = sin({}°)",
            format_wiki_number(angle_deg),
            format_wiki_number(2.0 * angle_deg)
        ),
        format_wiki_number(sin2_theta),
    ));

    let speed_ms = throwing_speed_ms(distance_m, angle_deg);
    steps.push(make_step(
        "Calculate Throwing Speed",
        format!(
            "v = √({} × {} / {})",
            format_wiki_number(distance_m),
            g,
            format_wiki_number(sin2_theta)
        ),
        format!("{} m/s", format_wiki_number(speed_ms)),
    ));

    let speed_tier = get_speed_tier(speed_ms).map(str::to_string);

    WikiExportData {
        title: "Throwing Speed Calculation".to_string(),
        calculator_type: "speed".to_string(),
        mode: Some("throwing".to_string()),
        inputs: vec![
            make_input("Distance", format_wiki_number(distance_m), "m"),
            make_input("Angle", format_wiki_number(angle_deg), "°"),
        ],
        steps,
        final_result: final_result(
            format_wiki_number(speed_ms),
            speed_tier,
            vec![
                conversion("km/h", format_wiki_number(speed_ms * 3.6)),
                conversion("mph", format_wiki_number(speed_ms * MS_TO_MPH)),
            ],
        ),
    }
}
