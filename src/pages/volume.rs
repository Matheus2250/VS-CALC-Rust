//! Volume page + 3D preview (port of `src/pages/Volume.tsx` and `VolumeVisualizer.tsx`).

use crate::format::{fmt, read_number, NumericRules};
use crate::formulas::volume as vol;
use crate::pages::{
    calculate_button, calculator_actions, formula_display, show_calc_error, Actions, PageAction,
};
use crate::render3d::{human_mesh_scaled, rgb, Mesh, SceneViewState, INNER_COLOR, SHAPE_COLOR};
use crate::route::Route;
use crate::theme::Theme;
use crate::ui::{self, number_field, result_infobox, results_grid, CalcState};
use crate::wiki;
use eframe::egui::Ui;
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum VolumeType {
    Sphere,
    Cylinder,
    Cone,
    Ellipsoid,
    Box,
    Hemisphere,
    Frustum,
    HollowCylinder,
    HollowSphere,
}

impl VolumeType {
    const ALL: [Self; 9] = [
        Self::Sphere,
        Self::Cylinder,
        Self::Cone,
        Self::Ellipsoid,
        Self::Box,
        Self::Hemisphere,
        Self::Frustum,
        Self::HollowCylinder,
        Self::HollowSphere,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Ellipsoid => "Ellipsoid",
            Self::Box => "Box",
            Self::Hemisphere => "Hemisphere",
            Self::Frustum => "Frustum",
            Self::HollowCylinder => "Hollow Cylinder",
            Self::HollowSphere => "Hollow Sphere",
        }
    }
    fn formula(self) -> &'static str {
        match self {
            Self::Sphere => "V = (4/3)πr³",
            Self::Cylinder => "V = πr²h",
            Self::Cone => "V = (1/3)πr²h",
            Self::Ellipsoid => "V = (4/3)πabc",
            Self::Box => "V = l × w × h",
            Self::Hemisphere => "V = (2/3)πr³",
            Self::Frustum => "V = (1/3)πh(r₁² + r₁r₂ + r₂²)",
            Self::HollowCylinder => "V = πh(R² - r²)",
            Self::HollowSphere => "V = (4/3)π(R³ - r³)",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Sphere => "sphere",
            Self::Cylinder => "cylinder",
            Self::Cone => "cone",
            Self::Ellipsoid => "ellipsoid",
            Self::Box => "box",
            Self::Hemisphere => "hemisphere",
            Self::Frustum => "frustum",
            Self::HollowCylinder => "hollowCylinder",
            Self::HollowSphere => "hollowSphere",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct VolumeDimensions {
    pub radius: Option<f32>,
    pub height: Option<f32>,
    pub length: Option<f32>,
    pub width: Option<f32>,
    pub semi_a: Option<f32>,
    pub semi_b: Option<f32>,
    pub semi_c: Option<f32>,
    pub top_radius: Option<f32>,
    pub bottom_radius: Option<f32>,
    pub outer_radius: Option<f32>,
    pub inner_radius: Option<f32>,
}

fn pos(v: Option<f32>) -> bool {
    v.map(|x| x.is_finite() && x > 0.0).unwrap_or(false)
}

fn nonneg(v: Option<f32>) -> bool {
    v.map(|x| x.is_finite() && x >= 0.0).unwrap_or(false)
}

pub fn volume_dimensions_valid(vtype: VolumeType, d: &VolumeDimensions) -> bool {
    match vtype {
        VolumeType::Sphere | VolumeType::Hemisphere => pos(d.radius),
        VolumeType::Cylinder | VolumeType::Cone => pos(d.radius) && pos(d.height),
        VolumeType::Ellipsoid => pos(d.semi_a) && pos(d.semi_b) && pos(d.semi_c),
        VolumeType::Box => pos(d.length) && pos(d.width) && pos(d.height),
        VolumeType::Frustum => pos(d.top_radius) && pos(d.bottom_radius) && pos(d.height),
        VolumeType::HollowCylinder => match (d.outer_radius, d.inner_radius) {
            (Some(o), Some(i)) if nonneg(d.inner_radius) => {
                o.is_finite() && o > 0.0 && i < o && pos(d.height)
            }
            _ => false,
        },
        VolumeType::HollowSphere => match (d.outer_radius, d.inner_radius) {
            (Some(o), Some(i)) if nonneg(d.inner_radius) => o.is_finite() && o > 0.0 && i < o,
            _ => false,
        },
    }
}

fn positive_or(v: Option<f32>, fallback: f64) -> f64 {
    match v {
        Some(x) if x.is_finite() && x > 0.0 => (x as f64).max(0.0001),
        _ => fallback.max(0.0001),
    }
}

fn nonneg_or(v: Option<f32>, fallback: f64) -> f64 {
    match v {
        Some(x) if x.is_finite() => (x as f64).max(0.0),
        _ => fallback.max(0.0),
    }
}

fn shape_extent(vtype: VolumeType, d: &VolumeDimensions) -> (f64, f64, f64) {
    let radius = positive_or(d.radius, 1.0);
    let height = positive_or(d.height, 1.0);
    let length = positive_or(d.length, 1.0);
    let width = positive_or(d.width, 1.0);
    let semi_a = positive_or(d.semi_a, 1.0);
    let semi_b = positive_or(d.semi_b, 1.0);
    let semi_c = positive_or(d.semi_c, 1.0);
    let top = positive_or(d.top_radius, 0.5);
    let bottom = positive_or(d.bottom_radius, 1.0);
    let outer = positive_or(d.outer_radius, 1.0);
    match vtype {
        VolumeType::Sphere => (radius, radius, radius * 2.0),
        VolumeType::Cylinder | VolumeType::Cone => (radius, radius, height),
        VolumeType::Ellipsoid => (semi_a, semi_b, semi_c * 2.0),
        VolumeType::Box => (length / 2.0, width / 2.0, height),
        VolumeType::Hemisphere => (radius, radius, radius),
        VolumeType::Frustum => {
            let r = top.max(bottom);
            (r, r, height)
        }
        VolumeType::HollowCylinder => (outer, outer, height),
        VolumeType::HollowSphere => (outer, outer, outer * 2.0),
    }
}

pub fn build_volume_meshes(vtype: VolumeType, d: &VolumeDimensions) -> Vec<Mesh> {
    let outer_color = rgb(SHAPE_COLOR);
    let inner_color = rgb(INNER_COLOR);
    let raw_radius = positive_or(d.radius, 1.0);
    let raw_height = positive_or(d.height, 1.0);
    let raw_length = positive_or(d.length, 1.0);
    let raw_width = positive_or(d.width, 1.0);
    let raw_semi_a = positive_or(d.semi_a, 1.0);
    let raw_semi_b = positive_or(d.semi_b, 1.0);
    let raw_semi_c = positive_or(d.semi_c, 1.0);
    let raw_top = positive_or(d.top_radius, 0.5);
    let raw_bottom = positive_or(d.bottom_radius, 1.0);
    let raw_outer = positive_or(d.outer_radius, 1.0);
    let raw_inner = nonneg_or(d.inner_radius, 0.5);
    let (ex, ez, eh) = shape_extent(vtype, d);
    let human_x_m = ex + (ex * 0.35).max(1.0);
    let norm = ex
        .max(ez)
        .max(eh)
        .max(human_x_m + 0.3)
        .max(1.75)
        .max(1e-12);
    if !norm.is_finite() || norm <= 0.0 {
        return Vec::new();
    }
    let u = |m: f64| -> f32 { (m / norm) as f32 };
    let radius = u(raw_radius);
    let height = u(raw_height);
    let length = u(raw_length);
    let width = u(raw_width);
    let semi_a = u(raw_semi_a);
    let semi_b = u(raw_semi_b);
    let semi_c = u(raw_semi_c);
    let top = u(raw_top);
    let bottom = u(raw_bottom);
    let outer = u(raw_outer);
    let inner = u(raw_inner);

    let shape = match vtype {
        VolumeType::Sphere => Mesh::ellipsoid(
            Vec3::new(0.0, radius, 0.0),
            Vec3::splat(radius),
            outer_color,
            36,
            24,
        ),
        VolumeType::Cylinder => Mesh::lathe(
            Vec3::ZERO,
            &[(radius, 0.0), (radius, height)],
            outer_color,
            40,
            true,
            true,
        ),
        VolumeType::Cone => Mesh::lathe(
            Vec3::ZERO,
            &[(radius, 0.0), (0.0, height)],
            outer_color,
            40,
            true,
            false,
        ),
        VolumeType::Ellipsoid => Mesh::ellipsoid(
            Vec3::new(0.0, semi_c, 0.0),
            Vec3::new(semi_a, semi_c, semi_b),
            outer_color,
            36,
            24,
        ),
        VolumeType::Box => Mesh::box_mesh(
            Vec3::new(0.0, height / 2.0, 0.0),
            Vec3::new(length, height, width),
            outer_color,
        ),
        VolumeType::Hemisphere => {
            let n = 14;
            let mut profile = Vec::with_capacity(n + 1);
            for k in 0..=n {
                let theta = (k as f32 / n as f32) * (std::f32::consts::PI / 2.0);
                profile.push((radius * theta.cos(), radius * theta.sin()));
            }
            Mesh::lathe(Vec3::ZERO, &profile, outer_color, 40, true, false)
        }
        VolumeType::Frustum => Mesh::lathe(
            Vec3::ZERO,
            &[(bottom, 0.0), (top, height)],
            outer_color,
            40,
            true,
            true,
        ),
        VolumeType::HollowCylinder => Mesh::hollow_cylinder_colored(
            Vec3::ZERO,
            0.0,
            height,
            outer,
            inner.min(outer * 0.999),
            outer_color,
            outer_color,
            40,
        ),
        VolumeType::HollowSphere => Mesh::hollow_sphere_cutaway_colored(
            Vec3::new(0.0, outer, 0.0),
            outer,
            inner.min(outer * 0.999),
            outer_color,
            inner_color,
        ),
    };
    let human = human_mesh_scaled(Vec3::new(u(human_x_m), 0.0, 0.0), u(1.0));
    vec![shape, human]
}

#[derive(Clone, Copy)]
struct VolumeResult {
    m3: f64,
    cm3: f64,
}

pub struct VolumePage {
    volume_type: VolumeType,
    radius: String,
    height: String,
    length: String,
    width: String,
    semi_a: String,
    semi_b: String,
    semi_c: String,
    top_radius: String,
    bottom_radius: String,
    outer_radius: String,
    inner_radius: String,
    calc: CalcState<VolumeResult>,
    viewer: SceneViewState,
}

impl Default for VolumePage {
    fn default() -> Self {
        Self {
            volume_type: VolumeType::Sphere,
            radius: String::new(),
            height: String::new(),
            length: String::new(),
            width: String::new(),
            semi_a: String::new(),
            semi_b: String::new(),
            semi_c: String::new(),
            top_radius: String::new(),
            bottom_radius: String::new(),
            outer_radius: String::new(),
            inner_radius: String::new(),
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
const NON_NEGATIVE: NumericRules = NumericRules {
    min: Some(0.0),
    max: None,
    exclusive_min: false,
    exclusive_max: false,
};
const HOLLOW_RADIUS_ERROR: &str = "The inner radius must be smaller than the outer radius.";

fn finite_or_undefined(raw: &str) -> Option<f32> {
    let n = raw.trim().parse::<f32>().ok()?;
    if n.is_finite() {
        Some(n)
    } else {
        None
    }
}

impl VolumePage {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.volume_type.key(),
            self.radius,
            self.height,
            self.length,
            self.width,
            self.semi_a,
            self.semi_b,
            self.semi_c,
            self.top_radius,
            self.bottom_radius,
            self.outer_radius,
            self.inner_radius
        )
    }

    fn dimensions(&self) -> VolumeDimensions {
        VolumeDimensions {
            radius: finite_or_undefined(&self.radius),
            height: finite_or_undefined(&self.height),
            length: finite_or_undefined(&self.length),
            width: finite_or_undefined(&self.width),
            semi_a: finite_or_undefined(&self.semi_a),
            semi_b: finite_or_undefined(&self.semi_b),
            semi_c: finite_or_undefined(&self.semi_c),
            top_radius: finite_or_undefined(&self.top_radius),
            bottom_radius: finite_or_undefined(&self.bottom_radius),
            outer_radius: finite_or_undefined(&self.outer_radius),
            inner_radius: finite_or_undefined(&self.inner_radius),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
        let description = format!(
            "Calculate the volume of a {}.",
            self.volume_type.label().to_lowercase()
        );
        if ui::calculator_header(ui, theme, "Scaling", "Volume", &description) {
            actions.push(PageAction::Navigate(Route::Home));
        }
        ui.add_space(6.0);
        let tabs: Vec<(VolumeType, &str)> =
            VolumeType::ALL.iter().map(|t| (*t, t.label())).collect();
        ui::tabs(ui, theme, &tabs, &mut self.volume_type);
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
                                ("Volume", format!("{} m³", fmt(res.m3))),
                                ("In cm³", format!("{} cm³", fmt(res.cm3))),
                            ],
                        );
                    }
                });
                if result.is_some() {
                    calculator_actions(ui, theme, wiki_data.as_ref(), actions);
                }
            },
            |ui| {
                match self.volume_type {
                    VolumeType::Sphere | VolumeType::Hemisphere => {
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
                    VolumeType::Cylinder | VolumeType::Cone => {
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
                    VolumeType::Ellipsoid => {
                        number_field(
                            ui,
                            theme,
                            &mut self.semi_a,
                            "Semi-axis A (meters)",
                            "e.g. 4",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.semi_b,
                            "Semi-axis B (meters)",
                            "e.g. 3",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.semi_c,
                            "Semi-axis C (meters)",
                            "e.g. 2",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    VolumeType::Box => {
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
                    VolumeType::Frustum => {
                        number_field(
                            ui,
                            theme,
                            &mut self.top_radius,
                            "Top Radius (meters)",
                            "e.g. 2",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.bottom_radius,
                            "Bottom Radius (meters)",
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
                            "e.g. 4",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                    VolumeType::HollowCylinder => {
                        number_field(
                            ui,
                            theme,
                            &mut self.outer_radius,
                            "Outer Radius (meters)",
                            "e.g. 5",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.inner_radius,
                            "Inner Radius (meters)",
                            "e.g. 3",
                            NON_NEGATIVE,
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
                    VolumeType::HollowSphere => {
                        number_field(
                            ui,
                            theme,
                            &mut self.outer_radius,
                            "Outer Radius (meters)",
                            "e.g. 10",
                            POSITIVE,
                            show_errors,
                            None,
                            None,
                        );
                        number_field(
                            ui,
                            theme,
                            &mut self.inner_radius,
                            "Inner Radius (meters)",
                            "e.g. 8",
                            NON_NEGATIVE,
                            show_errors,
                            None,
                            None,
                        );
                    }
                }
                if calculate_button(ui, theme, "Calculate volume") {
                    calculate_clicked = true;
                }
                show_calc_error(ui, theme, error.as_deref());
                ui.add_space(12.0);
                formula_display(ui, theme, self.volume_type.formula());
            },
        );

        // 3D preview.
        ui.add_space(14.0);
        let dims = self.dimensions();
        let ready = volume_dimensions_valid(self.volume_type, &dims);
        self.viewer.reset_view_if_needed();
        self.viewer.show(
            ui,
            theme,
            "3D Preview",
            ready,
            "Enter dimensions to see 3D preview",
            &format!(
                "volume-{}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}-{:?}",
                self.volume_type.key(),
                dims.radius.map(f32::to_bits),
                dims.height.map(f32::to_bits),
                dims.length.map(f32::to_bits),
                dims.width.map(f32::to_bits),
                dims.semi_a.map(f32::to_bits),
                dims.semi_b.map(f32::to_bits),
                dims.semi_c.map(f32::to_bits),
                dims.top_radius.map(f32::to_bits),
                dims.bottom_radius.map(f32::to_bits),
                dims.outer_radius.map(f32::to_bits),
                dims.inner_radius.map(f32::to_bits),
            ),
            &format!("volume_{}", self.volume_type.key()),
            "Red figure = 1.75 m human",
            || build_volume_meshes(self.volume_type, &dims),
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

    fn compute(&self) -> Result<(VolumeResult, wiki::WikiExportData), Option<String>> {
        let (volume_m3, export) = match self.volume_type {
            VolumeType::Sphere => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                (vol::sphere(r), wiki::generate_sphere_steps(r))
            }
            VolumeType::Cylinder => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                (vol::cylinder(r, h), wiki::generate_cylinder_steps(r, h))
            }
            VolumeType::Cone => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                (vol::cone(r, h), wiki::generate_cone_steps(r, h))
            }
            VolumeType::Ellipsoid => {
                let a = read_number(&self.semi_a, POSITIVE).ok().ok_or(None)?;
                let b = read_number(&self.semi_b, POSITIVE).ok().ok_or(None)?;
                let c = read_number(&self.semi_c, POSITIVE).ok().ok_or(None)?;
                (
                    vol::ellipsoid(a, b, c),
                    wiki::generate_ellipsoid_steps(a, b, c),
                )
            }
            VolumeType::Box => {
                let l = read_number(&self.length, POSITIVE).ok().ok_or(None)?;
                let w = read_number(&self.width, POSITIVE).ok().ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                (vol::box_volume(l, w, h), wiki::generate_box_steps(l, w, h))
            }
            VolumeType::Hemisphere => {
                let r = read_number(&self.radius, POSITIVE).ok().ok_or(None)?;
                (vol::hemisphere(r), wiki::generate_hemisphere_steps(r))
            }
            VolumeType::Frustum => {
                let t = read_number(&self.top_radius, POSITIVE).ok().ok_or(None)?;
                let b = read_number(&self.bottom_radius, POSITIVE)
                    .ok()
                    .ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                (vol::frustum(t, b, h), wiki::generate_frustum_steps(t, b, h))
            }
            VolumeType::HollowCylinder => {
                let o = read_number(&self.outer_radius, POSITIVE).ok().ok_or(None)?;
                let i = read_number(&self.inner_radius, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                let h = read_number(&self.height, POSITIVE).ok().ok_or(None)?;
                if i >= o {
                    return Err(Some(HOLLOW_RADIUS_ERROR.to_string()));
                }
                (
                    vol::hollow_cylinder(o, i, h),
                    wiki::generate_hollow_cylinder_steps(o, i, h),
                )
            }
            VolumeType::HollowSphere => {
                let o = read_number(&self.outer_radius, POSITIVE).ok().ok_or(None)?;
                let i = read_number(&self.inner_radius, NON_NEGATIVE)
                    .ok()
                    .ok_or(None)?;
                if i >= o {
                    return Err(Some(HOLLOW_RADIUS_ERROR.to_string()));
                }
                (
                    vol::hollow_sphere(o, i),
                    wiki::generate_hollow_sphere_steps(o, i),
                )
            }
        };
        Ok((
            VolumeResult {
                m3: volume_m3,
                cm3: vol::m3_to_cm3(volume_m3),
            },
            export,
        ))
    }
}
