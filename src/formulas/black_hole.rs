//! Black hole approximation formulas based on the Schwarzschild radius
//! r_s = 2GM/c^2  =>  M = r_s c^2 / (2G). (Port of `blackHole.ts`.)

use crate::constants::{C, G};

pub struct PhysicsConstants;
impl PhysicsConstants {
    pub const GRAVITATIONAL_CONSTANT: f64 = G;
    pub const SPEED_OF_LIGHT: f64 = C;
    pub const EARTH_MASS_KG: f64 = 5.972e24;
    pub const SUN_MASS_KG: f64 = 1.989e30;
    pub const PLANET_BASELINE_JOULES: f64 = 2.487e32;
    pub const STAR_BASELINE_JOULES: f64 = 5.693e41;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlackHoleReferenceBody {
    Earth,
    Sun,
}

impl BlackHoleReferenceBody {
    pub fn label(self) -> &'static str {
        match self {
            Self::Earth => "Earth",
            Self::Sun => "Sun",
        }
    }
    pub fn mass_kg(self) -> f64 {
        match self {
            Self::Earth => PhysicsConstants::EARTH_MASS_KG,
            Self::Sun => PhysicsConstants::SUN_MASS_KG,
        }
    }
    pub fn baseline_joules(self) -> f64 {
        match self {
            Self::Earth => PhysicsConstants::PLANET_BASELINE_JOULES,
            Self::Sun => PhysicsConstants::STAR_BASELINE_JOULES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlackHoleScalingMode {
    LinearEarth,
    LogInterpolated,
    LinearSun,
}

#[derive(Debug, Clone, Copy)]
pub struct BlackHoleEstimate {
    pub schwarzschild_radius_m: f64,
    pub mass_kg: f64,
    pub mass_in_earths: f64,
    pub mass_in_suns: f64,
    pub reference_body: BlackHoleReferenceBody,
    pub reference_mass_kg: f64,
    pub reference_baseline_joules: f64,
    pub mass_ratio: f64,
    pub estimated_energy_joules: f64,
    pub scaling_mode: BlackHoleScalingMode,
    pub interpolation_t: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct BlackHoleEnergy {
    pub joules: f64,
    pub scaling_mode: BlackHoleScalingMode,
    pub interpolation_t: Option<f64>,
}

pub fn mass_from_schwarzschild_radius(radius_m: f64) -> f64 {
    let c_squared = PhysicsConstants::SPEED_OF_LIGHT * PhysicsConstants::SPEED_OF_LIGHT;
    let denominator = 2.0 * PhysicsConstants::GRAVITATIONAL_CONSTANT;
    (radius_m * c_squared) / denominator
}

pub fn get_closest_reference_body(mass_kg: f64) -> BlackHoleReferenceBody {
    let earth_delta = (mass_kg - PhysicsConstants::EARTH_MASS_KG).abs();
    let sun_delta = (mass_kg - PhysicsConstants::SUN_MASS_KG).abs();
    if earth_delta <= sun_delta {
        BlackHoleReferenceBody::Earth
    } else {
        BlackHoleReferenceBody::Sun
    }
}

/// Reference energy for a mass, continuously scaled between Earth and Sun.
pub fn energy_from_mass(mass_kg: f64) -> BlackHoleEnergy {
    let earth = PhysicsConstants::EARTH_MASS_KG;
    let sun = PhysicsConstants::SUN_MASS_KG;
    let planet = PhysicsConstants::PLANET_BASELINE_JOULES;
    let star = PhysicsConstants::STAR_BASELINE_JOULES;

    if !(mass_kg >= 0.0) {
        return BlackHoleEnergy {
            joules: f64::NAN,
            scaling_mode: BlackHoleScalingMode::LinearEarth,
            interpolation_t: None,
        };
    }
    if mass_kg <= earth {
        return BlackHoleEnergy {
            joules: (mass_kg / earth) * planet,
            scaling_mode: BlackHoleScalingMode::LinearEarth,
            interpolation_t: None,
        };
    }
    if mass_kg >= sun {
        return BlackHoleEnergy {
            joules: (mass_kg / sun) * star,
            scaling_mode: BlackHoleScalingMode::LinearSun,
            interpolation_t: None,
        };
    }
    let log_earth = earth.log10();
    let log_sun = sun.log10();
    let t = (mass_kg.log10() - log_earth) / (log_sun - log_earth);
    let log_planet = planet.log10();
    let log_star = star.log10();
    BlackHoleEnergy {
        joules: 10f64.powf(log_planet + t * (log_star - log_planet)),
        scaling_mode: BlackHoleScalingMode::LogInterpolated,
        interpolation_t: Some(t),
    }
}

pub fn estimate_black_hole_attack_potency(radius_m: f64) -> BlackHoleEstimate {
    if !(radius_m >= 0.0) || !radius_m.is_finite() {
        let reference = get_closest_reference_body(PhysicsConstants::EARTH_MASS_KG);
        return BlackHoleEstimate {
            schwarzschild_radius_m: radius_m,
            mass_kg: f64::NAN,
            mass_in_earths: f64::NAN,
            mass_in_suns: f64::NAN,
            reference_body: reference,
            reference_mass_kg: reference.mass_kg(),
            reference_baseline_joules: reference.baseline_joules(),
            mass_ratio: f64::NAN,
            estimated_energy_joules: f64::NAN,
            scaling_mode: BlackHoleScalingMode::LinearEarth,
            interpolation_t: None,
        };
    }
    let mass_kg = mass_from_schwarzschild_radius(radius_m);
    let reference = get_closest_reference_body(mass_kg);
    let energy = energy_from_mass(mass_kg);
    BlackHoleEstimate {
        schwarzschild_radius_m: radius_m,
        mass_kg,
        mass_in_earths: mass_kg / PhysicsConstants::EARTH_MASS_KG,
        mass_in_suns: mass_kg / PhysicsConstants::SUN_MASS_KG,
        reference_body: reference,
        reference_mass_kg: reference.mass_kg(),
        reference_baseline_joules: reference.baseline_joules(),
        mass_ratio: mass_kg / reference.mass_kg(),
        estimated_energy_joules: energy.joules,
        scaling_mode: energy.scaling_mode,
        interpolation_t: energy.interpolation_t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel_err(a: f64, b: f64) -> f64 {
        (a - b).abs() / b.abs()
    }

    #[test]
    fn continuous_scale_between_earth_and_sun() {
        let earth = PhysicsConstants::EARTH_MASS_KG;
        let sun = PhysicsConstants::SUN_MASS_KG;
        let mid_mass = (earth + sun) / 2.0;
        let mid_radius = (2.0 * G * mid_mass) / (C * C);
        let below =
            estimate_black_hole_attack_potency(mid_radius * (1.0 - 1e-9)).estimated_energy_joules;
        let above =
            estimate_black_hole_attack_potency(mid_radius * (1.0 + 1e-9)).estimated_energy_joules;
        assert!(rel_err(above, below) < 1e-6);
        assert!(
            rel_err(
                energy_from_mass(earth).joules,
                PhysicsConstants::PLANET_BASELINE_JOULES
            ) < 1e-12
        );
        assert!(
            rel_err(
                energy_from_mass(sun).joules,
                PhysicsConstants::STAR_BASELINE_JOULES
            ) < 1e-12
        );
        let geo = (earth * sun).sqrt();
        let e = energy_from_mass(geo);
        assert!((e.interpolation_t.unwrap() - 0.5).abs() < 1e-12);
        assert!(
            rel_err(
                e.joules,
                (PhysicsConstants::PLANET_BASELINE_JOULES * PhysicsConstants::STAR_BASELINE_JOULES)
                    .sqrt()
            ) < 1e-9
        );
        let mut previous = 0.0;
        for i in 0..=50 {
            let mass = earth * (sun / earth).powf(i as f64 / 50.0);
            let joules = energy_from_mass(mass).joules;
            assert!(joules > previous);
            previous = joules;
        }
        assert_eq!(
            estimate_black_hole_attack_potency(0.0).estimated_energy_joules,
            0.0
        );
        assert!(estimate_black_hole_attack_potency(-1.0)
            .estimated_energy_joules
            .is_nan());
        assert!(estimate_black_hole_attack_potency(f64::NAN)
            .estimated_energy_joules
            .is_nan());
    }

    #[test]
    fn mass_and_reference_body() {
        let r = mass_from_schwarzschild_radius(0.00887);
        assert!(r > 5e23 && r < 7e24);
        assert_eq!(
            get_closest_reference_body(1e25),
            BlackHoleReferenceBody::Earth
        );
        assert_eq!(
            get_closest_reference_body(1e32),
            BlackHoleReferenceBody::Sun
        );
        let est = estimate_black_hole_attack_potency(1.0);
        assert!(
            est.mass_kg > 0.0
                && est.mass_in_earths > 0.0
                && est.mass_in_suns > 0.0
                && est.estimated_energy_joules > 0.0
        );
        assert!(
            (est.mass_ratio - est.mass_kg / est.reference_mass_kg).abs()
                < 1e-5 * est.mass_ratio.max(1.0)
        );
        assert_eq!(PhysicsConstants::SPEED_OF_LIGHT, 299792458.0);
    }
}
