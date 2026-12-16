//! Data model and constants for the Image Scaling tool.
//! Ports the data types and pure helpers from `src/pages/ImageScaling.tsx` and
//! `src/pages/ImageScaling/constants.ts`.

use serde::{Deserialize, Serialize};

use super::geometry::{calculate_total_length, closest_segment_insert_index, Point, Size};

// ===== Colors =====

/// Swatches offered for line and reference colours. The first new measurement takes the first swatch.
pub const COLOR_PRESETS: [&str; 10] = [
    "#e74c3c", "#3498db", "#2ecc71", "#f39c12", "#9b59b6", "#1abc9c", "#e91e63", "#00bcd4",
    "#ff5722", "#607d8b",
];

/// Default reference line colour (the first colour preset).
pub const REFERENCE_COLOR: &str = "#e74c3c";

/// Colour for a new measurement line: `colorPresets[(measureLineCounter - 1) % colorPresets.length]`.
/// `measure_line_counter` starts at 1.
pub fn measure_line_color(measure_line_counter: usize) -> &'static str {
    let index = measure_line_counter.saturating_sub(1) % COLOR_PRESETS.len();
    COLOR_PRESETS[index]
}

// ===== Limits and defaults =====

pub const MIN_LABEL_FONT_SIZE: f64 = 8.0;
pub const MAX_LABEL_FONT_SIZE: f64 = 48.0;
pub const DEFAULT_NAME_LABEL_FONT_SIZE: f64 = 14.0;
pub const DEFAULT_PIXEL_LABEL_FONT_SIZE: f64 = 12.0;

pub const ANG_FOV_DEGREES: f64 = 70.0;
pub const DEFAULT_IMAGE_BRIGHTNESS: f64 = 100.0;
pub const MIN_IMAGE_BRIGHTNESS: f64 = 25.0;
pub const MAX_IMAGE_BRIGHTNESS: f64 = 250.0;

/// A drawn line is only created when its total pixel length is greater than this.
pub const MIN_LINE_PIXEL_LENGTH: f64 = 1.0;

/// Zoom factor per wheel pixel: a typical 100 px notch zooms by about 10%.
pub const WHEEL_ZOOM_RATE: f64 = 0.001;
pub const WHEEL_DELTA_LIMIT: f64 = 300.0;
pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 10.0;

pub const IMAGE_LOAD_ERROR_MESSAGE: &str = "Could not load this image. Try a different file.";

// ===== Enums =====

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineType {
    Reference,
    Measure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolType {
    Select,
    Reference,
    Measure,
    Pan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReferenceMode {
    Scale,
    Angsize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AngSizeCalcMode {
    #[serde(rename = "distance")]
    Distance,
    #[serde(rename = "object-size")]
    ObjectSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompositionMode {
    #[serde(rename = "single")]
    Single,
    #[serde(rename = "side-by-side")]
    SideBySide,
    #[serde(rename = "overlay")]
    Overlay,
}

// ===== Lines =====

/// A reference or measurement line (polyline). Field names serialize to the TS JSON shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScalingLine {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub line_type: LineType,
    pub points: Vec<Point>,
    pub color: String,
    /// Total length of all segments (curve length for more than two points).
    pub pixel_length: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub real_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_label_offset: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_label_offset: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_label_font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_label_font_size: Option<f64>,
}

impl ScalingLine {
    /// Create a line as `handleMouseUp` creates it when releasing a new drawing.
    /// `is_reference` chooses the type, default name, colour and `Reference`/`Measure`.
    /// The pixel length is computed from the points.
    pub fn from_drawn(
        id: impl Into<String>,
        is_reference: bool,
        reference_mode: ReferenceMode,
        measure_line_counter: usize,
        points: Vec<Point>,
    ) -> Self {
        let name = if is_reference {
            match reference_mode {
                ReferenceMode::Angsize => "Panel".to_string(),
                ReferenceMode::Scale => "Reference".to_string(),
            }
        } else {
            match reference_mode {
                ReferenceMode::Angsize => "Object".to_string(),
                ReferenceMode::Scale => format!("Line {}", measure_line_counter),
            }
        };
        let color = if is_reference {
            REFERENCE_COLOR.to_string()
        } else {
            measure_line_color(measure_line_counter).to_string()
        };
        let pixel_length = calculate_total_length(&points);
        Self {
            id: id.into(),
            name,
            line_type: if is_reference {
                LineType::Reference
            } else {
                LineType::Measure
            },
            points,
            color,
            pixel_length,
            real_value: None,
            name_label_offset: None,
            pixel_label_offset: None,
            name_label_font_size: Some(DEFAULT_NAME_LABEL_FONT_SIZE),
            pixel_label_font_size: Some(DEFAULT_PIXEL_LABEL_FONT_SIZE),
        }
    }

    /// Move every point by a delta (line dragging). Length is unchanged.
    pub fn translate(&mut self, delta_x: f64, delta_y: f64) {
        for point in &mut self.points {
            point.x += delta_x;
            point.y += delta_y;
        }
    }

    /// Move one point and recompute the pixel length.
    pub fn set_point(&mut self, index: usize, point: Point) -> bool {
        let Some(slot) = self.points.get_mut(index) else {
            return false;
        };
        *slot = point;
        self.pixel_length = calculate_total_length(&self.points);
        true
    }

    /// Insert a point at the closest segment and recompute the pixel length (`handleAddPoint`).
    pub fn add_point(&mut self, click: Point) {
        let index = closest_segment_insert_index(&self.points, click);
        let index = index.min(self.points.len());
        self.points.insert(index, click);
        self.pixel_length = calculate_total_length(&self.points);
    }

    /// Remove one point when more than two remain, recomputing the pixel length.
    /// Returns `false` (no change) when the line has two or fewer points or the index is out of range.
    pub fn remove_point(&mut self, index: usize) -> bool {
        if self.points.len() <= 2 || index >= self.points.len() {
            return false;
        }
        self.points.remove(index);
        self.pixel_length = calculate_total_length(&self.points);
        true
    }

    pub fn recompute_pixel_length(&mut self) {
        self.pixel_length = calculate_total_length(&self.points);
    }
}

/// Whether a freshly drawn set of points is long enough to become a line (`pixelLength > 1`).
pub fn is_line_drawable(points: &[Point]) -> bool {
    calculate_total_length(points) > MIN_LINE_PIXEL_LENGTH
}

/// Add a drawn line to the list with the same replacement rules as `handleMouseUp`:
/// - a reference line replaces any existing reference line;
/// - in angsize mode, a measurement (object) line replaces any existing measurement line;
/// - in scale mode, a measurement line is appended.
///
/// Returns `true` when the caller must increment `measureLineCounter` (scale mode measurement).
pub fn add_drawn_line(
    lines: &mut Vec<ScalingLine>,
    new_line: ScalingLine,
    reference_mode: ReferenceMode,
) -> bool {
    if new_line.line_type == LineType::Reference {
        lines.retain(|line| line.line_type != LineType::Reference);
        lines.push(new_line);
        false
    } else if reference_mode == ReferenceMode::Angsize {
        lines.retain(|line| line.line_type != LineType::Measure);
        lines.push(new_line);
        false
    } else {
        lines.push(new_line);
        true
    }
}

/// Label font size for the name text, defaulting to 14.
pub fn get_name_label_font_size(line: &ScalingLine) -> f64 {
    line.name_label_font_size
        .unwrap_or(DEFAULT_NAME_LABEL_FONT_SIZE)
}

/// Label font size for the pixel text, defaulting to 12.
pub fn get_pixel_label_font_size(line: &ScalingLine) -> f64 {
    line.pixel_label_font_size
        .unwrap_or(DEFAULT_PIXEL_LABEL_FONT_SIZE)
}

/// Clamp an adjusted font size to `[8, 48]` like `handleAdjustLineLabelFontSize` (NaN propagates).
pub fn adjusted_label_font_size(current: f64, delta: f64) -> f64 {
    let next = current + delta;
    if next.is_nan() {
        f64::NAN
    } else {
        next.clamp(MIN_LABEL_FONT_SIZE, MAX_LABEL_FONT_SIZE)
    }
}

/// Change a line's name label font size (clamped to 8..=48).
pub fn adjust_line_name_font_size(line: &mut ScalingLine, delta: f64) {
    line.name_label_font_size = Some(adjusted_label_font_size(
        get_name_label_font_size(line),
        delta,
    ));
}

/// Change a line's pixel label font size (clamped to 8..=48).
pub fn adjust_line_pixel_font_size(line: &mut ScalingLine, delta: f64) {
    line.pixel_label_font_size = Some(adjusted_label_font_size(
        get_pixel_label_font_size(line),
        delta,
    ));
}

/// Whether a line drag delta is large enough to apply (`|dx| > 1 || |dy| > 1`).
pub fn should_apply_line_drag(delta_x: f64, delta_y: f64) -> bool {
    delta_x.abs() > 1.0 || delta_y.abs() > 1.0
}

// ===== Composition =====

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecondaryImage {
    pub src: String,
    pub size: Size,
    pub opacity: f64,
    pub position: Point,
}

// ===== Brightness and zoom =====

/// Konva `Brighten` filter value for the brightness slider (percentage 25..250, default 100).
pub fn get_brightness_filter_value(brightness: f64) -> f64 {
    (brightness - DEFAULT_IMAGE_BRIGHTNESS) / 100.0
}

/// Fill percentage for the brightness slider track (`((b - 25) / 225) * 100`).
pub fn brightness_slider_fill_percent(brightness: f64) -> f64 {
    ((brightness - MIN_IMAGE_BRIGHTNESS) / (MAX_IMAGE_BRIGHTNESS - MIN_IMAGE_BRIGHTNESS)) * 100.0
}

/// Brightness slider value as an integer percentage in `25..=250` (default 100).
pub fn brightness_percent(brightness: f64) -> i32 {
    if brightness.is_finite() {
        brightness
            .round()
            .clamp(MIN_IMAGE_BRIGHTNESS, MAX_IMAGE_BRIGHTNESS) as i32
    } else {
        DEFAULT_IMAGE_BRIGHTNESS as i32
    }
}

/// Images above 4 megapixels defer brightness reprocessing while the slider is being dragged.
pub const LARGE_BRIGHTNESS_IMAGE_PIXELS: u64 = 4_000_000;

/// Whether an image exceeds the 4 megapixel brightness deferral threshold.
pub fn is_large_brightness_image(width: u32, height: u32) -> bool {
    (width as u64).saturating_mul(height as u64) > LARGE_BRIGHTNESS_IMAGE_PIXELS
}

/// Whether the pixels need reprocessing: only when the integer brightness or image changed, and
/// not while the slider is being dragged on an image above 4 megapixels.
pub fn should_process_brightness(
    cached_percent: Option<i32>,
    next_percent: i32,
    slider_dragging: bool,
    width: u32,
    height: u32,
) -> bool {
    if cached_percent == Some(next_percent) {
        return false;
    }
    !(slider_dragging && is_large_brightness_image(width, height))
}

/// New zoom scale for a wheel event. `delta_mode_line` is true when the browser reports
/// `WheelEvent.DOM_DELTA_LINE` (delta converted by multiplying by 16).
pub fn wheel_zoom_scale(old_scale: f64, delta_y: f64, delta_mode_line: bool) -> f64 {
    let raw_delta = if delta_mode_line {
        delta_y * 16.0
    } else {
        delta_y
    };
    let delta = if raw_delta.is_nan() {
        f64::NAN
    } else {
        raw_delta.clamp(-WHEEL_DELTA_LIMIT, WHEEL_DELTA_LIMIT)
    };
    let next = old_scale * (-delta * WHEEL_ZOOM_RATE).exp();
    if next.is_nan() {
        f64::NAN
    } else {
        next.clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

/// Pan position that keeps the image point under `pointer` fixed while zooming.
pub fn zoom_at_point(pointer: Point, old_position: Point, old_scale: f64, new_scale: f64) -> Point {
    let mouse_point_to = Point {
        x: (pointer.x - old_position.x) / old_scale,
        y: (pointer.y - old_position.y) / old_scale,
    };
    Point {
        x: pointer.x - mouse_point_to.x * new_scale,
        y: pointer.y - mouse_point_to.y * new_scale,
    }
}

/// New zoom scale for a pinch gesture (distance ratio), clamped to `[0.1, 10]`.
pub fn pinch_zoom_scale(old_scale: f64, old_distance: f64, new_distance: f64) -> f64 {
    let next = old_scale * (new_distance / old_distance);
    if next.is_nan() {
        f64::NAN
    } else {
        next.clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

// ===== Legend / export options =====

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegendTheme {
    pub bg: &'static str,
    pub text: &'static str,
    pub name: &'static str,
}

pub const LEGEND_BG_PRESETS: [LegendTheme; 6] = [
    LegendTheme {
        bg: "rgba(0, 0, 0, 0.85)",
        text: "#ffffff",
        name: "Dark",
    },
    LegendTheme {
        bg: "rgba(255, 255, 255, 0.95)",
        text: "#1a1a2e",
        name: "Light",
    },
    LegendTheme {
        bg: "rgba(30, 60, 114, 0.9)",
        text: "#ffffff",
        name: "Blue",
    },
    LegendTheme {
        bg: "rgba(46, 125, 50, 0.9)",
        text: "#ffffff",
        name: "Green",
    },
    LegendTheme {
        bg: "rgba(183, 28, 28, 0.9)",
        text: "#ffffff",
        name: "Red",
    },
    LegendTheme {
        bg: "rgba(74, 20, 140, 0.9)",
        text: "#ffffff",
        name: "Purple",
    },
];

/// Legend size buttons in the export modal.
pub const LEGEND_SIZE_OPTIONS: [f64; 5] = [0.5, 0.75, 1.0, 1.5, 2.0];

pub const DEFAULT_LEGEND_POSITION: Point = Point { x: 20.0, y: 20.0 };

/// Default export options of the image export modal.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    pub legend_position: Point,
    pub legend_scale: f64,
    pub legend_theme: LegendTheme,
    /// Whether to include the second image/frame. The modal initializes this to whether a
    /// secondary image exists (`compositionMode !== 'single' && secondaryImage`).
    pub include_secondary_frame: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            legend_position: DEFAULT_LEGEND_POSITION,
            legend_scale: 1.0,
            legend_theme: LEGEND_BG_PRESETS[0],
            include_secondary_frame: false,
        }
    }
}

// ===== Undo/redo snapshot and tabs =====

/// History entry: the lines and the next measurement line number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryState {
    pub lines: Vec<ScalingLine>,
    pub measure_line_counter: usize,
}

impl HistoryState {
    pub fn new(lines: Vec<ScalingLine>, measure_line_counter: usize) -> Self {
        Self {
            lines,
            measure_line_counter,
        }
    }
}

impl Default for HistoryState {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            measure_line_counter: 1,
        }
    }
}

/// Per-tab document state (history is kept separately with `UndoHistory<HistoryState>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabState {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_src: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_size: Option<Size>,
    pub lines: Vec<ScalingLine>,
    pub measure_line_counter: usize,
    pub reference_input: String,
    pub scale: f64,
    pub position: Point,
    pub composition_mode: CompositionMode,
    pub secondary_image: Option<SecondaryImage>,
    pub active_image_index: u8,
    pub primary_image_offset: Point,
}

/// Random-looking 7-character base36 id (same shape as `Math.random().toString(36).substring(2, 9)`).
pub fn generate_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut value = nanos ^ count.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value ^= value >> 12;
    value ^= value << 25;
    value ^= value >> 27;
    value = value.wrapping_mul(0x2545_f491_4f6c_dd1d);

    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut id = String::with_capacity(7);
    let mut n = value;
    for _ in 0..7 {
        id.push(CHARS[(n % 36) as usize] as char);
        n /= 36;
    }
    id
}

pub const DEFAULT_TAB_NAME: &str = "Image 1";

/// Empty tab with the same defaults as `createEmptyTab`.
pub fn create_empty_tab() -> TabState {
    create_empty_tab_named(DEFAULT_TAB_NAME)
}

/// Empty tab with a custom name.
pub fn create_empty_tab_named(name: &str) -> TabState {
    TabState {
        id: generate_id(),
        name: name.to_string(),
        image_src: None,
        image_size: None,
        lines: Vec::new(),
        measure_line_counter: 1,
        reference_input: String::new(),
        scale: 1.0,
        position: Point::new(0.0, 0.0),
        composition_mode: CompositionMode::Single,
        secondary_image: None,
        active_image_index: 0,
        primary_image_offset: Point::new(0.0, 0.0),
    }
}

/// "Image N" for a new tab, with N chosen so no other tab already has that name.
pub fn next_tab_name(tabs: &[TabState]) -> String {
    let taken: std::collections::HashSet<&str> = tabs.iter().map(|tab| tab.name.as_str()).collect();
    let mut n = tabs.len() + 1;
    loop {
        let candidate = format!("Image {}", n);
        if !taken.contains(candidate.as_str()) {
            return candidate;
        }
        n += 1;
    }
}

/// Name for a renamed tab: trimmed, never empty (the old name is kept), and unique among other tabs.
pub fn unique_tab_name(
    requested: &str,
    tabs: &[TabState],
    tab_id: &str,
    current_name: &str,
) -> String {
    let base = requested.trim();
    if base.is_empty() {
        return current_name.to_string();
    }
    let taken: std::collections::HashSet<&str> = tabs
        .iter()
        .filter(|tab| tab.id != tab_id)
        .map(|tab| tab.name.as_str())
        .collect();
    if !taken.contains(base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{} ({})", base, n);
        if !taken.contains(candidate.as_str()) {
            return candidate;
        }
        n += 1;
    }
}

/// Reset: clear lines but keep the image and composition (web `handleReset`).
pub fn reset_tab_document(tab: &mut TabState) {
    tab.lines.clear();
    tab.measure_line_counter = 1;
    tab.reference_input.clear();
    tab.scale = 1.0;
    tab.position = Point::new(0.0, 0.0);
}

/// Clear: remove the image, lines and composition state (web `handleClear`).
pub fn clear_tab_document(tab: &mut TabState) {
    tab.image_src = None;
    tab.image_size = None;
    tab.lines.clear();
    tab.measure_line_counter = 1;
    tab.reference_input.clear();
    tab.scale = 1.0;
    tab.position = Point::new(0.0, 0.0);
    tab.secondary_image = None;
    tab.composition_mode = CompositionMode::Single;
    tab.active_image_index = 0;
    tab.primary_image_offset = Point::new(0.0, 0.0);
}

// ===== File drop handling =====

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropDecision {
    LoadPrimary,
    AskReplaceOrAdd,
    Reject,
}

/// Whether a dropped file looks like a supported image (image/* MIME or an image extension).
pub fn is_image_drop(name: &str, mime: &str) -> bool {
    if mime.trim().starts_with("image/") {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    match lower.rsplit_once('.') {
        Some((_, ext)) => matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"),
        None => false,
    }
}

/// Drop behavior from the web page: non-images are rejected; an image dropped on a tab that already
/// has a primary image but no second image opens the Replace Current / Add as Second Image dialog;
/// otherwise it replaces the primary image directly.
pub fn drop_file_decision(
    has_image: bool,
    has_secondary: bool,
    is_image: bool,
) -> DropDecision {
    if !is_image {
        DropDecision::Reject
    } else if has_image && !has_secondary {
        DropDecision::AskReplaceOrAdd
    } else {
        DropDecision::LoadPrimary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_colors_cycle_through_the_presets() {
        assert_eq!(measure_line_color(1), "#e74c3c");
        assert_eq!(measure_line_color(2), "#3498db");
        assert_eq!(measure_line_color(10), "#607d8b");
        assert_eq!(measure_line_color(11), "#e74c3c");
        assert_eq!(REFERENCE_COLOR, COLOR_PRESETS[0]);
    }

    #[test]
    fn drawn_line_defaults_match_handle_mouse_up() {
        let points = vec![Point::new(0.0, 0.0), Point::new(3.0, 4.0)];
        let reference = ScalingLine::from_drawn("r", true, ReferenceMode::Scale, 1, points.clone());
        assert_eq!(reference.name, "Reference");
        assert_eq!(reference.line_type, LineType::Reference);
        assert_eq!(reference.color, REFERENCE_COLOR);
        assert_eq!(reference.pixel_length, 5.0);
        assert_eq!(reference.name_label_font_size, Some(14.0));
        assert_eq!(reference.pixel_label_font_size, Some(12.0));

        let measure = ScalingLine::from_drawn("m", false, ReferenceMode::Scale, 2, points.clone());
        assert_eq!(measure.name, "Line 2");
        assert_eq!(measure.line_type, LineType::Measure);
        assert_eq!(measure.color, "#3498db");

        let panel = ScalingLine::from_drawn("p", true, ReferenceMode::Angsize, 1, points.clone());
        assert_eq!(panel.name, "Panel");
        let object = ScalingLine::from_drawn("o", false, ReferenceMode::Angsize, 1, points);
        assert_eq!(object.name, "Object");
    }

    #[test]
    fn line_operations_recompute_length_and_respect_minimum_points() {
        let mut line = ScalingLine::from_drawn(
            "a",
            false,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
        );
        assert!(line.set_point(1, Point::new(10.0, 10.0)));
        assert!((line.pixel_length - (200.0f64).sqrt()).abs() < 1e-12);

        // Add a point near the middle of the segment -> inserted between the endpoints.
        line.add_point(Point::new(5.0, 0.0));
        assert_eq!(line.points.len(), 3);
        assert_eq!(line.points[1], Point::new(5.0, 0.0));

        assert!(line.remove_point(1));
        assert_eq!(line.points.len(), 2);
        // Cannot remove from a 2-point line.
        assert!(!line.remove_point(0));
        assert_eq!(line.points.len(), 2);

        line.translate(5.0, -2.0);
        assert_eq!(line.points[0], Point::new(5.0, -2.0));
        assert_eq!(line.points[1], Point::new(15.0, 8.0));
    }

    #[test]
    fn label_font_sizes_default_and_clamp() {
        let mut line = ScalingLine::from_drawn(
            "a",
            true,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)],
        );
        line.name_label_font_size = None;
        line.pixel_label_font_size = None;
        assert_eq!(get_name_label_font_size(&line), 14.0);
        assert_eq!(get_pixel_label_font_size(&line), 12.0);

        adjust_line_name_font_size(&mut line, 1.0);
        assert_eq!(get_name_label_font_size(&line), 15.0);
        for _ in 0..100 {
            adjust_line_name_font_size(&mut line, 1.0);
        }
        assert_eq!(get_name_label_font_size(&line), 48.0);
        for _ in 0..100 {
            adjust_line_pixel_font_size(&mut line, -1.0);
        }
        assert_eq!(get_pixel_label_font_size(&line), 8.0);
        assert!(adjusted_label_font_size(f64::NAN, 1.0).is_nan());
    }

    #[test]
    fn add_drawn_line_replacement_rules() {
        let make = |id: &str, reference: bool| {
            ScalingLine::from_drawn(
                id,
                reference,
                ReferenceMode::Scale,
                1,
                vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
            )
        };

        let mut lines = vec![make("r1", true), make("m1", false)];
        // Reference replaces the old reference, measurement counter does not increment.
        assert!(!add_drawn_line(
            &mut lines,
            make("r2", true),
            ReferenceMode::Scale
        ));
        assert_eq!(
            lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            vec!["m1", "r2"]
        );

        // Scale measurement appends and increments the counter.
        assert!(add_drawn_line(
            &mut lines,
            make("m2", false),
            ReferenceMode::Scale
        ));
        assert_eq!(lines.len(), 3);

        // Angsize measurement replaces the old measurement.
        let mut ang_lines = vec![make("r1", true), make("m1", false)];
        assert!(!add_drawn_line(
            &mut ang_lines,
            make("o2", false),
            ReferenceMode::Angsize
        ));
        assert_eq!(
            ang_lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            vec!["r1", "o2"]
        );
    }

    #[test]
    fn drawable_line_requires_more_than_one_pixel() {
        assert!(!is_line_drawable(&[
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0)
        ]));
        assert!(is_line_drawable(&[
            Point::new(0.0, 0.0),
            Point::new(1.5, 0.0)
        ]));
        assert!(!is_line_drawable(&[]));
    }

    #[test]
    fn brightness_and_zoom_helpers_match_formulas() {
        assert_eq!(get_brightness_filter_value(100.0), 0.0);
        assert_eq!(get_brightness_filter_value(150.0), 0.5);
        assert_eq!(get_brightness_filter_value(25.0), -0.75);
        assert_eq!(brightness_slider_fill_percent(25.0), 0.0);
        assert_eq!(brightness_slider_fill_percent(250.0), 100.0);

        // A positive wheel delta zooms out; 100 px notch at rate 0.001 gives exp(-0.1).
        let zoomed = wheel_zoom_scale(1.0, 100.0, false);
        assert!((zoomed - (-0.1f64).exp()).abs() < 1e-12);
        // Delta is clamped to +-300.
        assert!((wheel_zoom_scale(1.0, 1000.0, false) - (-0.3f64).exp()).abs() < 1e-12);
        // Line delta mode multiplies by 16.
        assert!((wheel_zoom_scale(1.0, 10.0, true) - (-0.16f64).exp()).abs() < 1e-12);
        // Result is clamped to [0.1, 10] (the per-event delta itself is capped at 300).
        assert_eq!(wheel_zoom_scale(9.0, -300.0, false), 10.0);
        assert_eq!(wheel_zoom_scale(0.1, 300.0, false), 0.1);
        assert_eq!(wheel_zoom_scale(0.12, 1000.0, false), 0.1);

        let pos = zoom_at_point(Point::new(200.0, 100.0), Point::new(0.0, 0.0), 1.0, 2.0);
        assert_eq!(pos, Point::new(-200.0, -100.0));
    }

    #[test]
    fn tab_names_match_rules() {
        let mut a = create_empty_tab_named("Image 1");
        a.id = "a".into();
        let mut b = create_empty_tab_named("Image 2");
        b.id = "b".into();
        let tabs = vec![a, b];
        assert_eq!(next_tab_name(&tabs), "Image 3");

        assert_eq!(unique_tab_name("  Notes  ", &tabs, "a", "Image 1"), "Notes");
        assert_eq!(unique_tab_name("   ", &tabs, "a", "Image 1"), "Image 1");
        assert_eq!(
            unique_tab_name("Image 2", &tabs, "a", "Image 1"),
            "Image 2 (2)"
        );
        // Renaming the same tab keeps its own name rather than colliding with itself.
        assert_eq!(unique_tab_name("Image 2", &tabs, "b", "Image 2"), "Image 2");
    }

    #[test]
    fn empty_tab_defaults() {
        let tab = create_empty_tab();
        assert_eq!(tab.name, "Image 1");
        assert_eq!(tab.id.len(), 7);
        assert_eq!(tab.measure_line_counter, 1);
        assert_eq!(tab.scale, 1.0);
        assert_eq!(tab.position, Point::new(0.0, 0.0));
        assert_eq!(tab.composition_mode, CompositionMode::Single);
        assert_eq!(tab.active_image_index, 0);
    }

    #[test]
    fn reset_and_clear_match_the_web_state() {
        let mut tab = create_empty_tab();
        tab.image_src = Some("image.png".into());
        tab.image_size = Some(Size::new(100.0, 80.0));
        tab.lines.push(ScalingLine::from_drawn(
            "l",
            false,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
        ));
        tab.measure_line_counter = 4;
        tab.reference_input = "2".into();
        tab.scale = 2.5;
        tab.position = Point::new(12.0, 34.0);
        tab.secondary_image = Some(SecondaryImage {
            src: "second.png".into(),
            size: Size::new(50.0, 40.0),
            opacity: 0.5,
            position: Point::new(3.0, 4.0),
        });
        tab.composition_mode = CompositionMode::Overlay;
        tab.active_image_index = 1;
        tab.primary_image_offset = Point::new(5.0, 6.0);

        let mut reset = tab.clone();
        reset_tab_document(&mut reset);
        assert!(reset.lines.is_empty());
        assert_eq!(reset.measure_line_counter, 1);
        assert_eq!(reset.reference_input, "");
        assert_eq!(reset.scale, 1.0);
        assert_eq!(reset.position, Point::new(0.0, 0.0));
        // Reset keeps the image and composition state.
        assert_eq!(reset.image_src, tab.image_src);
        assert_eq!(reset.image_size, tab.image_size);
        assert_eq!(reset.secondary_image, tab.secondary_image);
        assert_eq!(reset.composition_mode, tab.composition_mode);
        assert_eq!(reset.active_image_index, tab.active_image_index);
        assert_eq!(reset.primary_image_offset, tab.primary_image_offset);

        let mut cleared = tab.clone();
        clear_tab_document(&mut cleared);
        assert_eq!(cleared.image_src, None);
        assert_eq!(cleared.image_size, None);
        assert!(cleared.lines.is_empty());
        assert_eq!(cleared.measure_line_counter, 1);
        assert_eq!(cleared.reference_input, "");
        assert_eq!(cleared.scale, 1.0);
        assert_eq!(cleared.position, Point::new(0.0, 0.0));
        assert_eq!(cleared.secondary_image, None);
        assert_eq!(cleared.composition_mode, CompositionMode::Single);
        assert_eq!(cleared.active_image_index, 0);
        assert_eq!(cleared.primary_image_offset, Point::new(0.0, 0.0));
    }

    #[test]
    fn drop_decision_and_image_detection_match_web_rules() {
        assert!(is_image_drop("photo.PNG", ""));
        assert!(is_image_drop("photo.jpeg", "application/octet-stream"));
        assert!(is_image_drop("noextension", "image/webp"));
        assert!(!is_image_drop("notes.txt", "text/plain"));
        assert!(!is_image_drop("png", ""));

        assert_eq!(
            drop_file_decision(false, false, true),
            DropDecision::LoadPrimary
        );
        assert_eq!(
            drop_file_decision(true, false, true),
            DropDecision::AskReplaceOrAdd
        );
        assert_eq!(
            drop_file_decision(true, true, true),
            DropDecision::LoadPrimary
        );
        assert_eq!(
            drop_file_decision(false, false, false),
            DropDecision::Reject
        );
        assert_eq!(
            drop_file_decision(true, true, false),
            DropDecision::Reject
        );
    }

    #[test]
    fn brightness_processing_is_integer_gated_and_deferred_for_large_images() {
        assert_eq!(brightness_percent(100.4), 100);
        assert_eq!(brightness_percent(100.6), 101);
        assert_eq!(brightness_percent(10.0), 25);
        assert_eq!(brightness_percent(999.0), 250);
        assert_eq!(brightness_percent(f64::NAN), 100);

        assert!(!is_large_brightness_image(2000, 2000));
        assert!(is_large_brightness_image(2001, 2000));

        // Same integer value never reprocesses.
        assert!(!should_process_brightness(Some(100), 100, false, 100, 100));
        // New image (cache missing) or new integer value processes when not deferred.
        assert!(should_process_brightness(None, 100, false, 2001, 2000));
        assert!(should_process_brightness(Some(100), 101, false, 2001, 2000));
        // Small image applies while dragging.
        assert!(should_process_brightness(Some(100), 101, true, 2000, 2000));
        // Large image defers while dragging, then applies on release.
        assert!(!should_process_brightness(Some(100), 101, true, 2001, 2000));
        assert!(should_process_brightness(Some(100), 101, false, 2001, 2000));
    }

    #[test]
    fn scaling_line_serializes_to_ts_json_shape() {
        let line = ScalingLine::from_drawn(
            "x",
            true,
            ReferenceMode::Scale,
            1,
            vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
        );
        let json = serde_json::to_value(&line).unwrap();
        assert_eq!(json["type"], "reference");
        assert_eq!(json["pixelLength"], 10.0);
        assert_eq!(json["nameLabelFontSize"], 14.0);
        assert!(json.get("realValue").is_none());
    }
}
