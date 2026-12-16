//! Mass page (port of `src/pages/Mass.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::mass::{kg_to_tons, mass_from_volume};
use crate::formulas::volume as vol;
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, CalcState};
use crate::wiki;
use eframe::egui::Ui;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MassCalcType {
    FromVolume,
    QuickSphere,
    QuickCylinder,
    QuickBox,
}

impl MassCalcType {
    const ALL: [Self; 4] = [
        Self::FromVolume,
        Self::QuickSphere,
        Self::QuickCylinder,
        Self::QuickBox,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::FromVolume => "From Volume",
            Self::QuickSphere => "Sphere Mass",
            Self::QuickCylinder => "Cylinder Mass",
            Self::QuickBox => "Box Mass",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::FromVolume => "Calculate mass from a known volume and material",
            Self::QuickSphere => "Quick mass calculation for a sphere",
            Self::QuickCylinder => "Quick mass calculation for a cylinder",
            Self::QuickBox => "Quick mass calculation for a box",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::FromVolume => "from_volume",
            Self::QuickSphere => "quick_sphere",
            Self::QuickCylinder => "quick_cylinder",
            Self::QuickBox => "quick_box",
        }
    }
}

#[derive(Clone, Copy)]
struct MaterialInfo {
    name: &'static str,
    density: f64,
    #[allow(dead_code)]
    category: &'static str,
}

const MATERIALS: &[MaterialInfo] = &[
    MaterialInfo {
        name: "Steel",
        density: 7850.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Iron",
        density: 7874.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Aluminum",
        density: 2700.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Copper",
        density: 8960.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Gold",
        density: 19300.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Titanium",
        density: 4506.0,
        category: "Metals",
    },
    MaterialInfo {
        name: "Concrete",
        density: 2400.0,
        category: "Construction",
    },
    MaterialInfo {
        name: "Brick",
        density: 1920.0,
        category: "Construction",
    },
    MaterialInfo {
        name: "Glass",
        density: 2500.0,
        category: "Construction",
    },
    MaterialInfo {
        name: "Wood (Oak)",
        density: 750.0,
        category: "Construction",
    },
    MaterialInfo {
        name: "Granite",
        density: 2750.0,
        category: "Stone",
    },
    MaterialInfo {
        name: "Marble",
        density: 2700.0,
        category: "Stone",
    },
    MaterialInfo {
        name: "Limestone",
        density: 2600.0,
        category: "Stone",
    },
    MaterialInfo {
        name: "Basalt",
        density: 2950.0,
        category: "Stone",
    },
    MaterialInfo {
        name: "Water",
        density: 1000.0,
        category: "Other",
    },
    MaterialInfo {
        name: "Ice",
        density: 917.0,
        category: "Other",
    },
    MaterialInfo {
        name: "Sand",
        density: 1600.0,
        category: "Other",
    },
    MaterialInfo {
        name: "Human Body",
        density: 1010.0,
        category: "Other",
    },
];

#[derive(Clone, Copy)]
struct MassResult {
    kg: f64,
    tons: f64,
}

pub struct MassPage {
    calc_type: MassCalcType,
    material_idx: usize,
    custom_density: String,
    use_custom_density: bool,
    volume_m3: String,
    radius: String,
    height: String,
    length: String,
    width: String,
    calc: CalcState<MassResult>,
}

impl Default for MassPage {
    fn default() -> Self {
        Self {
            calc_type: MassCalcType::FromVolume,
            material_idx: 0,
            custom_density: String::new(),
            use_custom_density: false,
            volume_m3: String::new(),
            radius: String::new(),
            height: String::new(),
            length: String::new(),
            width: String::new(),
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

impl MassPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.calc_type.key(),
            self.material_idx,
            self.custom_density,
            self.use_custom_density,
            self.volume_m3,
            self.radius,
            self.height,
            self.length,
            self.width
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(ui, theme, "Scaling", "Mass", self.calc_type.description()) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs: Vec<(MassCalcType, &str)> =
            MassCalcType::ALL.iter().map(|t| (*t, t.label())).collect();
        ui::tabs(ui, theme, &tabs, &mut self.calc_type);
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).copied();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| {
                    if let Some(res) = result {
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("Mass", format!("{} kg", fmt(res.kg))),
                                ("Tons", format!("{} t", fmt(res.tons))),
                            ],
                        );
                    }
                });
                if result.is_some() {
                    calculator_actions(ui, theme, wiki_data.as_ref(), actions);
                }
            },
            |ui| {
                match self.calc_type {
                    MassCalcType::FromVolume => {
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
                    MassCalcType::QuickSphere => {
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
                    MassCalcType::QuickCylinder => {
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
                    MassCalcType::QuickBox => {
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

                ui.checkbox(&mut self.use_custom_density, "Use custom density");
                if self.use_custom_density {
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_density,
                        "Density (kg/m³)",
                        "e.g. 2500",
                        POSITIVE,
                        show_errors,
                        None,
                        None,
                    );
                } else {
                    let mat = MATERIALS[self.material_idx];
                    ui.label(
                        egui::RichText::new(format!(
                            "Material: {} ({} kg/m³)",
                            mat.name, mat.density
                        ))
                        .size(14.0)
                        .color(theme.text_primary)
                        .strong(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (i, m) in MATERIALS.iter().enumerate() {
                            let active = i == self.material_idx;
                            if ui.selectable_label(active, m.name).clicked() && !active {
                                self.material_idx = i;
                            }
                        }
                    });
                }

                if calculate_button(ui, theme, "Calculate mass") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                formula_display(ui, theme, "M = ρ × V (mass = density × volume)");
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Ok((res, export)) => self.calc.set_ok(k, res, Some(export)),
                Err(()) => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Result<(MassResult, wiki::WikiExportData), ()> {
        let density = if self.use_custom_density {
            read_number(&self.custom_density, POSITIVE).ok().ok_or(())?
        } else {
            MATERIALS[self.material_idx].density
        };
        let volume;
        let mut volume_params: Option<HashMap<String, f64>> = None;
        match self.calc_type {
            MassCalcType::FromVolume => {
                volume = read_number(&self.volume_m3, POSITIVE).ok().ok_or(())?;
            }
            MassCalcType::QuickSphere => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(())?;
                volume = vol::sphere(r);
                volume_params = Some(HashMap::from([("radius".to_string(), r)]));
            }
            MassCalcType::QuickCylinder => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(())?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(())?;
                volume = vol::cylinder(r, h);
                volume_params = Some(HashMap::from([
                    ("radius".to_string(), r),
                    ("height".to_string(), h),
                ]));
            }
            MassCalcType::QuickBox => {
                let l = read_number(&self.length, POSITIVE).ok().ok_or(())?;
                let w = read_number(&self.width, POSITIVE).ok().ok_or(())?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(())?;
                volume = vol::box_volume(l, w, h);
                volume_params = Some(HashMap::from([
                    ("length".to_string(), l),
                    ("width".to_string(), w),
                    ("height".to_string(), h),
                ]));
            }
        }
        let mass_kg = mass_from_volume(volume, density);
        let material_name = if self.use_custom_density {
            "Custom".to_string()
        } else {
            MATERIALS[self.material_idx].name.to_string()
        };
        let export = wiki::generate_mass_from_volume_steps(
            volume,
            density,
            &material_name,
            Some(self.calc_type.key()),
            volume_params.as_ref(),
        );
        Ok((
            MassResult {
                kg: mass_kg,
                tons: kg_to_tons(mass_kg),
            },
            export,
        ))
    }
}
