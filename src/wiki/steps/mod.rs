//! Wiki Step Generators.
//! Re-exports all calculator-specific step generators.

pub mod black_hole_steps;
pub mod destruction_steps;
pub mod earthquake_steps;
pub mod energy_steps;
pub mod explosion_steps;
pub mod force_steps;
pub mod gbe_steps;
pub mod inverse_square_steps;
pub mod kinetic_impact_steps;
pub mod mass_steps;
pub mod pixel_scaling_steps;
pub mod speed_steps;
pub mod storm_steps;
pub mod thermal_steps;
pub mod volume_steps;

pub use black_hole_steps::*;
pub use destruction_steps::*;
pub use earthquake_steps::*;
pub use energy_steps::*;
pub use explosion_steps::*;
pub use force_steps::*;
pub use gbe_steps::*;
pub use inverse_square_steps::*;
pub use kinetic_impact_steps::*;
pub use mass_steps::*;
pub use pixel_scaling_steps::*;
pub use speed_steps::*;
pub use storm_steps::*;
pub use thermal_steps::*;
pub use volume_steps::*;

use crate::formulas::destruction::AP_TIERS;

/// VS Battles Wiki tier from energy in joules, matching the TypeScript
/// `getTierFromJoules` output exactly: values above the arithmetic mean get "+"
/// after both the tier name and the tier code (e.g. `"Wall+ (9-B+)"`).
///
/// `crate::formulas::destruction::get_tier_from_joules` currently omits the "+"
/// after the tier name; this local workaround keeps wiki output 1:1 with TS.
pub(crate) fn tier_from_joules(joules: f64) -> Option<String> {
    if !joules.is_finite() || joules < 0.0 {
        return None;
    }
    for tier in AP_TIERS {
        if joules >= tier.low && joules < tier.high {
            let mean = (tier.low + tier.high) / 2.0;
            let plus = if joules > mean { "+" } else { "" };
            return Some(format!("{}{} ({}{})", tier.name, plus, tier.tier, plus));
        }
    }
    None
}
