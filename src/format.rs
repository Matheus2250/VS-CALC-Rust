//! Numeric formatting for calculators: the single display rule.
//! 1:1 port of `src/utils/format.ts`.

const DEFAULT_SIGNIFICANT_DIGITS: i32 = 4;
const PLAIN_MIN_ABS: f64 = 1e-3;
const PLAIN_MAX_ABS_EXCLUSIVE: f64 = 1e6;
const MAX_SIGNIFICANT_DIGITS: i32 = 21;

/// Narrow no-break space: groups thousands without being mistaken for a decimal mark.
pub const THOUSANDS_SEPARATOR: char = '\u{202F}';

fn clamp_significant_digits(sig: i32) -> i32 {
    sig.clamp(1, MAX_SIGNIFICANT_DIGITS)
}

const EXACT_DECIMAL_DIGITS: usize = 1100;

struct ExactDecimal {
    digits: String,
    exp10: i32,
}

/// Exact significant decimal digits of a positive finite f64, as (digits, exp10) where the
/// first digit has decimal place 10^exp10. Trailing zeros are removed.
fn exact_decimal(abs: f64) -> ExactDecimal {
    decimal_digits(abs, |abs| format!("{:.*e}", EXACT_DECIMAL_DIGITS, abs))
}

/// Digits of the shortest decimal that reads back as `abs`. `toLocaleString` rounds from these,
/// while `toFixed` and `toExponential` round from the exact binary value: 1.005 with 3 digits is
/// "1.01" in the former and "1.00" in the latter.
fn shortest_decimal(abs: f64) -> ExactDecimal {
    decimal_digits(abs, |abs| format!("{abs:e}"))
}

fn decimal_digits(abs: f64, render: impl Fn(f64) -> String) -> ExactDecimal {
    if !(abs > 0.0) || !abs.is_finite() {
        return ExactDecimal {
            digits: String::new(),
            exp10: 0,
        };
    }
    let raw = render(abs);
    let (mantissa, exp10) = match raw.split_once('e') {
        Some((m, e)) => (
            m,
            match e.parse::<i32>() {
                Ok(v) => v,
                Err(_) => 0,
            },
        ),
        None => (raw.as_str(), 0),
    };
    let mut digits = String::with_capacity(mantissa.len());
    for c in mantissa.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        }
    }
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    ExactDecimal { digits, exp10 }
}

/// Round exact decimal digits to a multiple of 10^place_exp, ties away from zero.
fn round_exact_to_place(exact: ExactDecimal, place_exp: i32) -> ExactDecimal {
    if exact.digits.is_empty() {
        return exact;
    }
    let keep = exact.exp10 as i64 - place_exp as i64 + 1;
    if keep <= 0 {
        let round_up = keep == 0 && exact.digits.as_bytes().first().is_some_and(|b| *b >= b'5');
        if round_up {
            return ExactDecimal {
                digits: "1".to_string(),
                exp10: place_exp,
            };
        }
        return ExactDecimal {
            digits: String::new(),
            exp10: exact.exp10,
        };
    }
    let len = exact.digits.len() as i64;
    if keep > len {
        return exact;
    }
    let keep = keep as usize;
    let src = exact.digits.as_bytes();
    let mut kept: Vec<u8> = Vec::with_capacity(keep);
    for b in src.iter().take(keep) {
        kept.push(*b);
    }
    let mut new_exp = exact.exp10;
    let round_up = src.get(keep).is_some_and(|b| *b >= b'5');
    if round_up {
        let mut i = kept.len();
        let mut carry = true;
        while i > 0 && carry {
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                carry = false;
            }
        }
        if carry {
            kept.clear();
            kept.push(b'1');
            for _ in 1..keep {
                kept.push(b'0');
            }
            new_exp += 1;
        }
    }
    let mut digits = String::with_capacity(kept.len());
    for b in kept {
        digits.push(b as char);
    }
    ExactDecimal {
        digits,
        exp10: new_exp,
    }
}

fn round_significant(exact: ExactDecimal, significant: usize) -> ExactDecimal {
    if exact.digits.is_empty() {
        return exact;
    }
    let place_exp = exact.exp10 - (significant as i32) + 1;
    round_exact_to_place(exact, place_exp)
}

fn digit_at(digits: &str, exp10: i32, place_exp: i32) -> Option<u8> {
    let idx = exp10 as i64 - place_exp as i64;
    let idx = usize::try_from(idx).ok()?;
    digits.as_bytes().get(idx).copied()
}

fn format_fixed_components(rounded: &ExactDecimal, decimals: usize) -> String {
    let mut out = String::new();
    if rounded.digits.is_empty() {
        out.push('0');
    } else if rounded.exp10 >= 0 {
        for p in (0..=rounded.exp10).rev() {
            let digit = match digit_at(&rounded.digits, rounded.exp10, p) {
                Some(b) => b as char,
                None => '0',
            };
            out.push(digit);
        }
    } else {
        out.push('0');
    }
    if decimals > 0 {
        out.push('.');
        for i in 1..=decimals {
            let p = -(i as i32);
            let digit = match digit_at(&rounded.digits, rounded.exp10, p) {
                Some(b) => b as char,
                None => '0',
            };
            out.push(digit);
        }
    }
    out
}

fn trim_trailing_fractional_zeros(mut text: String) -> String {
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// Fixed-point decimal string of `abs` rounded to `decimals` places from its exact binary
/// value, ties away from zero (JS `toFixed` rounding).
pub(crate) fn to_fixed_abs(abs: f64, decimals: usize) -> String {
    if abs.is_nan() {
        return "NaN".to_string();
    }
    if abs == f64::INFINITY {
        return "Infinity".to_string();
    }
    let decimals = decimals.min(100);
    if abs == 0.0 || !abs.is_finite() {
        let mut out = String::from("0");
        if decimals > 0 {
            out.push('.');
            for _ in 0..decimals {
                out.push('0');
            }
        }
        return out;
    }
    let exact = exact_decimal(abs);
    let rounded = round_exact_to_place(exact, -(decimals as i32));
    format_fixed_components(&rounded, decimals)
}

/// Same as [`to_fixed_abs`], then trim trailing fractional zeros and a trailing dot.
pub(crate) fn to_fixed_trimmed_abs(abs: f64, decimals: usize) -> String {
    trim_trailing_fractional_zeros(to_fixed_abs(abs, decimals))
}

/// `toLocaleString` with `maximumFractionDigits`, without grouping.
pub(crate) fn to_locale_fixed_abs(abs: f64, max_decimals: usize) -> String {
    let rounded = round_exact_to_place(shortest_decimal(abs), -(max_decimals as i32));
    trim_trailing_fractional_zeros(format_fixed_components(&rounded, max_decimals))
}

fn format_plain_rounded(rounded: &ExactDecimal) -> String {
    if rounded.digits.is_empty() {
        return "0".to_string();
    }
    let digits = &rounded.digits;
    let len = digits.len() as i32;
    if rounded.exp10 >= len - 1 {
        let mut out = String::from(digits.as_str());
        for _ in 0..(rounded.exp10 - (len - 1)) {
            out.push('0');
        }
        out
    } else if rounded.exp10 >= 0 {
        let int_len = rounded.exp10 as usize + 1;
        let mut out = String::new();
        for (i, ch) in digits.chars().enumerate() {
            if i == int_len {
                out.push('.');
            }
            out.push(ch);
        }
        trim_trailing_fractional_zeros(out)
    } else {
        let mut out = String::from("0.");
        for _ in 0..(-rounded.exp10 - 1) {
            out.push('0');
        }
        out.push_str(digits);
        trim_trailing_fractional_zeros(out)
    }
}

fn group_thousands(int_part: &str) -> String {
    let mut out = String::new();
    let bytes = int_part.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(THOUSANDS_SEPARATOR);
        }
        out.push(*b as char);
    }
    out
}

fn group_number_text(text: &str) -> String {
    let (int_part, frac_part) = match text.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (text.to_string(), None),
    };
    let grouped = group_thousands(&int_part);
    match frac_part {
        Some(f) if !f.is_empty() => format!("{}.{}", grouped, f),
        _ => grouped,
    }
}

/// JS `toExponential(digits - 1)` equivalent: mantissa with fixed digits, exponent with sign
/// and no zero padding.
pub fn to_exponential(value: f64, fraction_digits: usize) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value == f64::INFINITY {
        return "Infinity".to_string();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    let fraction_digits = fraction_digits.min(100);
    if value == 0.0 {
        let mut out = String::from("0");
        if fraction_digits > 0 {
            out.push('.');
            for _ in 0..fraction_digits {
                out.push('0');
            }
        }
        out.push_str("e+0");
        return out;
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let rounded = round_significant(exact_decimal(value.abs()), fraction_digits + 1);
    let mut chars = rounded.digits.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => '0',
    };
    let mut out = String::with_capacity(fraction_digits + 12);
    out.push_str(sign);
    out.push(first);
    if fraction_digits > 0 {
        out.push('.');
        let mut written = 0usize;
        for ch in chars {
            if written >= fraction_digits {
                break;
            }
            out.push(ch);
            written += 1;
        }
        while written < fraction_digits {
            out.push('0');
            written += 1;
        }
    }
    out.push_str(&format!("e{:+}", rounded.exp10));
    out
}

/// Format a number for calculator display.
///
/// - NaN becomes "—".
/// - +Infinity becomes "∞" and -Infinity becomes "-∞".
/// - 0 becomes "0".
/// - |n| outside [1e-3, 1e6) uses scientific notation with `sig` digits.
/// - Otherwise uses `sig` significant digits, with a thin-space thousands separator above 1000.
pub fn format_number(n: f64, sig: i32) -> String {
    if n.is_nan() {
        return "—".to_string();
    }
    if n == f64::INFINITY {
        return "∞".to_string();
    }
    if n == f64::NEG_INFINITY {
        return "-∞".to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }

    let digits = clamp_significant_digits(sig);
    let abs = n.abs();

    if abs < PLAIN_MIN_ABS || abs >= PLAIN_MAX_ABS_EXCLUSIVE {
        return to_exponential(n, (digits - 1) as usize);
    }

    if abs >= 1000.0 {
        let integer_digits = abs.log10().floor() as i32 + 1;
        let max_frac = (digits - integer_digits).max(0) as usize;
        let mut text = group_number_text(&to_locale_fixed_abs(abs, max_frac));
        if n < 0.0 {
            text.insert(0, '-');
        }
        return text;
    }

    // Normal range below 1000: `toLocaleString('en-US', { maximumSignificantDigits })`.
    let rounded = round_significant(shortest_decimal(abs), digits as usize);
    let mut text = format_plain_rounded(&rounded);
    if rounded.exp10 >= 3 {
        text = group_number_text(&text);
    }
    if n < 0.0 && !rounded.digits.is_empty() {
        text.insert(0, '-');
    }
    text
}

/// Format using the default 4 significant digits.
pub fn fmt(n: f64) -> String {
    format_number(n, DEFAULT_SIGNIFICANT_DIGITS)
}

/// Limits of a numeric field. Inclusive unless `exclusive_min` / `exclusive_max` are set.
#[derive(Debug, Clone, Copy, Default)]
pub struct NumericRules {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub exclusive_min: bool,
    pub exclusive_max: bool,
}

impl NumericRules {
    pub const NONE: Self = Self {
        min: None,
        max: None,
        exclusive_min: false,
        exclusive_max: false,
    };

    pub fn min(min: f64) -> Self {
        Self {
            min: Some(min),
            ..Self::NONE
        }
    }

    pub fn positive() -> Self {
        Self {
            min: Some(0.0),
            exclusive_min: true,
            ..Self::NONE
        }
    }

    pub fn max(max: f64) -> Self {
        Self {
            max: Some(max),
            ..Self::NONE
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NumericRead {
    Ok(f64),
    Err(String),
}

impl NumericRead {
    pub fn ok(&self) -> Option<f64> {
        match self {
            NumericRead::Ok(v) => Some(*v),
            NumericRead::Err(_) => None,
        }
    }
    pub fn is_ok(&self) -> bool {
        matches!(self, NumericRead::Ok(_))
    }
    pub fn error(&self) -> Option<&str> {
        match self {
            NumericRead::Err(e) => Some(e),
            NumericRead::Ok(_) => None,
        }
    }
}

fn radix_digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some((byte - b'0') as u32),
        b'a'..=b'f' => Some((byte - b'a' + 10) as u32),
        b'A'..=b'F' => Some((byte - b'A' + 10) as u32),
        _ => None,
    }
}

/// Parses JS `Number()` 0x/0b/0o integer literals (unsigned only) with IEEE round-to-even.
fn parse_js_radix(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let (radix, bits_per_digit) = match bytes {
        [b'0', b'x' | b'X', ..] => (16u32, 4u32),
        [b'0', b'b' | b'B', ..] => (2u32, 1u32),
        [b'0', b'o' | b'O', ..] => (8u32, 3u32),
        _ => return None,
    };
    let digits = text.get(2..)?.as_bytes();
    if digits.is_empty() {
        return None;
    }

    let mut idx = 0usize;
    let mut started = false;
    while idx < digits.len() {
        let d = radix_digit(digits[idx])?;
        if d >= radix {
            return None;
        }
        if d != 0 {
            started = true;
            break;
        }
        idx += 1;
    }
    if !started {
        return Some(0.0);
    }

    let mut acc: u128 = 0;
    let mut i = idx;
    while i < digits.len() {
        let d = radix_digit(digits[i])?;
        if d >= radix {
            return None;
        }
        acc = acc * radix as u128 + d as u128;
        i += 1;
        if 128 - acc.leading_zeros() >= 54 {
            break;
        }
    }
    let rem = digits.len() - i;
    let mut tail_nonzero = false;
    let mut j = i;
    while j < digits.len() {
        let d = radix_digit(digits[j])?;
        if d >= radix {
            return None;
        }
        if d != 0 {
            tail_nonzero = true;
        }
        j += 1;
    }

    let p = 128 - acc.leading_zeros();
    if p <= 53 && rem == 0 {
        return Some(acc as f64);
    }
    let exp_bits = match (bits_per_digit as u64).checked_mul(rem as u64) {
        Some(v) => v,
        None => return Some(f64::INFINITY),
    };
    let mut bits_total = match (p as u64).checked_add(exp_bits) {
        Some(v) => v,
        None => return Some(f64::INFINITY),
    };
    if bits_total > 1024 {
        return Some(f64::INFINITY);
    }

    let shift = p - 53;
    let mut sig = acc >> shift;
    let guard_bit = 1u128 << (p - 54);
    let guard = (acc & guard_bit) != 0;
    let sticky = (acc & (guard_bit - 1)) != 0 || tail_nonzero;
    if guard && (sticky || (sig & 1) != 0) {
        sig += 1;
    }
    if sig == (1u128 << 53) {
        sig >>= 1;
        bits_total += 1;
    }
    if bits_total > 1024 {
        return Some(f64::INFINITY);
    }
    let exp = (bits_total - 53) as i32;
    Some((sig as f64) * 2f64.powi(exp))
}

/// JS `String(number)` conversion rules.
pub(crate) fn js_number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value == f64::INFINITY {
        return "Infinity".to_string();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    let negative = value < 0.0;
    let abs = value.abs();
    let raw = format!("{:e}", abs);
    let (mantissa, exp) = match raw.split_once('e') {
        Some((m, e)) => (
            m,
            match e.parse::<i32>() {
                Ok(v) => v,
                Err(_) => 0,
            },
        ),
        None => (raw.as_str(), 0),
    };
    let mut digits = String::with_capacity(mantissa.len());
    for c in mantissa.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        }
    }
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    if digits.is_empty() {
        return "0".to_string();
    }
    let k = digits.len() as i32;
    let n = exp + 1;
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(&digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if n > 0 && n <= 21 {
        let int_len = n as usize;
        for (i, ch) in digits.chars().enumerate() {
            if i == int_len {
                out.push('.');
            }
            out.push(ch);
        }
    } else if n > -6 && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let mut chars = digits.chars();
        if let Some(first) = chars.next() {
            out.push(first);
        }
        let rest: String = chars.collect();
        if !rest.is_empty() {
            out.push('.');
            out.push_str(&rest);
        }
        out.push_str(&format!("e{:+}", exp));
    }
    out
}

/// Reads and validates the text of a numeric field.
pub fn read_number(raw: &str, rules: NumericRules) -> NumericRead {
    let text = raw.trim();
    if text.is_empty() {
        return NumericRead::Err("Enter a value.".to_string());
    }
    // Reject non-finite spellings like JS Number() does for Infinity/NaN rejected below.
    let value: f64 = match parse_js_radix(text) {
        Some(v) => v,
        None => match text.parse() {
            Ok(v) => v,
            Err(_) => return NumericRead::Err("Enter a valid number.".to_string()),
        },
    };
    if !value.is_finite() {
        return NumericRead::Err("Enter a valid number.".to_string());
    }
    if let Some(min) = rules.min {
        if if rules.exclusive_min {
            value <= min
        } else {
            value < min
        } {
            let msg = if rules.exclusive_min {
                format!("Must be greater than {}.", format_js_bound(min))
            } else {
                format!("Must be at least {}.", format_js_bound(min))
            };
            return NumericRead::Err(msg);
        }
    }
    if let Some(max) = rules.max {
        if if rules.exclusive_max {
            value >= max
        } else {
            value > max
        } {
            let msg = if rules.exclusive_max {
                format!("Must be less than {}.", format_js_bound(max))
            } else {
                format!("Must be at most {}.", format_js_bound(max))
            };
            return NumericRead::Err(msg);
        }
    }
    NumericRead::Ok(value)
}

/// JS number-to-string for the bound values used in messages.
fn format_js_bound(v: f64) -> String {
    js_number_to_string(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_values() {
        assert_eq!(format_number(f64::NAN, 4), "—");
        assert_eq!(format_number(f64::INFINITY, 4), "∞");
        assert_eq!(format_number(f64::NEG_INFINITY, 4), "-∞");
        assert_eq!(format_number(0.0, 4), "0");
        assert_eq!(format_number(-0.0, 4), "0");
    }

    #[test]
    fn normal_range() {
        assert_eq!(format_number(12.5, 4), "12.5");
        assert_eq!(format_number(3.14159, 4), "3.142");
        assert_eq!(format_number(0.5, 4), "0.5");
        let thin = '\u{202F}';
        assert_eq!(format_number(1234.5678, 4), format!("1{thin}235"));
        assert_eq!(format_number(12345.0, 4), format!("12{thin}345"));
        assert_eq!(format_number(123456.7, 4), format!("123{thin}457"));
        assert_eq!(format_number(999999.0, 4), format!("999{thin}999"));
        assert_eq!(format_number(-1234.5, 4), format!("-1{thin}235"));
        assert_eq!(format_number(0.001, 4), "0.001");
        assert_eq!(format_number(1234.5678, 6), format!("1{thin}234.57"));
        assert_eq!(format_number(0.123456, 6), "0.123456");
        assert_eq!(format_number(3.14159, 3), "3.14");
        assert_eq!(format_number(3.14159, 0), "3");
        assert_eq!(format_number(3.14159, i32::MIN), "3");
    }

    #[test]
    fn scientific_range() {
        assert_eq!(format_number(1e6, 4), "1.000e+6");
        assert_eq!(format_number(1234567.0, 4), "1.235e+6");
        assert_eq!(format_number(-2500000.0, 4), "-2.500e+6");
        assert_eq!(format_number(0.0001234, 4), "1.234e-4");
        assert_eq!(format_number(1.5e-7, 2), "1.5e-7");
        assert_eq!(format_number(1234567.0, 6), "1.23457e+6");
        assert_eq!(format_number(1e21, 4), "1.000e+21");
    }

    #[test]
    fn exact_decimal_rounding_and_trailing_zero_trimming() {
        let thin = THOUSANDS_SEPARATOR;
        assert_eq!(format_number(1031250.0, 5), "1.0313e+6");
        assert_eq!(format_number(-1031250.0, 5), "-1.0313e+6");
        assert_eq!(to_exponential(1.03125, 4), "1.0313e+0");
        assert_eq!(format_number(1000.0, 6), format!("1{thin}000"));
        assert_eq!(format_number(1234.5, 6), format!("1{thin}234.5"));
        assert_eq!(format_number(123.45, 1), "100");
        assert_eq!(format_number(2.5, 1), "3");
        assert_eq!(format_number(999.9, 3), format!("1{thin}000"));
        assert_eq!(format_number(1.005, 3), "1.01");
        assert_eq!(format_number(2.675, 3), "2.68");
        assert_eq!(to_fixed_abs(1.005, 2), "1.00");
        assert_eq!(to_fixed_abs(2.675, 2), "2.67");
        assert_eq!(to_fixed_abs(0.125, 2), "0.13");
        assert_eq!(to_fixed_abs(2.5, 0), "3");
        assert_eq!(to_fixed_trimmed_abs(1234.5, 4), "1234.5");
    }

    #[test]
    fn js_number_to_string_matches_tostring() {
        assert_eq!(js_number_to_string(0.0), "0");
        assert_eq!(js_number_to_string(-0.0), "0");
        assert_eq!(js_number_to_string(1e-7), "1e-7");
        assert_eq!(js_number_to_string(1e-6), "0.000001");
        assert_eq!(js_number_to_string(1.5e-6), "0.0000015");
        assert_eq!(js_number_to_string(1e20), "100000000000000000000");
        assert_eq!(js_number_to_string(1e21), "1e+21");
        assert_eq!(js_number_to_string(1.5e21), "1.5e+21");
        assert_eq!(js_number_to_string(-1e-7), "-1e-7");
        assert_eq!(js_number_to_string(123.45), "123.45");
        assert_eq!(js_number_to_string(f64::NAN), "NaN");
        assert_eq!(js_number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(js_number_to_string(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn read_number_accepts_radix_literals_and_js_bound_strings() {
        assert_eq!(
            read_number("0x10", NumericRules::NONE),
            NumericRead::Ok(16.0)
        );
        assert_eq!(
            read_number("0Xff", NumericRules::NONE),
            NumericRead::Ok(255.0)
        );
        assert_eq!(
            read_number("0b101", NumericRules::NONE),
            NumericRead::Ok(5.0)
        );
        assert_eq!(
            read_number("0B11", NumericRules::NONE),
            NumericRead::Ok(3.0)
        );
        assert_eq!(
            read_number("0o17", NumericRules::NONE),
            NumericRead::Ok(15.0)
        );
        assert_eq!(
            read_number("0O10", NumericRules::NONE),
            NumericRead::Ok(8.0)
        );
        assert_eq!(
            read_number(" 0x10 ", NumericRules::NONE),
            NumericRead::Ok(16.0)
        );
        assert_eq!(
            read_number("0x20000000000001", NumericRules::NONE),
            NumericRead::Ok(9007199254740992.0)
        );
        assert_eq!(
            read_number("0xFFFFFFFFFFFFFFFF", NumericRules::NONE),
            NumericRead::Ok(18446744073709551616.0)
        );
        for bad in ["-0x10", "+0x10", "0x", "0b2", "0o8", "0x1.0", "0xg"] {
            assert_eq!(
                read_number(bad, NumericRules::NONE),
                NumericRead::Err("Enter a valid number.".into())
            );
        }
        assert_eq!(
            read_number("0", NumericRules::min(1e-7)),
            NumericRead::Err("Must be at least 1e-7.".into())
        );
        assert_eq!(
            read_number("0", NumericRules::min(1e20)),
            NumericRead::Err(
                "Must be at least 100000000000000000000.".into()
            )
        );
    }

    #[test]
    fn read_number_matches_contract() {
        assert_eq!(
            read_number("", NumericRules::NONE),
            NumericRead::Err("Enter a value.".into())
        );
        assert_eq!(
            read_number("   ", NumericRules::NONE),
            NumericRead::Err("Enter a value.".into())
        );
        assert_eq!(
            read_number("abc", NumericRules::NONE),
            NumericRead::Err("Enter a valid number.".into())
        );
        assert_eq!(
            read_number("Infinity", NumericRules::NONE),
            NumericRead::Err("Enter a valid number.".into())
        );
        assert_eq!(
            read_number("1e400", NumericRules::NONE),
            NumericRead::Err("Enter a valid number.".into())
        );
        assert_eq!(
            read_number(" 12.5 ", NumericRules::NONE),
            NumericRead::Ok(12.5)
        );
        assert_eq!(
            read_number("5.972e24", NumericRules::NONE),
            NumericRead::Ok(5.972e24)
        );
        assert_eq!(read_number("0", NumericRules::NONE), NumericRead::Ok(0.0));
        assert_eq!(
            read_number("0", NumericRules::min(0.0)),
            NumericRead::Ok(0.0)
        );
        assert_eq!(
            read_number("-1", NumericRules::min(0.0)),
            NumericRead::Err("Must be at least 0.".into())
        );
        assert_eq!(
            read_number("0", NumericRules::positive()),
            NumericRead::Err("Must be greater than 0.".into())
        );
        assert_eq!(
            read_number("0.001", NumericRules::positive()),
            NumericRead::Ok(0.001)
        );
        assert_eq!(
            read_number("90", NumericRules::max(90.0)),
            NumericRead::Ok(90.0)
        );
        assert_eq!(
            read_number("91", NumericRules::max(90.0)),
            NumericRead::Err("Must be at most 90.".into())
        );
        let ex = NumericRules {
            max: Some(90.0),
            exclusive_max: true,
            ..NumericRules::NONE
        };
        assert_eq!(
            read_number("90", ex),
            NumericRead::Err("Must be less than 90.".into())
        );
        assert_eq!(
            read_number("-273.15", NumericRules::NONE),
            NumericRead::Ok(-273.15)
        );
    }
}
