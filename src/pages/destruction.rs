//! Destruction Values page (port of `src/pages/Destruction.tsx`).

use crate::format::{fmt, read_number, to_exponential, NumericRules};
use crate::formulas::destruction::{destruction_energy_from_m3, get_tier_from_joules};
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::formulas::volume;
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct MaterialValues {
    material: &'static str,
    fragmentation: Option<f64>,
    violent: Option<f64>,
    pulverization: Option<f64>,
    melting: Option<f64>,
    vaporization: Option<f64>,
    atomization: Option<f64>,
    subatomic: Option<f64>,
    category: &'static str,
}

const fn v(x: f64) -> Option<f64> {
    Some(x)
}

/// Values from VS Battles Wiki - https://vsbattles.fandom.com/wiki/Calculations
const MATERIALS: &[MaterialValues] = &[
    // Rocks & Stone
    MaterialValues {
        material: "Rock (General)",
        fragmentation: v(8.0),
        violent: v(69.0),
        pulverization: v(214.0),
        melting: v(6174.5),
        vaporization: v(25700.0),
        atomization: v(30852.2),
        subatomic: v(5.403e13),
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Granite",
        fragmentation: v(14.0),
        violent: v(103.42),
        pulverization: v(203.25),
        melting: v(3142.935),
        vaporization: v(27050.0),
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Marble",
        fragmentation: v(14.0),
        violent: v(62.1),
        pulverization: v(154.95),
        melting: v(1684.74),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Limestone",
        fragmentation: v(10.0),
        violent: v(50.0),
        pulverization: v(250.0),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Sandstone",
        fragmentation: v(8.0),
        violent: v(55.16),
        pulverization: v(144.7),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Basalt",
        fragmentation: v(20.0),
        violent: v(60.0),
        pulverization: v(224.0),
        melting: v(2123.61),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    MaterialValues {
        material: "Slate",
        fragmentation: v(15.0),
        violent: v(103.42),
        pulverization: v(172.5),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Rocks & Stone",
    },
    // Wood
    MaterialValues {
        material: "Oak (White)",
        fragmentation: v(7.3774),
        violent: v(13.7895),
        pulverization: v(51.297),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Wood",
    },
    MaterialValues {
        material: "Oak (Live)",
        fragmentation: v(18.3401),
        violent: v(19.5811),
        pulverization: v(61.3633),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Wood",
    },
    MaterialValues {
        material: "Pine (Eastern White)",
        fragmentation: v(3.0337),
        violent: v(6.2053),
        pulverization: v(33.0948),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Wood",
    },
    MaterialValues {
        material: "Cedar (Northern White)",
        fragmentation: v(2.1374),
        violent: v(5.8605),
        pulverization: v(27.3032),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Wood",
    },
    MaterialValues {
        material: "Maple (Sugar)",
        fragmentation: v(10.1353),
        violent: v(16.0648),
        pulverization: v(53.9859),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Wood",
    },
    // Organic
    MaterialValues {
        material: "Bone",
        fragmentation: v(51.6),
        violent: v(67.5),
        pulverization: v(170.0),
        melting: v(4763.49),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Organic",
    },
    MaterialValues {
        material: "Human Body",
        fragmentation: v(4.4),
        violent: v(7.533),
        pulverization: v(12.9),
        melting: None,
        vaporization: v(4638.75),
        atomization: v(72416.33),
        subatomic: v(1.09729000691e10),
        category: "Organic",
    },
    // Ice & Water
    MaterialValues {
        material: "Ice (0°C)",
        fragmentation: v(0.5271),
        violent: v(0.825),
        pulverization: v(4.3919),
        melting: v(306.0529),
        vaporization: None,
        atomization: v(51384.16),
        subatomic: v(8.9363e12),
        category: "Ice & Water",
    },
    MaterialValues {
        material: "Ice (-10°C)",
        fragmentation: v(0.5271),
        violent: v(0.825),
        pulverization: v(4.3919),
        melting: v(324.9405),
        vaporization: None,
        atomization: v(51384.16),
        subatomic: v(8.9363e12),
        category: "Ice & Water",
    },
    MaterialValues {
        material: "Water",
        fragmentation: None,
        violent: None,
        pulverization: None,
        melting: None,
        vaporization: v(2575.0),
        atomization: v(51384.16),
        subatomic: v(8.9363e12),
        category: "Ice & Water",
    },
    // Construction
    MaterialValues {
        material: "Concrete",
        fragmentation: v(6.0),
        violent: v(17.0),
        pulverization: v(40.0),
        melting: v(4814.5),
        vaporization: v(5304.0),
        atomization: None,
        subatomic: v(4.168e12),
        category: "Construction",
    },
    MaterialValues {
        material: "Cement",
        fragmentation: v(6.0),
        violent: v(17.0),
        pulverization: v(40.0),
        melting: v(4814.5),
        vaporization: v(5304.0),
        atomization: None,
        subatomic: v(4.168e12),
        category: "Construction",
    },
    MaterialValues {
        material: "Reinforced Concrete",
        fragmentation: v(13.8),
        violent: v(26.0),
        pulverization: v(99.0),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Construction",
    },
    MaterialValues {
        material: "Red Brick",
        fragmentation: v(0.51),
        violent: v(2.81),
        pulverization: v(19.28),
        melting: v(2052.975),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Construction",
    },
    MaterialValues {
        material: "Glass",
        fragmentation: None,
        violent: None,
        pulverization: v(1000.0),
        melting: v(935.83),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Construction",
    },
    MaterialValues {
        material: "Ballistic Glass",
        fragmentation: v(32.41),
        violent: v(38.89),
        pulverization: None,
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Construction",
    },
    MaterialValues {
        material: "Ceramic",
        fragmentation: v(3.4),
        violent: v(4.53),
        pulverization: v(2393.33),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Construction",
    },
    // Metals
    MaterialValues {
        material: "Steel",
        fragmentation: v(208.0),
        violent: v(568.5),
        pulverization: v(1000.0),
        melting: v(6916.07),
        vaporization: v(59944.88),
        atomization: v(59526.65),
        subatomic: v(6.7034e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Iron",
        fragmentation: v(20.0),
        violent: v(42.43),
        pulverization: v(90.0),
        melting: v(7312.54),
        vaporization: v(60915.7),
        atomization: v(58401.0),
        subatomic: v(6.6965e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Aluminum",
        fragmentation: v(48.75),
        violent: v(234.0),
        pulverization: v(280.0),
        melting: v(2633.63),
        vaporization: v(35190.2),
        atomization: v(32241.5),
        subatomic: v(2.172e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Titanium",
        fragmentation: v(550.0),
        violent: v(760.0),
        pulverization: v(970.0),
        melting: v(5623.05),
        vaporization: v(49097.7),
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Copper",
        fragmentation: v(172.37),
        violent: v(217.1),
        pulverization: v(330.0),
        melting: v(5514.58),
        vaporization: v(52455.62),
        atomization: v(47784.97),
        subatomic: v(7.11e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Gold",
        fragmentation: v(50.0),
        violent: v(132.0),
        pulverization: v(205.0),
        melting: v(3826.54),
        vaporization: v(39486.35),
        atomization: v(36058.28),
        subatomic: v(1.474e13),
        category: "Metals",
    },
    MaterialValues {
        material: "Silver",
        fragmentation: v(65.0),
        violent: v(204.0),
        pulverization: v(300.0),
        melting: v(3420.53),
        vaporization: v(31177.58),
        atomization: v(27669.25),
        subatomic: v(8.983e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Tungsten",
        fragmentation: v(400.0),
        violent: v(1412.5),
        pulverization: v(2425.0),
        melting: v(12309.35),
        vaporization: None,
        atomization: v(88098.07),
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Stainless Steel",
        fragmentation: v(358.0),
        violent: v(597.0),
        pulverization: v(1631.0),
        melting: v(7208.52),
        vaporization: v(58574.59),
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Grey Cast Iron",
        fragmentation: v(400.0),
        violent: v(613.5),
        pulverization: v(827.0),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Damascus Steel",
        fragmentation: v(814.5),
        violent: None,
        pulverization: None,
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Wrought Iron",
        fragmentation: v(194.22),
        violent: v(308.76),
        pulverization: v(699.0),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Tin",
        fragmentation: v(5.5),
        violent: v(10.8),
        pulverization: v(11.0),
        melting: v(767.23),
        vaporization: v(22317.22),
        atomization: v(18693.24),
        subatomic: v(6.058e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Bronze",
        fragmentation: v(297.0),
        violent: v(538.0),
        pulverization: v(641.0),
        melting: v(3894.61),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Brass",
        fragmentation: v(205.0),
        violent: v(531.0),
        pulverization: v(489.528),
        melting: v(4124.23),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Zinc",
        fragmentation: v(45.0),
        violent: v(120.0),
        pulverization: v(160.0),
        melting: v(1909.5),
        vaporization: v(15402.32),
        atomization: v(13758.07),
        subatomic: v(5.982e12),
        category: "Metals",
    },
    MaterialValues {
        material: "Chromium",
        fragmentation: v(166.67),
        violent: v(194.44),
        pulverization: v(360.32),
        melting: v(8912.99),
        vaporization: v(58250.71),
        atomization: None,
        subatomic: None,
        category: "Metals",
    },
    MaterialValues {
        material: "Calcium",
        fragmentation: v(8.22),
        violent: v(27.0),
        pulverization: v(12.0),
        melting: v(1134.24),
        vaporization: None,
        atomization: v(7116.124),
        subatomic: v(1.276e12),
        category: "Metals",
    },
    // Other
    MaterialValues {
        material: "Diamond",
        fragmentation: None,
        violent: None,
        pulverization: v(110000.0),
        melting: None,
        vaporization: v(215767.74),
        atomization: v(210081.0),
        subatomic: None,
        category: "Other",
    },
    MaterialValues {
        material: "Soil",
        fragmentation: v(0.15),
        violent: v(0.2),
        pulverization: v(0.4),
        melting: None,
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Other",
    },
    MaterialValues {
        material: "Sand",
        fragmentation: v(0.0963),
        violent: v(0.17236),
        pulverization: v(1.0),
        melting: v(2041.37),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Other",
    },
    MaterialValues {
        material: "Quartz/Silica",
        fragmentation: v(28.8),
        violent: v(70.0),
        pulverization: v(1100.0),
        melting: v(3748.65),
        vaporization: None,
        atomization: None,
        subatomic: None,
        category: "Other",
    },
    MaterialValues {
        material: "Silicon",
        fragmentation: v(56.5),
        violent: v(67.8),
        pulverization: v(120.0),
        melting: v(6470.81),
        vaporization: v(34542.6),
        atomization: v(36484.37),
        subatomic: v(1.895e12),
        category: "Other",
    },
    MaterialValues {
        material: "Carbon",
        fragmentation: v(11.7),
        violent: v(22.0),
        pulverization: v(51.0),
        melting: None,
        vaporization: v(141159.06),
        atomization: v(156545.0),
        subatomic: v(1.9414e12),
        category: "Other",
    },
    MaterialValues {
        material: "Sulfur",
        fragmentation: v(0.197),
        violent: v(2.568),
        pulverization: v(12.41),
        melting: v(237.33),
        vaporization: v(1291.77),
        atomization: None,
        subatomic: None,
        category: "Other",
    },
];

const CATEGORIES: &[&str] = &[
    "Rocks & Stone",
    "Wood",
    "Organic",
    "Ice & Water",
    "Construction",
    "Metals",
    "Other",
];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DestructionType {
    Fragmentation,
    Violent,
    Pulverization,
    Melting,
    Vaporization,
    Atomization,
    Subatomic,
}

impl DestructionType {
    const ALL: [Self; 7] = [
        Self::Fragmentation,
        Self::Violent,
        Self::Pulverization,
        Self::Melting,
        Self::Vaporization,
        Self::Atomization,
        Self::Subatomic,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Fragmentation => "Fragmentation",
            Self::Violent => "Violent Fragmentation",
            Self::Pulverization => "Pulverization",
            Self::Melting => "Melting",
            Self::Vaporization => "Vaporization",
            Self::Atomization => "Atomization",
            Self::Subatomic => "Subatomic Destruction",
        }
    }
    fn value(self, m: &MaterialValues) -> Option<f64> {
        match self {
            Self::Fragmentation => m.fragmentation,
            Self::Violent => m.violent,
            Self::Pulverization => m.pulverization,
            Self::Melting => m.melting,
            Self::Vaporization => m.vaporization,
            Self::Atomization => m.atomization,
            Self::Subatomic => m.subatomic,
        }
    }
    fn wiki_key(self) -> &'static str {
        match self {
            Self::Fragmentation => "fragmentation",
            Self::Violent => "violent",
            Self::Pulverization => "pulverization",
            Self::Melting => "melting",
            Self::Vaporization => "vaporization",
            Self::Atomization => "atomization",
            Self::Subatomic => "subatomic",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QuickVolumeType {
    None,
    Sphere,
    Cylinder,
    Box,
}

impl QuickVolumeType {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Sphere => "sphere",
            Self::Cylinder => "cylinder",
            Self::Box => "box",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalcType {
    Calculator,
    Reference,
}

#[derive(Clone)]
struct DestructionResult {
    joules: f64,
    tnt: JoulesToTnt,
    tier: String,
}

fn format_jcc_value(value: Option<f64>) -> String {
    match value {
        None => "-".to_string(),
        Some(v) => {
            if v.abs() >= 1e6 {
                to_exponential(v, 2)
            } else {
                format!("{v}")
            }
        }
    }
}

pub struct DestructionPage {
    calc_type: CalcType,
    selected_category: String,
    selected_material_idx: usize,
    selected_destruction_type: DestructionType,
    custom_jcc: String,
    use_custom_jcc: bool,
    volume_m3: String,
    quick_volume_type: QuickVolumeType,
    radius: String,
    height: String,
    length: String,
    width: String,
    reference_category: String,
    calc: CalcState<DestructionResult>,
}

impl Default for DestructionPage {
    fn default() -> Self {
        Self {
            calc_type: CalcType::Calculator,
            selected_category: "Rocks & Stone".into(),
            selected_material_idx: 0,
            selected_destruction_type: DestructionType::Fragmentation,
            custom_jcc: String::new(),
            use_custom_jcc: false,
            volume_m3: String::new(),
            quick_volume_type: QuickVolumeType::None,
            radius: String::new(),
            height: String::new(),
            length: String::new(),
            width: String::new(),
            reference_category: "Rocks & Stone".into(),
            calc: CalcState::new(),
        }
    }
}

const POSITIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: true,
    exclusive_max: false,
};
const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};

impl DestructionPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.selected_material_idx,
            self.selected_destruction_type.wiki_key(),
            self.custom_jcc,
            self.use_custom_jcc,
            self.volume_m3,
            self.quick_volume_type.key(),
            self.radius,
            self.height,
            self.length,
            self.width
        )
    }

    fn handle_material_change(&mut self, idx: usize) {
        self.selected_material_idx = idx;
        let mat = &MATERIALS[idx];
        if self.selected_destruction_type.value(mat).is_none() {
            for t in DestructionType::ALL {
                if t.value(mat).is_some() {
                    self.selected_destruction_type = t;
                    break;
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let description = match self.calc_type {
            CalcType::Calculator => {
                "Destruction energy from a volume and a material, using VS Battles Wiki values."
            }
            CalcType::Reference => {
                "Destruction values in joules per cm³ (VS Battles Wiki standards)."
            }
        };
        if ui::calculator_header(ui, theme, "Destruction", "Destruction Values", description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (CalcType::Calculator, "Calculator"),
            (CalcType::Reference, "Reference Table"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.calc_type);
        ui.add_space(8.0);

        if self.calc_type == CalcType::Reference {
            self.reference_table(ui, theme);
            return;
        }

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(res) = &result {
                        tier_display(ui, theme, "Attack Potency", &res.tier);
                        ui.add_space(8.0);
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("Joules", fmt(res.joules)),
                                ("Megajoules", fmt(res.tnt.megajoules)),
                                ("Tons TNT", fmt(res.tnt.tons_of_tnt)),
                                ("Kilotons", fmt(res.tnt.kilotons_of_tnt)),
                                ("Megatons", fmt(res.tnt.megatons_of_tnt)),
                                ("Gigatons", fmt(res.tnt.gigatons_of_tnt)),
                                ("Teratons", fmt(res.tnt.teratons_of_tnt)),
                                ("Petatons", fmt(res.tnt.petatons_of_tnt)),
                                ("Exatons", fmt(res.tnt.exatons_of_tnt)),
                            ],
                        );
                    }
                });
                if result.is_some() {
                    calculator_actions(ui, theme, wiki_data.as_ref(), actions);
                }
            },
            |ui| {
                ui.label(
                    egui::RichText::new("Volume Input Method")
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                );
                let method_items = [
                    (QuickVolumeType::None, "Direct Volume (m³)"),
                    (QuickVolumeType::Sphere, "Calculate from Sphere"),
                    (QuickVolumeType::Cylinder, "Calculate from Cylinder"),
                    (QuickVolumeType::Box, "Calculate from Box"),
                ];
                ui::select(
                    ui,
                    "destruction-volume-method",
                    &mut self.quick_volume_type,
                    &method_items,
                );
                match self.quick_volume_type {
                    QuickVolumeType::None => {
                        number_field(
                            ui,
                            theme,
                            &mut self.volume_m3,
                            "Volume (m³)",
                            "e.g. 100",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    QuickVolumeType::Sphere => {
                        number_field(
                            ui,
                            theme,
                            &mut self.radius,
                            "Radius (meters)",
                            "e.g. 5",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    QuickVolumeType::Cylinder => {
                        number_field(
                            ui,
                            theme,
                            &mut self.radius,
                            "Radius (meters)",
                            "e.g. 2",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.height,
                            "Height (meters)",
                            "e.g. 10",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    QuickVolumeType::Box => {
                        number_field(
                            ui,
                            theme,
                            &mut self.length,
                            "Length (meters)",
                            "e.g. 10",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.width,
                            "Width (meters)",
                            "e.g. 5",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.height,
                            "Height (meters)",
                            "e.g. 3",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                }

                ui.checkbox(&mut self.use_custom_jcc, "Use custom J/cc value");

                if self.use_custom_jcc {
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_jcc,
                        "J/cc (Joules per cm³)",
                        "e.g. 69",
                        NON_NEGATIVE,
                        show_errors,
                        None,
                        None,
                    );
                } else {
                    ui.label(
                        egui::RichText::new("Material")
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for cat in CATEGORIES {
                            let active = self.selected_category == *cat;
                            if ui.selectable_label(active, *cat).clicked() {
                                self.selected_category = cat.to_string();
                                if let Some(idx) = MATERIALS.iter().position(|m| m.category == *cat)
                                {
                                    self.handle_material_change(idx);
                                }
                            }
                        }
                    });
                    let current = MATERIALS[self.selected_material_idx];
                    let mut chosen: Option<usize> = None;
                    ui.horizontal_wrapped(|ui| {
                        for (i, m) in MATERIALS.iter().enumerate() {
                            if m.category == self.selected_category {
                                let active = m.material == current.material;
                                if ui.selectable_label(active, m.material).clicked() && !active {
                                    chosen = Some(i);
                                }
                            }
                        }
                    });
                    if let Some(idx) = chosen {
                        self.handle_material_change(idx);
                    }

                    ui.label(
                        egui::RichText::new("Destruction Type")
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    let mat = MATERIALS[self.selected_material_idx];
                    let mut chosen_type: Option<DestructionType> = None;
                    for t in DestructionType::ALL {
                        if let Some(value) = t.value(&mat) {
                            let active = self.selected_destruction_type == t;
                            let text =
                                format!("{}  —  {} J/cc", t.label(), format_jcc_value(Some(value)));
                            if ui.selectable_label(active, text).clicked() && !active {
                                chosen_type = Some(t);
                            }
                        }
                    }
                    if let Some(t) = chosen_type {
                        self.selected_destruction_type = t;
                    }
                }

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                formula_display(ui, theme, "E = volume (cm³) × J/cc");
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Ok((res, export)) => self.calc.set_ok(k, res, Some(export)),
                Err(Some(msg)) => self.calc.set_error(k, msg),
                Err(None) => self.calc.invalid(k),
            }
        }
    }

    fn reference_table(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.horizontal_wrapped(|ui| {
            for cat in CATEGORIES {
                let active = self.reference_category == *cat;
                if ui.selectable_label(active, *cat).clicked() {
                    self.reference_category = cat.to_string();
                }
            }
        });
        ui.add_space(6.0);
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0_f32, theme.panel_border))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("destruction-reference-table")
                        .striped(true)
                        .spacing([14.0, 4.0])
                        .show(ui, |ui| {
                            for h in [
                                "Material",
                                "Frag.",
                                "V. Frag.",
                                "Pulv.",
                                "Melting",
                                "Vapor.",
                                "Atom.",
                                "Subatomic",
                            ] {
                                ui.label(
                                    egui::RichText::new(h)
                                        .size(13.0)
                                        .color(theme.label_strong)
                                        .strong(),
                                );
                            }
                            ui.end_row();
                            ui.label(
                                egui::RichText::new(self.reference_category.as_str())
                                    .size(13.0)
                                    .color(theme.label_strong)
                                    .strong(),
                            );
                            for _ in 1..8 {
                                ui.label("");
                            }
                            ui.end_row();
                            for m in MATERIALS
                                .iter()
                                .filter(|m| m.category == self.reference_category)
                            {
                                ui.label(egui::RichText::new(m.material).size(13.0).strong());
                                for val in [
                                    m.fragmentation,
                                    m.violent,
                                    m.pulverization,
                                    m.melting,
                                    m.vaporization,
                                    m.atomization,
                                    m.subatomic,
                                ] {
                                    let color = if val.is_some() {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    };
                                    ui.label(
                                        egui::RichText::new(format_jcc_value(val))
                                            .size(13.0)
                                            .color(color),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            });
    }

    fn compute(&self) -> Result<(DestructionResult, wiki::WikiExportData), Option<String>> {
        let volume_m3;
        let mut params: HashMap<String, f64> = HashMap::new();
        match self.quick_volume_type {
            QuickVolumeType::None => {
                volume_m3 = read_number(&self.volume_m3, POSITIVE).ok().ok_or(None)?;
            }
            QuickVolumeType::Sphere => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                volume_m3 = volume::sphere(r);
                params.insert("radius".into(), r);
            }
            QuickVolumeType::Cylinder => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                volume_m3 = volume::cylinder(r, h);
                params.insert("radius".into(), r);
                params.insert("height".into(), h);
            }
            QuickVolumeType::Box => {
                let l = read_number(&self.length, POSITIVE).ok().ok_or(None)?;
                let w = read_number(&self.width, POSITIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                volume_m3 = volume::box_volume(l, w, h);
                params.insert("length".into(), l);
                params.insert("width".into(), w);
                params.insert("height".into(), h);
            }
        }
        let mat = MATERIALS[self.selected_material_idx];
        let (jcc, material_name, destruction_label) = if self.use_custom_jcc {
            (
                read_number(&self.custom_jcc, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?,
                "Custom".to_string(),
                "Custom J/cc".to_string(),
            )
        } else {
            match self.selected_destruction_type.value(&mat) {
                Some(v) => (
                    v,
                    mat.material.to_string(),
                    self.selected_destruction_type.label().to_string(),
                ),
                None => {
                    return Err(Some(
                        "This material has no value for the selected destruction type.".to_string(),
                    ))
                }
            }
        };
        let joules = destruction_energy_from_m3(volume_m3, jcc);
        let volume_method = if self.quick_volume_type == QuickVolumeType::None {
            None
        } else {
            Some(self.quick_volume_type.key().to_string())
        };
        let volume_params = if params.is_empty() {
            None
        } else {
            Some(params)
        };
        let export = wiki::generate_destruction_steps(wiki::DestructionStepsInput {
            volume_m3,
            jcc,
            material: material_name,
            destruction_type: destruction_label,
            volume_method,
            volume_params,
        });
        Ok((
            DestructionResult {
                joules,
                tnt: joules_to_tnt(joules),
                tier: get_tier_from_joules(joules).unwrap_or_else(|| "—".into()),
            },
            export,
        ))
    }
}
