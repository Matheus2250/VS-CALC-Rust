//! Energy Calculator Step Generators.
//! Generates WikiExportData for all energy calculation modes.

use super::tier_from_joules;
use crate::constants::{C, G, MS_TO_MPH, TNT_JOULES_PER_TON};
use crate::formulas::energy::{
    get_speed_tier, kinetic_energy, mass_energy, omnidirectional_case, orbital_potential_energy,
    potential_energy, relativistic_kinetic_energy, rotational_kinetic_energy,
    OmnidirectionalKEMode,
};
use crate::wiki::markup::format_wiki_number;
use crate::wiki::types::{
    CalculationStep, TierType, WikiConversion, WikiExportData, WikiFinalResult, WikiInput,
};

const SPEED_OF_LIGHT: f64 = C;
const TNT_JOULES: f64 = TNT_JOULES_PER_TON;

fn or_zero(value: Option<f64>) -> f64 {
    match value {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 0.0,
    }
}

fn make_step(label: &str, substitution: Option<String>, result: String) -> CalculationStep {
    CalculationStep {
        label: label.to_string(),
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

fn final_result(
    primary_value: String,
    primary_unit: &str,
    tier: Option<String>,
    speed_tier: Option<String>,
    conversions: Vec<WikiConversion>,
) -> WikiFinalResult {
    WikiFinalResult {
        primary_value,
        primary_unit: primary_unit.to_string(),
        tier,
        tier_type: TierType::AttackPotency,
        speed_tier,
        conversions,
    }
}

fn export(
    title: &str,
    mode: &str,
    inputs: Vec<WikiInput>,
    steps: Vec<CalculationStep>,
    final_result: WikiFinalResult,
) -> WikiExportData {
    WikiExportData {
        title: title.to_string(),
        calculator_type: "energy".to_string(),
        mode: Some(mode.to_string()),
        inputs,
        steps,
        final_result,
    }
}

/// Generate steps for Mass-Energy equivalence calculation. Formula: E = mc^2
pub fn generate_mass_energy_steps(mass_kg: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let c_squared = SPEED_OF_LIGHT * SPEED_OF_LIGHT;
    steps.push(make_step(
        "Square the speed of light",
        Some(format!("c^2 = {}^2", format_wiki_number(SPEED_OF_LIGHT))),
        format!("{} m^2/s^2", format_wiki_number(c_squared)),
    ));

    let energy = mass_energy(mass_kg);
    steps.push(make_step(
        "Calculate Mass-Energy",
        Some(format!(
            "E = {} kg * {} m^2/s^2",
            format_wiki_number(mass_kg),
            format_wiki_number(c_squared)
        )),
        format!("{} Joules", format_wiki_number(energy)),
    ));

    let tons_of_tnt = energy / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J / 4.184x10^9", format_wiki_number(energy))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(energy);

    export(
        "Mass-Energy Calculation",
        "mass_energy",
        vec![make_input("Mass", format_wiki_number(mass_kg), Some("kg"))],
        steps,
        final_result(
            format_wiki_number(energy),
            "Joules",
            tier,
            None,
            vec![
                conversion("Megajoules", format_wiki_number(energy / 1e6)),
                conversion("Gigajoules", format_wiki_number(energy / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    )
}

/// Generate steps for Kinetic Energy calculation. Formula: KE = ½mv²
pub fn generate_kinetic_energy_steps(mass_kg: f64, velocity_ms: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let v_squared = velocity_ms.powi(2);
    steps.push(make_step(
        "Calculate velocity squared",
        Some(format!(
            "v² = {} × {}",
            format_wiki_number(velocity_ms),
            format_wiki_number(velocity_ms)
        )),
        format!("{} m²/s²", format_wiki_number(v_squared)),
    ));

    let ke = kinetic_energy(mass_kg, velocity_ms);
    steps.push(make_step(
        "Calculate Kinetic Energy",
        Some(format!(
            "KE = 0.5 × {} kg × {} m²/s²",
            format_wiki_number(mass_kg),
            format_wiki_number(v_squared)
        )),
        format!("{} Joules", format_wiki_number(ke)),
    ));

    let tons_of_tnt = ke / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(ke))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(ke);

    export(
        "Kinetic Energy Calculation",
        "kinetic",
        vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Velocity", format_wiki_number(velocity_ms), Some("m/s")),
        ],
        steps,
        final_result(
            format_wiki_number(ke),
            "Joules",
            tier,
            None,
            vec![
                conversion("Kilojoules", format_wiki_number(ke / 1e3)),
                conversion("Megajoules", format_wiki_number(ke / 1e6)),
                conversion("Gigajoules", format_wiki_number(ke / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    )
}

/// Generate steps for Omnidirectional Kinetic Energy calculation.
pub fn generate_omnidirectional_energy_steps(
    mass_kg: f64,
    velocity_ms: f64,
    mode: OmnidirectionalKEMode,
    use_relativistic: bool,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let config = omnidirectional_case(mode);

    let v_squared = velocity_ms.powi(2);
    let classical_ke = config.coefficient * mass_kg * v_squared;
    let relativistic_base_ke = if use_relativistic {
        Some(relativistic_kinetic_energy(mass_kg, velocity_ms))
    } else {
        None
    };
    let ke = if use_relativistic {
        config.relativistic_multiplier * or_zero(relativistic_base_ke)
    } else {
        classical_ke
    };

    steps.push(make_step(
        "Select Omnidirectional Case",
        Some(config.label.to_string()),
        if use_relativistic {
            format!(
                "Using relativistic multiplier {} x ((gamma - 1)mc^2)",
                config.relativistic_multiplier_text
            )
        } else {
            format!(
                "Using classical coefficient {} in k * m * v^2",
                config.coefficient_text
            )
        },
    ));

    if use_relativistic {
        let v_over_c = velocity_ms / SPEED_OF_LIGHT;
        steps.push(make_step(
            "Calculate velocity ratio (v/c)",
            Some(format!(
                "v/c = {} m/s / {} m/s",
                format_wiki_number(velocity_ms),
                format_wiki_number(SPEED_OF_LIGHT)
            )),
            format!(
                "{} ({}% of light speed)",
                format_wiki_number(v_over_c),
                format_wiki_number(v_over_c * 100.0)
            ),
        ));

        steps.push(make_step(
            "Calculate baseline relativistic KE",
            Some("KE_rel = (gamma - 1)mc^2".to_string()),
            format!(
                "{} Joules",
                format_wiki_number(or_zero(relativistic_base_ke))
            ),
        ));

        steps.push(make_step(
            "Apply omnidirectional relativistic multiplier",
            Some(format!(
                "KE = {} * {} J",
                config.relativistic_multiplier_text,
                format_wiki_number(or_zero(relativistic_base_ke))
            )),
            format!("{} Joules", format_wiki_number(ke)),
        ));
    } else {
        steps.push(make_step(
            "Calculate velocity squared",
            Some(format!(
                "v^2 = {} x {}",
                format_wiki_number(velocity_ms),
                format_wiki_number(velocity_ms)
            )),
            format!("{} m^2/s^2", format_wiki_number(v_squared)),
        ));

        steps.push(make_step(
            "Calculate Omnidirectional Kinetic Energy",
            Some(format!(
                "KE = {} x {} kg x {} m^2/s^2",
                config.coefficient_text,
                format_wiki_number(mass_kg),
                format_wiki_number(v_squared)
            )),
            format!("{} Joules", format_wiki_number(ke)),
        ));
    }

    let tons_of_tnt = ke / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J / 4.184x10^9", format_wiki_number(ke))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(ke);
    let mode_key = if use_relativistic {
        format!("omnidirectional_{}_relativistic", mode.key())
    } else {
        format!("omnidirectional_{}", mode.key())
    };

    export(
        &format!(
            "{} Omnidirectional Kinetic Energy Calculation",
            config.label
        ),
        &mode_key,
        vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Top Speed", format_wiki_number(velocity_ms), Some("m/s")),
            make_input("Geometry Case", config.label.to_string(), None),
            make_input(
                "Method",
                if use_relativistic {
                    "Relativistic"
                } else {
                    "Classical"
                }
                .to_string(),
                None,
            ),
        ],
        steps,
        final_result(
            format_wiki_number(ke),
            "Joules",
            tier,
            None,
            vec![
                conversion("Kilojoules", format_wiki_number(ke / 1e3)),
                conversion("Megajoules", format_wiki_number(ke / 1e6)),
                conversion("Gigajoules", format_wiki_number(ke / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    )
}

/// Generate steps for Rotational Kinetic Energy calculation. Formula: KE = ½Iω²
pub fn generate_rotational_energy_steps(
    moment_of_inertia: f64,
    angular_velocity_rad_s: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let omega_squared = angular_velocity_rad_s.powi(2);
    steps.push(make_step(
        "Calculate angular velocity squared",
        Some(format!(
            "ω² = {} × {}",
            format_wiki_number(angular_velocity_rad_s),
            format_wiki_number(angular_velocity_rad_s)
        )),
        format!("{} rad²/s²", format_wiki_number(omega_squared)),
    ));

    let ke = rotational_kinetic_energy(moment_of_inertia, angular_velocity_rad_s);
    steps.push(make_step(
        "Calculate Rotational Kinetic Energy",
        Some(format!(
            "KE = 0.5 × {} kg·m² × {} rad²/s²",
            format_wiki_number(moment_of_inertia),
            format_wiki_number(omega_squared)
        )),
        format!("{} Joules", format_wiki_number(ke)),
    ));

    let tons_of_tnt = ke / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(ke))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(ke);

    export(
        "Rotational Kinetic Energy Calculation",
        "rotational",
        vec![
            make_input(
                "Moment of Inertia",
                format_wiki_number(moment_of_inertia),
                Some("kg·m²"),
            ),
            make_input(
                "Angular Velocity",
                format_wiki_number(angular_velocity_rad_s),
                Some("rad/s"),
            ),
        ],
        steps,
        final_result(
            format_wiki_number(ke),
            "Joules",
            tier,
            None,
            vec![
                conversion("Kilojoules", format_wiki_number(ke / 1e3)),
                conversion("Megajoules", format_wiki_number(ke / 1e6)),
                conversion("Gigajoules", format_wiki_number(ke / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    )
}

/// Generate steps for Potential Energy calculation with Earth gravity (9.81 m/s²).
/// Formula: PE = mgh
pub fn generate_potential_energy_steps(mass_kg: f64, height_m: f64) -> WikiExportData {
    generate_potential_energy_steps_with_gravity(mass_kg, height_m, 9.81)
}

/// Generate steps for Potential Energy calculation with a custom gravity.
pub fn generate_potential_energy_steps_with_gravity(
    mass_kg: f64,
    height_m: f64,
    gravity_ms2: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let pe = potential_energy(mass_kg, height_m, gravity_ms2);
    steps.push(make_step(
        "Calculate Potential Energy",
        Some(format!(
            "PE = {} kg × {} m/s² × {} m",
            format_wiki_number(mass_kg),
            format_wiki_number(gravity_ms2),
            format_wiki_number(height_m)
        )),
        format!("{} Joules", format_wiki_number(pe)),
    ));

    let tons_of_tnt = pe / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(pe))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(pe);

    export(
        "Potential Energy Calculation",
        "potential",
        vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Height", format_wiki_number(height_m), Some("m")),
            make_input("Gravity", format_wiki_number(gravity_ms2), Some("m/s²")),
        ],
        steps,
        final_result(
            format_wiki_number(pe),
            "Joules",
            tier,
            None,
            vec![
                conversion("Kilojoules", format_wiki_number(pe / 1e3)),
                conversion("Megajoules", format_wiki_number(pe / 1e6)),
                conversion("Gigajoules", format_wiki_number(pe / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
            ],
        ),
    )
}

/// Convenience wrapper for [`generate_potential_energy_steps`].
pub fn generate_potential_energy_steps_default(mass_kg: f64, height_m: f64) -> WikiExportData {
    generate_potential_energy_steps(mass_kg, height_m)
}

/// Generate steps for Relativistic Kinetic Energy calculation. Formula: KE = (γ - 1)mc²
pub fn generate_relativistic_energy_steps(mass_kg: f64, velocity_ms: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();
    let c = SPEED_OF_LIGHT;

    let v_over_c = velocity_ms / c;
    steps.push(make_step(
        "Calculate velocity ratio (v/c)",
        Some(format!(
            "v/c = {} m/s ÷ {} m/s",
            format_wiki_number(velocity_ms),
            format_wiki_number(c)
        )),
        format!(
            "{} ({}% of light speed)",
            format_wiki_number(v_over_c),
            format_wiki_number(v_over_c * 100.0)
        ),
    ));

    let is_below_c = v_over_c < 1.0;

    let gamma = 1.0 / (1.0 - v_over_c.powi(2)).sqrt();
    steps.push(make_step(
        "Calculate Lorentz factor (γ)",
        Some(format!("γ = 1 / √(1 - {}²)", format_wiki_number(v_over_c))),
        if is_below_c {
            format!("γ = {}", format_wiki_number(gamma))
        } else {
            "undefined (v ≥ c)".to_string()
        },
    ));

    let gamma_minus_one = gamma - 1.0;
    steps.push(make_step(
        "Calculate (γ - 1)",
        Some(format!("{} - 1", format_wiki_number(gamma))),
        if is_below_c {
            format_wiki_number(gamma_minus_one)
        } else {
            "undefined (v ≥ c)".to_string()
        },
    ));

    let mc2 = mass_kg * c.powi(2);
    steps.push(make_step(
        "Calculate rest mass energy (mc²)",
        Some(format!(
            "mc² = {} kg × ({} m/s)²",
            format_wiki_number(mass_kg),
            format_wiki_number(c)
        )),
        format!("{} Joules", format_wiki_number(mc2)),
    ));

    let relativistic_ke = if is_below_c {
        gamma_minus_one * mc2
    } else {
        f64::INFINITY
    };
    steps.push(make_step(
        "Calculate relativistic energy (γ - 1)mc²",
        Some(if is_below_c {
            format!(
                "KE_rel = {} × {} J",
                format_wiki_number(gamma_minus_one),
                format_wiki_number(mc2)
            )
        } else {
            "KE_rel = ∞ (v ≥ c)".to_string()
        }),
        format!("{} Joules", format_wiki_number(relativistic_ke)),
    ));

    let newtonian_ke = kinetic_energy(mass_kg, velocity_ms);
    let cap = 4.0 * newtonian_ke;
    steps.push(make_step(
        "Calculate 4x Newtonian cap (4 × ½mv²)",
        Some(format!(
            "cap = 4 × ½ × {} kg × ({} m/s)²",
            format_wiki_number(mass_kg),
            format_wiki_number(velocity_ms)
        )),
        format!("{} Joules", format_wiki_number(cap)),
    ));

    let ke = relativistic_kinetic_energy(mass_kg, velocity_ms);
    let cap_applied = relativistic_ke > cap;
    steps.push(make_step(
        if cap_applied {
            "Apply 4x Newtonian cap"
        } else {
            "Check 4x Newtonian cap (not reached)"
        },
        Some(format!(
            "KE = min({}, {}) = {}",
            format_wiki_number(relativistic_ke),
            format_wiki_number(cap),
            format_wiki_number(ke)
        )),
        format!("{} Joules", format_wiki_number(ke)),
    ));

    let tons_of_tnt = ke / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(ke))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(ke);

    export(
        "Relativistic Kinetic Energy Calculation",
        "relativistic",
        vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Velocity", format_wiki_number(velocity_ms), Some("m/s")),
            make_input(
                "Velocity (% of c)",
                format_wiki_number(v_over_c * 100.0),
                Some("%"),
            ),
        ],
        steps,
        final_result(
            format_wiki_number(ke),
            "Joules",
            tier,
            None,
            vec![
                conversion("Megajoules", format_wiki_number(ke / 1e6)),
                conversion("Gigajoules", format_wiki_number(ke / 1e9)),
                conversion("Terajoules", format_wiki_number(ke / 1e12)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
            ],
        ),
    )
}

/// Generate steps for Velocity from Kinetic Energy calculation. Formula: v = √(2KE/m)
pub fn generate_velocity_from_ke_steps(energy_j: f64, mass_kg: f64) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let two_ke_over_m = (2.0 * energy_j) / mass_kg;
    steps.push(make_step(
        "Calculate 2KE / m",
        Some(format!(
            "(2 × {} J) / {} kg",
            format_wiki_number(energy_j),
            format_wiki_number(mass_kg)
        )),
        format!("{} m²/s²", format_wiki_number(two_ke_over_m)),
    ));

    let velocity = two_ke_over_m.sqrt();
    steps.push(make_step(
        "Calculate velocity",
        Some(format!("v = √({})", format_wiki_number(two_ke_over_m))),
        format!("{} m/s", format_wiki_number(velocity)),
    ));

    let kmh = velocity * 3.6;
    let mph = velocity * MS_TO_MPH;
    let mach = velocity / 343.0;
    let percent_c = (velocity / SPEED_OF_LIGHT) * 100.0;

    steps.push(make_step(
        "Convert to other speed units",
        Some(format!("{} m/s × 3.6", format_wiki_number(velocity))),
        format!(
            "{} km/h | {} mph | Mach {}",
            format_wiki_number(kmh),
            format_wiki_number(mph),
            format_wiki_number(mach)
        ),
    ));

    let speed_tier = get_speed_tier(velocity).map(str::to_string);

    export(
        "Velocity from Kinetic Energy Calculation",
        "velocity_from_ke",
        vec![
            make_input(
                "Kinetic Energy",
                format_wiki_number(energy_j),
                Some("Joules"),
            ),
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
        ],
        steps,
        final_result(
            format_wiki_number(velocity),
            "m/s",
            None,
            speed_tier,
            vec![
                conversion("km/h", format_wiki_number(kmh)),
                conversion("mph", format_wiki_number(mph)),
                conversion("Mach", format_wiki_number(mach)),
                conversion("% of light", format!("{}%", format_wiki_number(percent_c))),
            ],
        ),
    )
}

/// Generate steps for Orbital Potential Energy calculation. Formula: Ep = |GMm/r1 - GMm/r2|
pub fn generate_orbital_potential_energy_steps(
    mass_kg: f64,
    r1_m: f64,
    r2_m: f64,
    planet_mass_kg: f64,
) -> WikiExportData {
    let mut steps: Vec<CalculationStep> = Vec::new();

    let gmm = G * planet_mass_kg * mass_kg;
    steps.push(make_step(
        "Calculate G × M × m",
        Some(format!(
            "{} × {} × {}",
            format_wiki_number(G),
            format_wiki_number(planet_mass_kg),
            format_wiki_number(mass_kg)
        )),
        format_wiki_number(gmm),
    ));

    let p1 = gmm / r1_m;
    steps.push(make_step(
        "Calculate Potential at r1 (GMm/r1)",
        Some(format!(
            "{} / {}",
            format_wiki_number(gmm),
            format_wiki_number(r1_m)
        )),
        format!("{} Joules", format_wiki_number(p1)),
    ));

    let p2 = gmm / r2_m;
    steps.push(make_step(
        "Calculate Potential at r2 (GMm/r2)",
        Some(format!(
            "{} / {}",
            format_wiki_number(gmm),
            format_wiki_number(r2_m)
        )),
        format!("{} Joules", format_wiki_number(p2)),
    ));

    let diff = orbital_potential_energy(mass_kg, r1_m, r2_m, planet_mass_kg);
    steps.push(make_step(
        "Calculate Energy Difference |Ep1 - Ep2|",
        Some(format!(
            "|{} - {}|",
            format_wiki_number(p1),
            format_wiki_number(p2)
        )),
        format!("{} Joules", format_wiki_number(diff)),
    ));

    let tons_of_tnt = diff / TNT_JOULES;
    steps.push(make_step(
        "Convert to Tons of TNT",
        Some(format!("{} J ÷ 4.184×10⁹", format_wiki_number(diff))),
        format!("{} Tons of TNT", format_wiki_number(tons_of_tnt)),
    ));

    let tier = tier_from_joules(diff);

    export(
        "Orbital Potential Energy Calculation",
        "orbital_potential",
        vec![
            make_input("Mass", format_wiki_number(mass_kg), Some("kg")),
            make_input("Initial Radius (r1)", format_wiki_number(r1_m), Some("m")),
            make_input("Final Radius (r2)", format_wiki_number(r2_m), Some("m")),
            make_input(
                "Planet Mass",
                format_wiki_number(planet_mass_kg),
                Some("kg"),
            ),
        ],
        steps,
        final_result(
            format_wiki_number(diff),
            "Joules",
            tier,
            None,
            vec![
                conversion("Kilojoules", format_wiki_number(diff / 1e3)),
                conversion("Megajoules", format_wiki_number(diff / 1e6)),
                conversion("Gigajoules", format_wiki_number(diff / 1e9)),
                conversion("Tons of TNT", format_wiki_number(tons_of_tnt)),
                conversion("Kilotons", format_wiki_number(tons_of_tnt / 1e3)),
                conversion("Megatons", format_wiki_number(tons_of_tnt / 1e6)),
                conversion("Gigatons", format_wiki_number(tons_of_tnt / 1e9)),
            ],
        ),
    )
}

/// Convenience wrapper for [`generate_orbital_potential_energy_steps`] with Earth's mass (5.972e24 kg).
pub fn generate_orbital_potential_energy_steps_default(
    mass_kg: f64,
    r1_m: f64,
    r2_m: f64,
) -> WikiExportData {
    generate_orbital_potential_energy_steps(mass_kg, r1_m, r2_m, 5.972e24)
}
