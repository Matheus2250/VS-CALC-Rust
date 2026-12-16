//! Conversions page (port of `src/pages/Conversions.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{
    get_speed_tier, joules_to_tnt, speed_conversions, JoulesToTnt, SpeedConversions,
};
use crate::pages::{calculate_button, show_calc_error, Actions, PageAction};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox_with, results_grid, tier_display, CalcState};
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConversionType {
    Energy,
    Speed,
    Distance,
    Volume,
}

const OPTIONS: &[(ConversionType, &str)] = &[
    (ConversionType::Energy, "Energy"),
    (ConversionType::Speed, "Speed"),
    (ConversionType::Distance, "Distance"),
    (ConversionType::Volume, "Volume"),
];

fn description(t: ConversionType) -> &'static str {
    match t {
        ConversionType::Energy => "Convert between all energy units (Joules, TNT, Foe, etc)",
        ConversionType::Speed => "Convert between different speed units",
        ConversionType::Distance => "Convert between different distance units",
        ConversionType::Volume => "Convert between common volume units",
    }
}

const TNT_JOULES: f64 = 4.184e9;
const MPH_TO_MS: f64 = 0.44704;
const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};

const ENERGY_UNITS: &[(&str, &str, f64)] = &[
    ("joules", "Joules", 1.0),
    ("kilojoules", "Kilojoules", 1e3),
    ("megajoules", "Megajoules", 1e6),
    ("gigajoules", "Gigajoules", 1e9),
    ("tons", "Tons of TNT", TNT_JOULES),
    ("kilotons", "Kilotons of TNT", TNT_JOULES * 1e3),
    ("megatons", "Megatons of TNT", TNT_JOULES * 1e6),
    ("gigatons", "Gigatons of TNT", TNT_JOULES * 1e9),
    ("teratons", "Teratons of TNT", TNT_JOULES * 1e12),
    ("petatons", "Petatons of TNT", TNT_JOULES * 1e15),
    ("exatons", "Exatons of TNT", TNT_JOULES * 1e18),
    ("zettatons", "Zettatons of TNT", TNT_JOULES * 1e21),
    ("yottatons", "Yottatons of TNT", TNT_JOULES * 1e24),
    ("foe", "Foe (10^51 Ergs)", 1e44),
];

const SPEED_UNITS: &[(&str, &str)] = &[
    ("ms", "m/s"),
    ("kmh", "km/h"),
    ("mph", "mph"),
    ("mach", "Mach"),
];
const DIST_UNITS: &[(&str, &str)] = &[
    ("m", "Meters"),
    ("km", "Kilometers"),
    ("mi", "Miles"),
    ("ft", "Feet"),
    ("ly", "Light-years"),
    ("au", "AU"),
];
const VOLUME_UNITS: &[(&str, &str)] = &[
    ("m3", "Cubic Meters (m³)"),
    ("l", "Liters (L)"),
    ("ml", "Milliliters (mL)"),
    ("cm3", "Cubic Centimeters (cm³)"),
    ("in3", "Cubic Inches (in³)"),
    ("ft3", "Cubic Feet (ft³)"),
    ("yd3", "Cubic Yards (yd³)"),
    ("gal_us", "US Gallons"),
];

#[derive(Clone)]
pub enum ConversionResult {
    Energy(JoulesToTnt),
    Speed(SpeedConversions),
    Distance {
        meters: f64,
        kilometers: f64,
        miles: f64,
        feet: f64,
        light_years: f64,
        au: f64,
    },
    Volume {
        cubic_meters: f64,
        liters: f64,
        milliliters: f64,
        cubic_centimeters: f64,
        cubic_inches: f64,
        cubic_feet: f64,
        cubic_yards: f64,
        gallons_us: f64,
    },
}

pub struct ConversionsPage {
    conv_type: ConversionType,
    energy_value: String,
    energy_unit: usize,
    speed_value: String,
    speed_unit: usize,
    dist_value: String,
    dist_unit: usize,
    volume_value: String,
    volume_unit: usize,
    calc: CalcState<ConversionResult>,
}

impl Default for ConversionsPage {
    fn default() -> Self {
        Self {
            conv_type: ConversionType::Energy,
            energy_value: String::new(),
            energy_unit: 0,
            speed_value: String::new(),
            speed_unit: 0,
            dist_value: String::new(),
            dist_unit: 0,
            volume_value: String::new(),
            volume_unit: 0,
            calc: CalcState::new(),
        }
    }
}

impl ConversionsPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.conv_type as u8,
            self.energy_value,
            self.energy_unit,
            self.speed_value,
            self.speed_unit,
            self.dist_value,
            self.dist_unit,
            self.volume_value,
            self.volume_unit
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Physics",
            "Conversions",
            description(self.conv_type),
        ) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        ui::tabs(ui, theme, OPTIONS, &mut self.conv_type);
        ui.add_space(8.0);

        let key = self.key();
        let show_errors = self.calc.error(&key).is_some();
        let result = self.calc.result(&key).cloned();
        let error = self.calc.error(&key).map(|s| s.to_string());
        let mut calculate_clicked = false;

        ui::calc_layout(
            ui,
            |ui| {
                result_infobox_with(
                    ui,
                    theme,
                    result.is_some(),
                    None,
                    Some("Enter a value and press Convert to see every unit here."),
                    |ui| {
                    if let Some(res) = &result {
                        match res {
                            ConversionResult::Energy(tnt) => {
                                tier_display(
                                    ui,
                                    theme,
                                    "Attack Potency Tier",
                                    get_tier_from_joules(tnt.joules).as_deref().unwrap_or("—"),
                                );
                                ui.add_space(6.0);
                                ui::h3(ui, theme, "Conversion Results");
                                results_grid(
                                    ui,
                                    theme,
                                    &[
                                        ("Joules", fmt(tnt.joules)),
                                        ("Kilojoules", fmt(tnt.kilojoules)),
                                        ("Megajoules", fmt(tnt.megajoules)),
                                        ("Gigajoules", fmt(tnt.gigajoules)),
                                        ("Tons (TNT)", fmt(tnt.tons_of_tnt)),
                                        ("Kilotons", fmt(tnt.kilotons_of_tnt)),
                                        ("Megatons", fmt(tnt.megatons_of_tnt)),
                                        ("Gigatons", fmt(tnt.gigatons_of_tnt)),
                                        ("Teratons", fmt(tnt.teratons_of_tnt)),
                                        ("Petatons", fmt(tnt.petatons_of_tnt)),
                                        ("Exatons", fmt(tnt.exatons_of_tnt)),
                                        ("Zettatons", fmt(tnt.zettatons_of_tnt)),
                                        ("Yottatons", fmt(tnt.yottatons_of_tnt)),
                                        ("Foe (10^51 Ergs)", fmt(tnt.foe)),
                                    ],
                                );
                            }
                            ConversionResult::Speed(c) => {
                                tier_display(
                                    ui,
                                    theme,
                                    "Speed Tier",
                                    get_speed_tier(c.ms).unwrap_or("—"),
                                );
                                ui.add_space(6.0);
                                ui::h3(ui, theme, "Conversion Results");
                                results_grid(
                                    ui,
                                    theme,
                                    &[
                                        ("m/s", fmt(c.ms)),
                                        ("km/h", fmt(c.kmh)),
                                        ("mph", fmt(c.mph)),
                                        ("Mach", fmt(c.mach)),
                                        ("% of Light", format!("{}%", fmt(c.percent_c))),
                                    ],
                                );
                            }
                            ConversionResult::Distance {
                                meters,
                                kilometers,
                                miles,
                                feet,
                                light_years,
                                au,
                            } => {
                                results_grid(
                                    ui,
                                    theme,
                                    &[
                                        ("Meters", fmt(*meters)),
                                        ("Kilometers", fmt(*kilometers)),
                                        ("Miles", fmt(*miles)),
                                        ("Feet", fmt(*feet)),
                                        ("Light-years", fmt(*light_years)),
                                        ("AU", fmt(*au)),
                                    ],
                                );
                            }
                            ConversionResult::Volume {
                                cubic_meters,
                                liters,
                                milliliters,
                                cubic_centimeters,
                                cubic_inches,
                                cubic_feet,
                                cubic_yards,
                                gallons_us,
                            } => {
                                results_grid(
                                    ui,
                                    theme,
                                    &[
                                        ("Cubic Meters (m³)", fmt(*cubic_meters)),
                                        ("Liters (L)", fmt(*liters)),
                                        ("Milliliters (mL)", fmt(*milliliters)),
                                        ("Cubic Centimeters (cm³)", fmt(*cubic_centimeters)),
                                        ("Cubic Inches (in³)", fmt(*cubic_inches)),
                                        ("Cubic Feet (ft³)", fmt(*cubic_feet)),
                                        ("Cubic Yards (yd³)", fmt(*cubic_yards)),
                                        ("US Gallons", fmt(*gallons_us)),
                                    ],
                                );
                            }
                        }
                    }
                    },
                );
            },
            |ui| {
                match self.conv_type {
                    ConversionType::Energy => {
                        number_field(
                            ui,
                            theme,
                            &mut self.energy_value,
                            "Energy Value",
                            "e.g. 1",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Energy unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = ENERGY_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l, _))| (i, *l))
                            .collect();
                        ui::select(ui, "energy-unit", &mut self.energy_unit, &items);
                    }
                    ConversionType::Speed => {
                        number_field(
                            ui,
                            theme,
                            &mut self.speed_value,
                            "Speed",
                            "e.g. 343",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Speed unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = SPEED_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l))| (i, *l))
                            .collect();
                        ui::select(ui, "speed-unit", &mut self.speed_unit, &items);
                    }
                    ConversionType::Distance => {
                        number_field(
                            ui,
                            theme,
                            &mut self.dist_value,
                            "Distance",
                            "e.g. 1000",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Distance unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = DIST_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l))| (i, *l))
                            .collect();
                        ui::select(ui, "dist-unit", &mut self.dist_unit, &items);
                    }
                    ConversionType::Volume => {
                        number_field(
                            ui,
                            theme,
                            &mut self.volume_value,
                            "Volume",
                            "e.g. 1",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                        ui.label(
                            egui::RichText::new("Volume unit")
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                        let items: Vec<(usize, &str)> = VOLUME_UNITS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, l))| (i, *l))
                            .collect();
                        ui::select(ui, "volume-unit", &mut self.volume_unit, &items);
                    }
                }
                if calculate_button(ui, theme, "Convert") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
            },
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Some(res) => self.calc.set_ok(k, res, None),
                None => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Option<ConversionResult> {
        match self.conv_type {
            ConversionType::Energy => {
                let val = read_number(&self.energy_value, NON_NEGATIVE).ok()?;
                let factor = ENERGY_UNITS.get(self.energy_unit)?.2;
                Some(ConversionResult::Energy(joules_to_tnt(val * factor)))
            }
            ConversionType::Speed => {
                let raw = read_number(&self.speed_value, NON_NEGATIVE).ok()?;
                let unit = SPEED_UNITS.get(self.speed_unit)?.0;
                let ms = match unit {
                    "kmh" => raw / 3.6,
                    "mph" => raw * MPH_TO_MS,
                    "mach" => raw * 343.0,
                    _ => raw,
                };
                Some(ConversionResult::Speed(speed_conversions(ms)))
            }
            ConversionType::Distance => {
                let raw = read_number(&self.dist_value, NON_NEGATIVE).ok()?;
                let unit = DIST_UNITS.get(self.dist_unit)?.0;
                let mut meters = raw;
                match unit {
                    "km" => meters *= 1000.0,
                    "mi" => meters *= 1609.34,
                    "ft" => meters *= 0.3048,
                    "ly" => meters *= 9.461e15,
                    "au" => meters *= 1.496e11,
                    _ => {}
                }
                Some(ConversionResult::Distance {
                    meters,
                    kilometers: meters / 1000.0,
                    miles: meters / 1609.34,
                    feet: meters / 0.3048,
                    light_years: meters / 9.461e15,
                    au: meters / 1.496e11,
                })
            }
            ConversionType::Volume => {
                let raw = read_number(&self.volume_value, NON_NEGATIVE).ok()?;
                let unit = VOLUME_UNITS.get(self.volume_unit)?.0;
                let mut cubic_meters = raw;
                match unit {
                    "l" => cubic_meters /= 1000.0,
                    "ml" => cubic_meters /= 1e6,
                    "cm3" => cubic_meters /= 1e6,
                    "in3" => cubic_meters *= 1.6387064e-5,
                    "ft3" => cubic_meters *= 0.028316846592,
                    "yd3" => cubic_meters *= 0.764554857984,
                    "gal_us" => cubic_meters *= 0.003785411784,
                    _ => {}
                }
                Some(ConversionResult::Volume {
                    cubic_meters,
                    liters: cubic_meters * 1000.0,
                    milliliters: cubic_meters * 1e6,
                    cubic_centimeters: cubic_meters * 1e6,
                    cubic_inches: cubic_meters / 1.6387064e-5,
                    cubic_feet: cubic_meters / 0.028316846592,
                    cubic_yards: cubic_meters / 0.764554857984,
                    gallons_us: cubic_meters / 0.003785411784,
                })
            }
        }
    }
}
