//! Storm and cloud energy calculations (port of `storm.ts`).

use crate::constants::LATENT_HEAT_VAPORIZATION_WATER;
use std::f64::consts::PI;

pub const LATENT_HEAT_VAPORIZATION: f64 = LATENT_HEAT_VAPORIZATION_WATER;
pub const AIR_DENSITY_AVG: f64 = 1.003;
pub const STORM_CLOUD_DENSITY: f64 = 0.54;

#[derive(Debug, Clone, Copy)]
pub struct CapeValue {
    pub name: &'static str,
    pub value: f64,
    pub description: &'static str,
}

pub const CAPE_VALUES: [CapeValue; 5] = [
    CapeValue {
        name: "Weak Instability",
        value: 1000.0,
        description: "Weak instability typically found in ordinary showers.",
    },
    CapeValue {
        name: "Moderate Instability",
        value: 2500.0,
        description: "Moderate instability, common in thunderstorms.",
    },
    CapeValue {
        name: "Strong Instability",
        value: 4000.0,
        description: "Strong instability, can produce severe weather.",
    },
    CapeValue {
        name: "Oklahoma Tornado (1999)",
        value: 5890.0,
        description: "Extreme instability recorded during the 1999 outbreak.",
    },
    CapeValue {
        name: "Plainfield Tornado (1990)",
        value: 8000.0,
        description: "Very extreme instability.",
    },
];

pub fn calculate_cloud_mass(radius_meters: f64, height_meters: f64, density: f64) -> f64 {
    let area = PI * radius_meters.powi(2);
    let volume = area * height_meters;
    volume * density
}

pub fn calculate_cloud_mass_default(radius_meters: f64, height_meters: f64) -> f64 {
    calculate_cloud_mass(radius_meters, height_meters, STORM_CLOUD_DENSITY)
}

pub fn calculate_cape_energy(cloud_mass_kg: f64, cape_jkg: f64) -> f64 {
    cloud_mass_kg * cape_jkg
}

pub fn calculate_condensation_energy(water_mass_kg: f64) -> f64 {
    water_mass_kg * LATENT_HEAT_VAPORIZATION
}

pub fn calculate_rain_mass(radius_meters: f64, rainfall_meters: f64) -> f64 {
    let volume_m3 = PI * radius_meters.powi(2) * rainfall_meters;
    volume_m3 * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storm_formulas() {
        assert!(calculate_cloud_mass_default(10000.0, 8000.0) > 0.0);
        assert_eq!(calculate_cape_energy(1000.0, 1000.0), 1e6);
        assert!(calculate_condensation_energy(1e3) > 0.0);
        assert!(calculate_rain_mass(100.0, 0.01) > 0.0);
        assert_eq!(CAPE_VALUES.len(), 5);
        assert_eq!(CAPE_VALUES[0].value, 1000.0);
    }
}
