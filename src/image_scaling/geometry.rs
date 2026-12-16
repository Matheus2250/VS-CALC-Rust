//! Pure geometry for the image scaling tool: distances, the length of the curve a line is drawn as,
//! axis snapping, the vertical height used by angsize, segment hit testing and viewport fitting.
//! 1:1 port of `src/pages/ImageScaling/utils/geometry.ts` plus the inline geometry from `ImageScaling.tsx`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapAxis {
    Horizontal,
    Vertical,
}

/// A segment snaps to horizontal or vertical when its end is within this many screen pixels of that axis.
pub const SNAP_AXIS_THRESHOLD_SCREEN_PX: f64 = 8.0;

/// JS `Math.min` equivalent (NaN propagates, unlike Rust's `f64::min`).
pub(crate) fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

/// JS `Math.max` equivalent (NaN propagates, unlike Rust's `f64::max`).
pub(crate) fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

pub fn calculate_distance(start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    (dx * dx + dy * dy).sqrt()
}

/// Point on a uniform Catmull-Rom segment between p1 and p2 (the curve Konva draws with tension 0.5).
pub fn get_point_on_catmull_rom(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let t2 = t * t;
    let t3 = t2 * t;

    let f1 = -0.5 * t3 + t2 - 0.5 * t;
    let f2 = 1.5 * t3 - 2.5 * t2 + 1.0;
    let f3 = -1.5 * t3 + 2.0 * t2 + 0.5 * t;
    let f4 = 0.5 * t3 - 0.5 * t2;

    Point {
        x: p0.x * f1 + p1.x * f2 + p2.x * f3 + p3.x * f4,
        y: p0.y * f1 + p1.y * f2 + p2.y * f3 + p3.y * f4,
    }
}

/// Length of the drawn line. Two points are a straight segment; more points are the curve through them.
pub fn calculate_total_length(points: &[Point]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    if points.len() == 2 {
        return calculate_distance(points[0], points[1]);
    }

    let mut total_length = 0.0;
    // Duplicate the first and last points so the curve starts and ends on them.
    let mut curve_points = Vec::with_capacity(points.len() + 2);
    curve_points.push(points[0]);
    curve_points.extend_from_slice(points);
    curve_points.push(*points.last().expect("non-empty"));

    for i in 0..curve_points.len() - 3 {
        let p0 = curve_points[i];
        let p1 = curve_points[i + 1];
        let p2 = curve_points[i + 2];
        let p3 = curve_points[i + 3];

        let mut last_p = get_point_on_catmull_rom(p0, p1, p2, p3, 0.0);

        // Subdivide each segment to approximate its arc length.
        const STEPS: usize = 20;
        for j in 1..=STEPS {
            let t = j as f64 / STEPS as f64;
            let p = get_point_on_catmull_rom(p0, p1, p2, p3, t);
            total_length += calculate_distance(last_p, p);
            last_p = p;
        }
    }

    total_length
}

pub fn get_line_snap_axis(start: Point, end: Point, scale: f64) -> Option<SnapAxis> {
    let axis_threshold = SNAP_AXIS_THRESHOLD_SCREEN_PX / scale.max(0.0001);
    let delta_x = (end.x - start.x).abs();
    let delta_y = (end.y - start.y).abs();

    if delta_y <= axis_threshold && delta_x > axis_threshold {
        return Some(SnapAxis::Horizontal);
    }
    if delta_x <= axis_threshold && delta_y > axis_threshold {
        return Some(SnapAxis::Vertical);
    }
    if delta_x <= axis_threshold && delta_y <= axis_threshold {
        return Some(if delta_x <= delta_y {
            SnapAxis::Vertical
        } else {
            SnapAxis::Horizontal
        });
    }
    None
}

pub fn apply_line_snap(start: Point, end: Point, scale: f64) -> Point {
    match get_line_snap_axis(start, end, scale) {
        Some(SnapAxis::Horizontal) => Point {
            x: end.x,
            y: start.y,
        },
        Some(SnapAxis::Vertical) => Point {
            x: start.x,
            y: end.y,
        },
        None => end,
    }
}

/// Vertical height in pixels: the span between the highest and lowest point.
/// Angsize uses this rather than the drawn length, because a tilted panel is shorter in height than in length.
pub fn get_vertical_extent(points: &[Point]) -> f64 {
    if points.is_empty() {
        return 0.0;
    }
    let mut min_y = points[0].y;
    let mut max_y = points[0].y;
    for point in points {
        if point.y < min_y {
            min_y = point.y;
        }
        if point.y > max_y {
            max_y = point.y;
        }
    }
    max_y - min_y
}

/// Distance from a point to a line segment, clamping the projection to the segment.
/// Zero-length segments return the distance to the segment's start point.
pub fn distance_to_segment(point: Point, start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return calculate_distance(point, start);
    }
    let raw_t = ((point.x - start.x) * dx + (point.y - start.y) * dy) / len_sq;
    // Match JS Math.max(0, Math.min(1, rawT)), including NaN propagation.
    let t = if raw_t.is_nan() {
        f64::NAN
    } else if raw_t < 0.0 {
        0.0
    } else if raw_t > 1.0 {
        1.0
    } else {
        raw_t
    };
    let proj_x = start.x + t * dx;
    let proj_y = start.y + t * dy;
    let ex = point.x - proj_x;
    let ey = point.y - proj_y;
    (ex * ex + ey * ey).sqrt()
}

/// Minimum distance from a point to a sampled polyline. Returns infinity for an empty polyline.
pub fn distance_to_polyline(point: Point, polyline: &[Point]) -> f64 {
    if polyline.is_empty() {
        return f64::INFINITY;
    }
    if polyline.len() == 1 {
        return calculate_distance(point, polyline[0]);
    }
    let mut best = f64::INFINITY;
    for segment in polyline.windows(2) {
        let d = distance_to_segment(point, segment[0], segment[1]);
        if d < best {
            best = d;
        }
    }
    best
}

/// Edge distance in screen pixels where drawing starts auto-panning.
pub const AUTO_PAN_EDGE_SCREEN_PX: f64 = 20.0;
/// Pan speed in screen pixels per second (web: 10 px every 30 ms).
pub const AUTO_PAN_SPEED_PX_PER_SEC: f64 = 10.0 / 0.03;

/// Pan direction on each axis while drawing near a canvas edge (web `handleMouseMove`):
/// 1 on the left/top edge, -1 on the right/bottom edge, 0 otherwise.
pub fn auto_pan_direction(pointer: Point, viewport: Size) -> Point {
    let mut pan_x = 0.0;
    let mut pan_y = 0.0;
    if pointer.x < AUTO_PAN_EDGE_SCREEN_PX {
        pan_x = 1.0;
    } else if pointer.x > viewport.width - AUTO_PAN_EDGE_SCREEN_PX {
        pan_x = -1.0;
    }
    if pointer.y < AUTO_PAN_EDGE_SCREEN_PX {
        pan_y = 1.0;
    } else if pointer.y > viewport.height - AUTO_PAN_EDGE_SCREEN_PX {
        pan_y = -1.0;
    }
    Point {
        x: pan_x,
        y: pan_y,
    }
}

/// Pan movement in screen pixels for a frame of `dt` seconds.
pub fn auto_pan_delta(direction: Point, dt: f64) -> Point {
    if !dt.is_finite() || dt <= 0.0 {
        return Point { x: 0.0, y: 0.0 };
    }
    // Cap a long frame so a resumed window does not jump the view.
    let step = AUTO_PAN_SPEED_PX_PER_SEC * dt.min(0.1);
    Point {
        x: direction.x * step,
        y: direction.y * step,
    }
}

/// Index at which `handleAddPoint` inserts a clicked point: the segment whose projection is closest
/// to the click (zero-length segments are skipped; default insert index is 1).
pub fn closest_segment_insert_index(points: &[Point], click: Point) -> usize {
    let mut insert_index = 1usize;
    let mut min_dist = f64::INFINITY;

    if points.len() >= 2 {
        for i in 0..points.len() - 1 {
            let p1 = points[i];
            let p2 = points[i + 1];
            let dx = p2.x - p1.x;
            let dy = p2.y - p1.y;
            let len_sq = dx * dx + dy * dy;
            if len_sq == 0.0 {
                continue;
            }
            let raw_t = ((click.x - p1.x) * dx + (click.y - p1.y) * dy) / len_sq;
            let t = if raw_t.is_nan() {
                f64::NAN
            } else if raw_t < 0.0 {
                0.0
            } else if raw_t > 1.0 {
                1.0
            } else {
                raw_t
            };
            let proj_x = p1.x + t * dx;
            let proj_y = p1.y + t * dy;
            let dist = ((click.x - proj_x).powi(2) + (click.y - proj_y).powi(2)).sqrt();
            if dist < min_dist {
                min_dist = dist;
                insert_index = i + 1;
            }
        }
    }

    insert_index.min(points.len())
}

/// Result of fitting an image inside a viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitResult {
    pub scale: f64,
    pub position: Point,
}

/// Fit an image into a viewport with the same formula as upload/fit-to-view:
/// `scale = min((vw - 2*pad) / w, (vh - 2*pad) / h, 1)`, centered.
pub fn fit_image_to_viewport(viewport: Size, image: Size, padding: f64) -> FitResult {
    let scale_x = (viewport.width - padding * 2.0) / image.width;
    let scale_y = (viewport.height - padding * 2.0) / image.height;
    let new_scale = js_min(js_min(scale_x, scale_y), 1.0);
    FitResult {
        scale: new_scale,
        position: Point {
            x: (viewport.width - image.width * new_scale) / 2.0,
            y: (viewport.height - image.height * new_scale) / 2.0,
        },
    }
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
    fn distance_measures_the_straight_distance_between_two_points() {
        assert_eq!(
            calculate_distance(Point::new(0.0, 0.0), Point::new(3.0, 4.0)),
            5.0
        );
    }

    #[test]
    fn distance_is_zero_for_the_same_point() {
        assert_eq!(
            calculate_distance(Point::new(7.0, -2.0), Point::new(7.0, -2.0)),
            0.0
        );
    }

    #[test]
    fn catmull_rom_passes_through_control_points() {
        let p0 = Point::new(-10.0, 4.0);
        let p1 = Point::new(0.0, 0.0);
        let p2 = Point::new(10.0, 5.0);
        let p3 = Point::new(20.0, 9.0);

        let start = get_point_on_catmull_rom(p0, p1, p2, p3, 0.0);
        close(start.x, p1.x, 12);
        close(start.y, p1.y, 12);

        let end = get_point_on_catmull_rom(p0, p1, p2, p3, 1.0);
        close(end.x, p2.x, 12);
        close(end.y, p2.y, 12);
    }

    #[test]
    fn total_length_is_zero_with_no_points_or_one_point() {
        assert_eq!(calculate_total_length(&[]), 0.0);
        assert_eq!(calculate_total_length(&[Point::new(5.0, 5.0)]), 0.0);
    }

    #[test]
    fn total_length_uses_the_straight_distance_for_two_points() {
        assert_eq!(
            calculate_total_length(&[Point::new(0.0, 0.0), Point::new(6.0, 8.0)]),
            10.0
        );
    }

    #[test]
    fn total_length_equals_the_span_of_a_monotone_collinear_polyline() {
        let length = calculate_total_length(&[
            Point::new(0.0, 0.0),
            Point::new(5.0, 0.0),
            Point::new(10.0, 0.0),
        ]);
        close(length, 10.0, 6);
    }

    #[test]
    fn total_length_stays_between_straight_distance_and_a_little_over_polyline_length_around_a_corner(
    ) {
        let points = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        let length = calculate_total_length(&points);
        assert!(length >= calculate_distance(points[0], points[2]));
        assert!(length <= 20.5);
        assert!(length > 19.0);
    }

    #[test]
    fn snap_axis_snaps_nearly_horizontal_at_scale_1() {
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(100.0, 3.0), 1.0),
            Some(SnapAxis::Horizontal)
        );
    }

    #[test]
    fn snap_axis_snaps_nearly_vertical_at_scale_1() {
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(3.0, 100.0), 1.0),
            Some(SnapAxis::Vertical)
        );
    }

    #[test]
    fn snap_axis_does_not_snap_a_diagonal_segment() {
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(100.0, 100.0), 1.0),
            None
        );
    }

    #[test]
    fn snap_axis_treats_a_very_short_segment_as_vertical_when_x_is_smaller_horizontal_otherwise() {
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(2.0, 5.0), 1.0),
            Some(SnapAxis::Vertical)
        );
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(5.0, 2.0), 1.0),
            Some(SnapAxis::Horizontal)
        );
    }

    #[test]
    fn snap_axis_shrinks_the_threshold_in_screen_pixels_as_zoom_grows() {
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(100.0, 6.0), 1.0),
            Some(SnapAxis::Horizontal)
        );
        assert_eq!(
            get_line_snap_axis(Point::new(0.0, 0.0), Point::new(100.0, 6.0), 2.0),
            None
        );
    }

    #[test]
    fn apply_snap_keeps_the_start_height_for_a_horizontal_snap() {
        assert_eq!(
            apply_line_snap(Point::new(10.0, 20.0), Point::new(100.0, 23.0), 1.0),
            Point::new(100.0, 20.0)
        );
    }

    #[test]
    fn apply_snap_keeps_the_start_x_for_a_vertical_snap() {
        assert_eq!(
            apply_line_snap(Point::new(10.0, 20.0), Point::new(13.0, 100.0), 1.0),
            Point::new(10.0, 100.0)
        );
    }

    #[test]
    fn apply_snap_returns_the_end_unchanged_when_there_is_no_snap() {
        let end = Point::new(100.0, 150.0);
        assert_eq!(apply_line_snap(Point::new(0.0, 0.0), end, 1.0), end);
    }

    #[test]
    fn vertical_extent_is_zero_with_no_points() {
        assert_eq!(get_vertical_extent(&[]), 0.0);
    }

    #[test]
    fn vertical_extent_is_the_height_difference_of_a_tilted_segment_not_its_length() {
        assert_eq!(
            get_vertical_extent(&[Point::new(0.0, 100.0), Point::new(400.0, 400.0)]),
            300.0
        );
    }

    #[test]
    fn vertical_extent_spans_the_highest_and_lowest_point_of_a_polyline() {
        assert_eq!(
            get_vertical_extent(&[
                Point::new(0.0, 0.0),
                Point::new(5.0, 20.0),
                Point::new(10.0, 5.0),
            ]),
            20.0
        );
    }

    #[test]
    fn distance_to_segment_supports_projection_and_endpoints() {
        let a = Point::new(0.0, 0.0);
        let b = Point::new(10.0, 0.0);
        assert_eq!(distance_to_segment(Point::new(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(Point::new(-4.0, 3.0), a, b), 5.0);
        assert_eq!(distance_to_segment(Point::new(14.0, 3.0), a, b), 5.0);
        assert_eq!(distance_to_segment(Point::new(3.0, 4.0), a, a), 5.0);
    }

    #[test]
    fn closest_segment_insertion_picks_the_nearest_segment_and_skips_zero_length_segments() {
        let points = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        // Click near the second segment (vertical) inserts between index 2 and 3 -> index 3.
        assert_eq!(
            closest_segment_insert_index(&points, Point::new(11.0, 5.0)),
            3
        );
        // Click near the first segment inserts at index 1.
        assert_eq!(
            closest_segment_insert_index(&points, Point::new(3.0, 1.0)),
            1
        );
        // No valid segment: default index 1 clamped to the point count.
        assert_eq!(
            closest_segment_insert_index(
                &[Point::new(0.0, 0.0), Point::new(0.0, 0.0)],
                Point::new(1.0, 1.0)
            ),
            1
        );
        assert_eq!(closest_segment_insert_index(&[], Point::new(1.0, 1.0)), 0);
    }

    #[test]
    fn distance_to_polyline_handles_segments_and_empty() {
        let poly = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        assert_eq!(distance_to_polyline(Point::new(5.0, 3.0), &poly), 3.0);
        assert_eq!(distance_to_polyline(Point::new(12.0, 5.0), &poly), 2.0);
        assert_eq!(
            distance_to_polyline(Point::new(0.0, 0.0), &[]),
            f64::INFINITY
        );
        assert_eq!(
            distance_to_polyline(Point::new(3.0, 4.0), &[Point::new(0.0, 0.0)]),
            5.0
        );
    }

    #[test]
    fn auto_pan_direction_and_delta_match_web_edge_rules() {
        let viewport = Size::new(800.0, 600.0);
        assert_eq!(
            auto_pan_direction(Point::new(10.0, 10.0), viewport),
            Point::new(1.0, 1.0)
        );
        assert_eq!(
            auto_pan_direction(Point::new(795.0, 595.0), viewport),
            Point::new(-1.0, -1.0)
        );
        assert_eq!(
            auto_pan_direction(Point::new(400.0, 19.0), viewport),
            Point::new(0.0, 1.0)
        );
        assert_eq!(
            auto_pan_direction(Point::new(20.0, 300.0), viewport),
            Point::new(0.0, 0.0)
        );
        let delta = auto_pan_delta(Point::new(1.0, 0.0), 0.03);
        assert!((delta.x - 10.0).abs() < 1e-9);
        assert_eq!(delta.y, 0.0);
        assert_eq!(
            auto_pan_delta(Point::new(1.0, 0.0), 0.0),
            Point::new(0.0, 0.0)
        );
        assert_eq!(
            auto_pan_delta(Point::new(1.0, 0.0), f64::NAN),
            Point::new(0.0, 0.0)
        );
    }

    #[test]
    fn fit_image_to_viewport_matches_upload_and_fit_to_view_math() {
        let fit = fit_image_to_viewport(Size::new(800.0, 600.0), Size::new(400.0, 200.0), 40.0);
        assert_eq!(fit.scale, 1.0);
        assert_eq!(fit.position, Point::new(200.0, 200.0));

        let upload = fit_image_to_viewport(Size::new(800.0, 600.0), Size::new(1600.0, 800.0), 0.0);
        assert_eq!(upload.scale, 0.5);
        assert_eq!(upload.position, Point::new(0.0, 100.0));
    }
}
