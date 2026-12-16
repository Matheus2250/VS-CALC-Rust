//! Earthquake calculator page (port of `src/pages/Earthquake.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{
    earthquake_meteor_energy, earthquake_radiated_energy, earthquake_total_energy,
    get_richter_magnitude_at_origin, joules_to_tnt, JoulesToTnt,
};
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubMode {
    Energy,
    Magnitude,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    Radiated,
    Total,
    Meteor,
}

const METHODS: &[(Method, &str)] = &[
    (Method::Radiated, "Radiated waves (standard / fictional)"),
    (Method::Total, "Total seismic energy (real earthquakes)"),
    (Method::Meteor, "Meteor impact"),
];

impl Method {
    fn formula(self) -> &'static str {
        match self {
            Method::Radiated => "E = 10^(1.5M + 4.8) J",
            Method::Total => "E = 10^(1.5M + 9.091) J",
            Method::Meteor => "E = 10^((M + 5.87) / 0.67) J",
        }
    }
    #[allow(dead_code)]
    fn key(self) -> &'static str {
        match self {
            Method::Radiated => "radiated",
            Method::Total => "total",
            Method::Meteor => "meteor",
        }
    }
}

#[derive(Clone)]
enum EarthquakeResult {
    Energy(JoulesToTnt),
    Magnitude { magnitude: f64, original_dist: f64 },
}

pub struct EarthquakePage {
    magnitude: String,
    sub_mode: SubMode,
    method: Method,
    mag_at_dist: String,
    dist_for_mag: String,
    calc: CalcState<EarthquakeResult>,
}

impl Default for EarthquakePage {
    fn default() -> Self {
        Self {
            magnitude: String::new(),
            sub_mode: SubMode::Energy,
            method: Method::Radiated,
            mag_at_dist: String::new(),
            dist_for_mag: String::new(),
            calc: CalcState::new(),
        }
    }
}

impl EarthquakePage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.sub_mode as u8,
            self.method as u8,
            self.magnitude,
            self.mag_at_dist,
            self.dist_for_mag
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Destruction",
            "Earthquake",
            "Energy from a Richter magnitude, or the magnitude at the source from a measurement taken at a distance.",
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (SubMode::Energy, "Energy from magnitude"),
            (SubMode::Magnitude, "Magnitude at the source"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.sub_mode);
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let wiki_data = self.calc.wiki(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;
        let mut use_magnitude: Option<f64> = None;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox(ui, theme, result.is_some(), |ui| match &result {
                    Some(EarthquakeResult::Energy(tnt)) => {
                        tier_display(
                            ui,
                            theme,
                            "Attack Potency",
                            get_tier_from_joules(tnt.joules).as_deref().unwrap_or("—"),
                        );
                        ui.add_space(8.0);
                        results_grid(
                            ui,
                            theme,
                            &[
                                ("Joules", fmt(tnt.joules)),
                                ("Megajoules", fmt(tnt.megajoules)),
                                ("Gigajoules", fmt(tnt.gigajoules)),
                                ("Tons of TNT", fmt(tnt.tons_of_tnt)),
                                ("Kilotons", fmt(tnt.kilotons_of_tnt)),
                                ("Megatons", fmt(tnt.megatons_of_tnt)),
                            ],
                        );
                    }
                    Some(EarthquakeResult::Magnitude {
                        magnitude,
                        original_dist,
                    }) => {
                        tier_display(ui, theme, "Magnitude at the epicenter", &fmt(*magnitude));
                        ui.label(
                            egui::RichText::new(format!(
                                "From a magnitude measured {original_dist} km away."
                            ))
                            .size(13.0)
                            .color(theme.text_secondary),
                        );
                        ui.add_space(6.0);
                        if ui::secondary_button(ui, theme, "Use this magnitude for energy")
                            .clicked()
                        {
                            use_magnitude = Some(*magnitude);
                        }
                    }
                    None => {}
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                match self.sub_mode {
                    SubMode::Energy => {
                        number_field(
                            ui,
                            theme,
                            &mut self.magnitude,
                            "Richter magnitude",
                            "e.g. 7.0",
                            NumericRules::NONE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Calculation method")
                                .size(14.0)
                                .color(theme.text_primary)
                                .strong(),
                        );
                        ui::select(ui, "earthquake-method", &mut self.method, METHODS);
                        let hint = match self.method {
                            Method::Radiated => {
                                "Standard for most fiction feats (10^(1.5M + 4.8))."
                            }
                            Method::Total => {
                                "For real-life earthquakes (about 20,000× the radiated energy)."
                            }
                            Method::Meteor => "When the quake comes from a meteor impact.",
                        };
                        ui.label(egui::RichText::new(hint).size(12.0).color(theme.text_muted));
                    }
                    SubMode::Magnitude => {
                        number_field(
                            ui,
                            theme,
                            &mut self.mag_at_dist,
                            "Measured magnitude (at distance)",
                            "e.g. 5.0",
                            NumericRules::NONE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.dist_for_mag,
                            "Distance to epicenter (km)",
                            "e.g. 100",
                            NumericRules::min(0.0),
                            show_errors,
                            None,
                            None,
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                let formula = match self.sub_mode {
                    SubMode::Energy => self.method.formula(),
                    SubMode::Magnitude => "M_origin = M_dist + correction(d), with d in km",
                };
                formula_display(ui, theme, formula);
            },
        );

        if let Some(mag) = use_magnitude {
            self.magnitude = format!("{mag}");
            self.sub_mode = SubMode::Energy;
        }
        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Some((res, export)) => self.calc.set_ok(k, res, Some(export)),
                None => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Option<(EarthquakeResult, wiki::WikiExportData)> {
        if self.sub_mode == SubMode::Energy {
            let mag = read_number(&self.magnitude, NumericRules::NONE).ok()?;
            let (joules, export) = match self.method {
                Method::Radiated => (
                    earthquake_radiated_energy(mag),
                    wiki::generate_earthquake_radiated_steps(mag),
                ),
                Method::Total => (
                    earthquake_total_energy(mag),
                    wiki::generate_earthquake_total_steps(mag),
                ),
                Method::Meteor => (
                    earthquake_meteor_energy(mag),
                    wiki::generate_earthquake_meteor_steps(mag),
                ),
            };
            return Some((EarthquakeResult::Energy(joules_to_tnt(joules)), export));
        }
        let m_dist = read_number(&self.mag_at_dist, NumericRules::NONE).ok()?;
        let d = read_number(&self.dist_for_mag, NumericRules::min(0.0)).ok()?;
        Some((
            EarthquakeResult::Magnitude {
                magnitude: get_richter_magnitude_at_origin(m_dist, d),
                original_dist: d,
            },
            wiki::generate_magnitude_at_source_steps(m_dist, d),
        ))
    }
}
