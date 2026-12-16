//! Pixel scaling / Angular Size (Angsizing) formulas (port of `pixelScaling.ts`).
//! Assumes 70 deg human field of view (35 deg to each side).

pub fn ang_size_distance(
    object_size: f64,
    object_height_px: f64,
    panel_height_px: f64,
    fov_degrees: f64,
) -> f64 {
    let half_fov_radians = (fov_degrees / 2.0) * std::f64::consts::PI / 180.0;
    (object_size * panel_height_px) / (object_height_px * 2.0 * half_fov_radians.tan())
}

pub fn ang_size_distance_default(
    object_size: f64,
    object_height_px: f64,
    panel_height_px: f64,
) -> f64 {
    ang_size_distance(object_size, object_height_px, panel_height_px, 70.0)
}

pub fn ang_size_object(
    distance: f64,
    object_height_px: f64,
    panel_height_px: f64,
    fov_degrees: f64,
) -> f64 {
    let half_fov_radians = (fov_degrees / 2.0) * std::f64::consts::PI / 180.0;
    2.0 * half_fov_radians.tan() * distance * object_height_px / panel_height_px
}

pub fn ang_size_object_default(distance: f64, object_height_px: f64, panel_height_px: f64) -> f64 {
    ang_size_object(distance, object_height_px, panel_height_px, 70.0)
}

pub fn calculate_viewing_angle(
    object_height_px: f64,
    panel_height_px: f64,
    fov_degrees: f64,
) -> f64 {
    let half_fov_radians = (fov_degrees / 2.0) * std::f64::consts::PI / 180.0;
    let angle_radians =
        2.0 * (half_fov_radians.tan() * (object_height_px / panel_height_px)).atan();
    angle_radians * 180.0 / std::f64::consts::PI
}

pub fn calculate_viewing_angle_default(object_height_px: f64, panel_height_px: f64) -> f64 {
    calculate_viewing_angle(object_height_px, panel_height_px, 70.0)
}

pub fn pixels_per_meter(reference_pixels: f64, reference_meters: f64) -> f64 {
    reference_pixels / reference_meters
}

pub fn pixels_to_meters(pixels: f64, px_per_meter: f64) -> f64 {
    pixels / px_per_meter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angsize_contract() {
        assert!(ang_size_distance_default(1.75, 100.0, 1080.0) > 0.0);
        assert!(
            ang_size_distance_default(1.75, 50.0, 1080.0)
                > ang_size_distance_default(1.75, 500.0, 1080.0)
        );
        assert!(ang_size_object_default(10.0, 100.0, 1080.0) > 0.0);
        let angle = calculate_viewing_angle_default(100.0, 1080.0);
        assert!(angle > 0.0 && angle < 90.0);
        assert_eq!(pixels_per_meter(100.0, 2.0), 50.0);
        assert_eq!(pixels_to_meters(100.0, 50.0), 2.0);
    }
}
