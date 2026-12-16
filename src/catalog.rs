//! Calculator catalog, home groups and search.
//! Ports `src/lib/calculatorCatalog.ts` and the `calculatorGroups` data from `src/pages/Home.tsx`.

#[derive(Debug, Clone, Copy)]
pub struct CalculatorCatalogItem {
    pub path: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    pub keywords: &'static [&'static str],
}

pub const CALCULATOR_CATALOG: &[CalculatorCatalogItem] = &[
    CalculatorCatalogItem {
        path: "/pixelscaling",
        title: "Pixel Scaling",
        group: "Scaling",
        keywords: &["pixel", "fov", "angsize", "height", "distance"],
    },
    CalculatorCatalogItem {
        path: "/imagescaling",
        title: "Image Scaling",
        group: "Scaling",
        keywords: &["image", "measure", "line", "scale"],
    },
    CalculatorCatalogItem {
        path: "/volume",
        title: "Volume",
        group: "Scaling",
        keywords: &["radius", "height", "length", "width", "sphere", "cylinder"],
    },
    CalculatorCatalogItem {
        path: "/mass",
        title: "Mass",
        group: "Scaling",
        keywords: &["density", "volume", "weight"],
    },
    CalculatorCatalogItem {
        path: "/energy",
        title: "Mass, Kinetic & Potential",
        group: "Energy",
        keywords: &[
            "mass",
            "mass energy",
            "emc2",
            "joule",
            "velocity",
            "height",
            "rotational",
        ],
    },
    CalculatorCatalogItem {
        path: "/thermal",
        title: "Thermal Energy",
        group: "Energy",
        keywords: &["heat", "temperature", "specific heat", "latent"],
    },
    CalculatorCatalogItem {
        path: "/explosion",
        title: "Explosion Yield",
        group: "Energy",
        keywords: &["blast", "radius", "pressure", "yield"],
    },
    CalculatorCatalogItem {
        path: "/destruction",
        title: "Destruction Values",
        group: "Destruction",
        keywords: &["material", "atomization", "pulverization"],
    },
    CalculatorCatalogItem {
        path: "/earthquake",
        title: "Earthquake",
        group: "Destruction",
        keywords: &["magnitude", "richter", "distance"],
    },
    CalculatorCatalogItem {
        path: "/storm",
        title: "Storm / Clouds",
        group: "Destruction",
        keywords: &["cloud", "cape", "density", "storm"],
    },
    CalculatorCatalogItem {
        path: "/kinetic",
        title: "Meteor Impact",
        group: "Destruction",
        keywords: &["meteor", "impact", "entry", "angle"],
    },
    CalculatorCatalogItem {
        path: "/gbe",
        title: "GBE",
        group: "Destruction",
        keywords: &["gravitational binding energy", "planet", "radius"],
    },
    CalculatorCatalogItem {
        path: "/black-hole",
        title: "Black Hole",
        group: "Destruction",
        keywords: &["schwarzschild", "event horizon", "mass"],
    },
    CalculatorCatalogItem {
        path: "/speed",
        title: "Speed",
        group: "Physics",
        keywords: &["velocity", "distance", "time", "projectile"],
    },
    CalculatorCatalogItem {
        path: "/force",
        title: "Force",
        group: "Physics",
        keywords: &["force", "torque", "work", "lifting strength"],
    },
    CalculatorCatalogItem {
        path: "/inverse-square",
        title: "Inverse Square",
        group: "Physics",
        keywords: &["energy", "distance", "area"],
    },
    CalculatorCatalogItem {
        path: "/conversions",
        title: "Conversions",
        group: "Physics",
        keywords: &["convert", "unit", "energy units", "speed units"],
    },
];

/// Strip accents and lowercase (rough equivalent of `.normalize('NFD').replace(diacritics, '')`).
pub fn normalize_for_search(value: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    value
        .to_lowercase()
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect()
}

/// Minimum query length before the header search runs live post/author queries.
pub const GLOBAL_SEARCH_MIN_LENGTH: usize = 2;

/// Debounce delay before the header search queries public posts/calcs.
pub const GLOBAL_SEARCH_DEBOUNCE_MS: u64 = 300;

/// Whether the header search should show its results panel for `query`.
pub fn global_search_visible(query: &str) -> bool {
    query.trim().chars().count() >= GLOBAL_SEARCH_MIN_LENGTH
}

/// Header/catalog search (max 5 results), matching every whitespace-separated term.
pub fn search_calculator_catalog(query: &str) -> Vec<&'static CalculatorCatalogItem> {
    let terms: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    CALCULATOR_CATALOG
        .iter()
        .filter(|item| {
            let mut haystack = format!("{} {}", item.title, item.group).to_lowercase();
            for kw in item.keywords {
                haystack.push(' ');
                haystack.push_str(kw);
            }
            terms.iter().all(|t| haystack.contains(t))
        })
        .take(5)
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct HomeCalculatorItem {
    pub path: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub inputs: &'static [&'static str],
    pub keywords: &'static [&'static str],
}

#[derive(Debug, Clone, Copy)]
pub struct HomeCalculatorGroup {
    pub title: &'static str,
    pub items: &'static [HomeCalculatorItem],
}

pub const HOME_GROUPS: &[HomeCalculatorGroup] = &[
    HomeCalculatorGroup {
        title: "Energy",
        items: &[
            HomeCalculatorItem {
                path: "/energy",
                title: "Mass, Kinetic & Potential",
                description: "From mass and speed, height or E = mc²",
                inputs: &[
                    "Mass",
                    "Velocity",
                    "Height",
                    "Moment of Inertia",
                    "Angular Velocity",
                    "r1",
                    "r2",
                ],
                keywords: &[
                    "energia",
                    "massa",
                    "mass",
                    "mass energy",
                    "emc2",
                    "velocity",
                    "rotational",
                ],
            },
            HomeCalculatorItem {
                path: "/thermal",
                title: "Thermal Energy",
                description: "Heating, melting and vaporizing",
                inputs: &["Mass", "Temperature Change", "Specific Heat", "Latent Heat"],
                keywords: &["thermal", "calor", "massa", "mass", "temperatura"],
            },
            HomeCalculatorItem {
                path: "/explosion",
                title: "Explosion Yield",
                description: "Blast radius to tons of TNT",
                inputs: &["Radius", "Distance", "Pressure"],
                keywords: &["explosion", "yield", "raio", "distancia"],
            },
        ],
    },
    HomeCalculatorGroup {
        title: "Destruction",
        items: &[
            HomeCalculatorItem {
                path: "/destruction",
                title: "Destruction Values",
                description: "Fragmentation to vaporization by material",
                inputs: &["Material", "Volume", "Destruction Type"],
                keywords: &["destruction", "material", "atomization", "subatomic"],
            },
            HomeCalculatorItem {
                path: "/earthquake",
                title: "Earthquake",
                description: "Richter magnitude to joules",
                inputs: &["Magnitude", "Distance"],
                keywords: &["quake", "richter", "magnitude", "distance"],
            },
            HomeCalculatorItem {
                path: "/storm",
                title: "Storm / Clouds",
                description: "CAPE and condensation energy",
                inputs: &["Cloud Area", "Cloud Height", "CAPE", "Density"],
                keywords: &["storm", "cloud", "nuvem", "cape", "densidade"],
            },
            HomeCalculatorItem {
                path: "/kinetic",
                title: "Meteor Impact",
                description: "Impacts with atmospheric entry",
                inputs: &["Mass", "Velocity", "Radius", "Density", "Entry Angle"],
                keywords: &["meteor", "impact", "massa", "mass", "velocidade"],
            },
            HomeCalculatorItem {
                path: "/gbe",
                title: "GBE",
                description: "Gravitational binding energy of planets and stars",
                inputs: &["Planet Mass", "Planet Radius", "Density Model"],
                keywords: &["gravitational binding energy", "planet", "massa", "raio"],
            },
            HomeCalculatorItem {
                path: "/black-hole",
                title: "Black Hole",
                description: "Mass and energy from the event horizon",
                inputs: &["Event Horizon Radius"],
                keywords: &[
                    "black hole",
                    "schwarzschild",
                    "event horizon",
                    "mass",
                    "raio",
                ],
            },
        ],
    },
    HomeCalculatorGroup {
        title: "Scaling",
        items: &[
            HomeCalculatorItem {
                path: "/imagescaling",
                title: "Image Scaling",
                description: "Draw lines on a frame to measure",
                inputs: &["Reference Line", "Measurement Lines", "Scale Unit"],
                keywords: &["image", "imagem", "pixel", "line", "linha", "measure"],
            },
            HomeCalculatorItem {
                path: "/pixelscaling",
                title: "Pixel Scaling",
                description: "Angular size and field of view",
                inputs: &[
                    "Object Size",
                    "Object Height (pixels)",
                    "Panel Height (pixels)",
                    "Field of View",
                    "Distance",
                ],
                keywords: &["pixel", "fov", "angsize", "altura", "distancia"],
            },
            HomeCalculatorItem {
                path: "/volume",
                title: "Volume",
                description: "Spheres, cylinders, boxes and more",
                inputs: &["Radius", "Height", "Length", "Width", "Semi-axis"],
                keywords: &["volume", "raio", "altura", "comprimento", "largura"],
            },
            HomeCalculatorItem {
                path: "/mass",
                title: "Mass",
                description: "Weight from shape and material density",
                inputs: &["Density", "Volume", "Radius", "Height", "Length", "Width"],
                keywords: &["massa", "mass", "densidade", "material"],
            },
        ],
    },
    HomeCalculatorGroup {
        title: "Physics",
        items: &[
            HomeCalculatorItem {
                path: "/speed",
                title: "Speed",
                description: "Distance over time, dodges, slow motion, throws",
                inputs: &["Distance", "Time", "Projectile Speed"],
                keywords: &["speed", "velocity", "distancia", "tempo"],
            },
            HomeCalculatorItem {
                path: "/force",
                title: "Force, Torque & Work",
                description: "Lifting strength and mechanical work",
                inputs: &[
                    "Mass",
                    "Acceleration",
                    "Lever Arm",
                    "Force",
                    "Distance",
                    "Angle",
                ],
                keywords: &["forca", "force", "torque", "work", "massa"],
            },
            HomeCalculatorItem {
                path: "/inverse-square",
                title: "Inverse Square",
                description: "Energy at a distance from an explosion",
                inputs: &["Energy", "Distance", "Affected Area"],
                keywords: &["inverse square", "energy", "distance", "area"],
            },
            HomeCalculatorItem {
                path: "/conversions",
                title: "Conversions",
                description: "Joules, tons of TNT, mach, c and more",
                inputs: &[
                    "Energy Units",
                    "Speed Units",
                    "Distance Units",
                    "Volume Units",
                ],
                keywords: &["convert", "conversion", "unit", "unidade"],
            },
        ],
    },
];

pub fn home_search(query: &str) -> Vec<(&'static str, HomeCalculatorItem)> {
    let normalized = normalize_for_search(query.trim());
    if normalized.is_empty() {
        return Vec::new();
    }
    let terms: Vec<&str> = normalized
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = Vec::new();
    for group in HOME_GROUPS {
        for item in group.items {
            let mut text = format!("{} {} {} ", item.title, item.description, group.title);
            for i in item.inputs {
                text.push_str(i);
                text.push(' ');
            }
            for k in item.keywords {
                text.push_str(k);
                text.push(' ');
            }
            let haystack = normalize_for_search(&text);
            if terms.iter().all(|t| haystack.contains(t)) {
                out.push((group.title, *item));
            }
        }
    }
    out
}

/// Maps a catalog/route path to its display title, used by header search results.
pub fn title_for_path(path: &str) -> Option<&'static str> {
    CALCULATOR_CATALOG
        .iter()
        .find(|i| i.path == path)
        .map(|i| i.title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_search_matches_contract() {
        assert_eq!(search_calculator_catalog("").len(), 0);
        assert!(search_calculator_catalog("energy")
            .iter()
            .any(|i| i.path == "/energy"));
        assert!(search_calculator_catalog("mass")
            .iter()
            .any(|i| i.path == "/energy"));
        assert!(search_calculator_catalog("zzzz").is_empty());
        assert!(search_calculator_catalog("pixel fov")
            .iter()
            .any(|i| i.path == "/pixelscaling"));
        assert!(search_calculator_catalog("mass velocity").len() >= 1);
        assert_eq!(search_calculator_catalog("").len(), 0);
    }

    #[test]
    fn global_search_requires_two_trimmed_characters() {
        assert!(!global_search_visible(""));
        assert!(!global_search_visible(" "));
        assert!(!global_search_visible(" a "));
        assert!(global_search_visible("ab"));
        assert!(global_search_visible("  ab  "));
        assert!(global_search_visible("é1"));
    }

    #[test]
    fn home_search_normalizes_accents() {
        assert!(home_search("distância")
            .iter()
            .any(|(_, i)| i.path == "/pixelscaling"));
        assert!(home_search("massa").iter().any(|(_, i)| i.path == "/mass"));
        assert!(home_search("zzzz").is_empty());
        assert!(home_search("").is_empty());
    }
}
