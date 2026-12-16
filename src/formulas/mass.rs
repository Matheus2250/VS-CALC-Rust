//! Mass formulas and material densities (port of `mass.ts`).

/// Common material densities in kg/m^3. Keyed by the same snake_case names as the web app.
pub const MATERIAL_DENSITIES: &[(&str, f64)] = &[
    // Metals
    ("steel", 7850.0),
    ("iron", 7874.0),
    ("aluminum", 2700.0),
    ("copper", 8960.0),
    ("gold", 19300.0),
    ("silver", 10490.0),
    ("titanium", 4506.0),
    ("lead", 11340.0),
    // Construction
    ("concrete", 2400.0),
    ("brick", 1920.0),
    ("glass", 2500.0),
    ("wood_oak", 750.0),
    ("wood_pine", 510.0),
    // Stone
    ("granite", 2750.0),
    ("marble", 2700.0),
    ("limestone", 2600.0),
    ("sandstone", 2300.0),
    ("basalt", 2950.0),
    ("obsidian", 2400.0),
    // Earth materials
    ("soil", 1500.0),
    ("sand", 1600.0),
    ("clay", 1750.0),
    ("gravel", 1800.0),
    ("ice", 917.0),
    // Other
    ("water", 1000.0),
    ("seawater", 1025.0),
    ("air", 1.225),
    ("carbon_fiber", 1600.0),
    ("diamond", 3510.0),
    ("bone", 1900.0),
    ("human_body", 1010.0),
];

pub fn mass_from_volume(volume_m3: f64, density_kg_m3: f64) -> f64 {
    volume_m3 * density_kg_m3
}

pub fn mass_from_volume_cm3(volume_cm3: f64, density_kg_m3: f64) -> f64 {
    let volume_m3 = volume_cm3 / 1e6;
    volume_m3 * density_kg_m3
}

/// Density by material name (lowercase, whitespace -> underscore).
pub fn get_density(material: &str) -> Option<f64> {
    let key = material
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_");
    MATERIAL_DENSITIES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, v)| *v)
}

/// Mass of debris/fragments. Unknown material -> NaN (never a silent default).
pub fn debris_mass(volume_m3: f64, material: &str, hollowness_factor: f64) -> f64 {
    match get_density(material) {
        Some(density) => volume_m3 * density * hollowness_factor,
        None => f64::NAN,
    }
}

pub fn kg_to_tons(kg: f64) -> f64 {
    kg / 1000.0
}

pub fn tons_to_kg(tons: f64) -> f64 {
    tons * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn densities_and_mass() {
        assert_eq!(get_density("water"), Some(1000.0));
        assert_eq!(get_density("steel"), Some(7850.0));
        assert_eq!(get_density("ice"), Some(917.0));
        assert_eq!(get_density("unknown_x"), None);
        assert_eq!(get_density("constructor"), None);
        assert_eq!(get_density("toString"), None);
        assert_eq!(mass_from_volume(1.0, 1000.0), 1000.0);
        assert!((mass_from_volume_cm3(1e6, 1000.0) - 1000.0).abs() < 1e-9);
        assert!((debris_mass(1.0, "water", 1.0) - 1000.0).abs() < 0.5);
        assert!((debris_mass(1.0, "water", 0.5) - 500.0).abs() < 0.5);
        assert!(debris_mass(1.0, "unobtainium", 1.0).is_nan());
        assert_eq!(kg_to_tons(1000.0), 1.0);
        assert_eq!(tons_to_kg(1.0), 1000.0);
    }
}
