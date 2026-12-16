use super::*;
use crate::constants::{MS_TO_MPH, TNT_JOULES_PER_TON};
use crate::formulas::black_hole::estimate_black_hole_attack_potency;
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{
    earthquake_meteor_energy, earthquake_radiated_energy, earthquake_total_energy,
    get_richter_magnitude_at_origin, get_speed_tier, kinetic_energy, mass_energy,
    orbital_potential_energy_default, potential_energy_default, relativistic_kinetic_energy,
    rotational_kinetic_energy, throwing_speed_ms,
};
use crate::formulas::explosion::{
    calculate_air_burst_yield_kilotons, calculate_ground_burst_yield,
};
use crate::formulas::force::{torque_from_force, work_from_force};
use crate::formulas::gbe::{calculate_gbe_polytropic, calculate_gbe_uniform, PREM_NUM_STEPS};
use crate::formulas::mass::mass_from_volume;
use crate::formulas::pixel_scaling::{ang_size_distance, ang_size_object};
use crate::formulas::storm::{
    calculate_cape_energy, calculate_cloud_mass, calculate_condensation_energy, calculate_rain_mass,
};
use crate::formulas::volume as volume_formulas;
use crate::formulas::volume::hollow_cylinder;
use std::collections::HashMap;

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b}");
}

// ---------------------------------------------------------------------------
// markup tests (wikiMarkupGenerator.test.ts)
// ---------------------------------------------------------------------------

fn base_data() -> WikiExportData {
    WikiExportData {
        title: "Test Calculation".to_string(),
        calculator_type: "energy".to_string(),
        mode: Some("kinetic".to_string()),
        inputs: vec![
            WikiInput {
                label: "Mass".to_string(),
                value: "10".to_string(),
                unit: Some("kg".to_string()),
            },
            WikiInput {
                label: "Velocity".to_string(),
                value: "5".to_string(),
                unit: Some("m/s".to_string()),
            },
        ],
        steps: vec![CalculationStep {
            label: "Kinetic Energy".to_string(),
            formula: None,
            substitution: Some("0.5 * 10 * 5^2".to_string()),
            result: "125 J".to_string(),
            note: None,
        }],
        final_result: WikiFinalResult {
            primary_value: "125".to_string(),
            primary_unit: "J".to_string(),
            tier: Some("10-A (Athlete)".to_string()),
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: Vec::new(),
        },
    }
}

#[test]
fn format_wiki_number_contract() {
    assert_eq!(format_wiki_number(0.0), "0");
    assert_eq!(format_wiki_number(-0.0), "0");
    assert_eq!(format_wiki_number(42.5), "42.5");
    assert!(format_wiki_number(1.2e10).contains("10^10"));
    assert_eq!(format_wiki_number(f64::NAN), "NaN");
    assert_eq!(format_wiki_number(f64::INFINITY), "Infinity");
    assert_eq!(format_wiki_number(f64::NEG_INFINITY), "-Infinity");
    assert_eq!(format_wiki_number(1234.5678), "1,234.5678");
    assert_eq!(format_wiki_number(2_260_000.0), "2,260,000");
    assert_eq!(format_wiki_number(0.0001), "1.0000 × 10^-4");
    assert_eq!(format_wiki_number(0.001), "0.001");
}

#[test]
fn format_wiki_number_exact_rounding_and_trailing_zeros() {
    assert_eq!(format_wiki_number(1031250000.0), "1.0313 × 10^9");
    assert_eq!(format_wiki_number(-1031250000.0), "-1.0313 × 10^9");
    assert_eq!(format_wiki_number(999_999_999.1234), "999,999,999.1234");
    assert_eq!(format_wiki_number(1234.5), "1,234.5");
    assert_eq!(format_wiki_number(2.0), "2");
}

#[test]
fn escape_wiki_text_contract() {
    assert_eq!(escape_wiki_text("a | b"), "a &#124; b");
    assert_eq!(escape_wiki_text("v < c"), "v &lt; c");
    assert_eq!(
        escape_wiki_text("linha 1\nlinha 2\r\nlinha 3"),
        "linha 1 linha 2 linha 3"
    );
}

#[test]
fn markup_headers_sections_and_tiers() {
    let data = base_data();
    let markup = generate_wiki_markup(&data);
    assert!(markup.contains("== Test Calculation =="));
    assert!(markup.contains("=== Inputs ==="));
    assert!(markup.contains("'''Mass:''' 10 kg"));
    assert!(markup.contains("=== Calculation ==="));
    assert!(markup.contains("'''Step 1: Kinetic Energy'''"));
    assert!(markup.contains("=== Result ==="));
    assert!(markup.contains("'''125 J'''"));
    assert!(markup.contains("'''Attack Potency:''' [[Attack Potency|10-A (Athlete)]]"));
}

#[test]
fn markup_lifting_strength_tier() {
    let mut data = base_data();
    data.final_result = WikiFinalResult {
        primary_value: "9,810".to_string(),
        primary_unit: "N".to_string(),
        tier: Some("Class 1".to_string()),
        tier_type: TierType::LiftingStrength,
        speed_tier: None,
        conversions: Vec::new(),
    };
    assert!(generate_wiki_markup(&data)
        .contains("'''Lifting Strength:''' [[Lifting Strength|Class 1]]"));
}

#[test]
fn markup_conversions_table() {
    let mut data = base_data();
    data.final_result.tier = Some("10-A".to_string());
    data.final_result.conversions = vec![WikiConversion {
        label: "Kilojoules".to_string(),
        value: "0.125".to_string(),
    }];
    let markup = generate_wiki_markup(&data);
    assert!(markup.contains("{| class=\"wikitable\""));
    assert!(markup.contains("Kilojoules"));
}

#[test]
fn markup_speed_tier() {
    let mut data = base_data();
    data.final_result = WikiFinalResult {
        primary_value: "343".to_string(),
        primary_unit: "m/s".to_string(),
        tier: None,
        tier_type: TierType::AttackPotency,
        speed_tier: Some("Supersonic".to_string()),
        conversions: Vec::new(),
    };
    assert!(generate_wiki_markup(&data).contains("Supersonic"));
}

#[test]
fn markup_multiple_steps() {
    let data = WikiExportData {
        title: "Multi-Step".to_string(),
        calculator_type: "destruction".to_string(),
        mode: Some("fragmentation".to_string()),
        inputs: vec![WikiInput {
            label: "Volume".to_string(),
            value: "1000".to_string(),
            unit: Some("cm^3".to_string()),
        }],
        steps: vec![
            CalculationStep {
                label: "Calculate".to_string(),
                formula: None,
                substitution: Some("1000 * 8".to_string()),
                result: "8000 J".to_string(),
                note: None,
            },
            CalculationStep {
                label: "Convert to TNT".to_string(),
                formula: None,
                substitution: Some("8000 / 4.184e9".to_string()),
                result: "1.91e-6 tons".to_string(),
                note: None,
            },
        ],
        final_result: WikiFinalResult {
            primary_value: "8000".to_string(),
            primary_unit: "J".to_string(),
            tier: Some("9-C (Street)".to_string()),
            tier_type: TierType::AttackPotency,
            speed_tier: None,
            conversions: Vec::new(),
        },
    };
    let markup = generate_wiki_markup(&data);
    assert!(markup.contains("'''Step 1: Calculate'''"));
    assert!(markup.contains("'''Step 2: Convert to TNT'''"));
    assert!(markup.contains("9-C"));
}

// ---------------------------------------------------------------------------
// unit tables (unitTables.test.ts)
// ---------------------------------------------------------------------------

#[test]
fn speed_unknown_distance_unit_returns_nan() {
    assert_eq!(
        generate_basic_speed_steps(1.0, "furlong", 1.0, "s")
            .final_result
            .primary_value,
        "NaN"
    );
}

#[test]
fn speed_unknown_time_unit_returns_nan() {
    assert_eq!(
        generate_basic_speed_steps(1.0, "m", 1.0, "fortnight")
            .final_result
            .primary_value,
        "NaN"
    );
}

#[test]
fn pixel_scaling_unknown_distance_unit_returns_nan() {
    assert_eq!(
        generate_ang_size_object_steps(AngSizeObjectInput {
            distance: 1.0,
            distance_unit: "parsec".to_string(),
            object_px: 10.0,
            panel_px: 100.0,
            fov: 60.0,
        })
        .final_result
        .primary_value,
        "NaN"
    );
    assert_eq!(
        generate_ang_size_distance_steps(AngSizeDistanceInput {
            object_size: 1.0,
            object_size_unit: "parsec".to_string(),
            object_px: 10.0,
            panel_px: 100.0,
            fov: 60.0,
        })
        .final_result
        .primary_value,
        "NaN"
    );
}

#[test]
fn inverse_square_unknown_energy_unit_returns_nan() {
    assert_eq!(
        generate_inverse_square_explosion_steps(ExplosionEnergyInput {
            explosion_radius: 10.0,
            explosion_shape: ExplosionShape::Sphere,
            object_area: 1.0,
            object_energy: 1.0,
            object_energy_unit: "foo".to_string(),
        })
        .final_result
        .primary_value,
        "NaN"
    );
    assert_eq!(
        generate_inverse_square_durability_steps(DurabilityInput {
            explosion_yield: 1.0,
            yield_unit: "foo".to_string(),
            distance: 1.0,
            target_area: 1.0,
        })
        .final_result
        .primary_value,
        "NaN"
    );
}

#[test]
fn speed_unit_tables() {
    let mm = generate_basic_speed_steps(1.0, "mm", 1.0, "s");
    assert_eq!(mm.final_result.primary_value, format_wiki_number(0.001));
    let hour = generate_basic_speed_steps(1.0, "m", 1.0, "h");
    assert_eq!(
        hour.final_result.primary_value,
        format_wiki_number(1.0 / 3600.0)
    );
}

#[test]
fn pixel_unit_tables() {
    let mm = generate_ang_size_object_steps(AngSizeObjectInput {
        distance: 1000.0,
        distance_unit: "mm".to_string(),
        object_px: 10.0,
        panel_px: 100.0,
        fov: 60.0,
    });
    let m = generate_ang_size_object_steps(AngSizeObjectInput {
        distance: 1.0,
        distance_unit: "m".to_string(),
        object_px: 10.0,
        panel_px: 100.0,
        fov: 60.0,
    });
    assert_eq!(mm.final_result.primary_value, m.final_result.primary_value);
}

#[test]
fn energy_unit_tables() {
    let gj = generate_inverse_square_explosion_steps(ExplosionEnergyInput {
        explosion_radius: 10.0,
        explosion_shape: ExplosionShape::Sphere,
        object_area: 1.0,
        object_energy: 1.0,
        object_energy_unit: "gigajoules".to_string(),
    });
    let j = generate_inverse_square_explosion_steps(ExplosionEnergyInput {
        explosion_radius: 10.0,
        explosion_shape: ExplosionShape::Sphere,
        object_area: 1.0,
        object_energy: 1e9,
        object_energy_unit: "joules".to_string(),
    });
    assert_eq!(gj.final_result.primary_value, j.final_result.primary_value);
}

// ---------------------------------------------------------------------------
// thermalSteps.test.ts
// ---------------------------------------------------------------------------

fn water_vaporization(start_temp: f64) -> ThermalVaporizationInput {
    ThermalVaporizationInput {
        mass: 1.0,
        mass_unit: "kg".to_string(),
        specific_heat: 4186.0,
        latent_fusion: Some(334000.0),
        latent_vaporization: 2.26e6,
        start_temp,
        melting_point: 0.0,
        boiling_point: 100.0,
        material_name: "Water".to_string(),
    }
}

#[test]
fn thermal_vaporization_steps_match_formula() {
    let data = generate_thermal_vaporization_steps(water_vaporization(50.0));
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(2469300.0)
    );

    let data = generate_thermal_vaporization_steps(water_vaporization(-10.0));
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(41860.0 + 334000.0 + 418600.0 + 2.26e6)
    );

    let data = generate_thermal_vaporization_steps(water_vaporization(0.0));
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(334000.0 + 418600.0 + 2.26e6)
    );
}

#[test]
fn thermal_melting_steps_match_formula() {
    let data = generate_thermal_melting_steps(ThermalMeltingInput {
        mass: 1.0,
        mass_unit: "kg".to_string(),
        specific_heat: 4186.0,
        latent_fusion: 334000.0,
        start_temp: 50.0,
        melting_point: 0.0,
        material_name: "Water".to_string(),
    });
    assert_eq!(data.final_result.primary_value, format_wiki_number(0.0));
}

// ---------------------------------------------------------------------------
// speedSteps.test.ts
// ---------------------------------------------------------------------------

#[test]
fn basic_speed_tier_matches_calculator() {
    let data = generate_basic_speed_steps(340.0, "m", 1.0, "s");
    assert_eq!(
        data.final_result.speed_tier.as_deref(),
        get_speed_tier(340.0)
    );
}

#[test]
fn basic_speed_mph_uses_exact_factor() {
    let data = generate_basic_speed_steps(10.0, "m", 1.0, "s");
    let mph = data
        .final_result
        .conversions
        .iter()
        .find(|c| c.label == "mph")
        .unwrap();
    assert_eq!(mph.value, format_wiki_number(10.0 * MS_TO_MPH));
}

// ---------------------------------------------------------------------------
// pixelScalingSteps.test.ts
// ---------------------------------------------------------------------------

const LIGHT_YEAR_METERS: f64 = 9_460_730_472_580_800.0;

#[test]
fn pixel_scaling_accepts_light_years_for_distance() {
    let data = generate_ang_size_distance_steps(AngSizeDistanceInput {
        object_size: 1.0,
        object_size_unit: "ly".to_string(),
        object_px: 100.0,
        panel_px: 100.0,
        fov: 90.0,
    });
    assert_eq!(
        data.steps[0].result,
        format!("{} m", format_wiki_number(LIGHT_YEAR_METERS))
    );
    assert!(data
        .final_result
        .conversions
        .iter()
        .any(|entry| entry.label == "Light-years"));
}

#[test]
fn pixel_scaling_accepts_light_years_for_object_size() {
    let data = generate_ang_size_object_steps(AngSizeObjectInput {
        distance: 1.0,
        distance_unit: "ly".to_string(),
        object_px: 100.0,
        panel_px: 100.0,
        fov: 90.0,
    });
    assert_eq!(
        data.steps[0].result,
        format!("{} m", format_wiki_number(LIGHT_YEAR_METERS))
    );
    assert!(data
        .final_result
        .conversions
        .iter()
        .any(|entry| entry.label == "Light-years"));
}

// ---------------------------------------------------------------------------
// gbeSteps.test.ts
// ---------------------------------------------------------------------------

#[test]
fn gbe_uniform_matches_formula() {
    let data = generate_gbe_uniform_steps(5.972e24, 6.371e6, None);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(calculate_gbe_uniform(5.972e24, 6.371e6))
    );
}

#[test]
fn gbe_polytropic_matches_formula() {
    let data = generate_gbe_polytropic_steps(1.989e30, 6.96e8, 3.0, None);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(calculate_gbe_polytropic(1.989e30, 6.96e8, 3.0).unwrap())
    );
}

#[test]
fn gbe_polytropic_invalid_index_returns_nan() {
    for n in [5.0, f64::NAN, f64::INFINITY] {
        let data = generate_gbe_polytropic_steps(1.0, 1.0, n, None);
        assert_eq!(data.final_result.primary_value, "NaN");
        assert_eq!(data.final_result.tier, None);
    }
}

#[test]
fn gbe_polytropic_index_uses_js_number_string() {
    let data = generate_gbe_polytropic_steps(1e30, 1e8, 1e-7, None);
    assert_eq!(data.inputs[2].value, "1e-7");
    let has_js_index = data.steps.iter().any(|step| {
        step.substitution
            .as_deref()
            .is_some_and(|text| text.contains("(5 - 1e-7)"))
    });
    assert!(has_js_index);
    let neg_zero = generate_gbe_polytropic_steps(1e30, 1e8, -0.0, None);
    assert_eq!(neg_zero.inputs[2].value, "0");
}

#[test]
fn gbe_prem_reports_real_step_count() {
    let data = generate_gbe_prem_steps(2.487e32);
    assert_eq!(
        data.steps[0].result,
        format!("Numerical integration with {} steps", PREM_NUM_STEPS)
    );
}

// ---------------------------------------------------------------------------
// formulaConsistency.test.ts
// ---------------------------------------------------------------------------

#[test]
fn torque_steps_match_formula() {
    for angle in [30.0, 90.0, 270.0, 400.0] {
        let data = generate_torque_steps(TorqueInput {
            lever_arm_m: 2.0,
            force_n: 100.0,
            angle_deg: angle,
        });
        assert_eq!(
            data.final_result.primary_value,
            format_wiki_number(torque_from_force(2.0, 100.0, angle))
        );
    }
}

#[test]
fn work_steps_match_formula() {
    for angle in [0.0, 60.0, 180.0] {
        let data = generate_work_steps(WorkInput {
            force_n: 50.0,
            distance_m: 4.0,
            angle_deg: angle,
        });
        assert_eq!(
            data.final_result.primary_value,
            format_wiki_number(work_from_force(50.0, 4.0, angle))
        );
    }
}

#[test]
fn storm_cape_steps_match_formula() {
    let data = generate_storm_cape_steps(CAPEInput {
        radius: 1000.0,
        height: 8000.0,
        density: 0.54,
        cape_value: 2500.0,
        cape_name: None,
    });
    let mass = calculate_cloud_mass(1000.0, 8000.0, 0.54);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(calculate_cape_energy(mass, 2500.0))
    );
}

#[test]
fn storm_condensation_steps_match_formula() {
    let data = generate_storm_condensation_steps(CondensationInput {
        radius: 5000.0,
        rainfall_cm: 1.5,
    });
    let mass = calculate_rain_mass(5000.0, 0.015);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(calculate_condensation_energy(mass))
    );
}

#[test]
fn kinetic_impact_mass_steps_match_formula() {
    let data = generate_kinetic_impact_mass_steps(KineticImpactMassVelocityInput {
        mass: 1000.0,
        mass_unit: "kg".to_string(),
        velocity: 300.0,
        velocity_preset: None,
    });
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(kinetic_energy(1000.0, 300.0))
    );
}

// ---------------------------------------------------------------------------
// energySteps.test.ts
// ---------------------------------------------------------------------------

#[test]
fn mass_energy_steps_contract() {
    let data = generate_mass_energy_steps(1.0);
    let expected_joules = mass_energy(1.0);
    assert_eq!(data.title, "Mass-Energy Calculation");
    assert_eq!(data.mode.as_deref(), Some("mass_energy"));
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(expected_joules)
    );
    assert!(data.steps[1]
        .substitution
        .as_deref()
        .unwrap()
        .contains("E = 1 kg"));
}

#[test]
fn relativistic_steps_match_formula_and_cap_labels() {
    let c = 299_792_458.0;
    for frac in [0.5, 0.99, 0.999] {
        let v = frac * c;
        let data = generate_relativistic_energy_steps(1.0, v);
        assert_eq!(
            data.final_result.primary_value,
            format_wiki_number(relativistic_kinetic_energy(1.0, v))
        );
    }

    let data = generate_relativistic_energy_steps(1.0, 0.99 * c);
    assert!(data
        .steps
        .iter()
        .any(|s| s.label == "Apply 4x Newtonian cap"));

    let data = generate_relativistic_energy_steps(1.0, 0.5 * c);
    assert!(data
        .steps
        .iter()
        .any(|s| s.label == "Check 4x Newtonian cap (not reached)"));
}

// ---------------------------------------------------------------------------
// energyPixelMassConsistency.test.ts
// ---------------------------------------------------------------------------

#[test]
fn energy_steps_match_formula_functions() {
    assert_eq!(
        generate_mass_energy_steps(2.0).final_result.primary_value,
        format_wiki_number(mass_energy(2.0))
    );
    assert_eq!(
        generate_kinetic_energy_steps(10.0, 300.0)
            .final_result
            .primary_value,
        format_wiki_number(kinetic_energy(10.0, 300.0))
    );
    assert_eq!(
        generate_rotational_energy_steps(2.0, 5.0)
            .final_result
            .primary_value,
        format_wiki_number(rotational_kinetic_energy(2.0, 5.0))
    );
    assert_eq!(
        generate_potential_energy_steps_default(3.0, 10.0)
            .final_result
            .primary_value,
        format_wiki_number(potential_energy_default(3.0, 10.0))
    );
    assert_eq!(
        generate_orbital_potential_energy_steps_default(1000.0, 7e6, 8e6)
            .final_result
            .primary_value,
        format_wiki_number(orbital_potential_energy_default(1000.0, 7e6, 8e6))
    );
}

#[test]
fn pixel_scaling_steps_match_formula_functions() {
    let data = generate_ang_size_distance_steps(AngSizeDistanceInput {
        object_size: 2.0,
        object_size_unit: "m".to_string(),
        object_px: 100.0,
        panel_px: 800.0,
        fov: 60.0,
    });
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(ang_size_distance(2.0, 100.0, 800.0, 60.0))
    );

    let data = generate_ang_size_object_steps(AngSizeObjectInput {
        distance: 1000.0,
        distance_unit: "m".to_string(),
        object_px: 100.0,
        panel_px: 800.0,
        fov: 60.0,
    });
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(ang_size_object(1000.0, 100.0, 800.0, 60.0))
    );
}

#[test]
fn mass_steps_match_formula_function() {
    let data = generate_mass_from_volume_steps(2.0, 1000.0, "water", None, None);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(mass_from_volume(2.0, 1000.0))
    );
}

// ---------------------------------------------------------------------------
// earthquakeSteps.test.ts
// ---------------------------------------------------------------------------

#[test]
fn earthquake_steps_match_formulas() {
    for m in [3.0, 5.0, 7.5] {
        let meteor = generate_earthquake_meteor_steps(m);
        assert_eq!(
            meteor.final_result.primary_value,
            format_wiki_number(earthquake_meteor_energy(m))
        );
        assert!(meteor.steps[0]
            .substitution
            .as_deref()
            .unwrap()
            .contains("+ 5.87) ÷ 0.67"));

        let total = generate_earthquake_total_steps(m);
        assert_eq!(
            total.final_result.primary_value,
            format_wiki_number(earthquake_total_energy(m))
        );

        let radiated = generate_earthquake_radiated_steps(m);
        assert_eq!(
            radiated.final_result.primary_value,
            format_wiki_number(earthquake_radiated_energy(m))
        );
    }
}

#[test]
fn magnitude_at_source_matches_formula() {
    for distance in [50.0, 100.0, 1000.0] {
        let data = generate_magnitude_at_source_steps(5.0, distance);
        assert_eq!(
            data.final_result.primary_value,
            format_wiki_number(get_richter_magnitude_at_origin(5.0, distance))
        );
        if distance >= 700.0 {
            assert!(data.steps[0]
                .substitution
                .as_deref()
                .unwrap()
                .contains("((2*pi) / 360)"));
        }
    }
}

// ---------------------------------------------------------------------------
// blackHoleSteps.test.ts
// ---------------------------------------------------------------------------

#[test]
fn black_hole_steps_match_formula() {
    for radius in [0.00887, 1.0, 1e12] {
        let estimate = estimate_black_hole_attack_potency(radius);
        let data = generate_black_hole_steps(estimate);
        assert_eq!(
            data.final_result.primary_value,
            format_wiki_number(estimate.estimated_energy_joules)
        );
    }

    let data = generate_black_hole_steps(estimate_black_hole_attack_potency(1.0));
    assert!(data
        .steps
        .iter()
        .any(|s| s.label == "Log-interpolate energy between Earth and Sun baselines"));
}

// ---------------------------------------------------------------------------
// formula validation edge cases
// ---------------------------------------------------------------------------

#[test]
fn hollow_sphere_invalid_and_volume_generator_consistency() {
    assert_eq!(
        generate_hollow_sphere_steps(1.0, 2.0)
            .final_result
            .primary_value,
        "NaN"
    );
    let data = generate_hollow_cylinder_steps(2.0, 1.0, 3.0);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(hollow_cylinder(2.0, 1.0, 3.0))
    );

    assert_eq!(
        generate_sphere_steps(2.0).final_result.primary_value,
        format_wiki_number(volume_formulas::sphere(2.0))
    );
    assert_eq!(
        generate_hemisphere_steps(2.0).final_result.primary_value,
        format_wiki_number(volume_formulas::hemisphere(2.0))
    );
    assert_eq!(
        generate_cylinder_steps(2.0, 3.0).final_result.primary_value,
        format_wiki_number(volume_formulas::cylinder(2.0, 3.0))
    );
    assert_eq!(
        generate_cone_steps(2.0, 3.0).final_result.primary_value,
        format_wiki_number(volume_formulas::cone(2.0, 3.0))
    );
    assert_eq!(
        generate_ellipsoid_steps(1.0, 2.0, 3.0)
            .final_result
            .primary_value,
        format_wiki_number(volume_formulas::ellipsoid(1.0, 2.0, 3.0))
    );
    assert_eq!(
        generate_box_steps(2.0, 3.0, 4.0).final_result.primary_value,
        format_wiki_number(volume_formulas::box_volume(2.0, 3.0, 4.0))
    );
    assert_eq!(
        generate_frustum_steps(1.0, 2.0, 3.0)
            .final_result
            .primary_value,
        format_wiki_number(volume_formulas::frustum(1.0, 2.0, 3.0))
    );
    assert_eq!(
        generate_hollow_sphere_steps(2.0, 1.0)
            .final_result
            .primary_value,
        format_wiki_number(volume_formulas::hollow_sphere(2.0, 1.0))
    );

    let params = HashMap::from([("radius".to_string(), 2.0)]);
    assert!(generate_volume_steps("sphere", &params).is_some());
    assert!(generate_volume_steps("unknown", &params).is_none());
}

#[test]
fn explosion_steps_match_formula_and_pressure_zero_is_nan() {
    let air = generate_air_burst_steps(2.0);
    let expected_joules = calculate_air_burst_yield_kilotons(2.0) * 1000.0 * TNT_JOULES_PER_TON;
    assert_eq!(
        air.final_result.primary_value,
        format_wiki_number(expected_joules)
    );

    let ground = generate_ground_burst_steps(1000.0, 1.0, "test");
    let expected_joules = calculate_ground_burst_yield(1000.0, 1.0) * TNT_JOULES_PER_TON;
    assert_eq!(
        ground.final_result.primary_value,
        format_wiki_number(expected_joules)
    );

    let zero = generate_ground_burst_steps(100.0, 0.0, "zero");
    assert_eq!(zero.final_result.primary_value, "NaN");
}

#[test]
fn throwing_angle_zero_is_nan_and_formula_matches() {
    assert_eq!(
        generate_throwing_steps(10.0, 0.0)
            .final_result
            .primary_value,
        "NaN"
    );
    let data = generate_throwing_steps(10.0, 30.0);
    assert_eq!(
        data.final_result.primary_value,
        format_wiki_number(throwing_speed_ms(10.0, 30.0))
    );
}

#[test]
fn negative_energy_has_no_tier_and_tier_plus_matches_ts() {
    let data = generate_destruction_steps(DestructionStepsInput {
        volume_m3: 1.0,
        jcc: -8.0,
        material: "Rock".to_string(),
        destruction_type: "Fragmentation".to_string(),
        volume_method: None,
        volume_params: None,
    });
    assert_eq!(data.final_result.tier, None);

    // 1 m³ * 1e6 cm³/m³ * 15 J/cc = 1.5e7 J -> above Wall's arithmetic mean (1.04675e7).
    let data = generate_destruction_steps(DestructionStepsInput {
        volume_m3: 1.0,
        jcc: 15.0,
        material: "Rock".to_string(),
        destruction_type: "Fragmentation".to_string(),
        volume_method: None,
        volume_params: None,
    });
    assert_eq!(data.final_result.tier.as_deref(), Some("Wall+ (9-B+)"));

    assert_eq!(get_tier_from_joules(-1.0), None);
    assert_eq!(
        get_tier_from_joules(0.0).as_deref(),
        Some("Below Average Human (10-C)")
    );
}

#[test]
fn destruction_volume_formula_substitutions() {
    let cases: [(&str, HashMap<String, f64>, &str); 9] = [
        (
            "sphere",
            HashMap::from([("radius".to_string(), 1.0)]),
            "(4/3)",
        ),
        (
            "hemisphere",
            HashMap::from([("radius".to_string(), 1.0)]),
            "(2/3)",
        ),
        (
            "cylinder",
            HashMap::from([("radius".to_string(), 1.0), ("height".to_string(), 2.0)]),
            "π",
        ),
        (
            "cone",
            HashMap::from([("radius".to_string(), 1.0), ("height".to_string(), 3.0)]),
            "(1/3)",
        ),
        (
            "box",
            HashMap::from([
                ("length".to_string(), 1.0),
                ("width".to_string(), 2.0),
                ("height".to_string(), 3.0),
            ]),
            "×",
        ),
        (
            "ellipsoid",
            HashMap::from([
                ("a".to_string(), 1.0),
                ("b".to_string(), 2.0),
                ("c".to_string(), 3.0),
            ]),
            "(4/3)",
        ),
        (
            "frustum",
            HashMap::from([
                ("topRadius".to_string(), 1.0),
                ("bottomRadius".to_string(), 2.0),
                ("height".to_string(), 3.0),
            ]),
            "(1/3)",
        ),
        (
            "hollowCylinder",
            HashMap::from([
                ("outerRadius".to_string(), 2.0),
                ("innerRadius".to_string(), 1.0),
                ("height".to_string(), 3.0),
            ]),
            "π",
        ),
        (
            "hollowSphere",
            HashMap::from([
                ("outerRadius".to_string(), 2.0),
                ("innerRadius".to_string(), 1.0),
            ]),
            "(4/3)",
        ),
    ];

    for (method, params, marker) in cases {
        let data = generate_destruction_steps(DestructionStepsInput {
            volume_m3: 1.0,
            jcc: 8.0,
            material: "Rock".to_string(),
            destruction_type: "Fragmentation".to_string(),
            volume_method: Some(method.to_string()),
            volume_params: Some(params),
        });
        let substitution = data.steps[0].substitution.as_deref().unwrap();
        assert!(
            substitution.contains(marker),
            "{} => {}",
            method,
            substitution
        );
        assert!(!substitution.is_empty());
    }
}

#[test]
fn numeric_sanity_checks() {
    close(
        calculate_ground_burst_yield(1000.0, 1.0),
        1000.0f64.powi(3)
            * ((27136.0_f64 * 1.0 + 8649.0).sqrt() / 13568.0 - 93.0 / 13568.0).powi(2),
        1e-6,
    );
}
