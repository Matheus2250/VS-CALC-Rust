//! Destruction values and VS Battles Wiki Attack Potency tiers (port of `destruction.ts`).

/// Basic destruction values in J/cc (Rock/General - default).
pub const BASIC_DESTRUCTION_VALUES: &[(&str, f64)] = &[
    ("fragmentation", 8.0),
    ("violent_fragmentation", 69.0),
    ("pulverization", 214.0),
    ("melting", 6174.5),
    ("vaporization", 25700.0),
    ("atomization", 30852.2),
    ("subatomic", 5.403e13),
];

/// Material-specific destruction values in J/cc (VS Battles Wiki table).
pub const MATERIAL_DESTRUCTION_VALUES: &[(&str, f64)] = &[
    // Concrete
    ("concrete_fragmentation", 6.0),
    ("concrete_violent_fragmentation", 17.0),
    ("concrete_pulverization", 40.0),
    ("concrete_melting", 4814.5),
    ("concrete_vaporization", 5304.0),
    // Steel
    ("steel_fragmentation", 208.0),
    ("steel_violent_fragmentation", 568.5),
    ("steel_pulverization", 1000.0),
    ("steel_melting", 6916.07),
    ("steel_vaporization", 59944.88),
    // Rock/Stone (General)
    ("rock_fragmentation", 8.0),
    ("rock_violent_fragmentation", 69.0),
    ("rock_pulverization", 214.0),
    ("rock_melting", 6174.5),
    ("rock_vaporization", 25700.0),
    // Granite
    ("granite_fragmentation", 14.0),
    ("granite_violent_fragmentation", 103.42),
    ("granite_pulverization", 203.25),
    ("granite_melting", 3142.935),
    ("granite_vaporization", 27050.0),
    // Glass
    ("glass_pulverization", 1000.0),
    ("glass_melting", 935.83),
    // Wood (White Oak - default)
    ("wood_fragmentation", 7.3774),
    ("wood_violent_fragmentation", 13.7895),
    ("wood_pulverization", 51.297),
    ("wood_kindling", 107.1031),
    // Ice (near 0 C)
    ("ice_fragmentation", 0.5271),
    ("ice_violent_fragmentation", 0.825),
    ("ice_pulverization", 4.3919),
    ("ice_melting", 306.0529),
    // Iron
    ("iron_fragmentation", 20.0),
    ("iron_violent_fragmentation", 42.43),
    ("iron_pulverization", 90.0),
    ("iron_melting", 7312.54),
    ("iron_vaporization", 60915.7),
    // Titanium
    ("titanium_fragmentation", 550.0),
    ("titanium_violent_fragmentation", 760.0),
    ("titanium_pulverization", 970.0),
    ("titanium_melting", 5623.05),
    ("titanium_vaporization", 49097.7),
    // Aluminum
    ("aluminum_fragmentation", 48.75),
    ("aluminum_violent_fragmentation", 234.0),
    ("aluminum_pulverization", 280.0),
    ("aluminum_melting", 2633.63),
    ("aluminum_vaporization", 35190.2),
    // Gold
    ("gold_fragmentation", 50.0),
    ("gold_violent_fragmentation", 132.0),
    ("gold_pulverization", 205.0),
    ("gold_melting", 3826.54),
    ("gold_vaporization", 39486.35),
    // Silver
    ("silver_fragmentation", 65.0),
    ("silver_violent_fragmentation", 204.0),
    ("silver_pulverization", 300.0),
    ("silver_melting", 3420.53),
    ("silver_vaporization", 31177.58),
    // Copper
    ("copper_fragmentation", 172.37),
    ("copper_violent_fragmentation", 217.1),
    ("copper_pulverization", 330.0),
    ("copper_melting", 5514.58),
    ("copper_vaporization", 52455.62),
    // Human Body
    ("human_fragmentation", 4.4),
    ("human_violent_fragmentation", 7.533),
    ("human_pulverization", 12.9),
    ("human_vaporization", 4638.75),
    // Bone
    ("bone_fragmentation", 51.6),
    ("bone_violent_fragmentation", 67.5),
    ("bone_pulverization", 170.0),
    ("bone_melting", 4763.49),
    // Water
    ("water_vaporization", 2575.0),
    // Diamond
    ("diamond_pulverization", 110000.0),
    ("diamond_vaporization", 215767.74),
    // Reinforced Concrete
    ("reinforced_concrete_fragmentation", 13.8),
    ("reinforced_concrete_violent_fragmentation", 26.0),
    ("reinforced_concrete_pulverization", 99.0),
    // Red Brick
    ("brick_fragmentation", 0.51),
    ("brick_violent_fragmentation", 2.81),
    ("brick_pulverization", 19.28),
    ("brick_melting", 2052.975),
    // Soil
    ("soil_fragmentation", 0.15),
    ("soil_violent_fragmentation", 0.2),
    ("soil_pulverization", 0.4),
    // Sand
    ("sand_fragmentation", 0.0963),
    ("sand_violent_fragmentation", 0.17236),
    ("sand_pulverization", 1.0),
    ("sand_melting", 2041.37),
];

pub fn basic_destruction_value(key: &str) -> Option<f64> {
    BASIC_DESTRUCTION_VALUES
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

pub fn material_destruction_value(key: &str) -> Option<f64> {
    MATERIAL_DESTRUCTION_VALUES
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

pub fn destruction_energy(volume_cm3: f64, joules_per_cm3: f64) -> f64 {
    volume_cm3 * joules_per_cm3
}

pub fn destruction_energy_from_m3(volume_m3: f64, joules_per_cm3: f64) -> f64 {
    let volume_cm3 = volume_m3 * 1e6;
    volume_cm3 * joules_per_cm3
}

#[derive(Debug, Clone, Copy)]
pub struct ApTier {
    pub name: &'static str,
    pub tier: &'static str,
    pub low: f64,
    pub high: f64,
}

/// AP (Attack Potency) tier data based on VS Battles Wiki (joules).
pub const AP_TIERS: &[ApTier] = &[
    ApTier {
        name: "Below Average Human",
        tier: "10-C",
        low: 0.0,
        high: 60.0,
    },
    ApTier {
        name: "Human",
        tier: "10-B",
        low: 60.0,
        high: 106.0,
    },
    ApTier {
        name: "Athlete",
        tier: "10-A",
        low: 106.0,
        high: 300.0,
    },
    ApTier {
        name: "Street",
        tier: "9-C",
        low: 300.0,
        high: 1.5e4,
    },
    ApTier {
        name: "Wall",
        tier: "9-B",
        low: 1.5e4,
        high: 2.092e7,
    },
    ApTier {
        name: "Small Building",
        tier: "9-A",
        low: 2.092e7,
        high: 1.046e9,
    },
    ApTier {
        name: "Building",
        tier: "8-C",
        low: 1.046e9,
        high: 8.368e9,
    },
    ApTier {
        name: "Large Building",
        tier: "High 8-C",
        low: 8.368e9,
        high: 4.6024e10,
    },
    ApTier {
        name: "City Block",
        tier: "8-B",
        low: 4.6024e10,
        high: 4.184e11,
    },
    ApTier {
        name: "Multi-City Block",
        tier: "8-A",
        low: 4.184e11,
        high: 4.184e12,
    },
    ApTier {
        name: "Small Town",
        tier: "Low 7-C",
        low: 4.184e12,
        high: 2.42672e13,
    },
    ApTier {
        name: "Town",
        tier: "7-C",
        low: 2.42672e13,
        high: 4.184e14,
    },
    ApTier {
        name: "Large Town",
        tier: "High 7-C",
        low: 4.184e14,
        high: 4.184e15,
    },
    ApTier {
        name: "Small City",
        tier: "Low 7-B",
        low: 4.184e15,
        high: 2.63592e16,
    },
    ApTier {
        name: "City",
        tier: "7-B",
        low: 2.63592e16,
        high: 4.184e17,
    },
    ApTier {
        name: "Mountain",
        tier: "7-A",
        low: 4.184e17,
        high: 4.184e18,
    },
    ApTier {
        name: "Large Mountain",
        tier: "High 7-A",
        low: 4.184e18,
        high: 1.79912e19,
    },
    ApTier {
        name: "Island",
        tier: "6-C",
        low: 1.79912e19,
        high: 4.184e20,
    },
    ApTier {
        name: "Large Island",
        tier: "High 6-C",
        low: 4.184e20,
        high: 4.184e21,
    },
    ApTier {
        name: "Small Country",
        tier: "Low 6-B",
        low: 4.184e21,
        high: 2.9288e22,
    },
    ApTier {
        name: "Country",
        tier: "6-B",
        low: 2.9288e22,
        high: 4.184e23,
    },
    ApTier {
        name: "Large Country",
        tier: "High 6-B",
        low: 4.184e23,
        high: 3.17984e24,
    },
    ApTier {
        name: "Continent",
        tier: "6-A",
        low: 3.17984e24,
        high: 1.855604e25,
    },
    ApTier {
        name: "Multi-Continent",
        tier: "High 6-A",
        low: 1.855604e25,
        high: 1.24e29,
    },
    ApTier {
        name: "Moon",
        tier: "5-C",
        low: 1.24e29,
        high: 1.81e30,
    },
    ApTier {
        name: "Small Planet",
        tier: "Low 5-B",
        low: 1.81e30,
        high: 2.487e32,
    },
    ApTier {
        name: "Planet",
        tier: "5-B",
        low: 2.487e32,
        high: 1.59e34,
    },
    ApTier {
        name: "Large Planet",
        tier: "5-A",
        low: 1.59e34,
        high: 6.906e37,
    },
    ApTier {
        name: "Brown Dwarf",
        tier: "High 5-A",
        low: 6.906e37,
        high: 3.139e40,
    },
    ApTier {
        name: "Small Star",
        tier: "Low 4-C",
        low: 3.139e40,
        high: 5.693e41,
    },
    ApTier {
        name: "Star",
        tier: "4-C",
        low: 5.693e41,
        high: 3.182e42,
    },
    ApTier {
        name: "Large Star",
        tier: "High 4-C",
        low: 3.182e42,
        high: 2.923e45,
    },
    ApTier {
        name: "Solar System",
        tier: "4-B",
        low: 2.923e45,
        high: 2.008e57,
    },
    ApTier {
        name: "Multi-Solar System",
        tier: "4-A",
        low: 2.008e57,
        high: 1.053e66,
    },
    ApTier {
        name: "Galaxy",
        tier: "3-C",
        low: 1.053e66,
        high: 8.593e68,
    },
    ApTier {
        name: "Multi-Galaxy",
        tier: "3-B",
        low: 8.593e68,
        high: 2.825e92,
    },
    ApTier {
        name: "Universe",
        tier: "3-A",
        low: 2.825e92,
        high: f64::INFINITY,
    },
];

/// VS Battles Wiki tier from energy in joules. Values above the arithmetic mean get "+".
pub fn get_tier_from_joules(joules: f64) -> Option<String> {
    if !joules.is_finite() || joules < 0.0 {
        return None;
    }
    for tier in AP_TIERS {
        if joules >= tier.low && joules < tier.high {
            let mean = (tier.low + tier.high) / 2.0;
            let plus = if joules > mean { "+" } else { "" };
            return Some(format!("{}{} ({}{})", tier.name, plus, tier.tier, plus));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_and_material_values() {
        assert_eq!(basic_destruction_value("fragmentation"), Some(8.0));
        assert_eq!(basic_destruction_value("violent_fragmentation"), Some(69.0));
        assert_eq!(basic_destruction_value("pulverization"), Some(214.0));
        assert_eq!(basic_destruction_value("vaporization"), Some(25700.0));
        assert_eq!(
            material_destruction_value("concrete_fragmentation"),
            Some(6.0)
        );
        assert_eq!(
            material_destruction_value("concrete_violent_fragmentation"),
            Some(17.0)
        );
        assert_eq!(
            material_destruction_value("concrete_pulverization"),
            Some(40.0)
        );
        assert_eq!(
            material_destruction_value("steel_fragmentation"),
            Some(208.0)
        );
        assert_eq!(
            material_destruction_value("steel_pulverization"),
            Some(1000.0)
        );
    }

    #[test]
    fn energy_formulas() {
        assert_eq!(destruction_energy(10.0, 8.0), 80.0);
        assert_eq!(destruction_energy(0.0, 100.0), 0.0);
        assert_eq!(destruction_energy_from_m3(1.0, 8.0), 8_000_000.0);
        assert_eq!(destruction_energy_from_m3(2.0, 10.0), 20_000_000.0);
    }

    #[test]
    fn tiers() {
        assert!(get_tier_from_joules(0.0).unwrap().contains("10-C"));
        let t = get_tier_from_joules(100.0).unwrap();
        assert!(t.contains("10-B") && t.contains("Human"));
        assert!(get_tier_from_joules(0.25 * 4.184e9)
            .unwrap()
            .contains("8-C"));
        assert!(get_tier_from_joules(1e100).unwrap().contains("3-A"));
        assert!(get_tier_from_joules(3e4).unwrap().contains("Wall"));
        assert_eq!(get_tier_from_joules(f64::NAN), None);
        assert_eq!(get_tier_from_joules(-1.0), None);
        assert_eq!(get_tier_from_joules(f64::INFINITY), None);
        assert_eq!(get_tier_from_joules(f64::NEG_INFINITY), None);
        assert_eq!(
            get_tier_from_joules(0.0).as_deref(),
            Some("Below Average Human (10-C)")
        );
        assert_eq!(AP_TIERS.len(), 37);
        assert_eq!(AP_TIERS[0].tier, "10-C");
        assert_eq!(AP_TIERS[AP_TIERS.len() - 1].tier, "3-A");
        for i in 1..AP_TIERS.len() {
            assert_eq!(AP_TIERS[i].low, AP_TIERS[i - 1].high);
        }
        for tier in AP_TIERS {
            assert_eq!(
                get_tier_from_joules(tier.low),
                Some(format!("{} ({})", tier.name, tier.tier))
            );
        }
    }
}
