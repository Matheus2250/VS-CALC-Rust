//! Volume formulas (port of `volume.ts`).

use std::f64::consts::PI;

pub fn sphere(radius_meters: f64) -> f64 {
    (4.0 / 3.0) * PI * radius_meters.powi(3)
}

pub fn cylinder(radius_meters: f64, height_meters: f64) -> f64 {
    PI * radius_meters.powi(2) * height_meters
}

pub fn cone(radius_meters: f64, height_meters: f64) -> f64 {
    (1.0 / 3.0) * PI * radius_meters.powi(2) * height_meters
}

pub fn ellipsoid(a: f64, b: f64, c: f64) -> f64 {
    (4.0 / 3.0) * PI * a * b * c
}

pub fn box_volume(length_meters: f64, width_meters: f64, height_meters: f64) -> f64 {
    length_meters * width_meters * height_meters
}

pub fn cube(side_meters: f64) -> f64 {
    side_meters.powi(3)
}

pub fn hemisphere(radius_meters: f64) -> f64 {
    (2.0 / 3.0) * PI * radius_meters.powi(3)
}

pub fn frustum(top_radius_meters: f64, bottom_radius_meters: f64, height_meters: f64) -> f64 {
    let r1_sq = top_radius_meters.powi(2);
    let r2_sq = bottom_radius_meters.powi(2);
    let r1r2 = top_radius_meters * bottom_radius_meters;
    (1.0 / 3.0) * PI * height_meters * (r1_sq + r1r2 + r2_sq)
}

pub fn hollow_cylinder(
    outer_radius_meters: f64,
    inner_radius_meters: f64,
    height_meters: f64,
) -> f64 {
    if !(inner_radius_meters >= 0.0
        && inner_radius_meters <= outer_radius_meters
        && height_meters >= 0.0)
    {
        return f64::NAN;
    }
    PI * height_meters * (outer_radius_meters.powi(2) - inner_radius_meters.powi(2))
}

pub fn hollow_sphere(outer_radius_meters: f64, inner_radius_meters: f64) -> f64 {
    if !(inner_radius_meters >= 0.0 && inner_radius_meters <= outer_radius_meters) {
        return f64::NAN;
    }
    (4.0 / 3.0) * PI * (outer_radius_meters.powi(3) - inner_radius_meters.powi(3))
}

pub fn m3_to_cm3(volume_m3: f64) -> f64 {
    volume_m3 * 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, digits: i32) {
        let tol = 10f64.powi(-digits);
        assert!((a - b).abs() < tol, "{a} vs {b}");
    }

    #[test]
    fn volumes() {
        close(sphere(1.0), 4.18879, 3);
        assert_eq!(sphere(0.0), 0.0);
        close(cylinder(1.0, 1.0), PI, 3);
        close(cone(1.0, 1.0), PI / 3.0, 3);
        close(ellipsoid(1.0, 1.0, 1.0), 4.18879, 3);
        assert_eq!(box_volume(2.0, 3.0, 4.0), 24.0);
        assert_eq!(cube(3.0), 27.0);
        close(hemisphere(1.0), 2.094, 2);
        close(frustum(1.0, 1.0, 1.0), PI, 3);
        close(hollow_cylinder(2.0, 0.0, 1.0), 4.0 * PI, 3);
        close(hollow_sphere(1.0, 0.0), 4.18879, 3);
        assert_eq!(m3_to_cm3(1.0), 1e6);
        assert_eq!(m3_to_cm3(0.5), 500_000.0);
    }

    #[test]
    fn hollow_validation() {
        assert!(hollow_cylinder(1.0, 2.0, 3.0).is_nan());
        assert!(hollow_sphere(1.0, 2.0).is_nan());
        assert_eq!(hollow_sphere(2.0, 2.0), 0.0);
        assert_eq!(hollow_cylinder(2.0, 2.0, 1.0), 0.0);
        assert!(hollow_sphere(-1.0, -2.0).is_nan());
        assert!(hollow_cylinder(1.0, f64::NAN, 1.0).is_nan());
        assert!(hollow_cylinder(2.0, 1.0, -1.0).is_nan());
    }
}
