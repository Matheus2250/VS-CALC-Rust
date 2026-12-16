//! Kinetic Impact Step Generators.
//! Generates WikiExportData for kinetic impact / meteor calculations.

use super::tier_from_joules;
use crate::constants::TNT_JOULES_PER_TON;
use crate::formulas::energy::kinetic_energy;
use crate::formulas::mass::mass_from_volume;
use crate::formulas::meteor_entry::{calculate_meteor_entry, MeteorEntryInput};
use crate::formulas::volume::sphere;
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct KineticImpactMassVelocityInput {
    pub mass: f64,
    pub mass_unit: String,
    pub velocity: f64,
    pub velocity_preset: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct KineticImpactSphereInput {
    pub radius: f64,
    pub radius_unit: String,
    pub density: f64,
    pub density_name: String,
    pub velocity: f64,
    pub velocity_preset: Option<String>,
    pub entry_angle_deg: f64,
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

/// Generate steps for Mass + Velocity kinetic impact calculation.
pub fn generate_kinetic_impact_mass_steps(input: KineticImpactMassVelocityInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let v_squared = input.velocity * input.velocity;
    steps.push(make_step(
        "Calculate v²",
        format!(
            "v² = {} × {}",
            format_wiki_number(input.velocity),
            format_wiki_number(input.velocity)
        ),
        format!("{} m²/s²", format_wiki_number(v_squared)),
    ));

    let joules = kinetic_energy(input.mass, input.velocity);
    steps.push(make_step(
        "Calculate Kinetic Energy",
        format!(
            "KE = 0.5 × {} kg × {} m²/s²",
            format_wiki_number(input.mass),
            format_wiki_number(v_squared)
        ),
        format!("{} Joules", format_wiki_number(joules)),
    ));

    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    steps.push(make_step(
        "Convert to TNT Equivalent",
        format!("{} J ÷ 4.184×10⁹", format_wiki_number(joules)),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(joules);

    let mut inputs = vec![
        make_input(
            "Mass",
            format_wiki_number(input.mass),
            Some(&input.mass_unit),
        ),
        make_input("Velocity", format_wiki_number(input.velocity), Some("m/s")),
    ];
    if let Some(preset) = input.velocity_preset.as_deref().filter(|s| !s.is_empty()) {
        inputs.push(make_input("Preset", preset.to_string(), None));
    }

    WikiExportData {
        title: "Kinetic Impact Energy Calculation".to_string(),
        calculator_type: "kineticImpact".to_string(),
        mode: Some("massVelocity".to_string()),
        inputs,
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
            ],
        },
    }
}

/// Generate steps for Sphere + Density kinetic impact (meteor) calculation.
pub fn generate_kinetic_impact_sphere_steps(input: KineticImpactSphereInput) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    // Convert radius to meters
    let mut radius_m = input.radius;
    if input.radius_unit == "km" {
        radius_m = input.radius * 1000.0;
    }

    // Volume calculation
    let volume = sphere(radius_m);
    steps.push(make_step(
        "Calculate Sphere Volume",
        format!("V = (4/3) * pi * {}^3", format_wiki_number(radius_m)),
        format!("{} m^3", format_wiki_number(volume)),
    ));

    // Mass calculation
    let mass = mass_from_volume(volume, input.density);
    steps.push(make_step(
        "Calculate Mass",
        format!(
            "m = {} kg/m^3 * {} m^3",
            format_wiki_number(input.density),
            format_wiki_number(volume)
        ),
        format!("{} kg", format_wiki_number(mass)),
    ));

    // Entry model (ImpactEffects-style)
    let entry = calculate_meteor_entry(MeteorEntryInput {
        diameter_m: radius_m * 2.0,
        density_kg_m3: input.density,
        velocity_ms: input.velocity,
        angle_deg_from_horizontal: input.entry_angle_deg,
    });

    steps.push(make_step(
        "Compute Entry Model",
        "ImpactEffects entry model (Collins et al. 2005)".to_string(),
        format!("v_surface = {} m/s", format_wiki_number(entry.v_surface_ms)),
    ));

    let v_surface_squared = entry.v_surface_ms * entry.v_surface_ms;
    steps.push(make_step(
        "Calculate Surface Kinetic Energy",
        format!(
            "KE_surface = 0.5 * {} kg * {} m^2/s^2",
            format_wiki_number(mass),
            format_wiki_number(v_surface_squared)
        ),
        format!(
            "{} Joules",
            format_wiki_number(entry.kinetic_energy_surface_j)
        ),
    ));

    steps.push(make_step(
        "Energy Lost in Atmosphere",
        format!(
            "{} J - {} J",
            format_wiki_number(entry.kinetic_energy_before_entry_j),
            format_wiki_number(entry.kinetic_energy_surface_j)
        ),
        format!(
            "{} Joules",
            format_wiki_number(entry.energy_lost_atmosphere_j)
        ),
    ));

    steps.push(make_step(
        "Airblast / Impact Energy Used",
        "E_airblast = max(E_lost, E_surface)".to_string(),
        format!("{} Joules", format_wiki_number(entry.airblast_energy_j)),
    ));

    let joules = entry.airblast_energy_j;
    let tons_of_tnt = joules / TNT_JOULES_PER_TON;
    let tier = tier_from_joules(joules);

    let mut inputs = vec![
        make_input(
            "Radius",
            format_wiki_number(input.radius),
            Some(&input.radius_unit),
        ),
        make_input("Material", input.density_name.clone(), None),
        make_input("Density", format_wiki_number(input.density), Some("kg/m^3")),
        make_input(
            "Entry Velocity",
            format_wiki_number(input.velocity),
            Some("m/s"),
        ),
        make_input(
            "Entry Angle",
            format_wiki_number(input.entry_angle_deg),
            Some("deg (from horizontal)"),
        ),
    ];
    if let Some(preset) = input.velocity_preset.as_deref().filter(|s| !s.is_empty()) {
        inputs.push(make_input("Velocity Preset", preset.to_string(), None));
    }

    WikiExportData {
        title: "Meteor Impact Energy Calculation".to_string(),
        calculator_type: "kineticImpact".to_string(),
        mode: Some("sphereDensity".to_string()),
        inputs,
        steps,
        final_result: WikiFinalResult {
            primary_value: format_wiki_number(joules),
            primary_unit: "Joules".to_string(),
            tier,
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: vec![
                conversion(
                    "Calculated Mass",
                    format!("{} kg", format_wiki_number(mass)),
                ),
                conversion(
                    "Surface KE",
                    format!("{} J", format_wiki_number(entry.kinetic_energy_surface_j)),
                ),
                conversion(
                    "Energy Before Entry",
                    format!(
                        "{} J",
                        format_wiki_number(entry.kinetic_energy_before_entry_j)
                    ),
                ),
                conversion(
                    "Energy Lost (Atmosphere)",
                    format!("{} J", format_wiki_number(entry.energy_lost_atmosphere_j)),
                ),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1000.0)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
            ],
        },
    }
}
