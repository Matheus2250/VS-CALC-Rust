//! Scene layout, legend layout, label text and export text for the Image Scaling tool.
//! Ports `src/pages/ImageScaling/utils/sceneLayout.ts`, the export modals and label helpers from
//! `src/pages/ImageScaling.tsx`.

use serde::{Deserialize, Serialize};

use super::compute::{
    format_value, get_measured_px, get_real_size, has_valid_real_value, measurement_lines,
    pixels_per_meter_from_reference, reference_line, valid_real_value,
};
use super::geometry::{js_max, js_min, Point, Size};
use super::model::{
    brightness_percent, AngSizeCalcMode, CompositionMode, ExportOptions, LegendTheme, LineType,
    ReferenceMode, ScalingLine, SecondaryImage, TabState, ANG_FOV_DEGREES,
};
use super::units::{format_scale_value, js_number_to_string, unit_config, UnitType};

// ===== Scene layout (sceneLayout.ts) =====

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Subset of a line needed by the scene layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneLine {
    pub id: String,
    pub points: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_label_offset: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_label_offset: Option<Point>,
}

impl From<&ScalingLine> for SceneLine {
    fn from(line: &ScalingLine) -> Self {
        Self {
            id: line.id.clone(),
            points: line.points.clone(),
            name_label_offset: line.name_label_offset,
            pixel_label_offset: line.pixel_label_offset,
        }
    }
}

/// Trait so scene layout can be computed directly from `ScalingLine` or from the smaller `SceneLine`.
pub trait SceneLineLike {
    fn scene_id(&self) -> &str;
    fn scene_points(&self) -> &[Point];
    fn scene_name_label_offset(&self) -> Option<Point>;
    fn scene_pixel_label_offset(&self) -> Option<Point>;
}

impl SceneLineLike for SceneLine {
    fn scene_id(&self) -> &str {
        &self.id
    }
    fn scene_points(&self) -> &[Point] {
        &self.points
    }
    fn scene_name_label_offset(&self) -> Option<Point> {
        self.name_label_offset
    }
    fn scene_pixel_label_offset(&self) -> Option<Point> {
        self.pixel_label_offset
    }
}

impl SceneLineLike for ScalingLine {
    fn scene_id(&self) -> &str {
        &self.id
    }
    fn scene_points(&self) -> &[Point] {
        &self.points
    }
    fn scene_name_label_offset(&self) -> Option<Point> {
        self.name_label_offset
    }
    fn scene_pixel_label_offset(&self) -> Option<Point> {
        self.pixel_label_offset
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneSecondaryImage {
    pub size: Size,
    /// Side-by-side: offset from the slot to the right of the primary image. Overlay: image coordinates.
    pub position: Point,
    pub opacity: f64,
}

impl From<&SecondaryImage> for SceneSecondaryImage {
    fn from(image: &SecondaryImage) -> Self {
        Self {
            size: image.size,
            position: image.position,
            opacity: image.opacity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLayoutInput<'a, L: SceneLineLike = SceneLine> {
    pub image_size: Size,
    pub composition_mode: CompositionMode,
    pub secondary_image: Option<&'a SceneSecondaryImage>,
    pub primary_image_offset: Point,
    pub lines: &'a [L],
    /// Canvas: true. Export and preview: the "Include second image" checkbox.
    pub show_secondary: bool,
    /// Scale for labels that were never moved: the zoom on the canvas, 1 for export and preview.
    pub label_gap_scale: f64,
    /// Legend box. Only needed to size the export area.
    pub legend: Option<SceneRect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacedImage {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedLabel {
    pub line_id: String,
    /// Midpoint of the line's first and last point. Both labels hang from it.
    pub anchor: Point,
    pub name_offset: Point,
    pub pixel_offset: Point,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneLayout {
    pub primary: PlacedImage,
    pub secondary: Option<PlacedImage>,
    /// Same order as the input lines.
    pub labels: Vec<PlacedLabel>,
    /// Everything drawn, with `EXPORT_PADDING` around it.
    pub bounds: SceneRect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegendMetrics {
    pub padding: f64,
    pub line_height: f64,
    pub width: f64,
    pub height: f64,
    /// Distance from the legend top to its first row, below the "Measurements" title.
    pub first_row_offset: f64,
}

pub const SIDE_BY_SIDE_GAP: f64 = 20.0;
pub const EXPORT_PADDING: f64 = 20.0;

/// Label gaps in image pixels. A label that was never moved sits at these gaps (divided by `labelGapScale`).
pub const DEFAULT_NAME_LABEL_OFFSET: Point = Point { x: 0.0, y: -20.0 };
pub const DEFAULT_PIXEL_LABEL_OFFSET: Point = Point { x: 0.0, y: 2.0 };

// Rough extents used for the bounds: point circles, and the label boxes that hang from each anchor.
pub const POINT_RADIUS: f64 = 8.0;
pub const LABEL_HALF_WIDTH: f64 = 160.0;
pub const LABEL_ABOVE_ANCHOR: f64 = 28.0;
pub const LABEL_BELOW_ANCHOR: f64 = 24.0;

/// Compute the scene layout in image coordinates. The canvas, export preview and exported PNG all
/// use this so what the canvas shows is what gets exported. Each renderer adds its own origin
/// translation (`-bounds.x`, `-bounds.y`) and scale.
pub fn compute_scene_layout<L: SceneLineLike>(input: &SceneLayoutInput<'_, L>) -> SceneLayout {
    let image_size = input.image_size;
    let composition_mode = input.composition_mode;
    let secondary_image = input.secondary_image;
    let primary_image_offset = input.primary_image_offset;
    let lines = input.lines;
    let show_secondary = input.show_secondary;
    let label_gap_scale = input.label_gap_scale;
    let legend = input.legend;

    // The primary image moves only inside a composition, as it does on the canvas.
    let in_composition = composition_mode != CompositionMode::Single && secondary_image.is_some();
    let primary = PlacedImage {
        x: if in_composition {
            primary_image_offset.x
        } else {
            0.0
        },
        y: if in_composition {
            primary_image_offset.y
        } else {
            0.0
        },
        width: image_size.width,
        height: image_size.height,
        opacity: 1.0,
    };

    let secondary = if show_secondary && in_composition {
        secondary_image.map(|sec| PlacedImage {
            x: match composition_mode {
                CompositionMode::SideBySide => image_size.width + SIDE_BY_SIDE_GAP + sec.position.x,
                _ => sec.position.x,
            },
            y: sec.position.y,
            width: sec.size.width,
            height: sec.size.height,
            opacity: if composition_mode == CompositionMode::Overlay {
                sec.opacity
            } else {
                1.0
            },
        })
    } else {
        None
    };

    let labels: Vec<PlacedLabel> = lines
        .iter()
        .map(|line| {
            let points = line.scene_points();
            let anchor = match (points.first(), points.last()) {
                (Some(first), Some(last)) => Point {
                    x: (first.x + last.x) / 2.0,
                    y: (first.y + last.y) / 2.0,
                },
                // The TS code indexes points[0] / points[last] and would throw on an empty line.
                // Use the origin so empty lines cannot panic the layout.
                _ => Point::new(0.0, 0.0),
            };
            PlacedLabel {
                line_id: line.scene_id().to_string(),
                anchor,
                name_offset: line.scene_name_label_offset().unwrap_or(Point {
                    x: DEFAULT_NAME_LABEL_OFFSET.x,
                    y: DEFAULT_NAME_LABEL_OFFSET.y / label_gap_scale,
                }),
                pixel_offset: line.scene_pixel_label_offset().unwrap_or(Point {
                    x: DEFAULT_PIXEL_LABEL_OFFSET.x,
                    y: DEFAULT_PIXEL_LABEL_OFFSET.y / label_gap_scale,
                }),
            }
        })
        .collect();

    let mut min_x = primary.x;
    let mut min_y = primary.y;
    let mut max_x = primary.x + primary.width;
    let mut max_y = primary.y + primary.height;

    if let Some(sec) = secondary {
        min_x = js_min(min_x, sec.x);
        min_y = js_min(min_y, sec.y);
        max_x = js_max(max_x, sec.x + sec.width);
        max_y = js_max(max_y, sec.y + sec.height);
    }

    for (line, label) in lines.iter().zip(labels.iter()) {
        for point in line.scene_points() {
            min_x = js_min(min_x, point.x - POINT_RADIUS);
            min_y = js_min(min_y, point.y - POINT_RADIUS);
            max_x = js_max(max_x, point.x + POINT_RADIUS);
            max_y = js_max(max_y, point.y + POINT_RADIUS);
        }

        min_x = js_min(
            min_x,
            label.anchor.x + js_min(label.name_offset.x, label.pixel_offset.x) - LABEL_HALF_WIDTH,
        );
        min_y = js_min(
            min_y,
            label.anchor.y + js_min(label.name_offset.y, label.pixel_offset.y) - LABEL_ABOVE_ANCHOR,
        );
        max_x = js_max(
            max_x,
            label.anchor.x + js_max(label.name_offset.x, label.pixel_offset.x) + LABEL_HALF_WIDTH,
        );
        max_y = js_max(
            max_y,
            label.anchor.y + js_max(label.name_offset.y, label.pixel_offset.y) + LABEL_BELOW_ANCHOR,
        );
    }

    if let Some(legend) = legend {
        min_x = js_min(min_x, legend.x);
        min_y = js_min(min_y, legend.y);
        max_x = js_max(max_x, legend.x + legend.width);
        max_y = js_max(max_y, legend.y + legend.height);
    }

    SceneLayout {
        primary,
        secondary,
        labels,
        bounds: SceneRect {
            x: min_x - EXPORT_PADDING,
            y: min_y - EXPORT_PADDING,
            width: (max_x - min_x + EXPORT_PADDING * 2.0).ceil(),
            height: (max_y - min_y + EXPORT_PADDING * 2.0).ceil(),
        },
    }
}

/// Legend sizes for a scale and a number of rows (the reference row counts even before it has a size).
pub fn get_legend_metrics(legend_scale: f64, row_count: usize) -> LegendMetrics {
    let padding = 15.0 * legend_scale;
    let line_height = 24.0 * legend_scale;
    LegendMetrics {
        padding,
        line_height,
        width: 220.0 * legend_scale,
        height: padding * 2.0 + row_count as f64 * line_height + 35.0 * legend_scale,
        first_row_offset: padding + 28.0 * legend_scale,
    }
}

// ===== Number formatting helpers =====

/// JavaScript `Math.round`: nearest integer, ties toward +Infinity.
pub fn js_round(value: f64) -> f64 {
    if value.is_nan() || value.is_infinite() || value == 0.0 {
        return value;
    }
    (value + 0.5).floor()
}

/// JavaScript `Number.prototype.toFixed(digits)` equivalent for the values used by labels.
pub fn to_fixed_js(value: f64, digits: usize) -> String {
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
        return format!("{:.*}", digits, 0.0);
    }
    format!("{:.*}", digits, value)
}

/// `${Math.round(value)}` as a string (JavaScript number stringification).
pub fn rounded_number_string(value: f64) -> String {
    js_number_to_string(js_round(value))
}

/// `${value.toFixed(2)} px`, used for pixel labels and the angsize panel/object stat rows.
pub fn format_px_2(value: f64) -> String {
    format!("{} px", to_fixed_js(value, 2))
}

// ===== Label text (getLineNameLabel / getLinePixelLabel) =====

/// State needed to format line labels on the canvas, in the export preview and in the exported PNG.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelContext {
    pub reference_mode: ReferenceMode,
    pub unit: UnitType,
    pub sig_figs: i32,
    pub pixels_per_meter: Option<f64>,
    /// Viewing angle in degrees (`angsizeResult`).
    pub angsize_result: Option<f64>,
    /// Distance/object size result in meters (`angResultMeters`).
    pub ang_result_meters: Option<f64>,
}

/// Build a `LabelContext` from the current lines and angsize inputs.
pub fn compute_label_context(
    lines: &[ScalingLine],
    reference_mode: ReferenceMode,
    unit: UnitType,
    sig_figs: i32,
    ang_size_calc_mode: AngSizeCalcMode,
    ang_object_size_input: &str,
    ang_distance_input: &str,
) -> LabelContext {
    let reference = reference_line(lines);
    let measurements = measurement_lines(lines);
    let object_line = measurements.first().copied();
    let pixels_per_meter = pixels_per_meter_from_reference(reference);
    let angsize = super::compute::compute_angsize(
        reference,
        object_line,
        ang_size_calc_mode,
        ang_object_size_input,
        ang_distance_input,
        unit,
    );
    LabelContext {
        reference_mode,
        unit,
        sig_figs,
        pixels_per_meter,
        angsize_result: angsize.viewing_angle_deg,
        ang_result_meters: angsize.result_meters,
    }
}

/// Name label text for a line (`getLineNameLabel`).
pub fn get_line_name_label(line: &ScalingLine, ctx: &LabelContext) -> String {
    if line.line_type == LineType::Reference {
        if ctx.reference_mode == ReferenceMode::Angsize {
            if let Some(ang_result_meters) = ctx.ang_result_meters {
                return format!(
                    "{}: {} {}",
                    line.name,
                    format_value(ang_result_meters, ctx.unit, ctx.sig_figs),
                    ctx.unit
                );
            }
            if let Some(angle) = ctx.angsize_result {
                return format!("{}: {}°", line.name, to_fixed_js(angle, 4));
            }
        }
        if let Some(real_value) = valid_real_value(line) {
            return format!(
                "{}: {} {}",
                line.name,
                format_value(real_value, ctx.unit, ctx.sig_figs),
                ctx.unit
            );
        }
        return line.name.clone();
    }

    if let Some(real_size) = get_real_size(line, ctx.pixels_per_meter) {
        return format!(
            "{}: {} {}",
            line.name,
            format_value(real_size, ctx.unit, ctx.sig_figs),
            ctx.unit
        );
    }
    line.name.clone()
}

/// Pixel label text for a line: `${getMeasuredPx(line, referenceMode).toFixed(2)} px`.
pub fn get_line_pixel_label(line: &ScalingLine, reference_mode: ReferenceMode) -> String {
    format_px_2(get_measured_px(line, reference_mode))
}

// ===== Legend content =====

pub const LEGEND_TITLE: &str = "Measurements";

/// One legend entry with the text and the y offset (relative to the legend top) where it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub color: String,
    pub text: String,
    pub y: f64,
}

/// Everything drawn inside the legend box, plus the metrics used to position it.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendContent {
    pub metrics: LegendMetrics,
    pub title: &'static str,
    pub rows: Vec<LegendRow>,
    pub scale_label: Option<String>,
    pub scale_label_fill: &'static str,
}

/// Number of rows passed to `getLegendMetrics`: measurement lines plus the reference line if one
/// exists (even before it has a real size).
pub fn legend_row_count(lines: &[ScalingLine]) -> usize {
    let has_reference = reference_line(lines).is_some();
    measurement_lines(lines).len() + usize::from(has_reference)
}

/// `Scale: <value> px/<unit>` computed from pixels-per-meter, or `None` when there is no ratio.
/// The conversion multiplies by `unitConfig[unit].toMeters`.
pub fn legend_scale_label(pixels_per_meter: Option<f64>, unit: UnitType) -> Option<String> {
    pixels_per_meter.map(|ppm| {
        let pixels_per_current_unit = ppm * unit_config(unit).to_meters;
        format!(
            "Scale: {} px/{}",
            format_scale_value(pixels_per_current_unit),
            unit.as_str()
        )
    })
}

/// Fill colour of the scale label in the legend footer based on the theme text colour.
pub fn legend_scale_label_fill(theme: &LegendTheme) -> &'static str {
    if theme.text == "#ffffff" {
        "rgba(255,255,255,0.6)"
    } else {
        "rgba(0,0,0,0.5)"
    }
}

/// Build the legend content (rows and footer) using the same rules as the export modal.
pub fn compute_legend_content(
    lines: &[ScalingLine],
    reference_mode: ReferenceMode,
    unit: UnitType,
    sig_figs: i32,
    pixels_per_meter: Option<f64>,
    legend_scale: f64,
    theme: &LegendTheme,
) -> LegendContent {
    let reference = reference_line(lines);
    let measurements = measurement_lines(lines);
    let row_count = measurements.len() + usize::from(reference.is_some());
    let metrics = get_legend_metrics(legend_scale, row_count);

    let mut rows = Vec::new();
    let mut y = metrics.first_row_offset;

    if let Some(reference) = reference {
        if has_valid_real_value(reference) {
            let real_value = reference.real_value.unwrap_or(f64::NAN);
            let text = format!(
                "{}: {} {} ({}px)",
                reference.name,
                format_value(real_value, unit, sig_figs),
                unit,
                rounded_number_string(reference.pixel_length)
            );
            rows.push(LegendRow {
                color: reference.color.clone(),
                text,
                y,
            });
            y += metrics.line_height;
        }
    }

    for line in measurements {
        let px = rounded_number_string(get_measured_px(line, reference_mode));
        let text = match get_real_size(line, pixels_per_meter) {
            Some(real_size) => format!(
                "{}: {} {} ({}px)",
                line.name,
                format_value(real_size, unit, sig_figs),
                unit,
                px
            ),
            None => format!("{}: {}px", line.name, px),
        };
        rows.push(LegendRow {
            color: line.color.clone(),
            text,
            y,
        });
        y += metrics.line_height;
    }

    LegendContent {
        metrics,
        title: LEGEND_TITLE,
        rows,
        scale_label: legend_scale_label(pixels_per_meter, unit),
        scale_label_fill: legend_scale_label_fill(theme),
    }
}

/// Convenience wrapper deriving `pixels_per_meter` from the reference line.
pub fn compute_legend_content_for_lines(
    lines: &[ScalingLine],
    reference_mode: ReferenceMode,
    unit: UnitType,
    sig_figs: i32,
    legend_scale: f64,
    theme: &LegendTheme,
) -> LegendContent {
    let ppm = pixels_per_meter_from_reference(reference_line(lines));
    compute_legend_content(
        lines,
        reference_mode,
        unit,
        sig_figs,
        ppm,
        legend_scale,
        theme,
    )
}

// ===== Text export (TextExportModal) =====

pub struct TextExportParams<'a> {
    pub lines: &'a [ScalingLine],
    pub unit: UnitType,
    pub sig_figs: i32,
    pub reference_mode: ReferenceMode,
    pub ang_size_calc_mode: AngSizeCalcMode,
    pub ang_object_size_input: &'a str,
    pub ang_distance_input: &'a str,
    pub ang_result_meters: Option<f64>,
}

/// Build the exact text content of the text export modal (scale or angsize mode).
pub fn build_text_export(params: &TextExportParams<'_>) -> String {
    let lines = params.lines;
    let unit = params.unit;
    let sig_figs = params.sig_figs;
    let reference = reference_line(lines);
    let measurements = measurement_lines(lines);

    if params.reference_mode == ReferenceMode::Angsize {
        let panel_name = reference
            .map(|line| line.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("Panel Height");
        let object_line = measurements.first().copied();
        let object_name = object_line
            .map(|line| line.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("Object Size");

        let known_value_text = match params.ang_size_calc_mode {
            AngSizeCalcMode::Distance => {
                let trimmed = params.ang_object_size_input.trim();
                if trimmed.is_empty() {
                    "--"
                } else {
                    trimmed
                }
            }
            AngSizeCalcMode::ObjectSize => {
                let trimmed = params.ang_distance_input.trim();
                if trimmed.is_empty() {
                    "--"
                } else {
                    trimmed
                }
            }
        };
        let known_label = match params.ang_size_calc_mode {
            AngSizeCalcMode::Distance => "Object Size",
            AngSizeCalcMode::ObjectSize => "Distance",
        };
        let result_label = match params.ang_size_calc_mode {
            AngSizeCalcMode::Distance => "Calculated Distance",
            AngSizeCalcMode::ObjectSize => "Calculated Object Size",
        };
        let result_text = match params.ang_result_meters {
            Some(result_meters) => {
                format!("{} {}", format_value(result_meters, unit, sig_figs), unit)
            }
            None => "--".to_string(),
        };
        let formula_text = match params.ang_size_calc_mode {
            AngSizeCalcMode::Distance => {
                "Distance = (Object Size × Panel Height) / (Object Height × 2 × tan(70° / 2))"
            }
            AngSizeCalcMode::ObjectSize => {
                "Object Size = 2 × tan(70° / 2) × Distance × Object Height / Panel Height"
            }
        };

        let panel_px = match reference {
            Some(line) => format_px_2(get_measured_px(line, ReferenceMode::Angsize)),
            None => "--".to_string(),
        };
        let object_px = match object_line {
            Some(line) => format_px_2(get_measured_px(line, ReferenceMode::Angsize)),
            None => "--".to_string(),
        };

        return [
            format!("{}: {}", panel_name, panel_px),
            format!("{}: {}", object_name, object_px),
            format!("Known {}: {} {}", known_label, known_value_text, unit),
            String::new(),
            "Formula:".to_string(),
            formula_text.to_string(),
            String::new(),
            format!("{}: {}", result_label, result_text),
        ]
        .join("\n");
    }

    let pixels_per_meter = pixels_per_meter_from_reference(reference);
    let mut lines_output: Vec<String> = Vec::new();

    if let Some(reference) = reference {
        let real_size = match valid_real_value(reference) {
            Some(real_value) => format!("{} {}", format_value(real_value, unit, sig_figs), unit),
            None => "--".to_string(),
        };
        lines_output.push(format!(
            "{}: {} = {} px",
            reference.name,
            real_size,
            rounded_number_string(reference.pixel_length)
        ));
    }

    for line in measurements {
        let real_size_text = match get_real_size(line, pixels_per_meter) {
            Some(real_size) => format!("{} {}", format_value(real_size, unit, sig_figs), unit),
            None => "--".to_string(),
        };
        lines_output.push(format!(
            "{}: {} = {} px",
            line.name,
            real_size_text,
            rounded_number_string(line.pixel_length)
        ));
    }

    if lines_output.is_empty() {
        "No lines to export.".to_string()
    } else {
        lines_output.join("\n\n")
    }
}

// ===== Export preview geometry =====

/// Preview size for the image export modal: fits `bounds` inside the container minus a 40 px
/// margin, never scaling above 1.
pub fn compute_preview_size(
    bounds: &SceneRect,
    container_width: f64,
    container_height: f64,
) -> Size {
    let max_width = container_width - 40.0;
    let max_height = container_height - 40.0;
    let scale = js_min(
        js_min(max_width / bounds.width, max_height / bounds.height),
        1.0,
    );
    Size {
        width: bounds.width * scale,
        height: bounds.height * scale,
    }
}

/// Preview scale used to draw the preview stage: `preview.width / bounds.width`, 1 if width <= 0.
pub fn preview_scale(bounds: &SceneRect, preview: Size) -> f64 {
    if bounds.width > 0.0 {
        preview.width / bounds.width
    } else {
        1.0
    }
}

/// Translation that maps scene coordinates into export/preview coordinates.
pub fn scene_offset(bounds: &SceneRect) -> Point {
    Point {
        x: -bounds.x,
        y: -bounds.y,
    }
}

/// Map a screen-space drag delta in the export preview to scene units through the preview scale.
pub fn preview_drag_delta(delta: Point, preview_scale: f64) -> Point {
    if !preview_scale.is_finite() || preview_scale <= 0.0 {
        Point::new(0.0, 0.0)
    } else {
        Point::new(delta.x / preview_scale, delta.y / preview_scale)
    }
}

/// Legend rectangle in preview-local coordinates (pixels from the preview top-left).
pub fn legend_preview_rect(
    legend_position: Point,
    legend_size: Size,
    bounds: SceneRect,
    preview_scale: f64,
) -> SceneRect {
    let scale = if preview_scale.is_finite() && preview_scale > 0.0 {
        preview_scale
    } else {
        0.0
    };
    let offset = scene_offset(&bounds);
    SceneRect {
        x: (legend_position.x + offset.x) * scale,
        y: (legend_position.y + offset.y) * scale,
        width: legend_size.width * scale,
        height: legend_size.height * scale,
    }
}

/// Point-in-rectangle test used for the legend drag hit area.
pub fn point_in_scene_rect(point: Point, rect: SceneRect) -> bool {
    rect.width > 0.0
        && rect.height > 0.0
        && point.x >= rect.x
        && point.x <= rect.x + rect.width
        && point.y >= rect.y
        && point.y <= rect.y + rect.height
}

/// Cache key for the export preview image. Includes every input that affects rendering, including
/// composition offsets/second image fields, angsize mode and inputs, legend position and the line
/// label sizes/offsets/colours (part of `ScalingLine`'s debug representation).
#[allow(clippy::too_many_arguments)]
pub fn export_preview_cache_key(
    tab: &TabState,
    brightness: f64,
    unit: UnitType,
    sig_figs: i32,
    reference_mode: ReferenceMode,
    ang_size_calc_mode: AngSizeCalcMode,
    ang_object_size_input: &str,
    ang_distance_input: &str,
    include_secondary: bool,
    options: &ExportOptions,
) -> String {
    format!(
        "src={:?}|size={:?}|lines={:?}|bright={}|unit={}|sig={}|ref={:?}|ang_mode={:?}|ang_obj={:?}|ang_dist={:?}|comp={:?}|offset={:?}|sec={:?}|inc={}|legend_pos={:?}|legend_scale={:?}|legend_theme={:?}",
        tab.image_src,
        tab.image_size,
        tab.lines,
        brightness_percent(brightness),
        unit.as_str(),
        sig_figs,
        reference_mode,
        ang_size_calc_mode,
        ang_object_size_input,
        ang_distance_input,
        tab.composition_mode,
        tab.primary_image_offset,
        tab.secondary_image,
        include_secondary,
        options.legend_position,
        options.legend_scale,
        options.legend_theme,
    )
}

/// Legend font/circle measurements derived from the export options (kept for UI parity).
pub fn legend_style_metrics(scale: f64) -> ExportOptionsStyle {
    ExportOptionsStyle {
        corner_radius: 8.0 * scale,
        title_font_size: 14.0 * scale,
        row_font_size: 12.0 * scale,
        scale_font_size: 10.0 * scale,
        circle_x_offset: 18.0 * scale,
        circle_radius: 5.0 * scale,
        circle_y_offset: 8.0 * scale,
    }
}

/// Layout constants used when drawing the legend rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportOptionsStyle {
    pub corner_radius: f64,
    pub title_font_size: f64,
    pub row_font_size: f64,
    pub scale_font_size: f64,
    pub circle_x_offset: f64,
    pub circle_radius: f64,
    pub circle_y_offset: f64,
}

/// Default export options (position 20,20, scale 1, dark theme, no secondary frame).
pub fn default_export_options() -> ExportOptions {
    ExportOptions::default()
}

/// The degree symbol used in angsize labels/export text (kept here for convenience).
pub const DEGREE_SYMBOL: &str = "°";

/// FOV shown in the angsize panel (`ANG_FOV_DEGREES`).
pub const DISPLAY_ANG_FOV_DEGREES: f64 = ANG_FOV_DEGREES;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_scaling::model::LEGEND_BG_PRESETS;

    const IMAGE: Size = Size {
        width: 100.0,
        height: 50.0,
    };

    fn line(id: &str, points: Vec<Point>, extra: Option<(Point, Point)>) -> SceneLine {
        let (name_label_offset, pixel_label_offset) = match extra {
            Some((name, pixel)) => (Some(name), Some(pixel)),
            None => (None, None),
        };
        SceneLine {
            id: id.into(),
            points,
            name_label_offset,
            pixel_label_offset,
        }
    }

    fn compute(
        lines: &[SceneLine],
        legend: Option<SceneRect>,
        composition_mode: CompositionMode,
        secondary_image: Option<&SceneSecondaryImage>,
        primary_image_offset: Point,
        show_secondary: bool,
        label_gap_scale: f64,
    ) -> SceneLayout {
        compute_scene_layout(&SceneLayoutInput {
            image_size: IMAGE,
            composition_mode,
            secondary_image,
            primary_image_offset,
            lines,
            show_secondary,
            label_gap_scale,
            legend,
        })
    }

    fn secondary() -> SceneSecondaryImage {
        SceneSecondaryImage {
            size: Size::new(60.0, 40.0),
            position: Point::new(5.0, 7.0),
            opacity: 0.5,
        }
    }

    #[test]
    fn places_a_lone_image_at_the_origin_and_pads_its_bounds_by_20() {
        let layout = compute(
            &[],
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(
            layout.primary,
            PlacedImage {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 50.0,
                opacity: 1.0
            }
        );
        assert_eq!(layout.secondary, None);
        assert!(layout.labels.is_empty());
        assert_eq!(
            layout.bounds,
            SceneRect {
                x: -20.0,
                y: -20.0,
                width: 140.0,
                height: 90.0
            }
        );
    }

    #[test]
    fn grows_the_bounds_to_hold_labels_that_hang_off_the_line() {
        let lines = [line(
            "a",
            vec![Point::new(-30.0, 10.0), Point::new(120.0, 60.0)],
            None,
        )];
        let layout = compute(
            &lines,
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(
            layout.bounds,
            SceneRect {
                x: -135.0,
                y: -33.0,
                width: 360.0,
                height: 121.0
            }
        );
    }

    #[test]
    fn uses_the_gap_scale_for_unplaced_labels_but_not_for_stored_offsets() {
        let lines = [line(
            "a",
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
            None,
        )];
        let unplaced = compute(
            &lines,
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            2.0,
        );
        assert_eq!(unplaced.labels[0].name_offset, Point::new(0.0, -10.0));
        assert_eq!(unplaced.labels[0].pixel_offset, Point::new(0.0, 1.0));

        let stored_lines = [line(
            "a",
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
            Some((Point::new(12.0, -40.0), Point::new(0.0, 2.0))),
        )];
        let stored = compute(
            &stored_lines,
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            2.0,
        );
        assert_eq!(stored.labels[0].name_offset, Point::new(12.0, -40.0));
    }

    #[test]
    fn anchors_labels_on_the_midpoint_of_the_first_and_last_point_only() {
        let lines = [line(
            "a",
            vec![
                Point::new(0.0, 0.0),
                Point::new(50.0, 90.0),
                Point::new(100.0, 10.0),
            ],
            None,
        )];
        let layout = compute(
            &lines,
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(layout.labels[0].anchor, Point::new(50.0, 5.0));
        assert_eq!(layout.labels[0].line_id, "a");
    }

    #[test]
    fn gives_the_default_label_gaps_when_nothing_was_stored() {
        let lines = [line(
            "a",
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
            None,
        )];
        let layout = compute(
            &lines,
            None,
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(layout.labels[0].name_offset, DEFAULT_NAME_LABEL_OFFSET);
        assert_eq!(layout.labels[0].pixel_offset, DEFAULT_PIXEL_LABEL_OFFSET);
    }

    #[test]
    fn places_the_second_image_to_the_right_of_the_primary_in_side_by_side_mode() {
        let secondary = secondary();
        let layout = compute(
            &[],
            None,
            CompositionMode::SideBySide,
            Some(&secondary),
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(
            layout.secondary,
            Some(PlacedImage {
                x: 100.0 + SIDE_BY_SIDE_GAP + 5.0,
                y: 7.0,
                width: 60.0,
                height: 40.0,
                opacity: 1.0,
            })
        );
    }

    #[test]
    fn places_the_second_image_at_its_stored_position_and_keeps_opacity_in_overlay_mode() {
        let secondary = secondary();
        let layout = compute(
            &[],
            None,
            CompositionMode::Overlay,
            Some(&secondary),
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(
            layout.secondary,
            Some(PlacedImage {
                x: 5.0,
                y: 7.0,
                width: 60.0,
                height: 40.0,
                opacity: 0.5
            })
        );
    }

    #[test]
    fn moves_the_primary_image_only_inside_a_composition() {
        let secondary = secondary();
        let offset = Point::new(30.0, -12.0);
        let single = compute(
            &[],
            None,
            CompositionMode::Single,
            Some(&secondary),
            offset,
            true,
            1.0,
        );
        assert_eq!(single.primary.x, 0.0);
        assert_eq!(single.primary.y, 0.0);

        let side_by_side = compute(
            &[],
            None,
            CompositionMode::SideBySide,
            Some(&secondary),
            offset,
            true,
            1.0,
        );
        assert_eq!(side_by_side.primary.x, 30.0);
        assert_eq!(side_by_side.primary.y, -12.0);

        let overlay_without_second =
            compute(&[], None, CompositionMode::Overlay, None, offset, true, 1.0);
        assert_eq!(overlay_without_second.primary.x, 0.0);
    }

    #[test]
    fn leaves_the_second_image_out_when_not_shown_and_bounds_exclude_it() {
        let secondary = secondary();
        let shown = compute(
            &[],
            None,
            CompositionMode::SideBySide,
            Some(&secondary),
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        let hidden = compute(
            &[],
            None,
            CompositionMode::SideBySide,
            Some(&secondary),
            Point::new(0.0, 0.0),
            false,
            1.0,
        );
        assert_eq!(hidden.secondary, None);
        assert!(shown.bounds.width > hidden.bounds.width);
        assert_eq!(
            hidden.bounds,
            SceneRect {
                x: -20.0,
                y: -20.0,
                width: 140.0,
                height: 90.0
            }
        );
    }

    #[test]
    fn extends_the_bounds_to_the_second_image_when_shown() {
        let secondary = secondary();
        let layout = compute(
            &[],
            None,
            CompositionMode::SideBySide,
            Some(&secondary),
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(layout.bounds.x + layout.bounds.width, 205.0);
    }

    #[test]
    fn extends_the_bounds_to_include_the_legend_box() {
        let legend = SceneRect {
            x: 500.0,
            y: 300.0,
            width: 220.0,
            height: 113.0,
        };
        let layout = compute(
            &[],
            Some(legend),
            CompositionMode::Single,
            None,
            Point::new(0.0, 0.0),
            true,
            1.0,
        );
        assert_eq!(layout.bounds.x + layout.bounds.width, 740.0);
        assert_eq!(layout.bounds.y + layout.bounds.height, 433.0);
    }

    #[test]
    fn legend_metrics_match_export_legend_at_100_percent() {
        assert_eq!(
            get_legend_metrics(1.0, 2),
            LegendMetrics {
                padding: 15.0,
                line_height: 24.0,
                width: 220.0,
                height: 30.0 + 48.0 + 35.0,
                first_row_offset: 43.0,
            }
        );
    }

    #[test]
    fn legend_metrics_scale_every_measure_with_the_legend_size() {
        assert_eq!(
            get_legend_metrics(0.5, 0),
            LegendMetrics {
                padding: 7.5,
                line_height: 12.0,
                width: 110.0,
                height: 15.0 + 0.0 + 17.5,
                first_row_offset: 21.5,
            }
        );
    }

    #[test]
    fn scene_layout_accepts_scaling_lines_directly() {
        let scaling_lines = vec![ScalingLine::from_drawn(
            "x",
            false,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
        )];
        let input = SceneLayoutInput {
            image_size: IMAGE,
            composition_mode: CompositionMode::Single,
            secondary_image: None,
            primary_image_offset: Point::new(0.0, 0.0),
            lines: &scaling_lines,
            show_secondary: true,
            label_gap_scale: 1.0,
            legend: None,
        };
        let layout = compute_scene_layout(&input);
        assert_eq!(layout.labels.len(), 1);
        assert_eq!(layout.labels[0].line_id, "x");
    }

    // ===== Own export/label tests =====

    fn scaling_line(
        id: &str,
        name: &str,
        line_type: LineType,
        pixel_length: f64,
        real_value: Option<f64>,
    ) -> ScalingLine {
        ScalingLine {
            id: id.into(),
            name: name.into(),
            line_type,
            points: vec![Point::new(0.0, 0.0), Point::new(0.0, pixel_length)],
            color: if line_type == LineType::Reference {
                "#e74c3c".into()
            } else {
                "#3498db".into()
            },
            pixel_length,
            real_value,
            name_label_offset: None,
            pixel_label_offset: None,
            name_label_font_size: None,
            pixel_label_font_size: None,
        }
    }

    #[test]
    fn js_round_and_fixed_formatting_match_javascript() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(-2.6), -3.0);
        assert_eq!(rounded_number_string(10.4), "10");
        assert_eq!(rounded_number_string(10.5), "11");
        assert_eq!(rounded_number_string(f64::NAN), "NaN");
        assert_eq!(to_fixed_js(12.345, 2), "12.35");
        assert_eq!(to_fixed_js(10.0, 2), "10.00");
        assert_eq!(to_fixed_js(f64::NAN, 2), "NaN");
        assert_eq!(to_fixed_js(f64::INFINITY, 2), "Infinity");
        assert_eq!(to_fixed_js(-0.0, 2), "0.00");
        assert_eq!(format_px_2(100.0), "100.00 px");
    }

    #[test]
    fn line_labels_follow_reference_mode_and_calibration_rules() {
        let reference = scaling_line("r", "Door", LineType::Reference, 200.0, Some(2.0));
        let measurement = scaling_line("m", "Wall", LineType::Measure, 100.0, None);

        // Scale mode, valid reference: 200 px = 2 m -> 100 px/m; 100 px = 1 m.
        let ctx = LabelContext {
            reference_mode: ReferenceMode::Scale,
            unit: UnitType::M,
            sig_figs: 3,
            pixels_per_meter: Some(100.0),
            angsize_result: None,
            ang_result_meters: None,
        };
        assert_eq!(get_line_name_label(&reference, &ctx), "Door: 2 m");
        assert_eq!(get_line_name_label(&measurement, &ctx), "Wall: 1 m");
        assert_eq!(
            get_line_pixel_label(&measurement, ReferenceMode::Scale),
            "100.00 px"
        );

        // Scale mode, uncalibrated reference and no ppm: labels are just names.
        let uncalibrated = scaling_line("r", "Door", LineType::Reference, 200.0, None);
        let no_ctx = LabelContext {
            pixels_per_meter: None,
            ..ctx
        };
        assert_eq!(get_line_name_label(&uncalibrated, &no_ctx), "Door");
        assert_eq!(get_line_name_label(&measurement, &no_ctx), "Wall");

        // Unit and significant figure changes.
        let cm_ctx = LabelContext {
            unit: UnitType::Cm,
            sig_figs: 4,
            ..ctx
        };
        assert_eq!(get_line_name_label(&measurement, &cm_ctx), "Wall: 100 cm");

        // Angsize mode: result takes precedence over angle, angle over real value.
        let ang_result_ctx = LabelContext {
            reference_mode: ReferenceMode::Angsize,
            unit: UnitType::M,
            sig_figs: 3,
            pixels_per_meter: None,
            angsize_result: Some(12.34567),
            ang_result_meters: Some(25.0),
        };
        assert_eq!(
            get_line_name_label(&reference, &ang_result_ctx),
            "Door: 25 m"
        );
        let angle_only = LabelContext {
            ang_result_meters: None,
            ..ang_result_ctx
        };
        assert_eq!(
            get_line_name_label(&reference, &angle_only),
            "Door: 12.3457°"
        );
        assert_eq!(
            get_line_pixel_label(&reference, ReferenceMode::Angsize),
            "200.00 px"
        );

        // Without angle/result, angsize reference falls back to real value if valid.
        let fallback = LabelContext {
            angsize_result: None,
            ang_result_meters: None,
            ..ang_result_ctx
        };
        assert_eq!(get_line_name_label(&reference, &fallback), "Door: 2 m");
        // Measurement lines in angsize mode still have no ppm (getRealSize null) -> just name.
        assert_eq!(get_line_name_label(&measurement, &fallback), "Wall");

        // A tilted polyline has vertical extent smaller than its curve length in angsize mode.
        let tilted = ScalingLine {
            points: vec![
                Point::new(0.0, 0.0),
                Point::new(300.0, 0.0),
                Point::new(300.0, 400.0),
            ],
            ..measurement.clone()
        };
        assert_eq!(
            get_line_pixel_label(&tilted, ReferenceMode::Angsize),
            "400.00 px"
        );
    }

    #[test]
    fn legend_content_matches_export_modal_rules() {
        let reference = scaling_line("r", "Reference", LineType::Reference, 100.0, Some(2.0));
        let m1 = scaling_line("m1", "Line 1", LineType::Measure, 50.0, None);
        let m2 = scaling_line("m2", "Line 2", LineType::Measure, 25.0, None);
        let lines = vec![reference.clone(), m1.clone(), m2.clone()];
        let ppm = pixels_per_meter_from_reference(Some(&reference));
        let theme = LEGEND_BG_PRESETS[0];

        let content = compute_legend_content(
            &lines,
            ReferenceMode::Scale,
            UnitType::M,
            3,
            ppm,
            1.0,
            &theme,
        );
        assert_eq!(content.title, "Measurements");
        // row count includes reference + 2 measurements -> height 30 + 72 + 35 = 137.
        assert_eq!(content.metrics.height, 137.0);
        assert_eq!(content.rows.len(), 3);
        assert_eq!(content.rows[0].text, "Reference: 2 m (100px)");
        assert_eq!(content.rows[0].y, 43.0);
        assert_eq!(content.rows[1].text, "Line 1: 1 m (50px)");
        assert_eq!(content.rows[1].y, 67.0);
        assert_eq!(content.rows[1].color, "#3498db");
        assert_eq!(content.rows[2].text, "Line 2: 0.5 m (25px)");
        assert_eq!(content.rows[2].y, 91.0);
        assert_eq!(content.scale_label.as_deref(), Some("Scale: 50 px/m"));
        assert_eq!(content.scale_label_fill, "rgba(255,255,255,0.6)");

        // Invalid reference real value: metrics reserve the reference row (3 rows), but no reference
        // row is rendered and measurement rows start at the first row offset.
        let mut invalid_ref = reference.clone();
        invalid_ref.real_value = None;
        let lines_invalid = vec![invalid_ref, m1.clone()];
        let content_invalid = compute_legend_content(
            &lines_invalid,
            ReferenceMode::Scale,
            UnitType::M,
            3,
            None,
            1.0,
            &theme,
        );
        // Row count = reference + 1 measurement = 2 -> height 30 + 48 + 35 = 113.
        assert_eq!(content_invalid.metrics.height, 113.0);
        assert_eq!(content_invalid.rows.len(), 1);
        assert_eq!(content_invalid.rows[0].y, 43.0);
        assert_eq!(content_invalid.rows[0].text, "Line 1: 50px");
        assert_eq!(content_invalid.scale_label, None);

        // Unit conversion in the scale label and measurement text.
        let cm_theme = LEGEND_BG_PRESETS[1];
        let cm_content = compute_legend_content(
            &lines,
            ReferenceMode::Scale,
            UnitType::Cm,
            4,
            ppm,
            0.5,
            &cm_theme,
        );
        // 50 px/m * 0.01 m/cm = 0.5 px/cm; legend metrics scaled by 0.5.
        assert_eq!(cm_content.scale_label.as_deref(), Some("Scale: 0.5 px/cm"));
        assert_eq!(cm_content.scale_label_fill, "rgba(0,0,0,0.5)");
        assert_eq!(cm_content.metrics.width, 110.0);
        assert_eq!(cm_content.rows[0].text, "Reference: 200 cm (100px)");
        assert_eq!(cm_content.rows[1].text, "Line 1: 100 cm (50px)");

        // Angsize mode measurement rows use vertical extent (same as pixel length for vertical lines).
        let ang = compute_legend_content_for_lines(
            &lines,
            ReferenceMode::Angsize,
            UnitType::M,
            3,
            1.0,
            &theme,
        );
        assert_eq!(ang.rows[0].text, "Reference: 2 m (100px)");
        assert_eq!(ang.rows[1].text, "Line 1: 1 m (50px)");

        // Zero pixels-per-meter yields "Scale: 0 px/m" (non-null check in TS).
        let zero = compute_legend_content(
            &lines,
            ReferenceMode::Scale,
            UnitType::M,
            3,
            Some(0.0),
            1.0,
            &theme,
        );
        assert_eq!(zero.scale_label.as_deref(), Some("Scale: 0 px/m"));
        // NaN ppm similarly formats NaN.
        let nan = compute_legend_content(
            &lines,
            ReferenceMode::Scale,
            UnitType::M,
            3,
            Some(f64::NAN),
            1.0,
            &theme,
        );
        assert_eq!(nan.scale_label.as_deref(), Some("Scale: NaN px/m"));
        // A missing reference line still contributes no row; row count is just measurements.
        assert_eq!(legend_row_count(&[m1.clone(), m2.clone()]), 2);
        assert_eq!(legend_row_count(&lines), 3);
    }

    #[test]
    fn text_export_scale_mode_matches_modal_format() {
        let reference = scaling_line("r", "Pole", LineType::Reference, 100.0, Some(2.0));
        let measurement = scaling_line("m", "Wall", LineType::Measure, 50.0, None);
        let lines = vec![reference.clone(), measurement.clone()];

        let text = build_text_export(&TextExportParams {
            lines: &lines,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        // 100 px = 2 m -> 50 px/m, 50 px = 1 m. Blocks separated by a blank line.
        assert_eq!(text, "Pole: 2 m = 100 px\n\nWall: 1 m = 50 px");

        // Radio-style spacing: reference real value invalid still prints "--".
        let mut invalid_ref = reference.clone();
        invalid_ref.real_value = None;
        let lines_invalid = vec![invalid_ref, measurement.clone()];
        let text_invalid = build_text_export(&TextExportParams {
            lines: &lines_invalid,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert_eq!(text_invalid, "Pole: -- = 100 px\n\nWall: -- = 50 px");

        // Measurement line without a reference prints just "--" for the value.
        let lines_only_measure = vec![measurement];
        let text_only = build_text_export(&TextExportParams {
            lines: &lines_only_measure,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert_eq!(text_only, "Wall: -- = 50 px");

        // No lines at all.
        let empty = build_text_export(&TextExportParams {
            lines: &[],
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert_eq!(empty, "No lines to export.");

        // Unit conversion in text export.
        let cm_text = build_text_export(&TextExportParams {
            lines: &lines,
            unit: UnitType::Cm,
            sig_figs: 4,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert_eq!(cm_text, "Pole: 200 cm = 100 px\n\nWall: 100 cm = 50 px");
    }

    #[test]
    fn text_export_angsize_mode_matches_modal_format() {
        let panel = scaling_line("p", "Panel", LineType::Reference, 1000.0, None);
        let object = scaling_line("o", "Tower", LineType::Measure, 100.0, None);
        let lines = vec![panel.clone(), object.clone()];

        let distance = build_text_export(&TextExportParams {
            lines: &lines,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Angsize,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: " 1.75 ",
            ang_distance_input: "",
            ang_result_meters: Some(25.0),
        });
        assert_eq!(
            distance,
            [
                "Panel: 1000.00 px",
                "Tower: 100.00 px",
                "Known Object Size: 1.75 m",
                "",
                "Formula:",
                "Distance = (Object Size × Panel Height) / (Object Height × 2 × tan(70° / 2))",
                "",
                "Calculated Distance: 25 m",
            ]
            .join("\n")
        );

        let object_size = build_text_export(&TextExportParams {
            lines: &lines,
            unit: UnitType::Cm,
            sig_figs: 3,
            reference_mode: ReferenceMode::Angsize,
            ang_size_calc_mode: AngSizeCalcMode::ObjectSize,
            ang_object_size_input: "",
            ang_distance_input: "   ",
            ang_result_meters: None,
        });
        assert_eq!(
            object_size,
            [
                "Panel: 1000.00 px",
                "Tower: 100.00 px",
                "Known Distance: -- cm",
                "",
                "Formula:",
                "Object Size = 2 × tan(70° / 2) × Distance × Object Height / Panel Height",
                "",
                "Calculated Object Size: --",
            ]
            .join("\n")
        );

        // Missing lines -> default names and "--" pixel rows.
        let missing = build_text_export(&TextExportParams {
            lines: &[],
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Angsize,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert!(missing.starts_with("Panel Height: --\nObject Size: --\nKnown Object Size: -- m\n"));
        assert!(missing.ends_with("Calculated Distance: --"));

        // compute_label_context derives ppm and angsize results the same way.
        let ctx = compute_label_context(
            &lines,
            ReferenceMode::Angsize,
            UnitType::M,
            3,
            AngSizeCalcMode::Distance,
            "1.75",
            "",
        );
        assert_eq!(ctx.pixels_per_meter, None);
        assert!(ctx.angsize_result.is_some());
        assert!(ctx.ang_result_meters.is_some());
        assert_eq!(
            get_line_name_label(&panel, &ctx),
            format!(
                "Panel: {} m",
                format_value(ctx.ang_result_meters.unwrap(), UnitType::M, 3)
            )
        );
    }

    #[test]
    fn preview_geometry_fits_bounds_and_offsets_scene() {
        let bounds = SceneRect {
            x: -20.0,
            y: -20.0,
            width: 140.0,
            height: 90.0,
        };
        let preview = compute_preview_size(&bounds, 600.0, 400.0);
        // Container minus 40 margin is 560x360; scale capped at 1.
        assert_eq!(preview, Size::new(140.0, 90.0));
        assert_eq!(preview_scale(&bounds, preview), 1.0);
        assert_eq!(scene_offset(&bounds), Point::new(20.0, 20.0));

        let large = SceneRect {
            x: -20.0,
            y: -20.0,
            width: 1400.0,
            height: 900.0,
        };
        let small = compute_preview_size(&large, 600.0, 400.0);
        // scale = min(560/1400, 360/900, 1) = 0.4.
        assert_eq!(small, Size::new(560.0, 360.0));
        assert!((preview_scale(&large, small) - 0.4).abs() < 1e-12);
        assert_eq!(
            preview_scale(
                &SceneRect {
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 10.0
                },
                Size::new(0.0, 0.0)
            ),
            1.0
        );
    }

    #[test]
    fn preview_drag_maps_delta_and_hits_legend_rect() {
        let bounds = SceneRect {
            x: -20.0,
            y: -20.0,
            width: 140.0,
            height: 90.0,
        };
        // Preview at half scale: 10 screen px = 20 scene units.
        assert_eq!(
            preview_drag_delta(Point::new(10.0, -5.0), 0.5),
            Point::new(20.0, -10.0)
        );
        assert_eq!(
            preview_drag_delta(Point::new(10.0, 5.0), 0.0),
            Point::new(0.0, 0.0)
        );
        assert_eq!(
            preview_drag_delta(Point::new(10.0, 5.0), f64::NAN),
            Point::new(0.0, 0.0)
        );

        let rect = legend_preview_rect(
            Point::new(0.0, 10.0),
            Size::new(220.0, 113.0),
            bounds,
            0.5,
        );
        // Legend at scene (0, 10) maps to image-local (20, 30), times 0.5 -> (10, 15).
        assert_eq!(
            rect,
            SceneRect {
                x: 10.0,
                y: 15.0,
                width: 110.0,
                height: 56.5
            }
        );
        assert!(point_in_scene_rect(Point::new(10.0, 15.0), rect));
        assert!(point_in_scene_rect(Point::new(120.0, 71.5), rect));
        assert!(!point_in_scene_rect(Point::new(9.9, 15.0), rect));
        assert!(!point_in_scene_rect(Point::new(10.0, 71.6), rect));
        assert!(!point_in_scene_rect(Point::new(0.0, 0.0), SceneRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }));
    }

    #[test]
    fn preview_cache_key_tracks_every_render_input() {
        let mut tab = crate::image_scaling::model::create_empty_tab();
        tab.image_src = Some("one.png".into());
        tab.image_size = Some(Size::new(100.0, 80.0));
        tab.lines.push(ScalingLine::from_drawn(
            "line",
            false,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
        ));
        let options = ExportOptions::default();

        let key = |tab: &TabState,
                   brightness: f64,
                   ang_mode: AngSizeCalcMode,
                   ang_obj: &str,
                   ang_dist: &str,
                   include_secondary: bool,
                   options: &ExportOptions| {
            export_preview_cache_key(
                tab,
                brightness,
                UnitType::M,
                3,
                ReferenceMode::Scale,
                ang_mode,
                ang_obj,
                ang_dist,
                include_secondary,
                options,
            )
        };
        let base = key(
            &tab,
            100.0,
            AngSizeCalcMode::Distance,
            "",
            "",
            false,
            &options,
        );
        assert_eq!(
            base,
            key(
                &tab,
                100.4,
                AngSizeCalcMode::Distance,
                "",
                "",
                false,
                &options
            )
        );
        assert_ne!(
            base,
            key(
                &tab,
                101.0,
                AngSizeCalcMode::Distance,
                "",
                "",
                false,
                &options
            )
        );

        let mut changed = tab.clone();
        changed.primary_image_offset = Point::new(4.0, 5.0);
        assert_ne!(base, key(&changed, 100.0, AngSizeCalcMode::Distance, "", "", false, &options));

        let mut changed = tab.clone();
        changed.secondary_image = Some(SecondaryImage {
            src: "two.png".into(),
            size: Size::new(50.0, 40.0),
            opacity: 0.5,
            position: Point::new(2.0, 3.0),
        });
        let secondary_base = key(&changed, 100.0, AngSizeCalcMode::Distance, "", "", true, &options);
        let mut moved = changed.clone();
        if let Some(sec) = moved.secondary_image.as_mut() {
            sec.size = Size::new(51.0, 40.0);
        }
        assert_ne!(
            secondary_base,
            key(&moved, 100.0, AngSizeCalcMode::Distance, "", "", true, &options)
        );
        let mut moved = changed.clone();
        if let Some(sec) = moved.secondary_image.as_mut() {
            sec.position = Point::new(3.0, 3.0);
        }
        assert_ne!(
            secondary_base,
            key(&moved, 100.0, AngSizeCalcMode::Distance, "", "", true, &options)
        );
        let mut moved = changed.clone();
        if let Some(sec) = moved.secondary_image.as_mut() {
            sec.opacity = 0.75;
        }
        assert_ne!(
            secondary_base,
            key(&moved, 100.0, AngSizeCalcMode::Distance, "", "", true, &options)
        );

        assert_ne!(
            base,
            key(&tab, 100.0, AngSizeCalcMode::ObjectSize, "", "", false, &options)
        );
        assert_ne!(
            base,
            key(&tab, 100.0, AngSizeCalcMode::Distance, "1.75", "", false, &options)
        );
        assert_ne!(
            base,
            key(&tab, 100.0, AngSizeCalcMode::Distance, "", "100", false, &options)
        );

        let mut moved_legend = options.clone();
        moved_legend.legend_position = Point::new(30.0, 40.0);
        assert_ne!(
            base,
            key(&tab, 100.0, AngSizeCalcMode::Distance, "", "", false, &moved_legend)
        );

        let mut resized_label = tab.clone();
        if let Some(line) = resized_label.lines.first_mut() {
            line.name_label_font_size = Some(20.0);
        }
        assert_ne!(base, key(&resized_label, 100.0, AngSizeCalcMode::Distance, "", "", false, &options));
        let mut moved_label = tab.clone();
        if let Some(line) = moved_label.lines.first_mut() {
            line.name_label_offset = Some(Point::new(5.0, 6.0));
        }
        assert_ne!(base, key(&moved_label, 100.0, AngSizeCalcMode::Distance, "", "", false, &options));
        let mut recolored = tab.clone();
        if let Some(line) = recolored.lines.first_mut() {
            line.color = "#000000".into();
        }
        assert_ne!(base, key(&recolored, 100.0, AngSizeCalcMode::Distance, "", "", false, &options));
    }

    #[test]
    fn export_style_metrics_match_modal_scaling() {
        let style = legend_style_metrics(1.0);
        assert_eq!(style.corner_radius, 8.0);
        assert_eq!(style.title_font_size, 14.0);
        assert_eq!(style.row_font_size, 12.0);
        assert_eq!(style.scale_font_size, 10.0);
        assert_eq!(style.circle_radius, 5.0);
        assert_eq!(legend_style_metrics(2.0).row_font_size, 24.0);
        assert_eq!(DEGREE_SYMBOL, "°");
        assert_eq!(DISPLAY_ANG_FOV_DEGREES, 70.0);
    }
}
