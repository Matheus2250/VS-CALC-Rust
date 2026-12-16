//! Force Step Generators.
//! Generates WikiExportData for force, torque, and work calculations.

use crate::formulas::force::{
    force_from_mass_acceleration, force_to_mass, get_lifting_strength_tier, torque_from_force,
    work_from_force,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForceInput {
    pub mass_kg: f64,
    pub acceleration_ms2: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TorqueInput {
    pub lever_arm_m: f64,
    pub force_n: f64,
    pub angle_deg: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkInput {
    pub force_n: f64,
    pub distance_m: f64,
    pub angle_deg: f64,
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

pub fn generate_force_steps(input: ForceInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let force_n = force_from_mass_acceleration(input.mass_kg, input.acceleration_ms2);
    let mass_eq = force_to_mass(force_n);
    let tier = get_lifting_strength_tier(force_n);
    steps.push(make_step(
        "Calculate Force",
        format!(
            "F = {} * {}",
            format_wiki_number(input.mass_kg),
            format_wiki_number(input.acceleration_ms2)
        ),
        format!("{} N", format_wiki_number(force_n)),
    ));

    WikiExportData {
        title: "Force Calculation".to_string(),
        calculator_type: "force".to_string(),
        mode: Some("force".to_string()),
        inputs: vec![
            make_input("Mass", format_wiki_number(input.mass_kg), "kg"),
            make_input(
                "Acceleration",
                format_wiki_number(input.acceleration_ms2),
                "m/s^2",
            ),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(force_n),
            primary_unit: "N".to_string(),
            tier: Some(tier.to_string()),
            tier_type: TierType::LiftingStrength,
            speed_tier: None,
            conversions: vec![
                conversion("Equivalent Mass (kg)", format_wiki_number(mass_eq.kg)),
                conversion("Metric Tons", format_wiki_number(mass_eq.metric_tons)),
            ],
        },
    }
}

pub fn generate_torque_steps(input: TorqueInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let torque = torque_from_force(input.lever_arm_m, input.force_n, input.angle_deg);
    steps.push(make_step(
        "Calculate Torque",
        format!(
            "tau = {} * {} * sin({} deg)",
            format_wiki_number(input.lever_arm_m),
            format_wiki_number(input.force_n),
            format_wiki_number(input.angle_deg)
        ),
        format!("{} N*m", format_wiki_number(torque)),
    ));

    WikiExportData {
        title: "Torque Calculation".to_string(),
        calculator_type: "force".to_string(),
        mode: Some("torque".to_string()),
        inputs: vec![
            make_input("Lever Arm", format_wiki_number(input.lever_arm_m), "m"),
            make_input("Force", format_wiki_number(input.force_n), "N"),
            make_input("Angle", format_wiki_number(input.angle_deg), "deg"),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(torque),
            primary_unit: "N*m".to_string(),
            tier: None,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: Vec::new(),
        },
    }
}

pub fn generate_work_steps(input: WorkInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let work = work_from_force(input.force_n, input.distance_m, input.angle_deg);
    steps.push(make_step(
        "Calculate Work",
        format!(
            "W = {} * {} * cos({} deg)",
            format_wiki_number(input.force_n),
            format_wiki_number(input.distance_m),
            format_wiki_number(input.angle_deg)
        ),
        format!("{} J", format_wiki_number(work)),
    ));

    WikiExportData {
        title: "Work Calculation".to_string(),
        calculator_type: "force".to_string(),
        mode: Some("work".to_string()),
        inputs: vec![
            make_input("Force", format_wiki_number(input.force_n), "N"),
            make_input("Distance", format_wiki_number(input.distance_m), "m"),
            make_input("Angle", format_wiki_number(input.angle_deg), "deg"),
        ],
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(work),
            primary_unit: "J".to_string(),
            tier: None,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Kilojoules", format_wiki_number(work / 1e3)),
                conversion("Megajoules", format_wiki_number(work / 1e6)),
                conversion("Gigajoules", format_wiki_number(work / 1e9)),
            ],
        },
    }
}
