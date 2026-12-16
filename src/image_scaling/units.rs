//! Units and number formatting for the Image Scaling tool.
//! 1:1 port of `src/pages/ImageScaling/utils/units.ts`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Units the image scaling page converts between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitType {
    Cm,
    M,
    Km,
    Ly,
}

/// Units in the order the buttons show them.
pub const UNIT_TYPES: [UnitType; 4] = [UnitType::Cm, UnitType::M, UnitType::Km, UnitType::Ly];

/// Meters in one light-year (same JS number as `LIGHT_YEAR_METERS`).
pub const LIGHT_YEAR_METERS: f64 = 9_460_730_472_580_800.0;

/// Conversion factors and label for one unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitConfig {
    pub label: &'static str,
    pub to_meters: f64,
    pub from_meters: f64,
}

impl UnitType {
    pub const fn as_str(self) -> &'static str {
        match self {
            UnitType::Cm => "cm",
            UnitType::M => "m",
            UnitType::Km => "km",
            UnitType::Ly => "ly",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "cm" => Some(UnitType::Cm),
            "m" => Some(UnitType::M),
            "km" => Some(UnitType::Km),
            "ly" => Some(UnitType::Ly),
            _ => None,
        }
    }
}

impl fmt::Display for UnitType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UnitType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        UnitType::from_str(s).ok_or(())
    }
}

/// Conversion factors for a unit (corresponds to `unitConfig[unit]`).
pub const fn unit_config(unit: UnitType) -> UnitConfig {
    match unit {
        UnitType::Cm => UnitConfig {
            label: "cm",
            to_meters: 0.01,
            from_meters: 100.0,
        },
        UnitType::M => UnitConfig {
            label: "m",
            to_meters: 1.0,
            from_meters: 1.0,
        },
        UnitType::Km => UnitConfig {
            label: "km",
            to_meters: 1000.0,
            from_meters: 0.001,
        },
        UnitType::Ly => UnitConfig {
            label: "ly",
            to_meters: LIGHT_YEAR_METERS,
            from_meters: 1.0 / LIGHT_YEAR_METERS,
        },
    }
}

/// A length typed in a unit, in meters.
pub fn to_meters(value: f64, unit: UnitType) -> f64 {
    value * unit_config(unit).to_meters
}

/// A length in meters, in a unit.
pub fn from_meters(meters: f64, unit: UnitType) -> f64 {
    meters * unit_config(unit).from_meters
}

/// JavaScript `Number.prototype.toString()` / template-literal stringification for a number.
///
/// Uses the shortest round-trip decimal representation and the ECMAScript exponent thresholds
/// (exponent form below 1e-6 or at/above 1e21).
pub fn js_number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if value == 0.0 {
        return "0".to_string();
    }

    let negative = value < 0.0;
    let abs = value.abs();

    // Rust's LowerExp gives the shortest round-trip digits for the value, e.g. "1.2345e3".
    let raw = format!("{:e}", abs);
    let (mantissa, exp_str) = raw
        .split_once('e')
        .expect("LowerExp always has an exponent");
    let exp: i32 = exp_str.parse().expect("valid exponent");
    let digits_full: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits_full.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let k = digits.len() as i32;
    // value = 0.<digits> * 10^n
    let n = exp + 1;

    let mut out = String::new();
    if negative {
        out.push('-');
    }

    if k <= n && n <= 21 {
        out.push_str(digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        let e = n - 1;
        if e >= 0 {
            out.push('+');
        } else {
            out.push('-');
        }
        out.push_str(&e.abs().to_string());
    }

    out
}

/// JS `Number.prototype.toExponential(fractionDigits)` equivalent.
fn to_exponential_fixed(value: f64, fraction_digits: usize) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let abs = value.abs();
    let raw = format!("{:.*e}", fraction_digits, abs);
    let (mantissa, exp_str) = raw
        .split_once('e')
        .expect("LowerExp always has an exponent");
    let exp: i32 = exp_str.parse().expect("valid exponent");
    format!(
        "{}{}e{}{}",
        sign,
        mantissa,
        if exp >= 0 { "+" } else { "-" },
        exp.abs()
    )
}

/// Rounded to the given significant figures, without trailing zeros
/// (1234.5 with 3 figures is "1230"). Mirrors `Number(value.toPrecision(sigFigs)).toString()`.
pub fn format_with_sig_figs(value: f64, sig_figs: i32) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let figures = sig_figs.max(1) as usize;
    let rounded_text = format!("{:.*e}", figures - 1, value);
    let rounded: f64 = rounded_text.parse().unwrap_or(value);
    js_number_to_string(rounded)
}

/// Pixels-per-unit label: exponent form outside `[0.01, 1e6)`, otherwise four significant figures.
pub fn format_scale_value(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if value != 0.0 && (value.abs() >= 1e6 || value.abs() < 0.01) {
        return to_exponential_fixed(value, 3);
    }
    format_with_sig_figs(value, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64, decimals: i32) {
        let tolerance = 0.5 * 10f64.powi(-decimals);
        assert!(
            (actual - expected).abs() < tolerance,
            "expected {actual} to be within {tolerance} of {expected}"
        );
    }

    #[test]
    fn converts_typed_lengths_to_meters() {
        assert_eq!(to_meters(2.0, UnitType::Km), 2000.0);
        close(to_meters(150.0, UnitType::Cm), 1.5, 12);
        assert_eq!(to_meters(1.0, UnitType::Ly), LIGHT_YEAR_METERS);
        assert_eq!(to_meters(3.0, UnitType::M), 3.0);
    }

    #[test]
    fn converts_meters_back_to_the_unit() {
        close(from_meters(1500.0, UnitType::Km), 1.5, 12);
        close(from_meters(LIGHT_YEAR_METERS, UnitType::Ly), 1.0, 12);
        assert_eq!(from_meters(2.0, UnitType::Cm), 200.0);
    }

    #[test]
    fn round_trips_every_unit() {
        for unit in UNIT_TYPES {
            close(from_meters(to_meters(3.5, unit), unit), 3.5, 9);
        }
    }

    #[test]
    fn has_factors_that_are_inverses_of_each_other() {
        for unit in UNIT_TYPES {
            let cfg = unit_config(unit);
            close(cfg.to_meters * cfg.from_meters, 1.0, 12);
        }
    }

    #[test]
    fn lists_the_units_in_the_order_the_buttons_show_them() {
        assert_eq!(UNIT_TYPES.map(|u| u.as_str()), ["cm", "m", "km", "ly"]);
    }

    #[test]
    fn format_with_sig_figs_rounds_to_the_requested_significant_figures() {
        assert_eq!(format_with_sig_figs(1234.5678, 3), "1230");
        assert_eq!(format_with_sig_figs(1234.5678, 6), "1234.57");
    }

    #[test]
    fn format_with_sig_figs_keeps_small_values_readable_without_exponent_notation() {
        assert_eq!(format_with_sig_figs(0.00012345, 3), "0.000123");
    }

    #[test]
    fn format_with_sig_figs_drops_trailing_zeros() {
        assert_eq!(format_with_sig_figs(1.5, 2), "1.5");
        assert_eq!(format_with_sig_figs(100.0, 4), "100");
    }

    #[test]
    fn format_with_sig_figs_passes_nan_through() {
        assert_eq!(format_with_sig_figs(f64::NAN, 3), "NaN");
        assert_eq!(format_with_sig_figs(f64::INFINITY, 3), "Infinity");
        assert_eq!(format_with_sig_figs(f64::NEG_INFINITY, 3), "-Infinity");
    }

    #[test]
    fn format_scale_value_prints_ordinary_values_with_four_significant_figures() {
        assert_eq!(format_scale_value(12.5), "12.5");
        assert_eq!(format_scale_value(0.5), "0.5");
    }

    #[test]
    fn format_scale_value_prints_zero_as_zero() {
        assert_eq!(format_scale_value(0.0), "0");
        assert_eq!(format_scale_value(-0.0), "0");
    }

    #[test]
    fn format_scale_value_switches_to_exponent_form_at_the_edges() {
        assert_eq!(format_scale_value(1e6), "1.000e+6");
        assert_eq!(format_scale_value(0.001), "1.000e-3");
        assert_eq!(format_scale_value(0.01), "0.01");
        assert_eq!(format_scale_value(123_456.0), "123500");
    }

    #[test]
    fn format_scale_value_labels_infinities_and_nan_with_their_sign() {
        assert_eq!(format_scale_value(f64::INFINITY), "Infinity");
        assert_eq!(format_scale_value(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(format_scale_value(f64::NAN), "NaN");
    }

    #[test]
    fn js_number_to_string_matches_javascript_thresholds() {
        assert_eq!(js_number_to_string(1230.0), "1230");
        assert_eq!(js_number_to_string(0.000123), "0.000123");
        assert_eq!(js_number_to_string(0.000001), "0.000001");
        assert_eq!(js_number_to_string(0.0000001), "1e-7");
        assert_eq!(js_number_to_string(1e21), "1e+21");
        assert_eq!(js_number_to_string(-2.5), "-2.5");
        assert_eq!(js_number_to_string(12.5), "12.5");
    }
}
