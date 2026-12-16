//! Measurement, reference calibration, angsize and input parsing for the Image Scaling tool.
//! Ports the computation helpers from `src/pages/ImageScaling.tsx` and uses the shared
//! angsize formulas from `src/utils/formulas/pixelScaling.ts`.

use super::geometry::{get_vertical_extent, Point};
use super::model::{LineType, ReferenceMode, ScalingLine, ANG_FOV_DEGREES};
use super::units::{format_with_sig_figs, from_meters, to_meters, UnitType};
use crate::formulas::pixel_scaling::{ang_size_distance, ang_size_object, calculate_viewing_angle};

/// First reference line in the list (`lines.find(l => l.type === 'reference')`).
pub fn reference_line(lines: &[ScalingLine]) -> Option<&ScalingLine> {
    lines
        .iter()
        .find(|line| line.line_type == LineType::Reference)
}

/// All measurement lines in order (`lines.filter(l => l.type === 'measure')`).
pub fn measurement_lines(lines: &[ScalingLine]) -> Vec<&ScalingLine> {
    lines
        .iter()
        .filter(|line| line.line_type == LineType::Measure)
        .collect()
}

/// Pixel size that feeds a measurement: angsize uses the vertical height, scale mode uses the
/// full curve length (`getMeasuredPx`).
pub fn get_measured_px(line: &ScalingLine, mode: ReferenceMode) -> f64 {
    match mode {
        ReferenceMode::Angsize => get_vertical_extent(&line.points),
        ReferenceMode::Scale => line.pixel_length,
    }
}

/// Only a finite, positive real size calibrates a reference.
/// Zero, negative, NaN and Infinity all mean "not set".
pub fn valid_real_value(line: &ScalingLine) -> Option<f64> {
    match line.real_value {
        Some(value) if value.is_finite() && value > 0.0 => Some(value),
        _ => None,
    }
}

/// Whether the line has a usable real-world calibration value.
pub fn has_valid_real_value(line: &ScalingLine) -> bool {
    valid_real_value(line).is_some()
}

/// Pixels per meter derived from the reference line, or `None` when it has no valid real value.
///
/// Note: this intentionally returns `Some` even when `pixel_length` is 0 or NaN (like the web
/// state); `get_real_size` applies the JS truthiness check for `pixelsPerMeter` when converting.
pub fn pixels_per_meter_from_reference(reference: Option<&ScalingLine>) -> Option<f64> {
    reference
        .and_then(|line| valid_real_value(line).map(|real_value| line.pixel_length / real_value))
}

/// Pixels per meter for a known reference pixel length and real length in meters.
pub fn pixels_per_meter(reference_pixels: f64, reference_meters: f64) -> f64 {
    reference_pixels / reference_meters
}

/// Convert pixels to meters using a pixels-per-meter ratio.
pub fn pixels_to_meters(pixels: f64, pixels_per_meter: f64) -> f64 {
    pixels / pixels_per_meter
}

/// Real-world size of a measurement line in meters (`getRealSize`).
///
/// Mirrors `if (!pixelsPerMeter) return null; return line.pixelLength / pixelsPerMeter;`:
/// `None`, zero and NaN ratios yield `None`; Infinity is truthy and yields 0 for finite lengths.
pub fn get_real_size(line: &ScalingLine, pixels_per_meter: Option<f64>) -> Option<f64> {
    match pixels_per_meter {
        Some(ppm) if !(ppm == 0.0 || ppm.is_nan()) => Some(line.pixel_length / ppm),
        _ => None,
    }
}

/// Real-world size of a measurement line given the current lines: finds the reference line,
/// derives pixels per meter and converts. Returns `None` when there is no valid reference.
pub fn get_real_size_for_lines(lines: &[ScalingLine], line: &ScalingLine) -> Option<f64> {
    get_real_size(line, pixels_per_meter_from_reference(reference_line(lines)))
}

/// Format a length stored in meters in the display unit with the chosen significant figures.
/// `formatValue = formatWithSigFigs(fromMeters(meters, unit), sigFigs)`.
pub fn format_value(meters: f64, unit: UnitType, sig_figs: i32) -> String {
    format_with_sig_figs(from_meters(meters, unit), sig_figs)
}

/// JavaScript `parseFloat` for decimal strings: trims leading whitespace, parses the longest
/// valid numeric prefix, accepts optional sign, decimals, exponent and `Infinity`, returns NaN
/// when no numeric prefix exists. Trailing garbage is ignored (e.g. `"12px"` -> 12).
pub fn parse_float_js(raw: &str) -> f64 {
    let s = raw.trim_start();
    if s.is_empty() {
        return f64::NAN;
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut negative = false;
    if bytes[i] == b'+' || bytes[i] == b'-' {
        negative = bytes[i] == b'-';
        i += 1;
    }
    if i <= s.len() && s[i..].starts_with("Infinity") {
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }

    let num_start = i;
    let mut digits_before = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits_before += 1;
    }
    let mut digits_after = 0usize;
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits_after += 1;
        }
    }
    if digits_before == 0 && digits_after == 0 {
        return f64::NAN;
    }
    let mantissa_end = i;

    // Optional exponent: only attached when at least one digit follows e/E[+-].
    let mut end = mantissa_end;
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let exp_digits_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_digits_start {
            end = j;
        }
    }

    let mantissa = &s[num_start..mantissa_end];
    let mut normalized = String::new();
    if negative {
        normalized.push('-');
    }
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (mantissa, None),
    };
    if int_part.is_empty() {
        normalized.push('0');
    } else {
        normalized.push_str(int_part);
    }
    if let Some(frac) = frac_part {
        if frac.is_empty() {
            normalized.push_str(".0");
        } else {
            normalized.push('.');
            normalized.push_str(frac);
        }
    }
    if end > mantissa_end {
        normalized.push_str(&s[mantissa_end..end]);
    }

    match normalized.parse::<f64>() {
        Ok(value) => value,
        Err(_) => {
            // Overflow (e.g. "1e999") behaves like JS parseFloat -> +-Infinity.
            if normalized.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        }
    }
}

/// Parse a strict positive input (angsize known value, reference size): NaN and <= 0 are rejected.
/// Like JS `parseFloat(x)` checked with `isNaN(x) || x <= 0`; Infinity is accepted here
/// (and later rejected by `valid_real_value` for calibration).
pub fn parse_positive_input(raw: &str) -> Option<f64> {
    let value = parse_float_js(raw);
    if value.is_nan() || value <= 0.0 {
        None
    } else {
        Some(value)
    }
}

/// Parse the reference input in `unit` into meters. Returns `None` for invalid, zero or negative
/// input (the Set button is a no-op in those cases). Matches `handleSetReferenceValue`.
pub fn parse_reference_value(input: &str, unit: UnitType) -> Option<f64> {
    parse_positive_input(input).map(|value| to_meters(value, unit))
}

/// Apply the reference input to all reference lines (in place). Returns `true` when the input was
/// accepted (the caller should save history), `false` when it was rejected and nothing changed.
pub fn apply_reference_value(lines: &mut [ScalingLine], input: &str, unit: UnitType) -> bool {
    let Some(value_in_meters) = parse_reference_value(input, unit) else {
        return false;
    };
    for line in lines
        .iter_mut()
        .filter(|line| line.line_type == LineType::Reference)
    {
        line.real_value = Some(value_in_meters);
    }
    true
}

/// Angsize computation results from the current lines and inputs (`angsizeResult`,
/// `angDistanceResultMeters`, `angObjectSizeResultMeters`, `angResultMeters`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AngSizeComputation {
    /// Panel height in pixels (vertical extent of the reference line, 0 if missing).
    pub panel_px: f64,
    /// Object height in pixels (vertical extent of the first measurement line, 0 if missing).
    pub object_px: f64,
    pub heights_valid: bool,
    /// Viewing angle in degrees, when both pixel heights are positive.
    pub viewing_angle_deg: Option<f64>,
    /// Distance or object size result in meters depending on the calc mode.
    pub result_meters: Option<f64>,
}

/// Compute all angsize values. `reference` is the panel line, `object` is the first measurement
/// line. `object_line` is used for both calc modes (it defines `objectPx`).
pub fn compute_angsize(
    reference: Option<&ScalingLine>,
    object_line: Option<&ScalingLine>,
    calc_mode: super::model::AngSizeCalcMode,
    ang_object_size_input: &str,
    ang_distance_input: &str,
    unit: UnitType,
) -> AngSizeComputation {
    use super::model::AngSizeCalcMode;

    let panel_px = reference
        .map(|line| get_measured_px(line, ReferenceMode::Angsize))
        .unwrap_or(0.0);
    let object_px = object_line
        .map(|line| get_measured_px(line, ReferenceMode::Angsize))
        .unwrap_or(0.0);
    let heights_valid = panel_px > 0.0 && object_px > 0.0;

    let viewing_angle_deg = if heights_valid {
        Some(calculate_viewing_angle(
            object_px,
            panel_px,
            ANG_FOV_DEGREES,
        ))
    } else {
        None
    };

    let result_meters = if !heights_valid {
        None
    } else {
        match calc_mode {
            AngSizeCalcMode::Distance => parse_positive_input(ang_object_size_input).map(|value| {
                let object_size_meters = to_meters(value, unit);
                ang_size_distance(object_size_meters, object_px, panel_px, ANG_FOV_DEGREES)
            }),
            AngSizeCalcMode::ObjectSize => parse_positive_input(ang_distance_input).map(|value| {
                let distance_meters = to_meters(value, unit);
                ang_size_object(distance_meters, object_px, panel_px, ANG_FOV_DEGREES)
            }),
        }
    };

    AngSizeComputation {
        panel_px,
        object_px,
        heights_valid,
        viewing_angle_deg,
        result_meters,
    }
}

/// Convenience wrapper that derives the panel/object lines from `lines`.
pub fn compute_angsize_for_lines(
    lines: &[ScalingLine],
    calc_mode: super::model::AngSizeCalcMode,
    ang_object_size_input: &str,
    ang_distance_input: &str,
    unit: UnitType,
) -> AngSizeComputation {
    let reference = reference_line(lines);
    let measurements = measurement_lines(lines);
    let object = measurements.first().copied();
    compute_angsize(
        reference,
        object,
        calc_mode,
        ang_object_size_input,
        ang_distance_input,
        unit,
    )
}

/// Whether the Measure/Object tool may start drawing: in angsize mode any reference (panel) line
/// is enough; in scale mode the reference line must have a valid real size.
pub fn can_start_measure(lines: &[ScalingLine], reference_mode: ReferenceMode) -> bool {
    match reference_line(lines) {
        Some(line) => match reference_mode {
            ReferenceMode::Scale => has_valid_real_value(line),
            ReferenceMode::Angsize => true,
        },
        None => false,
    }
}

/// Dragged label offset: store `newOffset = { x: node.x - anchor.x, y: node.y - anchor.y }`.
pub fn dragged_label_offset(anchor: Point, node: Point) -> Point {
    Point {
        x: node.x - anchor.x,
        y: node.y - anchor.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_scaling::model::AngSizeCalcMode;

    fn make_line(
        line_type: LineType,
        points: Vec<Point>,
        pixel_length: f64,
        real_value: Option<f64>,
    ) -> ScalingLine {
        ScalingLine {
            id: "id".into(),
            name: "Line".into(),
            line_type,
            points,
            color: "#e74c3c".into(),
            pixel_length,
            real_value,
            name_label_offset: None,
            pixel_label_offset: None,
            name_label_font_size: None,
            pixel_label_font_size: None,
        }
    }

    #[test]
    fn measured_px_uses_length_for_scale_and_vertical_extent_for_angsize() {
        let line = make_line(
            LineType::Measure,
            vec![
                Point::new(0.0, 0.0),
                Point::new(300.0, 0.0),
                Point::new(300.0, 400.0),
            ],
            700.0,
            None,
        );
        // A straight-line length of 700 vs vertical span of 400.
        assert_eq!(get_measured_px(&line, ReferenceMode::Scale), 700.0);
        assert_eq!(get_measured_px(&line, ReferenceMode::Angsize), 400.0);
    }

    #[test]
    fn valid_real_value_requires_finite_positive_number() {
        let base = make_line(LineType::Reference, vec![], 100.0, None);
        for bad in [
            None,
            Some(0.0),
            Some(-5.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            let mut line = base.clone();
            line.real_value = bad;
            assert!(!has_valid_real_value(&line), "expected {bad:?} invalid");
            assert_eq!(valid_real_value(&line), None);
        }
        let mut line = base;
        line.real_value = Some(2.5);
        assert!(has_valid_real_value(&line));
        assert_eq!(valid_real_value(&line), Some(2.5));
    }

    #[test]
    fn pixels_per_meter_and_real_size_flow() {
        let reference = make_line(LineType::Reference, vec![], 200.0, Some(4.0));
        let ppm = pixels_per_meter_from_reference(Some(&reference));
        assert_eq!(ppm, Some(50.0));
        assert_eq!(pixels_per_meter(200.0, 4.0), 50.0);
        assert_eq!(pixels_to_meters(100.0, 50.0), 2.0);

        let measurement = make_line(LineType::Measure, vec![], 100.0, None);
        assert_eq!(get_real_size(&measurement, ppm), Some(2.0));
        assert_eq!(get_real_size(&measurement, None), None);
        assert_eq!(get_real_size(&measurement, Some(0.0)), None);
        assert_eq!(get_real_size(&measurement, Some(f64::NAN)), None);
        assert_eq!(get_real_size(&measurement, Some(f64::INFINITY)), Some(0.0));

        // Invalid reference real value -> no ppm.
        let mut bad_ref = reference.clone();
        bad_ref.real_value = Some(0.0);
        assert_eq!(pixels_per_meter_from_reference(Some(&bad_ref)), None);
        // Zero pixel length with valid real value still gives Some(0.0) (matches JS state).
        let mut zero_len = reference;
        zero_len.pixel_length = 0.0;
        assert_eq!(pixels_per_meter_from_reference(Some(&zero_len)), Some(0.0));
    }

    #[test]
    fn format_value_converts_unit_and_significant_figures() {
        assert_eq!(format_value(2.0, UnitType::M, 3), "2");
        assert_eq!(format_value(1500.0, UnitType::Km, 3), "1.5");
        assert_eq!(format_value(0.01, UnitType::Cm, 3), "1");
        assert_eq!(format_value(f64::NAN, UnitType::M, 3), "NaN");
    }

    #[test]
    fn parse_float_js_matches_javascript_prefix_parsing() {
        assert_eq!(parse_float_js("12.5"), 12.5);
        assert_eq!(parse_float_js("  -12.5abc"), -12.5);
        assert_eq!(parse_float_js("12px"), 12.0);
        assert_eq!(parse_float_js(".5"), 0.5);
        assert_eq!(parse_float_js("5."), 5.0);
        assert_eq!(parse_float_js("1e2"), 100.0);
        assert_eq!(parse_float_js("1e"), 1.0);
        assert_eq!(parse_float_js("1e+"), 1.0);
        assert_eq!(parse_float_js("0x10"), 0.0);
        assert_eq!(parse_float_js("Infinity"), f64::INFINITY);
        assert_eq!(parse_float_js("-Infinityx"), f64::NEG_INFINITY);
        assert_eq!(parse_float_js("1e400"), f64::INFINITY);
        assert!(parse_float_js("").is_nan());
        assert!(parse_float_js("abc").is_nan());
        assert!(parse_float_js(".").is_nan());
        assert!(parse_float_js("+").is_nan());
        assert!(parse_float_js("NaN").is_nan());
    }

    #[test]
    fn reference_value_validation_and_application() {
        // Invalid / zero / negative / empty inputs are rejected.
        assert_eq!(parse_reference_value("", UnitType::M), None);
        assert_eq!(parse_reference_value("abc", UnitType::M), None);
        assert_eq!(parse_reference_value("0", UnitType::M), None);
        assert_eq!(parse_reference_value("-5", UnitType::M), None);
        assert_eq!(parse_reference_value("NaN", UnitType::M), None);

        assert_eq!(parse_reference_value("12.5", UnitType::M), Some(12.5));
        assert_eq!(parse_reference_value("150", UnitType::Cm), Some(1.5));
        assert_eq!(parse_reference_value("2", UnitType::Km), Some(2000.0));
        // Infinity passes the Set-button check (later rejected by valid_real_value).
        assert_eq!(
            parse_reference_value("Infinity", UnitType::M),
            Some(f64::INFINITY)
        );

        let mut lines = vec![
            make_line(LineType::Reference, vec![], 100.0, None),
            make_line(LineType::Measure, vec![], 50.0, None),
        ];
        assert!(!apply_reference_value(&mut lines, "0", UnitType::M));
        assert_eq!(lines[0].real_value, None);
        assert!(!apply_reference_value(&mut lines, "nope", UnitType::Cm));
        assert_eq!(lines[0].real_value, None);

        assert!(apply_reference_value(&mut lines, "1.5", UnitType::Cm));
        assert_eq!(lines[0].real_value, Some(0.015));
        // Only reference lines are updated.
        assert_eq!(lines[1].real_value, None);
        // Measurement real size: 50 px / (100 px / 0.015 m) = 0.0075 m.
        assert_eq!(get_real_size_for_lines(&lines, &lines[1]), Some(0.0075));
    }

    #[test]
    fn angsize_computation_matches_formulas_and_guards_zero_heights() {
        let panel = make_line(
            LineType::Reference,
            vec![Point::new(0.0, 0.0), Point::new(0.0, 1000.0)],
            1000.0,
            None,
        );
        let object = make_line(
            LineType::Measure,
            vec![Point::new(0.0, 0.0), Point::new(0.0, 100.0)],
            100.0,
            None,
        );

        let distance_mode = compute_angsize(
            Some(&panel),
            Some(&object),
            AngSizeCalcMode::Distance,
            "1.75",
            "",
            UnitType::M,
        );
        assert_eq!(distance_mode.panel_px, 1000.0);
        assert_eq!(distance_mode.object_px, 100.0);
        assert!(distance_mode.heights_valid);
        let expected_angle = calculate_viewing_angle(100.0, 1000.0, 70.0);
        assert_eq!(distance_mode.viewing_angle_deg, Some(expected_angle));
        let expected_distance = ang_size_distance(1.75, 100.0, 1000.0, 70.0);
        assert_eq!(distance_mode.result_meters, Some(expected_distance));

        // Object sizes are converted from the display unit to meters first.
        let cm_distance = compute_angsize(
            Some(&panel),
            Some(&object),
            AngSizeCalcMode::Distance,
            "175",
            "",
            UnitType::Cm,
        );
        assert_eq!(cm_distance.result_meters, Some(expected_distance));

        let object_mode = compute_angsize(
            Some(&panel),
            Some(&object),
            AngSizeCalcMode::ObjectSize,
            "",
            "10",
            UnitType::M,
        );
        let expected_object = ang_size_object(10.0, 100.0, 1000.0, 70.0);
        assert_eq!(object_mode.result_meters, Some(expected_object));

        // Invalid known input -> no result, angle still available.
        let invalid_input = compute_angsize(
            Some(&panel),
            Some(&object),
            AngSizeCalcMode::Distance,
            "0",
            "",
            UnitType::M,
        );
        assert_eq!(invalid_input.result_meters, None);
        assert!(invalid_input.viewing_angle_deg.is_some());
        let nan_input = compute_angsize(
            Some(&panel),
            Some(&object),
            AngSizeCalcMode::Distance,
            "",
            "",
            UnitType::M,
        );
        assert_eq!(nan_input.result_meters, None);

        // Zero-height panel or missing lines -> no angle and no result.
        let flat_panel = make_line(
            LineType::Reference,
            vec![Point::new(0.0, 5.0), Point::new(100.0, 5.0)],
            100.0,
            None,
        );
        let flat = compute_angsize(
            Some(&flat_panel),
            Some(&object),
            AngSizeCalcMode::Distance,
            "1.75",
            "",
            UnitType::M,
        );
        assert!(!flat.heights_valid);
        assert_eq!(flat.viewing_angle_deg, None);
        assert_eq!(flat.result_meters, None);

        let missing = compute_angsize(
            None,
            None,
            AngSizeCalcMode::Distance,
            "1.75",
            "",
            UnitType::M,
        );
        assert_eq!(missing.panel_px, 0.0);
        assert_eq!(missing.object_px, 0.0);
        assert!(!missing.heights_valid);
        assert_eq!(missing.viewing_angle_deg, None);

        // compute_angsize_for_lines uses the first measurement line as the object.
        let lines = vec![panel.clone(), object.clone(), object.clone()];
        let for_lines =
            compute_angsize_for_lines(&lines, AngSizeCalcMode::Distance, "1.75", "", UnitType::M);
        assert_eq!(for_lines, distance_mode);
    }

    #[test]
    fn can_start_measure_rules() {
        let mut reference = make_line(LineType::Reference, vec![], 100.0, None);
        let lines = vec![reference.clone()];
        assert!(!can_start_measure(&lines, ReferenceMode::Scale));
        assert!(can_start_measure(&lines, ReferenceMode::Angsize));

        reference.real_value = Some(2.0);
        let lines = vec![reference];
        assert!(can_start_measure(&lines, ReferenceMode::Scale));
        assert!(can_start_measure(&lines, ReferenceMode::Angsize));

        assert!(!can_start_measure(&[], ReferenceMode::Scale));
        assert!(!can_start_measure(&[], ReferenceMode::Angsize));
    }

    #[test]
    fn dragged_label_offset_is_node_minus_anchor() {
        let offset = dragged_label_offset(Point::new(45.0, 35.0), Point::new(60.0, 10.0));
        assert_eq!(offset, Point::new(15.0, -25.0));
    }
}
