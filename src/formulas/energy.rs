//! Energy, speed, and earthquake formulas (port of `energy.ts`).

use crate::constants::{C, G, MS_TO_MPH, TNT_JOULES_PER_TON};

pub fn kinetic_energy(mass_kg: f64, velocity_ms: f64) -> f64 {
    0.5 * mass_kg * velocity_ms.powi(2)
}

pub fn mass_energy(mass_kg: f64) -> f64 {
    mass_kg * C * C
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OmnidirectionalKEMode {
    D2Expansion,
    D2Dispersing,
    D3Expansion,
    D3Dispersing,
}

impl OmnidirectionalKEMode {
    pub const ALL: [Self; 4] = [
        Self::D2Expansion,
        Self::D2Dispersing,
        Self::D3Expansion,
        Self::D3Dispersing,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::D2Expansion => "2d_expansion",
            Self::D2Dispersing => "2d_dispersing",
            Self::D3Expansion => "3d_expansion",
            Self::D3Dispersing => "3d_dispersing",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OmnidirectionalKECaseDefinition {
    pub key: OmnidirectionalKEMode,
    pub label: &'static str,
    pub description: &'static str,
    pub coefficient: f64,
    pub coefficient_text: &'static str,
    pub relativistic_multiplier: f64,
    pub relativistic_multiplier_text: &'static str,
}

pub const OMNIDIRECTIONAL_KE_CASE_OPTIONS: [OmnidirectionalKECaseDefinition; 4] = [
    OmnidirectionalKECaseDefinition {
        key: OmnidirectionalKEMode::D2Expansion,
        label: "2D Expansion / Compression",
        description: "KE = (1/4) * m * v^2",
        coefficient: 1.0 / 4.0,
        coefficient_text: "1/4",
        relativistic_multiplier: 1.0 / 2.0,
        relativistic_multiplier_text: "1/2",
    },
    OmnidirectionalKECaseDefinition {
        key: OmnidirectionalKEMode::D2Dispersing,
        label: "2D Dispersing / Reverse Dispersing",
        description: "KE = (1/12) * m * v^2",
        coefficient: 1.0 / 12.0,
        coefficient_text: "1/12",
        relativistic_multiplier: 1.0 / 6.0,
        relativistic_multiplier_text: "1/6",
    },
    OmnidirectionalKECaseDefinition {
        key: OmnidirectionalKEMode::D3Expansion,
        label: "3D Expansion / Compression",
        description: "KE = (3/10) * m * v^2",
        coefficient: 3.0 / 10.0,
        coefficient_text: "3/10",
        relativistic_multiplier: 3.0 / 5.0,
        relativistic_multiplier_text: "3/5",
    },
    OmnidirectionalKECaseDefinition {
        key: OmnidirectionalKEMode::D3Dispersing,
        label: "3D Dispersing / Reverse Dispersing",
        description: "KE = (1/20) * m * v^2",
        coefficient: 1.0 / 20.0,
        coefficient_text: "1/20",
        relativistic_multiplier: 1.0 / 10.0,
        relativistic_multiplier_text: "1/10",
    },
];

pub fn omnidirectional_case(
    mode: OmnidirectionalKEMode,
) -> &'static OmnidirectionalKECaseDefinition {
    OMNIDIRECTIONAL_KE_CASE_OPTIONS
        .iter()
        .find(|c| c.key == mode)
        .expect("all modes covered")
}

pub fn omnidirectional_kinetic_energy(
    mass_kg: f64,
    velocity_ms: f64,
    mode: OmnidirectionalKEMode,
) -> f64 {
    let config = omnidirectional_case(mode);
    config.coefficient * mass_kg * velocity_ms.powi(2)
}

pub fn rotational_kinetic_energy(moment_of_inertia: f64, angular_velocity_rad_s: f64) -> f64 {
    0.5 * moment_of_inertia * angular_velocity_rad_s.powi(2)
}

pub fn potential_energy(mass_kg: f64, height_meters: f64, gravity: f64) -> f64 {
    mass_kg * gravity * height_meters
}

pub fn potential_energy_default(mass_kg: f64, height_meters: f64) -> f64 {
    potential_energy(mass_kg, height_meters, 9.81)
}

pub const EARTH_MASS_KG: f64 = 5.972e24;

pub fn orbital_potential_energy(mass_kg: f64, r1: f64, r2: f64, planet_mass: f64) -> f64 {
    let potential1 = (G * planet_mass * mass_kg) / r1;
    let potential2 = (G * planet_mass * mass_kg) / r2;
    (potential1 - potential2).abs()
}

pub fn orbital_potential_energy_default(mass_kg: f64, r1: f64, r2: f64) -> f64 {
    orbital_potential_energy(mass_kg, r1, r2, EARTH_MASS_KG)
}

/// Relativistic KE with the VS Battles Wiki 4x Newtonian cap.
pub fn relativistic_kinetic_energy(mass_kg: f64, velocity_ms: f64) -> f64 {
    if !(mass_kg >= 0.0) || !(velocity_ms >= 0.0) {
        return f64::NAN;
    }
    let newtonian = 0.5 * mass_kg * velocity_ms.powi(2);
    let max_ke = 4.0 * newtonian;
    if velocity_ms >= C {
        return max_ke;
    }
    let v_over_c = velocity_ms / C;
    let gamma = 1.0 / (1.0 - v_over_c.powi(2)).sqrt();
    let rel = (gamma - 1.0) * mass_kg * C * C;
    rel.min(max_ke)
}

pub fn omnidirectional_relativistic_kinetic_energy(
    mass_kg: f64,
    velocity_ms: f64,
    mode: OmnidirectionalKEMode,
) -> f64 {
    let config = omnidirectional_case(mode);
    let base = relativistic_kinetic_energy(mass_kg, velocity_ms);
    config.relativistic_multiplier * base
}

#[derive(Debug, Clone, Copy, Default)]
pub struct JoulesToTnt {
    pub joules: f64,
    pub kilojoules: f64,
    pub megajoules: f64,
    pub gigajoules: f64,
    pub tons_of_tnt: f64,
    pub kilotons_of_tnt: f64,
    pub megatons_of_tnt: f64,
    pub gigatons_of_tnt: f64,
    pub teratons_of_tnt: f64,
    pub petatons_of_tnt: f64,
    pub exatons_of_tnt: f64,
    pub zettatons_of_tnt: f64,
    pub yottatons_of_tnt: f64,
    pub foe: f64,
}

pub fn joules_to_tnt(joules: f64) -> JoulesToTnt {
    let t = TNT_JOULES_PER_TON;
    JoulesToTnt {
        joules,
        kilojoules: joules / 1e3,
        megajoules: joules / 1e6,
        gigajoules: joules / 1e9,
        tons_of_tnt: joules / t,
        kilotons_of_tnt: joules / (t * 1e3),
        megatons_of_tnt: joules / (t * 1e6),
        gigatons_of_tnt: joules / (t * 1e9),
        teratons_of_tnt: joules / (t * 1e12),
        petatons_of_tnt: joules / (t * 1e15),
        exatons_of_tnt: joules / (t * 1e18),
        zettatons_of_tnt: joules / (t * 1e21),
        yottatons_of_tnt: joules / (t * 1e24),
        foe: joules / 1e44,
    }
}

pub fn tnt_to_joules(tons_of_tnt: f64) -> f64 {
    tons_of_tnt * TNT_JOULES_PER_TON
}

pub fn speed_from_distance_time(distance_meters: f64, time_seconds: f64) -> f64 {
    distance_meters / time_seconds
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SpeedConversions {
    pub ms: f64,
    pub kmh: f64,
    pub mph: f64,
    pub mach: f64,
    pub percent_c: f64,
}

pub fn speed_conversions(meters_per_second: f64) -> SpeedConversions {
    const MACH: f64 = 343.0;
    SpeedConversions {
        ms: meters_per_second,
        kmh: meters_per_second * 3.6,
        mph: meters_per_second * MS_TO_MPH,
        mach: meters_per_second / MACH,
        percent_c: (meters_per_second / C) * 100.0,
    }
}

/// Single speed tier table (m/s): [lower inclusive, upper exclusive, name].
pub const SPEED_TIERS: &[(f64, f64, &str)] = &[
    (0.0, 0.001, "Immobile"),
    (0.001, 5.0, "Below Average Human"),
    (5.0, 7.7, "Average Human"),
    (7.7, 10.03, "Athletic Human"),
    (10.03, 12.43, "Peak Human"),
    (12.43, 34.3, "Superhuman"),
    (34.3, 171.5, "Subsonic"),
    (171.5, 308.7, "Subsonic+"),
    (308.7, 377.3, "Transonic"),
    (377.3, 857.5, "Supersonic"),
    (857.5, 1715.0, "Supersonic+"),
    (1715.0, 3430.0, "Hypersonic"),
    (3430.0, 8575.0, "Hypersonic+"),
    (8575.0, 17150.0, "High Hypersonic"),
    (17150.0, 34300.0, "High Hypersonic+"),
    (34300.0, 343000.0, "Massively Hypersonic"),
    (343000.0, 2997925.0, "Massively Hypersonic+"),
    (2997925.0, 14989621.4, "Sub-Relativistic"),
    (14989621.4, 29979245.8, "Sub-Relativistic+"),
    (29979245.8, 149896229.0, "Relativistic"),
    (149896229.0, C, "Relativistic+"),
    (C, C * 10.0, "FTL"),
    (C * 10.0, C * 100.0, "FTL+"),
    (C * 100.0, C * 1000.0, "Massively FTL"),
    (C * 1000.0, f64::INFINITY, "Massively FTL+"),
];

pub fn throwing_speed_ms(distance_m: f64, angle_deg: f64) -> f64 {
    const GRAVITY: f64 = 9.81;
    if !(distance_m >= 0.0 && distance_m.is_finite()) {
        return f64::NAN;
    }
    if !(angle_deg > 0.0 && angle_deg < 90.0) {
        return f64::NAN;
    }
    let sin2_theta = (2.0 * angle_deg * std::f64::consts::PI / 180.0).sin();
    (distance_m * GRAVITY / sin2_theta).sqrt()
}

/// VS Battles Wiki speed tier from velocity in m/s.
pub fn get_speed_tier(meters_per_second: f64) -> Option<&'static str> {
    if !meters_per_second.is_finite() || meters_per_second < 0.0 {
        return None;
    }
    SPEED_TIERS
        .iter()
        .find(|(low, high, _)| meters_per_second >= *low && meters_per_second < *high)
        .map(|(_, _, name)| *name)
}

pub fn earthquake_radiated_energy(magnitude: f64) -> f64 {
    10f64.powf(1.5 * magnitude + 4.8)
}

pub fn earthquake_total_energy(magnitude: f64) -> f64 {
    10f64.powf(1.5 * magnitude + 9.091)
}

pub fn earthquake_meteor_energy(magnitude: f64) -> f64 {
    10f64.powf((magnitude + 5.87) / 0.67)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichterMagnitudeCorrectionCase {
    Short,
    Medium,
    Long,
}

#[derive(Debug, Clone, Copy)]
pub struct RichterMagnitudeCorrection {
    pub case: RichterMagnitudeCorrectionCase,
    pub correction: f64,
    pub log_term: Option<f64>,
}

pub fn get_richter_magnitude_correction(dist_km: f64) -> RichterMagnitudeCorrection {
    if dist_km < 60.0 {
        return RichterMagnitudeCorrection {
            case: RichterMagnitudeCorrectionCase::Short,
            correction: 0.0238 * dist_km,
            log_term: None,
        };
    }
    if dist_km < 700.0 {
        return RichterMagnitudeCorrection {
            case: RichterMagnitudeCorrectionCase::Medium,
            correction: 1.1644 + 0.0048 * dist_km,
            log_term: None,
        };
    }
    let log_term = ((dist_km / 110.0) * ((2.0 * std::f64::consts::PI) / 360.0)).log10();
    RichterMagnitudeCorrection {
        case: RichterMagnitudeCorrectionCase::Long,
        correction: 6.399 + 1.66 * log_term,
        log_term: Some(log_term),
    }
}

pub fn get_richter_magnitude_at_origin(mag_at_dist: f64, dist_km: f64) -> f64 {
    mag_at_dist + get_richter_magnitude_correction(dist_km).correction
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, digits: i32) {
        let tol = 10f64.powi(-digits) * b.abs().max(1.0);
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn energy_basics() {
        assert_eq!(mass_energy(1.0), 299792458.0f64.powi(2));
        close(kinetic_energy(1.0, 2.0), 2.0, 5);
        assert_eq!(kinetic_energy(100.0, 0.0), 0.0);
        assert_eq!(kinetic_energy(10.0, 10.0), 500.0);
        close(potential_energy(1.0, 10.0, 9.81), 98.1, 1);
        close(potential_energy_default(1.0, 1.0), 9.81, 1);
        close(rotational_kinetic_energy(1.0, 10.0), 50.0, 5);
    }

    #[test]
    fn relativistic_rules() {
        let rel = relativistic_kinetic_energy(1.0, 1000.0);
        let newton = kinetic_energy(1.0, 1000.0);
        let ratio = rel / newton;
        assert!(ratio > 0.99 && ratio < 1.01);
        assert!(relativistic_kinetic_energy(1.0, C) == 2.0 * C * C);
        let below = relativistic_kinetic_energy(1.0, C * (1.0 - 1e-9));
        let at = relativistic_kinetic_energy(1.0, C);
        assert!((below - at).abs() / at < 1e-8);
        let v = 1.5 * C;
        close(relativistic_kinetic_energy(1.0, v), 4.0 * 0.5 * v * v, -10);
        let v99 = 0.99 * C;
        close(
            relativistic_kinetic_energy(1.0, v99),
            2.0 * 0.99 * 0.99 * C * C,
            -10,
        );
        assert!(relativistic_kinetic_energy(1.0, -10.0).is_nan());
        assert!(relativistic_kinetic_energy(1.0, f64::NAN).is_nan());
        assert!(relativistic_kinetic_energy(-1.0, 1000.0).is_nan());
        assert!(relativistic_kinetic_energy(f64::NAN, 1000.0).is_nan());
        let rel2 = relativistic_kinetic_energy(1.0, 2.9e8);
        let newton2 = kinetic_energy(1.0, 2.9e8);
        assert!(rel2 <= 4.0 * newton2 + 1.0);
    }

    #[test]
    fn omnidirectional_cases() {
        close(
            omnidirectional_kinetic_energy(1.0, 2.0, OmnidirectionalKEMode::D2Expansion),
            1.0,
            5,
        );
        close(
            omnidirectional_kinetic_energy(1.0, 2.0, OmnidirectionalKEMode::D3Expansion),
            1.2,
            5,
        );
    }

    #[test]
    fn speed_tiers_and_conversions() {
        assert_eq!(get_speed_tier(0.0), Some("Immobile"));
        assert_eq!(get_speed_tier(10.0), Some("Athletic Human"));
        assert_eq!(get_speed_tier(343.0), Some("Transonic"));
        assert!(get_speed_tier(3e8).unwrap().contains("FTL"));
        assert_eq!(get_speed_tier(f64::NAN), None);
        assert_eq!(get_speed_tier(-1.0), None);
        assert_eq!(get_speed_tier(f64::INFINITY), None);
        assert_eq!(SPEED_TIERS[0].0, 0.0);
        for i in 1..SPEED_TIERS.len() {
            assert_eq!(SPEED_TIERS[i].0, SPEED_TIERS[i - 1].1);
        }
        assert_eq!(SPEED_TIERS.last().unwrap().1, f64::INFINITY);
        for (low, _, name) in SPEED_TIERS {
            assert_eq!(get_speed_tier(*low), Some(*name));
        }
        close(speed_conversions(343.0).mach, 1.0, 1);
        close(speed_conversions(1.0).mph, 2.2369362920544, 10);
    }

    #[test]
    fn tnt_and_earthquake() {
        close(joules_to_tnt(4.184e9).tons_of_tnt, 1.0, 5);
        close(tnt_to_joules(1.0), 4.184e9, 1);
        close(earthquake_radiated_energy(0.0), 63095.7, -2);
        assert!(earthquake_radiated_energy(5.0) > earthquake_radiated_energy(4.0));
        assert!(earthquake_total_energy(5.0) > earthquake_total_energy(4.0));
        assert!(earthquake_meteor_energy(5.0) > 0.0);
        assert!(get_richter_magnitude_at_origin(5.0, 30.0) > 5.0);
        let distance_km = 1000.0;
        let expected =
            6.399 + 1.66 * ((distance_km / 110.0) * ((2.0 * std::f64::consts::PI) / 360.0)).log10();
        close(
            get_richter_magnitude_at_origin(5.0, distance_km),
            5.0 + expected,
            12,
        );
        close(
            get_richter_magnitude_correction(59.999).correction,
            1.428,
            3,
        );
        close(get_richter_magnitude_correction(60.0).correction, 1.4524, 4);
        close(
            get_richter_magnitude_correction(699.999).correction,
            4.5244,
            3,
        );
        close(
            get_richter_magnitude_correction(700.0).correction,
            4.8147,
            3,
        );
    }

    #[test]
    fn throwing_speed_rules() {
        close(throwing_speed_ms(10.0, 45.0), (10.0 * 9.81f64).sqrt(), 10);
        for angle in [0.0, 90.0, -5.0, 120.0] {
            assert!(throwing_speed_ms(10.0, angle).is_nan());
        }
        assert!(throwing_speed_ms(-1.0, 45.0).is_nan());
        assert!(throwing_speed_ms(f64::NAN, 45.0).is_nan());
    }
}
