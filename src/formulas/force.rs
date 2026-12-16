//! Force-related formulas (SI units) (port of `force.ts`).

pub const G_STANDARD: f64 = 9.81;

pub fn force_from_mass_acceleration(mass_kg: f64, acceleration_ms2: f64) -> f64 {
    mass_kg * acceleration_ms2
}

#[derive(Debug, Clone, Copy)]
pub struct ForceMass {
    pub kg: f64,
    pub metric_tons: f64,
}

pub fn force_to_mass(force_n: f64) -> ForceMass {
    let kg = force_n / G_STANDARD;
    ForceMass {
        kg,
        metric_tons: kg / 1000.0,
    }
}

pub fn torque_from_force(lever_arm_m: f64, force_n: f64, angle_deg: f64) -> f64 {
    let theta = (angle_deg * std::f64::consts::PI) / 180.0;
    lever_arm_m * force_n * theta.sin()
}

pub fn work_from_force(force_n: f64, distance_m: f64, angle_deg: f64) -> f64 {
    let theta = (angle_deg * std::f64::consts::PI) / 180.0;
    force_n * distance_m * theta.cos()
}

pub const LIFTING_STRENGTH_TIERS: &[(&str, f64, f64)] = &[
    ("Below Average Human", 0.0, 490.5),
    ("Average Human", 490.5, 784.8),
    ("Above Average Human", 784.8, 1177.2),
    ("Athletic Human", 1177.2, 2226.87),
    ("Peak Human", 2226.87, 5348.412),
    ("Class 1", 5348.412, 9810.0),
    ("Class 5", 9810.0, 4.905e4),
    ("Class 10", 4.905e4, 9.81e4),
    ("Class 25", 9.81e4, 2.4525e5),
    ("Class 50", 2.4525e5, 4.905e5),
    ("Class 100", 4.905e5, 9.81e5),
    ("Class K", 9.81e5, 9.81e6),
    ("Class M", 9.81e6, 9.81e9),
    ("Class G", 9.81e9, 9.81e12),
    ("Class T", 9.81e12, 9.81e15),
    ("Class P", 9.81e15, 9.81e18),
    ("Class E", 9.81e18, 9.81e21),
    ("Class Z", 9.81e21, 9.81e24),
    ("Class Y", 9.81e24, 9.81e27),
    ("Pre-Stellar", 9.81e27, 1.962e30),
    ("Stellar", 1.962e30, 3.9e33),
    ("Multi-Stellar", 3.9e33, 1.569e43),
    ("Galactic", 1.569e43, 5.886e44),
    ("Multi-Galactic", 5.886e44, 1.4715e54),
    ("Universal", 1.4715e54, f64::INFINITY),
];

pub fn get_lifting_strength_tier(force_n: f64) -> &'static str {
    for (name, min_n, max_n) in LIFTING_STRENGTH_TIERS {
        if force_n >= *min_n && force_n < *max_n {
            return name;
        }
    }
    "Below Average Human"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_formulas() {
        assert!((force_from_mass_acceleration(10.0, 9.81) - 98.1).abs() < 0.01);
        let m = force_to_mass(9.81);
        assert!((m.kg - 1.0).abs() < 1e-2);
        assert!((m.metric_tons - 0.001).abs() < 1e-4);
        assert!((torque_from_force(1.0, 10.0, 90.0) - 10.0).abs() < 1e-5);
        assert!(torque_from_force(1.0, 10.0, 0.0).abs() < 1e-5);
        assert!((work_from_force(10.0, 2.0, 0.0) - 20.0).abs() < 1e-5);
        assert_eq!(get_lifting_strength_tier(0.0), "Below Average Human");
        assert_eq!(get_lifting_strength_tier(1000.0), "Above Average Human");
        assert_eq!(get_lifting_strength_tier(9810.0), "Class 5");
        assert_eq!(get_lifting_strength_tier(1.962e30), "Stellar");
        assert_eq!(get_lifting_strength_tier(1e60), "Universal");
    }
}
