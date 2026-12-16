//! ImpactEffects-style atmospheric entry model (Collins, Melosh & Marcus 2005).
//! Port of `meteorEntry.ts`.

#[derive(Debug, Clone, Copy)]
pub struct MeteorEntryInput {
    pub diameter_m: f64,
    pub density_kg_m3: f64,
    pub velocity_ms: f64,
    pub angle_deg_from_horizontal: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct MeteorEntryResult {
    pub mass_kg: f64,
    pub v_top_ms: f64,
    pub v_surface_ms: f64,
    pub airburst_altitude_m: f64,
    pub breakup_altitude_m: f64,
    pub yield_strength_pa: f64,
    pub breakup_parameter: f64,
    pub kinetic_energy_surface_j: f64,
    pub kinetic_energy_before_entry_j: f64,
    pub energy_lost_atmosphere_j: f64,
    pub airblast_energy_j: f64,
}

const H_ATM: f64 = 8000.0;
const RHO0_AIR: f64 = 1.0;
const C_D_AIR: f64 = 2.0;
const PANCAKE_FACTOR: f64 = 7.0;
const MAX_POST_BREAKUP_STEPS: usize = 100_000;

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        b
    } else if b < a {
        a
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else {
        a
    }
}

fn deg_to_rad(deg: f64) -> f64 {
    (deg * std::f64::consts::PI) / 180.0
}

fn rho_air(z_m: f64) -> f64 {
    RHO0_AIR * (-z_m / H_ATM).exp()
}

fn yield_strength_from_density(rho_i: f64) -> f64 {
    10f64.powf(2.107 + 0.0624 * rho_i.sqrt())
}

fn safe_sin(theta_rad: f64) -> f64 {
    let s = theta_rad.sin();
    if s.abs() < 1e-6 {
        if s < 0.0 {
            -1e-6
        } else {
            1e-6
        }
    } else {
        s
    }
}

fn velocity_intact_at_altitude(v0: f64, l0: f64, rho_i: f64, theta_rad: f64, z_m: f64) -> f64 {
    let sin_theta = safe_sin(theta_rad);
    let exponent = -(3.0 * rho_air(z_m) * C_D_AIR * H_ATM) / (4.0 * rho_i * l0 * sin_theta);
    v0 * exponent.exp()
}

fn breakup_altitude(l0: f64, rho_i: f64, v0: f64, theta_rad: f64) -> (f64, f64, f64) {
    let y_i = yield_strength_from_density(rho_i);
    let sin_theta = safe_sin(theta_rad);
    let i_f = (4.07 * C_D_AIR * H_ATM * y_i) / (rho_i * l0 * v0.powi(2) * sin_theta);
    if i_f >= 1.0 {
        return (0.0, i_f, y_i);
    }
    let z_star = -H_ATM
        * ((y_i / (RHO0_AIR * v0.powi(2))).ln() + 1.308 - 0.314 * i_f - 1.303 * (1.0 - i_f).sqrt());
    (js_max(0.0, z_star), i_f, y_i)
}

fn pancake_diameter(l0: f64, z_star: f64, rho_i: f64, theta_rad: f64) -> f64 {
    let sin_theta = safe_sin(theta_rad);
    l0 * sin_theta * (rho_i / (C_D_AIR * rho_air(z_star))).sqrt()
}

fn l_pancake(l0: f64, z_star: f64, z: f64, l: f64) -> f64 {
    let term = ((z_star - z) / (2.0 * H_ATM)).exp() - 1.0;
    l0 * (1.0 + ((2.0 * H_ATM) / l).powi(2) * term.powi(2)).sqrt()
}

fn integrate_post_breakup_velocity(
    v_at_z_star: f64,
    l0: f64,
    rho_i: f64,
    theta_rad: f64,
    z_star: f64,
) -> (f64, f64) {
    let dz = 20.0;
    if z_star <= 0.0 {
        return (v_at_z_star, 0.0);
    }
    if !z_star.is_finite() {
        if z_star.is_nan() {
            return (js_max(1.0, v_at_z_star), 0.0);
        }
        // Positive infinity would never advance the altitude loop in JS; fail safely.
        return (f64::NAN, 0.0);
    }
    let l = pancake_diameter(l0, z_star, rho_i, theta_rad);
    let fp = PANCAKE_FACTOR;
    let mut z = z_star;
    let mut v = js_max(1.0, v_at_z_star);
    let mut airburst_alt = 0.0;
    let mut reached_fp = false;
    let computed_steps = (z_star / dz).ceil();
    let max_steps = if computed_steps.is_finite() && computed_steps > 0.0 {
        (computed_steps as usize)
            .saturating_add(10)
            .min(MAX_POST_BREAKUP_STEPS)
    } else {
        MAX_POST_BREAKUP_STEPS
    };
    let mut steps = 0usize;
    while z > 0.0 && z.is_finite() && steps < max_steps {
        steps += 1;
        let z_next = js_max(0.0, z - dz);
        if !(z_next < z) {
            break;
        }
        let z_mid = 0.5 * (z + z_next);
        let mut l_eff = fp * l0;
        if !reached_fp {
            l_eff = l_pancake(l0, z_star, z_mid, l);
            if (l_eff / l0) >= fp {
                reached_fp = true;
                airburst_alt = z_mid;
                l_eff = fp * l0;
            }
        }
        let sin_theta = safe_sin(theta_rad);
        let k = (3.0 * rho_air(z_mid) * C_D_AIR) / (4.0 * rho_i * l0 * sin_theta)
            * (l_eff / l0).powi(2);
        v *= (-k * (z - z_next)).exp();
        z = z_next;
        v = js_max(0.0, v);
    }
    (v, airburst_alt)
}

fn is_positive_finite(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

fn is_valid_input(input: &MeteorEntryInput) -> bool {
    is_positive_finite(input.diameter_m)
        && is_positive_finite(input.density_kg_m3)
        && is_positive_finite(input.velocity_ms)
        && is_positive_finite(input.angle_deg_from_horizontal)
        && input.angle_deg_from_horizontal <= 90.0
}

fn invalid_result() -> MeteorEntryResult {
    MeteorEntryResult {
        mass_kg: f64::NAN,
        v_top_ms: f64::NAN,
        v_surface_ms: f64::NAN,
        airburst_altitude_m: f64::NAN,
        breakup_altitude_m: f64::NAN,
        yield_strength_pa: f64::NAN,
        breakup_parameter: f64::NAN,
        kinetic_energy_surface_j: f64::NAN,
        kinetic_energy_before_entry_j: f64::NAN,
        energy_lost_atmosphere_j: f64::NAN,
        airblast_energy_j: f64::NAN,
    }
}

pub fn calculate_meteor_entry(input: MeteorEntryInput) -> MeteorEntryResult {
    if !is_valid_input(&input) {
        return invalid_result();
    }
    let l0 = input.diameter_m;
    let rho_i = input.density_kg_m3;
    let v0 = input.velocity_ms;
    let theta = deg_to_rad(input.angle_deg_from_horizontal);
    let mass = (std::f64::consts::PI / 6.0) * rho_i * l0.powi(3);
    let (z_star, i_f, y_i) = breakup_altitude(l0, rho_i, v0, theta);
    let (v_surface, airburst, z_break) = if z_star <= 0.0 {
        (
            velocity_intact_at_altitude(v0, l0, rho_i, theta, 0.0),
            0.0,
            0.0,
        )
    } else {
        let v_at_z_star = velocity_intact_at_altitude(v0, l0, rho_i, theta, z_star);
        let (v_surface, airburst) =
            integrate_post_breakup_velocity(v_at_z_star, l0, rho_i, theta, z_star);
        (v_surface, airburst, z_star)
    };
    let e_surface = 0.5 * mass * v_surface.powi(2);
    let e_before = 0.5 * mass * v0.powi(2);
    let e_lost = js_max(0.0, e_before - e_surface);
    let e_airblast = js_max(e_lost, e_surface);
    MeteorEntryResult {
        mass_kg: mass,
        v_top_ms: v0,
        v_surface_ms: v_surface,
        airburst_altitude_m: airburst,
        breakup_altitude_m: z_break,
        yield_strength_pa: y_i,
        breakup_parameter: i_f,
        kinetic_energy_surface_j: e_surface,
        kinetic_energy_before_entry_j: e_before,
        energy_lost_atmosphere_j: e_lost,
        airblast_energy_j: e_airblast,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: MeteorEntryInput = MeteorEntryInput {
        diameter_m: 10.0,
        density_kg_m3: 3000.0,
        velocity_ms: 17000.0,
        angle_deg_from_horizontal: 45.0,
    };

    #[test]
    fn valid_entry() {
        let r = calculate_meteor_entry(BASE);
        assert!(r.mass_kg > 0.0);
        assert_eq!(r.v_top_ms, 17000.0);
        assert!(r.v_surface_ms >= 0.0);
        assert!(r.airburst_altitude_m >= 0.0);
        assert!(r.breakup_altitude_m >= 0.0);
        assert!(r.kinetic_energy_before_entry_j > 0.0);
        assert!(r.kinetic_energy_surface_j >= 0.0);
        assert!(r.energy_lost_atmosphere_j >= 0.0);
        let tiny = calculate_meteor_entry(MeteorEntryInput {
            diameter_m: 0.001,
            density_kg_m3: 2000.0,
            velocity_ms: 20000.0,
            angle_deg_from_horizontal: 90.0,
        });
        assert!(tiny.mass_kg > 0.0 && tiny.airblast_energy_j >= 0.0);
        let one = calculate_meteor_entry(MeteorEntryInput {
            diameter_m: 1.0,
            density_kg_m3: 3000.0,
            velocity_ms: 20000.0,
            angle_deg_from_horizontal: 45.0,
        });
        assert!(one.kinetic_energy_before_entry_j >= one.kinetic_energy_surface_j);
        for angle in [1.0, 10.0, 45.0, 90.0] {
            let r = calculate_meteor_entry(MeteorEntryInput {
                angle_deg_from_horizontal: angle,
                ..BASE
            });
            assert!(r.v_surface_ms <= BASE.velocity_ms);
        }
        assert!(calculate_meteor_entry(MeteorEntryInput {
            angle_deg_from_horizontal: 90.0,
            ..BASE
        })
        .v_surface_ms
        .is_finite());
    }

    #[test]
    fn invalid_entries() {
        for angle in [0.0, -10.0, 90.5, f64::NAN] {
            let r = calculate_meteor_entry(MeteorEntryInput {
                angle_deg_from_horizontal: angle,
                ..BASE
            });
            assert!(r.v_surface_ms.is_nan());
        }
        for override_input in [
            MeteorEntryInput {
                diameter_m: 0.0,
                ..BASE
            },
            MeteorEntryInput {
                diameter_m: -1.0,
                ..BASE
            },
            MeteorEntryInput {
                density_kg_m3: 0.0,
                ..BASE
            },
            MeteorEntryInput {
                velocity_ms: -5.0,
                ..BASE
            },
            MeteorEntryInput {
                velocity_ms: f64::NAN,
                ..BASE
            },
        ] {
            assert!(calculate_meteor_entry(override_input)
                .kinetic_energy_before_entry_j
                .is_nan());
        }
    }

    #[test]
    fn js_max_propagates_nan() {
        assert!(js_max(0.0, f64::NAN).is_nan());
        assert!(js_max(f64::NAN, 1.0).is_nan());
        assert_eq!(js_max(2.0, 3.0), 3.0);
        assert!(js_max(-0.0, 0.0).is_sign_positive());
    }

    #[test]
    fn extreme_inputs_terminate_and_match_nan_propagation() {
        let huge_velocity = calculate_meteor_entry(MeteorEntryInput {
            velocity_ms: 1e200,
            ..BASE
        });
        assert!(huge_velocity.v_surface_ms.is_nan());
        assert!(huge_velocity.energy_lost_atmosphere_j.is_nan());
        assert!(huge_velocity.airblast_energy_j.is_nan());

        let huge_density = calculate_meteor_entry(MeteorEntryInput {
            density_kg_m3: 1e308,
            ..BASE
        });
        assert!(huge_density.mass_kg.is_infinite());
        assert!(huge_density.breakup_altitude_m.is_nan());
        assert!(huge_density.energy_lost_atmosphere_j.is_nan());
        assert!(huge_density.airblast_energy_j.is_nan());

        let huge_diameter = calculate_meteor_entry(MeteorEntryInput {
            diameter_m: 1e308,
            ..BASE
        });
        assert!(huge_diameter.kinetic_energy_before_entry_j.is_infinite());
        assert!(huge_diameter.energy_lost_atmosphere_j.is_nan());
        assert!(huge_diameter.airblast_energy_j.is_nan());
    }
}
