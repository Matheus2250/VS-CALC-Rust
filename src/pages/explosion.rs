//! Explosion Yield page + blast radius 3D scene (port of `Explosion.tsx` / `explosionModels.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::destruction::get_tier_from_joules;
use crate::formulas::energy::{joules_to_tnt, tnt_to_joules, JoulesToTnt};
use crate::formulas::explosion::{
    calculate_air_burst_yield_kilotons, calculate_ground_burst_yield, PRESSURE_VALUES,
};
use crate::pages::{calculate_button, calculator_actions, show_calc_error, Actions, PageAction};
use crate::render3d::{self, rgb, Mesh, SceneLabel, SceneViewState, HUMAN_HEIGHT_M};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, tier_display, CalcState};
use crate::wiki;
use eframe::egui::Ui;
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExplosionType {
    Air,
    Ground,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RadiusUnit {
    M,
    Km,
}

#[derive(Clone)]
struct ExplosionResult {
    joules: f64,
    tnt: JoulesToTnt,
    tier: String,
}

pub struct ExplosionPage {
    explosion_type: ExplosionType,
    radius: String,
    radius_unit: RadiusUnit,
    pressure_idx: usize,
    custom_pressure: String,
    use_custom_pressure: bool,
    calc: CalcState<ExplosionResult>,
    viewer: SceneViewState,
}

impl Default for ExplosionPage {
    fn default() -> Self {
        Self {
            explosion_type: ExplosionType::Air,
            radius: String::new(),
            radius_unit: RadiusUnit::M,
            pressure_idx: 6,
            custom_pressure: String::new(),
            use_custom_pressure: false,
            calc: CalcState::new(),
            viewer: SceneViewState::default(),
        }
    }
}

const POSITIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: true,
    exclusive_max: false,
};

impl ExplosionPage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.explosion_type as u8,
            self.radius,
            self.radius_unit as u8,
            self.pressure_idx,
            self.custom_pressure,
            self.use_custom_pressure
        )
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let description = match self.explosion_type {
            ExplosionType::Air => "Explosion energy from the blast radius of a standard nuclear air burst (near-total fatalities).",
            ExplosionType::Ground => "Explosion energy from the blast radius of a ground-level burst, for a chosen destruction level (pressure).",
        };
        if ui::calculator_header(ui, theme, "Energy", "Explosion Yield", description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs = [
            (ExplosionType::Air, "Air burst (nuclear)"),
            (ExplosionType::Ground, "Ground burst"),
        ];
        ui::tabs(ui, theme, &tabs, &mut self.explosion_type);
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
                                ("Energy", format!("{} J", fmt(res.joules))),
                                ("Tons of TNT", fmt(res.tnt.tons_of_tnt)),
                                ("Kilotons", fmt(res.tnt.kilotons_of_tnt)),
                                ("Megatons", fmt(res.tnt.megatons_of_tnt)),
                            ],
                        );
                    }
                });
                calculator_actions(ui, theme, wiki_data.as_ref(), actions);
            },
            |ui| {
                if self.explosion_type == ExplosionType::Ground {
                    ui.label(
                        egui::RichText::new("Destruction level (pressure)")
                            .size(14.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    // 0..12 = PRESSURE_VALUES, 12 = Custom
                    let mut items: Vec<(usize, String)> = PRESSURE_VALUES
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (i, format!("{} ({} psi)", p.name, p.psi)))
                        .collect();
                    items.push((PRESSURE_VALUES.len(), "Custom pressure…".to_string()));
                    let current_idx = if self.use_custom_pressure {
                        PRESSURE_VALUES.len()
                    } else {
                        self.pressure_idx
                    };
                    let mut selected = current_idx;
                    let label = items
                        .iter()
                        .find(|(i, _)| *i == selected)
                        .map(|(_, l)| l.clone())
                        .unwrap_or_default();
                    egui::ComboBox::from_id_salt("explosion-pressure")
                        .selected_text(label)
                        .width(ui.available_width().min(540.0))
                        .show_ui(ui, |ui| {
                            for (idx, name) in &items {
                                if ui.selectable_value(&mut selected, *idx, name).changed() {
                                    if *idx == PRESSURE_VALUES.len() {
                                        self.use_custom_pressure = true;
                                    } else {
                                        self.use_custom_pressure = false;
                                        self.pressure_idx = *idx;
                                    }
                                }
                            }
                        });
                    if !self.use_custom_pressure {
                        ui.label(
                            egui::RichText::new(PRESSURE_VALUES[self.pressure_idx].description)
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                    }
                }
                if self.explosion_type == ExplosionType::Ground && self.use_custom_pressure {
                    number_field(
                        ui,
                        theme,
                        &mut self.custom_pressure,
                        "Custom pressure (bar)",
                        "Pressure in bars",
                        POSITIVE,
                        show_errors,
                        None,
                        None,
                    );
                }
                number_field(
                    ui,
                    theme,
                    &mut self.radius,
                    "Blast radius",
                    "e.g. 500",
                    POSITIVE,
                    show_errors,
                    None,
                    None,
                );
                ui.label(
                    egui::RichText::new("Radius unit")
                        .size(12.0)
                        .color(theme.text_muted),
                );
                let unit_items = [(RadiusUnit::M, "meters"), (RadiusUnit::Km, "km")];
                ui::select(
                    ui,
                    "explosion-radius-unit",
                    &mut self.radius_unit,
                    &unit_items,
                );

                if calculate_button(ui, theme, "Calculate") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
            },
        );

        // Blast radius 3D preview (below the main layout, like the web page).
        ui.add_space(14.0);
        let radius_m = self
            .radius
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|r| r.is_finite() && *r > 0.0)
            .map(|r| {
                if self.radius_unit == RadiusUnit::Km {
                    r * 1000.0
                } else {
                    r
                }
            });
        let ready = radius_m.is_some();
        let r = radius_m.unwrap_or(1.0);
        let (_reference_name, footer) = explosion_footer(ready, r);
        let labels = if ready {
            explosion_labels(r)
        } else {
            Vec::new()
        };
        self.viewer.show_labeled(
            ui,
            theme,
            "Blast Radius 3D",
            ready,
            "Enter a radius to see the 3D preview",
            &format!("explosion-{}", r.to_bits()),
            &format!("explosion_{}m", r.round()),
            &footer,
            &labels,
            || build_explosion_meshes(r),
        );
        ui::muted(
            ui,
            theme,
            "3D preview: drag to rotate, right-drag to pan, scroll to zoom. The red ring on the ground is the blast radius; the reference object changes with the scale.",
        );

        if calculate_clicked {
            let k = self.key();
            match self.compute() {
                Some((res, export)) => self.calc.set_ok(k, res, Some(export)),
                None => self.calc.invalid(k),
            }
        }
    }

    fn compute(&self) -> Option<(ExplosionResult, wiki::WikiExportData)> {
        let mut pressure_bars = 0.0;
        if self.explosion_type == ExplosionType::Ground {
            if self.use_custom_pressure {
                pressure_bars = read_number(&self.custom_pressure, POSITIVE).ok()?;
            } else {
                pressure_bars = PRESSURE_VALUES.get(self.pressure_idx)?.bars;
            }
        }
        let radius_input = read_number(&self.radius, POSITIVE).ok()?;
        let radius_meters = if self.radius_unit == RadiusUnit::M {
            radius_input
        } else {
            radius_input * 1000.0
        };
        let radius_km = radius_meters / 1000.0;
        let (yield_tons, export) = match self.explosion_type {
            ExplosionType::Air => (
                calculate_air_burst_yield_kilotons(radius_km) * 1000.0,
                wiki::generate_air_burst_steps(radius_km),
            ),
            ExplosionType::Ground => (
                calculate_ground_burst_yield(radius_meters, pressure_bars),
                wiki::generate_ground_burst_steps(
                    radius_meters,
                    pressure_bars,
                    if self.use_custom_pressure {
                        "Custom"
                    } else {
                        PRESSURE_VALUES[self.pressure_idx].name
                    },
                ),
            ),
        };
        let joules = tnt_to_joules(yield_tons);
        Some((
            ExplosionResult {
                joules,
                tnt: joules_to_tnt(joules),
                tier: get_tier_from_joules(joules).unwrap_or_else(|| "—".into()),
            },
            export,
        ))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReferenceType {
    Human,
    Tower,
    Mountain,
    Earth,
}

fn reference_type(radius_m: f64) -> ReferenceType {
    if radius_m < 40.0 {
        ReferenceType::Human
    } else if radius_m < 2500.0 {
        ReferenceType::Tower
    } else if radius_m < 150_000.0 {
        ReferenceType::Mountain
    } else {
        ReferenceType::Earth
    }
}

#[derive(Clone, Copy)]
struct ReferenceConfig {
    name: &'static str,
    height: f64,
    half_width: f64,
}

fn reference_config(radius_m: f64) -> ReferenceConfig {
    match reference_type(radius_m) {
        ReferenceType::Human => ReferenceConfig {
            name: "Human (1.75 m)",
            height: HUMAN_HEIGHT_M as f64,
            half_width: 0.3,
        },
        ReferenceType::Tower => ReferenceConfig {
            name: "Eiffel Tower (330 m)",
            height: 330.0,
            half_width: 90.0,
        },
        ReferenceType::Mountain => ReferenceConfig {
            name: "Mt. Everest (8,848 m)",
            height: 8848.0,
            half_width: 8848.0 * 1.2,
        },
        ReferenceType::Earth => ReferenceConfig {
            name: "Earth (12,742 km)",
            height: 12_742_000.0,
            half_width: 6_371_000.0,
        },
    }
}

fn explosion_scene_norm(radius_m: f64, config: ReferenceConfig) -> Option<f64> {
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return None;
    }
    let norm = radius_m.max(config.height).max(config.half_width);
    if !norm.is_finite() || norm <= 0.0 {
        None
    } else {
        Some(norm)
    }
}

fn format_distance(meters: f64) -> String {
    if !meters.is_finite() {
        return format!("{meters} m");
    }
    let (value, unit) = if meters >= 1000.0 {
        (meters / 1000.0, "km")
    } else {
        (meters, "m")
    };
    let fixed = format!("{value:.2}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    let (int_part, frac_part) = match trimmed.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (trimmed, None),
    };
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    let bytes_len = int_part.len();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (bytes_len - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac_part {
        Some(frac) => format!("{grouped}.{frac} {unit}"),
        None => format!("{grouped} {unit}"),
    }
}

fn explosion_footer(ready: bool, r: f64) -> (String, String) {
    if !ready {
        return (
            String::new(),
            "Enter a radius to see the comparison".to_string(),
        );
    }
    let config = reference_config(r);
    (
        config.name.to_string(),
        format!("Red ring = blast radius · Reference: {}", config.name),
    )
}

/// Billboard labels for the explosion scene, matching the web `ExplosionVisualizer`.
pub fn explosion_labels(radius_m: f64) -> Vec<SceneLabel> {
    let config = reference_config(radius_m);
    let Some(norm) = explosion_scene_norm(radius_m, config) else {
        return Vec::new();
    };
    let r = (radius_m / norm) as f32;
    let hw = (config.half_width / norm) as f32;
    let ref_h = (config.height / norm) as f32;
    let ref_x = -(1.15 * r + hw);
    let depth = r.max(hw);
    let min_x = ref_x - hw;
    let max_x = 1.05 * r;
    let max_y = (r * CLOUD_TOP).max(ref_h) * 1.12;
    let dx = max_x - min_x;
    let dy = max_y;
    let dz = depth * 2.0;
    let frame_radius = ((dx * dx + dy * dy + dz * dz).sqrt() * 0.5).max(0.5);
    let label_size = if frame_radius.is_finite() && frame_radius > 0.0 {
        frame_radius * 0.05
    } else {
        0.05
    };
    vec![
        SceneLabel {
            text: config.name.to_string(),
            position: Vec3::new(ref_x, ref_h + label_size * 0.8, 0.0),
            size: label_size,
        },
        SceneLabel {
            text: format!("Blast radius: {}", format_distance(radius_m)),
            position: Vec3::new(0.0, r * CLOUD_TOP * 1.02, 0.0),
            size: label_size,
        },
    ]
}

fn lerp_color(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn mulberry32(seed: u32) -> impl FnMut() -> f32 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6d2b79f5);
        let mut t = a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (((t ^ (t >> 14)) as f64) / 4294967296.0) as f32
    }
}

const FIRE: u32 = 0xff9a3c;
const EMBER: u32 = 0xd8582b;
const SMOKE_LIGHT: u32 = 0xe3d9cf;
const SMOKE_DARK: u32 = 0x9c8b7e;
const DUST: u32 = 0xb59a80;
const CLOUD_TOP: f32 = 2.05;

/// Builds the mushroom cloud + ground blast ring + scale reference.
pub fn build_explosion_meshes(radius_m: f64) -> Vec<Mesh> {
    let config = reference_config(radius_m);
    let Some(norm) = explosion_scene_norm(radius_m, config) else {
        return Vec::new();
    };
    let r = (radius_m / norm) as f32;
    if !r.is_finite() || r <= 0.0 {
        return Vec::new();
    }
    let scaled = |m: f64| -> f32 { (m / norm) as f32 };
    let mut meshes = Vec::new();
    let fire = rgb(FIRE);
    let ember = rgb(EMBER);
    let smoke_light = rgb(SMOKE_LIGHT);
    let smoke_dark = rgb(SMOKE_DARK);
    let dust = rgb(DUST);
    let stem_height = 1.35 * r;
    let cap_center = stem_height + 0.14 * r;

    // Stem (lathe profile).
    let profile: [(f32, f32); 7] = [
        (0.34, 0.0),
        (0.24, 0.06),
        (0.17, 0.25),
        (0.15, 0.6),
        (0.17, 1.0),
        (0.26, 1.3),
        (0.3, 1.38),
    ];
    let mut stem = Mesh::new();
    for w in profile.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        let t_mid = ((y0 + y1) * 0.5) / 1.38;
        let col = if t_mid < 0.35 {
            lerp_color(fire, ember, t_mid / 0.35)
        } else {
            lerp_color(ember, smoke_dark, ((t_mid - 0.35) / 0.65).min(1.0))
        };
        stem.push(Mesh::lathe(
            Vec3::ZERO,
            &[(x0 * r, y0 * r), (x1 * r, y1 * r)],
            col,
            28,
            false,
            false,
        ));
    }
    meshes.push(stem);

    // Puffs.
    let mut puffs = Mesh::new();
    let mut rand = mulberry32(7);
    let cap_a = 0.62 * r;
    let cap_c = 0.34 * r;
    for _ in 0..64 {
        let theta = (1.0 - rand() * 1.25).clamp(-1.0, 1.0).acos();
        let phi = rand() * std::f32::consts::TAU;
        let y = cap_center + cap_c * theta.cos();
        let t = (theta.cos() + 0.3) / 1.3;
        let radius = r * (0.15 + rand() * 0.1);
        let col = lerp_color(ember, smoke_light, t.clamp(0.0, 1.0).powf(0.7));
        let pos = Vec3::new(
            cap_a * theta.sin() * phi.cos(),
            y,
            cap_a * theta.sin() * phi.sin(),
        );
        puffs.push(Mesh::ellipsoid(
            pos,
            Vec3::new(radius, radius * 0.88, radius),
            col,
            10,
            6,
        ));
    }
    for i in 0..22 {
        let phi = (i as f32 / 22.0) * std::f32::consts::TAU + rand() * 0.2;
        let rr = r * (0.46 + rand() * 0.08);
        let radius = r * (0.13 + rand() * 0.05);
        let col = lerp_color(fire, ember, 0.4 + rand() * 0.4);
        puffs.push(Mesh::ellipsoid(
            Vec3::new(rr * phi.cos(), cap_center - 0.16 * r, rr * phi.sin()),
            Vec3::splat(radius) * Vec3::new(1.0, 0.88, 1.0),
            col,
            10,
            6,
        ));
    }
    for _ in 0..18 {
        let y = r * (0.15 + rand() * 1.1);
        let phi = rand() * std::f32::consts::TAU;
        let rr = r * 0.15;
        let radius = r * (0.07 + rand() * 0.05);
        let col = lerp_color(ember, smoke_dark, y / stem_height);
        puffs.push(Mesh::ellipsoid(
            Vec3::new(rr * phi.cos(), y, rr * phi.sin()),
            Vec3::new(radius, radius * 0.88, radius),
            col,
            8,
            5,
        ));
    }
    for _ in 0..30 {
        let phi = rand() * std::f32::consts::TAU;
        let rr = r * (0.28 + rand() * 0.3);
        let radius = r * (0.07 + rand() * 0.06);
        let col = lerp_color(dust, smoke_dark, rand() * 0.4);
        puffs.push(Mesh::ellipsoid(
            Vec3::new(rr * phi.cos(), r * 0.04, rr * phi.sin()),
            Vec3::new(radius, radius * 0.88, radius),
            col,
            8,
            5,
        ));
    }
    meshes.push(puffs);

    // Ground blast zone: translucent-looking red disk + solid red ring.
    let mut disk = Mesh::new();
    let disk_col = [1.0, 0.45, 0.32];
    let seg = 64usize;
    for k in 0..seg {
        let a0 = k as f32 / seg as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / seg as f32 * std::f32::consts::TAU;
        let p0 = Vec3::new(r * a0.cos(), r * 0.002, r * a0.sin());
        let p1 = Vec3::new(r * a1.cos(), r * 0.002, r * a1.sin());
        disk.tri_unlit(Vec3::new(0.0, r * 0.002, 0.0), p0, p1, disk_col);
    }
    meshes.push(disk);
    let ring_col = rgb(0xe2412b);
    let mut ring = Mesh::new();
    for k in 0..80 {
        let a0 = k as f32 / 80.0 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / 80.0 * std::f32::consts::TAU;
        let ri = r * 0.985;
        let ro = r * 1.012;
        let y = r * 0.004;
        let pts = [
            Vec3::new(ri * a0.cos(), y, ri * a0.sin()),
            Vec3::new(ro * a0.cos(), y, ro * a0.sin()),
            Vec3::new(ro * a1.cos(), y, ro * a1.sin()),
            Vec3::new(ri * a1.cos(), y, ri * a1.sin()),
        ];
        ring.tri_unlit(pts[0], pts[1], pts[2], ring_col);
        ring.tri_unlit(pts[0], pts[2], pts[3], ring_col);
    }
    meshes.push(ring);

    // Scale reference on the left of the ring.
    let ref_type = reference_type(radius_m);
    let half_width = scaled(config.half_width);
    let ref_x = -(1.15 * r + half_width);

    match ref_type {
        ReferenceType::Human => {
            let scale = scaled(1.0);
            meshes.push(render3d::human_mesh_scaled(
                Vec3::new(ref_x, 0.0, 0.0),
                scale,
            ))
        }
        ReferenceType::Tower => {
            let tower_profile: [(f32, f32); 9] = [
                (scaled(88.0), scaled(0.0)),
                (scaled(66.0), scaled(45.0)),
                (scaled(50.0), scaled(80.0)),
                (scaled(36.0), scaled(120.0)),
                (scaled(22.0), scaled(175.0)),
                (scaled(12.0), scaled(235.0)),
                (scaled(6.0), scaled(285.0)),
                (scaled(3.0), scaled(300.0)),
                (scaled(0.0), scaled(300.0)),
            ];
            let mut tower = Mesh::new();
            let base = Vec3::new(ref_x, 0.0, 0.0);
            let body = rgb(0x7b5a3c);
            for w in tower_profile.windows(2) {
                tower.push(Mesh::lathe(
                    base,
                    &[(w[0].0, w[0].1), (w[1].0, w[1].1)],
                    body,
                    4,
                    w[0].1 == 0.0,
                    false,
                ));
            }
            for (y, side, thick) in [
                (scaled(57.0), scaled(82.0), scaled(6.0)),
                (scaled(115.0), scaled(62.0), scaled(5.0)),
                (scaled(276.0), scaled(18.0), scaled(4.0)),
            ] {
                tower.push(Mesh::box_mesh(
                    base + Vec3::new(0.0, y, 0.0),
                    Vec3::new(side, thick, side),
                    rgb(0x5e432c),
                ));
            }
            tower.push(Mesh::cylinder_between(
                base,
                scaled(300.0),
                scaled(330.0),
                scaled(1.6),
                scaled(0.8),
                rgb(0x3b3b3b),
                8,
                true,
            ));
            meshes.push(tower);
        }
        ReferenceType::Mountain => {
            let mut mountain = Mesh::new();
            let rock = rgb(0x7b7168);
            let rock_dark = rgb(0x5d564f);
            let snow = rgb(0xf3f6f9);
            let h = scaled(8848.0);
            let peaks = [
                (0.0f32, 0.0f32, 1.0f32, 1.3f32),
                (-h * 0.7, -h * 0.55, 0.62, 4.1),
                (h * 0.75, -h * 0.5, 0.5, 2.7),
            ];
            for (px, pz, scale, seed) in peaks {
                let hh = h * scale;
                let base_r = hh * 1.05;
                let c = Vec3::new(ref_x + px, 0.0, pz);
                let mut peak = Mesh::lathe(
                    c,
                    &[
                        (base_r, 0.0),
                        (base_r * 0.62, hh * 0.35),
                        (base_r * 0.3, hh * 0.7),
                        (0.0, hh),
                    ],
                    rock_dark,
                    14,
                    false,
                    false,
                );
                peak.push(Mesh::lathe(
                    c,
                    &[
                        (base_r * 0.34, hh * 0.68),
                        (base_r * 0.16, hh * 0.86),
                        (0.0, hh),
                    ],
                    snow,
                    14,
                    false,
                    false,
                ));
                let _ = (rock, seed);
                mountain.push(peak);
            }
            meshes.push(mountain);
        }
        ReferenceType::Earth => {
            let radius = scaled(6_371_000.0);
            if radius > 1e-6 {
                let center = Vec3::new(ref_x, radius, 0.0);
                let mut earth =
                    Mesh::ellipsoid(center, Vec3::splat(radius), rgb(0x1f5fae), 36, 22);
                // Procedural continents: tint some triangles green based on a simple latitude/longitude pattern.
                let land = rgb(0x4f8a3c);
                for tri in &mut earth.tris {
                    let c = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0 - center;
                    let n = c / radius;
                    let f = (n.x * 3.1 + (n.z * 2.3).sin()).sin()
                        + (n.y * 3.7 + (n.x * 2.6).cos()).sin()
                        + 0.6 * (n.z * 5.3 + n.y * 2.1).sin();
                    if f > 0.65 && n.y.abs() <= 0.9 {
                        tri.color = if f > 1.35 { rgb(0xa48d58) } else { land };
                    } else if n.y.abs() > 0.9 {
                        tri.color = rgb(0xeef3f7);
                    }
                }
                meshes.push(earth);
            }
        }
    }

    meshes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_distance_like_the_web() {
        assert_eq!(format_distance(25.0), "25 m");
        assert_eq!(format_distance(25.5), "25.5 m");
        assert_eq!(format_distance(25.556), "25.56 m");
        assert_eq!(format_distance(1000.0), "1 km");
        assert_eq!(format_distance(1_234_567.0), "1,234.57 km");
    }

    #[test]
    fn labels_include_reference_and_blast_radius() {
        let labels = explosion_labels(25.0);
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].text, "Human (1.75 m)");
        assert_eq!(labels[1].text, "Blast radius: 25 m");
        assert!(explosion_labels(f64::NAN).is_empty());
    }
}
