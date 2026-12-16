//! Physical and conversion constants shared by formulas and wiki steps.
//! Single source of truth (ported from `src/utils/constants.ts`).

/// Gravitational constant, m^3 kg^-1 s^-2 (CODATA 2018).
pub const G: f64 = 6.6743e-11;

/// Speed of light in vacuum, m/s (exact by SI definition).
pub const C: f64 = 299_792_458.0;

/// Joules per ton of TNT (4.184 x 10^9 J).
pub const TNT_JOULES_PER_TON: f64 = 4.184e9;

/// Latent heat of vaporization of water, J/kg.
pub const LATENT_HEAT_VAPORIZATION_WATER: f64 = 2.26e6;

/// Speed conversion: 1 m/s = 2.2369362920544 mph (1 mile = 1609.344 m).
pub const MS_TO_MPH: f64 = 2.2369362920544;
