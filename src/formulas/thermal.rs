//! Thermal energy by phases: heat solid, melt, heat liquid and vaporize (port of `thermal.ts`).

#[derive(Debug, Clone, Copy)]
pub struct ThermalMeltingInput {
    pub mass_kg: f64,
    pub specific_heat: f64,
    /// Latent heat of fusion in J/kg. None or 0 = no fusion.
    pub latent_fusion: Option<f64>,
    pub start_temp_c: f64,
    pub melting_point_c: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct ThermalMeltingBreakdown {
    pub heat_to_melting: f64,
    pub fusion: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct ThermalVaporizationInput {
    pub mass_kg: f64,
    pub specific_heat: f64,
    pub latent_fusion: Option<f64>,
    pub start_temp_c: f64,
    pub melting_point_c: f64,
    pub boiling_point_c: f64,
    pub latent_vaporization: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct ThermalVaporizationBreakdown {
    pub heat_to_melting: f64,
    pub fusion: f64,
    pub heat_liquid_to_boiling: f64,
    pub vaporization: f64,
    pub total: f64,
}

fn is_non_negative_finite(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

const NAN_MELTING: ThermalMeltingBreakdown = ThermalMeltingBreakdown {
    heat_to_melting: f64::NAN,
    fusion: f64::NAN,
    total: f64::NAN,
};

const NAN_VAPORIZATION: ThermalVaporizationBreakdown = ThermalVaporizationBreakdown {
    heat_to_melting: f64::NAN,
    fusion: f64::NAN,
    heat_liquid_to_boiling: f64::NAN,
    vaporization: f64::NAN,
    total: f64::NAN,
};

pub fn thermal_melting_breakdown(input: &ThermalMeltingInput) -> ThermalMeltingBreakdown {
    let m = input.mass_kg;
    let c = input.specific_heat;
    let t1 = input.start_temp_c;
    let tf = input.melting_point_c;
    let lf = input.latent_fusion.unwrap_or(0.0);
    let valid = is_non_negative_finite(m)
        && is_non_negative_finite(c)
        && is_non_negative_finite(lf)
        && t1.is_finite()
        && tf.is_finite();
    if !valid {
        return NAN_MELTING;
    }
    let below_melting = t1 <= tf;
    let heat_to_melting = if below_melting {
        m * c * (tf - t1)
    } else {
        0.0
    };
    let fusion = if below_melting { m * lf } else { 0.0 };
    ThermalMeltingBreakdown {
        heat_to_melting,
        fusion,
        total: heat_to_melting + fusion,
    }
}

pub fn thermal_vaporization_breakdown(
    input: &ThermalVaporizationInput,
) -> ThermalVaporizationBreakdown {
    let melting = thermal_melting_breakdown(&ThermalMeltingInput {
        mass_kg: input.mass_kg,
        specific_heat: input.specific_heat,
        latent_fusion: input.latent_fusion,
        start_temp_c: input.start_temp_c,
        melting_point_c: input.melting_point_c,
    });
    let m = input.mass_kg;
    let c = input.specific_heat;
    let t1 = input.start_temp_c;
    let tf = input.melting_point_c;
    let tb = input.boiling_point_c;
    let lv = input.latent_vaporization;
    if melting.total.is_nan() || !tb.is_finite() || !is_non_negative_finite(lv) {
        return NAN_VAPORIZATION;
    }
    let liquid_start = t1.max(tf);
    let heat_liquid_to_boiling = if liquid_start < tb {
        m * c * (tb - liquid_start)
    } else {
        0.0
    };
    let vaporization = if t1 <= tb { m * lv } else { 0.0 };
    ThermalVaporizationBreakdown {
        heat_to_melting: melting.heat_to_melting,
        fusion: melting.fusion,
        heat_liquid_to_boiling,
        vaporization,
        total: melting.total + heat_liquid_to_boiling + vaporization,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water(start: f64) -> ThermalVaporizationInput {
        ThermalVaporizationInput {
            mass_kg: 1.0,
            specific_heat: 4186.0,
            latent_fusion: Some(334000.0),
            latent_vaporization: 2.26e6,
            melting_point_c: 0.0,
            boiling_point_c: 100.0,
            start_temp_c: start,
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }

    #[test]
    fn vaporization_contract() {
        let b = thermal_vaporization_breakdown(&water(50.0));
        assert_eq!(b.heat_to_melting, 0.0);
        assert_eq!(b.fusion, 0.0);
        close(b.heat_liquid_to_boiling, 4186.0 * 50.0);
        close(b.vaporization, 2.26e6);
        close(b.total, 2469300.0);

        let b = thermal_vaporization_breakdown(&water(-10.0));
        close(b.heat_to_melting, 4186.0 * 10.0);
        close(b.fusion, 334000.0);
        close(b.heat_liquid_to_boiling, 4186.0 * 100.0);
        close(b.total, 41860.0 + 334000.0 + 418600.0 + 2.26e6);

        let b = thermal_vaporization_breakdown(&water(0.0));
        close(b.fusion, 334000.0);
        close(b.heat_liquid_to_boiling, 418600.0);
        close(b.total, 334000.0 + 418600.0 + 2.26e6);

        assert_eq!(thermal_vaporization_breakdown(&water(120.0)).total, 0.0);
        let b = thermal_vaporization_breakdown(&water(100.0));
        close(b.vaporization, 2.26e6);
        close(b.total, 2.26e6);
        let mut w = water(-10.0);
        w.latent_fusion = None;
        assert_eq!(thermal_vaporization_breakdown(&w).fusion, 0.0);
        let mut w = water(f64::NAN);
        assert!(thermal_vaporization_breakdown(&w).total.is_nan());
        w = water(20.0);
        w.mass_kg = -1.0;
        assert!(thermal_vaporization_breakdown(&w).total.is_nan());
        w = water(20.0);
        w.specific_heat = -4186.0;
        assert!(thermal_vaporization_breakdown(&w).total.is_nan());
    }

    #[test]
    fn melting_contract() {
        let b = thermal_melting_breakdown(&ThermalMeltingInput {
            mass_kg: 1.0,
            specific_heat: 4186.0,
            latent_fusion: Some(334000.0),
            start_temp_c: 50.0,
            melting_point_c: 0.0,
        });
        assert_eq!(b.fusion, 0.0);
        assert_eq!(b.total, 0.0);
        let b = thermal_melting_breakdown(&ThermalMeltingInput {
            mass_kg: 2.0,
            specific_heat: 2090.0,
            latent_fusion: Some(334000.0),
            start_temp_c: -10.0,
            melting_point_c: 0.0,
        });
        close(b.heat_to_melting, 2.0 * 2090.0 * 10.0);
        close(b.fusion, 2.0 * 334000.0);
        close(b.total, 41800.0 + 668000.0);
    }
}
