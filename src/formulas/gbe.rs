//! Gravitational Binding Energy formulas with PREM model support (port of `gbe.ts`).

use crate::constants::G;
use std::f64::consts::PI;

pub const EARTH_RADIUS: f64 = 6.371e6;

#[derive(Debug, Clone, Copy)]
pub struct PremLayer {
    pub name: &'static str,
    pub r_min: f64,
    pub r_max: f64,
    pub a: f64,
    pub b: f64,
    pub c: f64,
}

/// PREM Earth density model - 11 layers (Dziewonski & Anderson, 1981).
pub const PREM_EARTH_LAYERS: [PremLayer; 11] = [
    PremLayer {
        name: "Inner Core",
        r_min: 0.0,
        r_max: 1.2215e6,
        a: -2.1773e-10,
        b: 1.911e-8,
        c: 13088.0,
    },
    PremLayer {
        name: "Outer Core",
        r_min: 1.2215e6,
        r_max: 3.48e6,
        a: -2.4123e-10,
        b: 1.3976e-4,
        c: 12346.0,
    },
    PremLayer {
        name: "D'' Layer",
        r_min: 3.48e6,
        r_max: 3.63e6,
        a: 0.0,
        b: -5.0007e-4,
        c: 7306.7,
    },
    PremLayer {
        name: "Lower Mantle",
        r_min: 3.63e6,
        r_max: 5.701e6,
        a: -3.0922e-11,
        b: -2.4441e-4,
        c: 6782.3,
    },
    PremLayer {
        name: "Inner Transition Zone 1",
        r_min: 5.701e6,
        r_max: 5.771e6,
        a: 0.0,
        b: -2.3286e-4,
        c: 5319.7,
    },
    PremLayer {
        name: "Inner Transition Zone 2",
        r_min: 5.771e6,
        r_max: 5.971e6,
        a: 0.0,
        b: -1.2603e-3,
        c: 11249.0,
    },
    PremLayer {
        name: "Outer Transition Zone",
        r_min: 5.971e6,
        r_max: 6.151e6,
        a: 0.0,
        b: -5.9706e-4,
        c: 7108.3,
    },
    PremLayer {
        name: "Low Velocity Zone & Lid",
        r_min: 6.151e6,
        r_max: 6.3466e6,
        a: 0.0,
        b: 1.0869e-4,
        c: 2691.0,
    },
    PremLayer {
        name: "Inner Crust",
        r_min: 6.3466e6,
        r_max: 6.356e6,
        a: 0.0,
        b: 0.0,
        c: 2900.0,
    },
    PremLayer {
        name: "Outer Crust",
        r_min: 6.356e6,
        r_max: 6.368e6,
        a: 0.0,
        b: 0.0,
        c: 2600.0,
    },
    PremLayer {
        name: "Ocean",
        r_min: 6.368e6,
        r_max: 6.371e6,
        a: 0.0,
        b: 0.0,
        c: 1020.0,
    },
];

pub const PREM_NUM_STEPS: usize = 5000;

/// Density at radius r using PREM: rho(r) = a r^2 + b r + c.
pub fn get_prem_density(r: f64, layers: &[PremLayer]) -> f64 {
    for layer in layers {
        if r >= layer.r_min && r <= layer.r_max {
            return layer.a * r * r + layer.b * r + layer.c;
        }
    }
    0.0
}

fn mass_integral(r: f64, a: f64, b: f64, c: f64) -> f64 {
    a * r.powi(5) / 5.0 + b * r.powi(4) / 4.0 + c * r.powi(3) / 3.0
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        b
    } else if b > a {
        a
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else {
        a
    }
}

/// Enclosed mass M(r) = 4*pi * integral_0^r rho(r') r'^2 dr'.
pub fn calculate_enclosed_mass(r: f64, layers: &[PremLayer]) -> f64 {
    if r.is_nan() {
        return f64::NAN;
    }
    let mut mass = 0.0;
    for layer in layers {
        if r <= layer.r_min {
            break;
        }
        let r_lower = layer.r_min;
        let r_upper = js_min(r, layer.r_max);
        let integral = mass_integral(r_upper, layer.a, layer.b, layer.c)
            - mass_integral(r_lower, layer.a, layer.b, layer.c);
        mass += 4.0 * PI * integral;
        if r <= layer.r_max {
            break;
        }
    }
    mass
}

/// GBE using PREM with Simpson's rule. `num_steps` must be an even integer >= 2.
pub fn calculate_gbe_with_prem(
    radius: f64,
    layers: &[PremLayer],
    num_steps: usize,
) -> Result<f64, String> {
    if num_steps < 2 || num_steps % 2 != 0 {
        return Err(format!(
            "numSteps deve ser um inteiro par ≥ 2 (recebido {num_steps})"
        ));
    }
    let dr = radius / num_steps as f64;
    let mut gbe = 0.0;
    for i in 0..=num_steps {
        let r = i as f64 * dr;
        if r == 0.0 {
            continue;
        }
        let density = get_prem_density(r, layers);
        let enclosed_mass = calculate_enclosed_mass(r, layers);
        let weight = if i == 0 || i == num_steps {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        };
        gbe += weight * density * enclosed_mass * r;
    }
    gbe = (dr / 3.0) * gbe;
    gbe = 4.0 * PI * G * gbe;
    Ok(gbe)
}

pub fn calculate_gbe_prem_default() -> f64 {
    calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, PREM_NUM_STEPS).unwrap_or(f64::NAN)
}

/// GBE using uniform density: GBE = 3GM^2 / (5R).
pub fn calculate_gbe_uniform(mass: f64, radius: f64) -> f64 {
    (3.0 * G * mass.powi(2)) / (5.0 * radius)
}

/// GBE using polytropic model: GBE = 3GM^2 / (R(5 - n)), n in [0, 5).
pub fn calculate_gbe_polytropic(mass: f64, radius: f64, n: f64) -> Result<f64, String> {
    if !(n >= 0.0 && n < 5.0) {
        return Err(format!(
            "Polytropic index must be in [0, 5) (recebido {})",
            crate::format::js_number_to_string(n)
        ));
    }
    Ok((3.0 * G * mass.powi(2)) / (radius * (5.0 - n)))
}

pub fn calculate_average_density(mass: f64, radius: f64) -> f64 {
    let volume = (4.0 / 3.0) * PI * radius.powi(3);
    mass / volume
}

pub struct ReferenceValues;
impl ReferenceValues {
    pub const EARTH_MASS: f64 = 5.972e24;
    pub const EARTH_RADIUS: f64 = 6.371e6;
    pub const EARTH_GBE_UNIFORM: f64 = 2.242e32;
    pub const EARTH_GBE_PREM: f64 = 2.487e32;
    pub const EARTH_AVERAGE_DENSITY: f64 = 5514.0;
    pub const MOON_MASS: f64 = 7.342e22;
    pub const MOON_RADIUS: f64 = 1.7374e6;
    pub const MOON_GBE_UNIFORM: f64 = 1.245e29;
    pub const MOON_AVERAGE_DENSITY: f64 = 3347.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prem_density_and_mass() {
        assert!(get_prem_density(0.0, &PREM_EARTH_LAYERS) > 0.0);
        assert!(get_prem_density(EARTH_RADIUS, &PREM_EARTH_LAYERS) > 0.0);
        assert_eq!(
            get_prem_density(EARTH_RADIUS * 2.0, &PREM_EARTH_LAYERS),
            0.0
        );
        assert_eq!(calculate_enclosed_mass(0.0, &PREM_EARTH_LAYERS), 0.0);
        let mass = calculate_enclosed_mass(EARTH_RADIUS, &PREM_EARTH_LAYERS);
        assert!(mass > 5e24 && mass < 7e24);
        let gbe =
            calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, PREM_NUM_STEPS).unwrap();
        assert!(gbe > 2e32 && gbe < 3e32);
        let gbe2 =
            calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, PREM_NUM_STEPS * 2).unwrap();
        assert!((gbe - gbe2).abs() / gbe2 < 1e-3);
        assert!(calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, 5001).is_err());
        assert!(calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, 0).is_err());
        assert_eq!(PREM_EARTH_LAYERS.len(), 11);
        assert_eq!(PREM_EARTH_LAYERS.last().unwrap().r_max, EARTH_RADIUS);
    }

    #[test]
    fn uniform_polytropic_density() {
        let gbe = calculate_gbe_uniform(5.972e24, 6.371e6);
        assert!(gbe > 2e32 && gbe < 3e32);
        assert!(calculate_gbe_polytropic(1.989e30, 6.96e8, 3.0).unwrap() > 0.0);
        for n in [5.0, 6.0, -0.1, f64::NAN] {
            assert!(calculate_gbe_polytropic(1.989e30, 6.96e8, n).is_err());
        }
        assert!(calculate_gbe_polytropic(1.0, 1.0, 0.0).unwrap() > 0.0);
        assert!(calculate_gbe_polytropic(1.0, 1.0, 4.9).unwrap() > 0.0);
        let d = calculate_average_density(5.972e24, 6.371e6);
        assert!((d - 5514.0).abs() < 50.0);
        assert!(ReferenceValues::EARTH_GBE_UNIFORM < ReferenceValues::EARTH_GBE_PREM);
    }

    #[test]
    fn validation_messages_and_nan_enclosed_mass() {
        assert_eq!(
            calculate_gbe_with_prem(EARTH_RADIUS, &PREM_EARTH_LAYERS, 5001)
                .err()
                .as_deref(),
            Some("numSteps deve ser um inteiro par ≥ 2 (recebido 5001)")
        );
        assert_eq!(
            calculate_gbe_polytropic(1.0, 1.0, f64::INFINITY)
                .err()
                .as_deref(),
            Some("Polytropic index must be in [0, 5) (recebido Infinity)")
        );
        assert_eq!(
            calculate_gbe_polytropic(1.0, 1.0, f64::NEG_INFINITY)
                .err()
                .as_deref(),
            Some("Polytropic index must be in [0, 5) (recebido -Infinity)")
        );
        assert_eq!(
            calculate_gbe_polytropic(1.0, 1.0, -1e-7)
                .err()
                .as_deref(),
            Some("Polytropic index must be in [0, 5) (recebido -1e-7)")
        );
        assert_eq!(
            calculate_gbe_polytropic(1.0, 1.0, f64::NAN)
                .err()
                .as_deref(),
            Some("Polytropic index must be in [0, 5) (recebido NaN)")
        );
        assert!(calculate_enclosed_mass(f64::NAN, &PREM_EARTH_LAYERS).is_nan());
    }
}
