//! Storm & Cloud Energy page (port of `src/pages/Storm.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, JoulesToTnt};
use crate::formulas::storm::{
    calculate_cape_energy, calculate_cloud_mass, calculate_condensation_energy,
    calculate_rain_mass, CAPE_VALUES, STORM_CLOUD_DENSITY,
};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Cape,
    Condensation,
}

#[derive(Clone)]
struct StormResult {
    joules: f64,
    tnt: JoulesToTnt,
    tier: String,
    mass: f64,
}

pub struct StormPage {
    mode: Mode,
    cape_radius: String,
    cape_height: String,
    cape_density: String,
    selected_cape_idx: usize,
    custom_cape: String,
    use_custom_cape: bool,
    cond_radius: String,
    cond_rainfall: String,
    calc: CalcState<StormResult>,
}

impl Default for StormPage {
    fn default() -> Self {
        Self {
            mode: Mode::Cape,
            cape_radius: "20000".into(),
            cape_height: "8000".into(),
            cape_density: format!("{STORM_CLOUD_DENSITY}"),
            selected_cape_idx: 1,
            custom_cape: String::new(),
            use_custom_cape: false,
            cond_radius: "665000".into(),
            cond_rainfall: "1.5".into(),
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

impl StormPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.mode as u8,
            self.cape_radius,
            self.cape_height,
            self.cape_density,
            self.selected_cape_idx,
            self.custom_cape,
            self.use_custom_cape,
            self.cond_radius,
            self.cond_rainfall
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let description = match self.mode {
            Mode::Cape => "Energy from atmospheric instability (CAPE) over the volume of a storm.",
            Mode::Condensation => "Energy released when water vapor condenses into rain. Often used for hurricanes and large storms.",
        };
        if ui::calculator_header(
            ui,
            theme,
            "Destruction",
            "Storm & Cloud Energy",
            description,
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (Mode::Cape, "CAPE (instability)"),
            (Mode::Condensation, "Condensation (rain)"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.mode);
        ui.add_space(8.0);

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
                                ("Total mass", format!("{} kg", fmt(res.mass))),
                                ("Energy", format!("{} J", fmt(res.joules))),
                                ("Tons of TNT", fmt(res.tnt.tons_of_tnt)),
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
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.mode {
                    Mode::Cape => {
                        number_field(
                            ui,
                            theme,
                            &mut self.cape_radius,
                            "Storm radius (m)",
                            "e.g. 20000",
                            POSITIVE,
                            show_errors,
                            None,
                            Some("Default 20 km (standard viewing distance)."),
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.cape_height,
                            "Cloud thickness (m)",
                            "e.g. 8000",
                            POSITIVE,
                            show_errors,
                            None,
                            Some("Typically 8,000 to 11,800 m."),
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.cape_density,
                            "Air density (kg/m³)",
                            "e.g. 0.54",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Instability (CAPE)")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        let mut items: Vec<(usize, String)> = CAPE_VALUES
                            .iter()
                            .enumerate()
                            .map(|(i, c)| (i, format!("{} ({} J/kg)", c.name, c.value)))
                            .collect();
                        items.push((CAPE_VALUES.len(), "Custom value…".to_string()));
                        let current_idx = if self.use_custom_cape {
                            CAPE_VALUES.len()
                        } else {
                            self.selected_cape_idx
                        };
                        let mut selected = current_idx;
                        let label = items
                            .iter()
                            .find(|(i, _)| *i == selected)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_default();
                        egui::ComboBox::from_id_salt("storm-cape")
                            .selected_text(label)
                            .width(ui.available_width().min(540.0))
                            .show_ui(ui, |ui| {
                                for (idx, name) in &items {
                                    if ui.selectable_value(&mut selected, *idx, name).changed() {
                                        if *idx == CAPE_VALUES.len() {
                                            self.use_custom_cape = true;
                                        } else {
                                            self.use_custom_cape = false;
                                            self.selected_cape_idx = *idx;
                                        }
                                    }
                                }
                            });
                        if !self.use_custom_cape {
                            ui.label(
                                egui::RichText::new(
                                    CAPE_VALUES[self.selected_cape_idx].description,
                                )
                                .size(12.0)
                                .color(theme.text_muted),
                            );
                        }
                        if self.use_custom_cape {
                            number_field(
                                ui,
                                theme,
                                &mut self.custom_cape,
                                "Custom CAPE (J/kg)",
                                "CAPE in J/kg",
                                NON_NEGATIVE,
                                show_errors,
                                None,
                                None,
                            );
                        }
                    }
                    Mode::Condensation => {
                        number_field(
                            ui,
                            theme,
                            &mut self.cond_radius,
                            "Storm radius (m)",
                            "e.g. 665000",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.cond_rainfall,
                            "Average rainfall (cm)",
                            "e.g. 1.5",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            Some("Total rainfall accumulation."),
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Some((res, export)) => self.calc.set_ok(k, res, Some(export)),
                None => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Option<(StormResult, wiki::WikiExportData)> {
        let make = |joules: f64, mass: f64| StormResult {
            joules,
            tnt: joules_to_tnt(joules),
            tier: get_tier_from_joules(joules).unwrap_or_else(|| "—".into()),
            mass,
        };
        if self.mode == Mode::Cape {
            let rad = read_number(&self.cape_radius, POSITIVE).ok()?;
            let h = read_number(&self.cape_height, POSITIVE).ok()?;
            let dens = read_number(&self.cape_density, POSITIVE).ok()?;
            let mass = calculate_cloud_mass(rad, h, dens);
            let (cape_value, cape_name) = if self.use_custom_cape {
                (read_number(&self.custom_cape, NON_NEGATIVE).ok()?, None)
            } else {
                let c = CAPE_VALUES.get(self.selected_cape_idx)?;
                (c.value, Some(c.name.to_string()))
            };
            let joules = calculate_cape_energy(mass, cape_value);
            let export = wiki::generate_storm_cape_steps(wiki::CapeInput {
                radius: rad,
                height: h,
                density: dens,
                cape_value,
                cape_name,
            });
            return Some((make(joules, mass), export));
        }
        let rad = read_number(&self.cond_radius, POSITIVE).ok()?;
        let rain_cm = read_number(&self.cond_rainfall, NON_NEGATIVE).ok()?;
        let mass = calculate_rain_mass(rad, rain_cm / 100.0);
        let joules = calculate_condensation_energy(mass);
        let export = wiki::generate_storm_condensation_steps(wiki::CondensationInput {
            radius: rad,
            rainfall_cm: rain_cm,
        });
        Some((make(joules, mass), export))
    }
}
