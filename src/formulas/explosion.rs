//! Explosion yield formulas (port of `explosion.ts`).

#[derive(Debug, Clone, Copy)]
pub struct PressureValue {
    pub name: &'static str,
    pub psi: f64,
    pub bars: f64,
    pub description: &'static str,
}

pub const PRESSURE_VALUES: [PressureValue; 12] = [
    PressureValue {
        name: "Shatter Window Glass (Minimal)",
        psi: 0.15,
        bars: 0.01034214,
        description: "Minimal pressure to shatter window glass",
    },
    PressureValue {
        name: "Window Fragmentation",
        psi: 1.0,
        bars: 0.0689476,
        description: "Violent fragmentation of window glass",
    },
    PressureValue {
        name: "Concrete Brick Failure",
        psi: 2.0,
        bars: 0.137895,
        description: "Minimal for failure of concrete bricks / Destruction of wooden doors",
    },
    PressureValue {
        name: "Residential Collapse",
        psi: 3.0,
        bars: 0.206843,
        description: "Non-reinforced concrete shattered / Residential structures collapse",
    },
    PressureValue {
        name: "Tree Demolition (Start)",
        psi: 3.6,
        bars: 0.248211,
        description: "Trees start being demolished",
    },
    PressureValue {
        name: "Steel Failure",
        psi: 4.0,
        bars: 0.27579,
        description: "Minimal for rupture and failure of steel",
    },
    PressureValue {
        name: "Building Collapse",
        psi: 5.0,
        bars: 0.344738,
        description: "Most buildings collapse",
    },
    PressureValue {
        name: "Wood Building Destruction",
        psi: 6.0,
        bars: 0.413685,
        description: "Complete destruction of wood made buildings",
    },
    PressureValue {
        name: "Tree Destruction (Max)",
        psi: 7.5,
        bars: 0.517107,
        description: "Maximum overpressure for tree destruction",
    },
    PressureValue {
        name: "Total Building Destruction",
        psi: 9.0,
        bars: 0.620528,
        description: "Total destruction of most buildings / Severe damage to reinforced concrete",
    },
    PressureValue {
        name: "Reinforced Concrete Demolition",
        psi: 10.0,
        bars: 0.689476,
        description: "Reinforced concrete buildings are severely damaged or demolished",
    },
    PressureValue {
        name: "Heavily Reinforced Concrete Demolition",
        psi: 20.0,
        bars: 1.37895,
        description: "Severe damage and demolition of heavily reinforced concrete buildings",
    },
];

/// Pressure factor of the ground burst model: ((sqrt(27136*P + 8649)/13568) - 93/13568)^2.
/// Returns NaN for P <= 0.
pub fn ground_burst_bracket(pressure_bars: f64) -> f64 {
    if !(pressure_bars > 0.0 && pressure_bars.is_finite()) {
        return f64::NAN;
    }
    let term1 = (27136.0 * pressure_bars + 8649.0).sqrt();
    let term2 = term1 / 13568.0;
    let term3 = 93.0 / 13568.0;
    (term2 - term3).powi(2)
}

/// Ground burst yield in tons of TNT: W = R^3 * bracket.
pub fn calculate_ground_burst_yield(radius_meters: f64, pressure_bars: f64) -> f64 {
    if !(radius_meters > 0.0 && radius_meters.is_finite()) {
        return f64::NAN;
    }
    let bracket = ground_burst_bracket(pressure_bars);
    radius_meters.powi(3) * bracket
}

/// Radius in meters for a ground burst yield in tons of TNT.
pub fn calculate_ground_burst_radius(yield_tons: f64, pressure_bars: f64) -> f64 {
    if !(yield_tons >= 0.0 && yield_tons.is_finite()) {
        return f64::NAN;
    }
    let bracket = ground_burst_bracket(pressure_bars);
    (yield_tons / bracket).powf(1.0 / 3.0)
}

/// Air burst: yield in kilotons from radius in km: Y = (R / 0.28)^3.
pub fn calculate_air_burst_yield_kilotons(radius_km: f64) -> f64 {
    if !(radius_km >= 0.0 && radius_km.is_finite()) {
        return f64::NAN;
    }
    (radius_km / 0.28).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_values_and_yield() {
        assert_eq!(PRESSURE_VALUES.len(), 12);
        for p in PRESSURE_VALUES {
            assert!(!p.name.is_empty() && p.psi > 0.0 && p.bars > 0.0);
        }
        let small = calculate_ground_burst_yield(10.0, PRESSURE_VALUES[0].bars);
        let large = calculate_ground_burst_yield(100.0, PRESSURE_VALUES[0].bars);
        assert!(small > 0.0);
        assert!(large > small * 100.0);
        let low = calculate_ground_burst_yield(10.0, PRESSURE_VALUES[0].bars);
        let high = calculate_ground_burst_yield(10.0, PRESSURE_VALUES[5].bars);
        assert!(high > low);
        let pressure = PRESSURE_VALUES[0].bars;
        let y = calculate_ground_burst_yield(100.0, pressure);
        assert!((calculate_ground_burst_radius(y, pressure) - 100.0).abs() < 1e-9);
        for (r, p) in [(100.0, 0.0), (100.0, -1.0), (-100.0, 1.0), (f64::NAN, 1.0)] {
            assert!(calculate_ground_burst_yield(r, p).is_nan());
        }
        assert!(calculate_ground_burst_yield(1000.0, 1.0) > 0.0);
        assert!(calculate_ground_burst_radius(1e6, 0.0).is_nan());
        assert!(calculate_ground_burst_radius(-1e6, 1.0).is_nan());
        assert!((calculate_air_burst_yield_kilotons(0.28) - 1.0).abs() < 1e-12);
        assert!(calculate_air_burst_yield_kilotons(-1.0).is_nan());
        assert!(calculate_air_burst_yield_kilotons(f64::NAN).is_nan());
    }
}
