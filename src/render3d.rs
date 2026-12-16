//! Minimal software 3D renderer (z-buffer + flat shading) used by the Volume and Explosion
//! visualizers, plus mesh builders (shapes, human figure, mushroom cloud) and an egui viewer widget.

use crate::theme::Theme;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use glam::{Mat4, Vec3, Vec4};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub v: [Vec3; 3],
    pub color: [f32; 3],
    pub unlit: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub tris: Vec<Tri>,
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, other: Mesh) {
        self.tris.extend(other.tris);
    }
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3]) {
        self.tris.push(Tri {
            v: [a, b, c],
            color,
            unlit: false,
        });
    }
    pub fn tri_unlit(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3]) {
        self.tris.push(Tri {
            v: [a, b, c],
            color,
            unlit: true,
        });
    }

    /// UV sphere (or ellipsoid if radii differ) centered at `center`.
    pub fn ellipsoid(center: Vec3, radii: Vec3, color: [f32; 3], lon: usize, lat: usize) -> Mesh {
        let mut m = Mesh::new();
        let point = |i: usize, j: usize| -> Vec3 {
            let theta = (j as f32 / lat as f32) * std::f32::consts::PI;
            let phi = (i as f32 / lon as f32) * std::f32::consts::TAU;
            center
                + Vec3::new(
                    radii.x * theta.sin() * phi.cos(),
                    radii.y * theta.cos(),
                    radii.z * theta.sin() * phi.sin(),
                )
        };
        for j in 0..lat {
            for i in 0..lon {
                let a = point(i, j);
                let b = point(i + 1, j);
                let c = point(i + 1, j + 1);
                let d = point(i, j + 1);
                if j > 0 {
                    m.tri(a, b, c, color);
                }
                if j < lat - 1 {
                    m.tri(a, c, d, color);
                }
            }
        }
        m
    }

    pub fn sphere(center: Vec3, radius: f32, color: [f32; 3]) -> Mesh {
        Self::ellipsoid(center, Vec3::splat(radius), color, 28, 18)
    }

    /// Surface of revolution around the Y axis. `profile` is a list of (radius, y) ordered from
    /// bottom to top. `center` offsets the whole mesh. Caps are added when the end radius > 0.
    pub fn lathe(
        center: Vec3,
        profile: &[(f32, f32)],
        color: [f32; 3],
        segments: usize,
        close_bottom: bool,
        close_top: bool,
    ) -> Mesh {
        let mut m = Mesh::new();
        let ring = |k: usize, p: (f32, f32)| -> Vec3 {
            let a = (k as f32 / segments as f32) * std::f32::consts::TAU;
            center + Vec3::new(p.0 * a.cos(), p.1, p.0 * a.sin())
        };
        for w in profile.windows(2) {
            let (r0, y0) = w[0];
            let (r1, y1) = w[1];
            for k in 0..segments {
                let a = ring(k, (r0, y0));
                let b = ring(k + 1, (r0, y0));
                let c = ring(k + 1, (r1, y1));
                let d = ring(k, (r1, y1));
                if r0 > 1e-6 {
                    m.tri(a, b, c, color);
                }
                if r1 > 1e-6 {
                    m.tri(a, c, d, color);
                }
            }
        }
        if close_bottom {
            if let Some(&(r, y)) = profile.first() {
                if r > 1e-6 {
                    for k in 0..segments {
                        m.tri(
                            center + Vec3::new(0.0, y, 0.0),
                            ring(k + 1, (r, y)),
                            ring(k, (r, y)),
                            color,
                        );
                    }
                }
            }
        }
        if close_top {
            if let Some(&(r, y)) = profile.last() {
                if r > 1e-6 {
                    for k in 0..segments {
                        m.tri(
                            center + Vec3::new(0.0, y, 0.0),
                            ring(k, (r, y)),
                            ring(k + 1, (r, y)),
                            color,
                        );
                    }
                }
            }
        }
        m
    }

    /// Vertical frustum/cylinder from y0 to y1 with bottom radius rb and top radius rt.
    pub fn cylinder_between(
        center: Vec3,
        y0: f32,
        y1: f32,
        rb: f32,
        rt: f32,
        color: [f32; 3],
        segments: usize,
        caps: bool,
    ) -> Mesh {
        Self::lathe(center, &[(rb, y0), (rt, y1)], color, segments, caps, caps)
    }

    pub fn box_mesh(center: Vec3, size: Vec3, color: [f32; 3]) -> Mesh {
        let mut m = Mesh::new();
        let h = size * 0.5;
        let c = center;
        let p = |x: f32, y: f32, z: f32| c + Vec3::new(x * h.x, y * h.y, z * h.z);
        let faces: [([Vec3; 4],); 6] = [
            ([
                p(-1.0, -1.0, 1.0),
                p(1.0, -1.0, 1.0),
                p(1.0, 1.0, 1.0),
                p(-1.0, 1.0, 1.0),
            ],),
            ([
                p(1.0, -1.0, -1.0),
                p(-1.0, -1.0, -1.0),
                p(-1.0, 1.0, -1.0),
                p(1.0, 1.0, -1.0),
            ],),
            ([
                p(-1.0, 1.0, 1.0),
                p(1.0, 1.0, 1.0),
                p(1.0, 1.0, -1.0),
                p(-1.0, 1.0, -1.0),
            ],),
            ([
                p(-1.0, -1.0, -1.0),
                p(1.0, -1.0, -1.0),
                p(1.0, -1.0, 1.0),
                p(-1.0, -1.0, 1.0),
            ],),
            ([
                p(1.0, -1.0, 1.0),
                p(1.0, -1.0, -1.0),
                p(1.0, 1.0, -1.0),
                p(1.0, 1.0, 1.0),
            ],),
            ([
                p(-1.0, -1.0, -1.0),
                p(-1.0, -1.0, 1.0),
                p(-1.0, 1.0, 1.0),
                p(-1.0, 1.0, -1.0),
            ],),
        ];
        for (quad,) in faces {
            m.tri(quad[0], quad[1], quad[2], color);
            m.tri(quad[0], quad[2], quad[3], color);
        }
        m
    }

    /// Hollow cylinder (ring) with outer wall, inner wall and ring caps.
    pub fn hollow_cylinder(
        center: Vec3,
        y0: f32,
        y1: f32,
        outer: f32,
        inner: f32,
        color: [f32; 3],
        segments: usize,
    ) -> Mesh {
        let inner_col = [color[0] * 0.72, color[1] * 0.78, color[2] * 0.9];
        Self::hollow_cylinder_colored(
            center, y0, y1, outer, inner, color, inner_col, segments,
        )
    }

    /// Hollow cylinder with explicit outer and inner face colours.
    pub fn hollow_cylinder_colored(
        center: Vec3,
        y0: f32,
        y1: f32,
        outer: f32,
        inner: f32,
        color: [f32; 3],
        inner_col: [f32; 3],
        segments: usize,
    ) -> Mesh {
        let mut m =
            Mesh::cylinder_between(center, y0, y1, outer, outer, color, segments, inner <= 1e-6);
        if inner > 1e-6 {
            // Inner wall faces point inward: reverse winding.
            let mut wall = Mesh::lathe(
                center,
                &[(inner, y0), (inner, y1)],
                inner_col,
                segments,
                false,
                false,
            );
            for t in &mut wall.tris {
                t.v.swap(1, 2);
            }
            m.push(wall);
            // Ring caps top and bottom.
            for k in 0..segments {
                let a0 = (k as f32 / segments as f32) * std::f32::consts::TAU;
                let a1 = ((k + 1) as f32 / segments as f32) * std::f32::consts::TAU;
                for (y, up) in [(y0, false), (y1, true)] {
                    let p = |r: f32, a: f32| center + Vec3::new(r * a.cos(), y, r * a.sin());
                    let (i0, i1, o0, o1) = (p(inner, a0), p(inner, a1), p(outer, a0), p(outer, a1));
                    if up {
                        m.tri(i0, o0, o1, color);
                        m.tri(i0, o1, i1, color);
                    } else {
                        m.tri(i0, o1, o0, color);
                        m.tri(i0, i1, o1, color);
                    }
                }
            }
        }
        m
    }

    /// Hollow sphere cutaway: outer shell and inner shell open for a quarter, with ring faces.
    pub fn hollow_sphere_cutaway(center: Vec3, outer: f32, inner: f32, color: [f32; 3]) -> Mesh {
        let inner_col = [color[0] * 0.72, color[1] * 0.8, color[2] * 0.95];
        Self::hollow_sphere_cutaway_colored(center, outer, inner, color, inner_col)
    }

    /// Hollow sphere cutaway with explicit outer/inner colours; the cut ring faces use the inner
    /// colour and are rendered even when the inner radius is zero.
    pub fn hollow_sphere_cutaway_colored(
        center: Vec3,
        outer: f32,
        inner: f32,
        color: [f32; 3],
        inner_col: [f32; 3],
    ) -> Mesh {
        let mut m = Mesh::new();
        let sweep = std::f32::consts::PI * 1.5;
        let lon = 36usize;
        let lat = 18usize;
        let inner = inner.clamp(0.0, outer.max(0.0));
        for layer in 0..2 {
            let (radius, col, flip) = if layer == 0 {
                (outer, color, false)
            } else {
                (inner, inner_col, true)
            };
            if radius <= 1e-6 {
                continue;
            }
            let pt = |i: usize, j: usize| -> Vec3 {
                let theta = (j as f32 / lat as f32) * std::f32::consts::PI;
                let phi = (i as f32 / lon as f32) * sweep;
                center
                    + Vec3::new(
                        radius * theta.sin() * phi.cos(),
                        radius * theta.cos(),
                        radius * theta.sin() * phi.sin(),
                    )
            };
            for j in 0..lat {
                for i in 0..lon {
                    let a = pt(i, j);
                    let b = pt(i + 1, j);
                    let c = pt(i + 1, j + 1);
                    let d = pt(i, j + 1);
                    let mut push = |x: Vec3, y: Vec3, z: Vec3| {
                        if flip {
                            m.tri(x, z, y, col)
                        } else {
                            m.tri(x, y, z, col)
                        }
                    };
                    if j > 0 {
                        push(a, b, c);
                    }
                    if j < lat - 1 {
                        push(a, c, d);
                    }
                }
            }
        }
        // Ring caps at phi = 0 (plane z = 0, x >= 0) and phi = sweep (z <= 0, x = 0).
        if outer > 1e-6 {
            let ring_inner = inner.max(0.0);
            for k in 0..lat {
                let t0 = (k as f32 / lat as f32) * std::f32::consts::PI;
                let t1 = ((k + 1) as f32 / lat as f32) * std::f32::consts::PI;
                for cap in 0..2 {
                    let dir = |theta: f32, r: f32| -> Vec3 {
                        if cap == 0 {
                            center + Vec3::new(r * theta.sin(), r * theta.cos(), 0.0)
                        } else {
                            center + Vec3::new(0.0, r * theta.cos(), -r * theta.sin())
                        }
                    };
                    let i0 = dir(t0, ring_inner);
                    let i1 = dir(t1, ring_inner);
                    let o0 = dir(t0, outer);
                    let o1 = dir(t1, outer);
                    if ring_inner > 1e-6 {
                        m.tri(i0, o0, o1, inner_col);
                        m.tri(i0, o1, i1, inner_col);
                        m.tri(i0, o1, o0, inner_col);
                        m.tri(i0, i1, o1, inner_col);
                    } else {
                        m.tri(i0, o0, o1, inner_col);
                        m.tri(i0, o1, o0, inner_col);
                    }
                }
            }
        }
        m
    }
}

pub fn rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

pub const SHAPE_COLOR: u32 = 0x2f6fd6;
pub const INNER_COLOR: u32 = 0x9db8e3;
pub const HUMAN_HEIGHT_M: f32 = 1.75;
pub const HUMAN_COLOR: u32 = 0xd9362b;

/// Red human figure (1.75 m) used as a scale reference. Position is the feet center.
pub fn human_mesh(position: Vec3) -> Mesh {
    human_mesh_scaled(position, 1.0)
}

/// Red human figure whose metre-sized geometry is multiplied by `scale` (normalised scenes).
pub fn human_mesh_scaled(position: Vec3, scale: f32) -> Mesh {
    if !position.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return Mesh::new();
    }
    let mut m = Mesh::new();
    let c = rgb(HUMAN_COLOR);
    let s = scale;
    let x = position.x;
    let z = position.z;
    let y0 = position.y;
    // Head & neck
    m.push(Mesh::sphere(Vec3::new(x, y0 + 1.63 * s, z), 0.115 * s, c));
    m.push(Mesh::cylinder_between(
        Vec3::new(x, y0, z),
        1.46 * s,
        1.53 * s,
        0.055 * s,
        0.055 * s,
        c,
        12,
        false,
    ));
    // Torso
    m.push(Mesh::ellipsoid(
        Vec3::new(x, y0 + 1.28 * s, z),
        Vec3::new(0.20 * s, 0.26 * s, 0.125 * s),
        c,
        16,
        10,
    ));
    m.push(Mesh::ellipsoid(
        Vec3::new(x, y0 + 1.04 * s, z),
        Vec3::new(0.165 * s, 0.16 * s, 0.115 * s),
        c,
        16,
        8,
    ));
    // Legs
    for side in [-1.0f32, 1.0] {
        let lx = x + side * 0.085 * s;
        m.push(Mesh::cylinder_between(
            Vec3::new(lx, y0, z),
            0.06 * s,
            0.92 * s,
            0.058 * s,
            0.082 * s,
            c,
            12,
            true,
        ));
        // Foot
        m.push(Mesh::box_mesh(
            Vec3::new(lx, y0 + 0.035 * s, z + 0.05 * s),
            Vec3::new(0.10 * s, 0.07 * s, 0.24 * s),
            c,
        ));
    }
    // Arms
    for side in [-1.0f32, 1.0] {
        let ax = x + side * 0.235 * s;
        m.push(Mesh::cylinder_between(
            Vec3::new(ax, y0, z),
            0.86 * s,
            1.46 * s,
            0.046 * s,
            0.06 * s,
            c,
            12,
            true,
        ));
    }
    m
}

/// Bounds helper: returns (min, max) of a mesh list.
pub fn mesh_bounds(meshes: &[Mesh]) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for mesh in meshes {
        for t in &mesh.tris {
            for v in t.v {
                min = min.min(v);
                max = max.max(v);
            }
        }
    }
    if !min.is_finite() || !max.is_finite() {
        (Vec3::splat(-1.0), Vec3::splat(1.0))
    } else {
        (min, max)
    }
}

pub struct RenderSettings {
    pub width: usize,
    pub height: usize,
    pub bg_top: [u8; 3],
    pub bg_bottom: [u8; 3],
    pub white_bg: bool,
}

pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    /// Multiplier on the auto-fit distance (scroll zoom).
    pub zoom: f32,
    pub target: Vec3,
    pub distance: f32,
}

/// A screen-facing text label anchored at a scene position. `size` is the glyph height in scene
/// units, matching the web `SceneLabel` billboard.
#[derive(Clone, Debug)]
pub struct SceneLabel {
    pub text: String,
    pub position: Vec3,
    pub size: f32,
}

const FOV_DEG: f32 = 50.0;
/// Hard cap for rendered width/height (avoids a bad caller blowing up memory).
pub const MAX_RENDER_DIM: usize = 2048;

/// Renders triangles to an RGBA buffer with a z-buffer and flat shading.
pub fn render_rgba(
    meshes: &[Mesh],
    bounds: (Vec3, Vec3),
    cam: &OrbitCamera,
    settings: &RenderSettings,
) -> Vec<u8> {
    render_rgba_with_labels(meshes, bounds, cam, settings, &[])
}

/// Same as `render_rgba`, plus billboard text labels rasterised with the bundled font.
pub fn render_rgba_with_labels(
    meshes: &[Mesh],
    _bounds: (Vec3, Vec3),
    cam: &OrbitCamera,
    settings: &RenderSettings,
    labels: &[SceneLabel],
) -> Vec<u8> {
    let w = settings.width.clamp(1, MAX_RENDER_DIM);
    let h = settings.height.clamp(1, MAX_RENDER_DIM);
    let mut buf = vec![0u8; w * h * 4];
    // Background gradient.
    for y in 0..h {
        let t = y as f32 / (h.max(2) - 1) as f32;
        let col = if settings.white_bg {
            [255u8, 255, 255]
        } else {
            [
                (settings.bg_top[0] as f32 * (1.0 - t) + settings.bg_bottom[0] as f32 * t) as u8,
                (settings.bg_top[1] as f32 * (1.0 - t) + settings.bg_bottom[1] as f32 * t) as u8,
                (settings.bg_top[2] as f32 * (1.0 - t) + settings.bg_bottom[2] as f32 * t) as u8,
            ]
        };
        for x in 0..w {
            let i = (y * w + x) * 4;
            buf[i] = col[0];
            buf[i + 1] = col[1];
            buf[i + 2] = col[2];
            buf[i + 3] = 255;
        }
    }
    let mut zbuf = vec![f32::INFINITY; w * h];

    if !cam.target.is_finite()
        || !cam.distance.is_finite()
        || cam.distance <= 0.0
        || !cam.yaw.is_finite()
        || !cam.pitch.is_finite()
    {
        return buf;
    }
    let eye = cam.target
        + Vec3::new(
            cam.distance * cam.pitch.cos() * cam.yaw.sin(),
            cam.distance * cam.pitch.sin(),
            cam.distance * cam.pitch.cos() * cam.yaw.cos(),
        );
    if !eye.is_finite() {
        return buf;
    }
    let up = Vec3::Y;
    let view = Mat4::look_at_rh(eye, cam.target, up);
    let near = cam.distance * 0.01 + 0.001;
    let far = cam.distance * 100.0 + 1000.0;
    if !near.is_finite() || near <= 0.0 || !far.is_finite() {
        return buf;
    }
    let proj = Mat4::perspective_rh_gl(
        FOV_DEG.to_radians(),
        w as f32 / h as f32,
        near,
        far,
    );
    let vp = proj * view;
    if !matrix_finite(vp) || !matrix_finite(proj) || !matrix_finite(view) {
        return buf;
    }
    let light_dir = Vec3::new(0.45, 0.8, 0.55).normalize();

    for mesh in meshes {
        for tri in &mesh.tris {
            if !tri.v[0].is_finite() || !tri.v[1].is_finite() || !tri.v[2].is_finite() {
                continue;
            }
            let normal = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]);
            let len = normal.length();
            if !len.is_finite() || len < 1e-12 {
                continue;
            }
            let normal = normal / len;
            let center = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0;
            if !center.is_finite() {
                continue;
            }
            let view_vec = eye - center;
            // Two-sided shading: flip normal if it faces away from camera.
            let facing = if view_vec.length_squared() > 1e-12 {
                let view_dir = view_vec.normalize();
                if normal.dot(view_dir) >= 0.0 {
                    normal
                } else {
                    -normal
                }
            } else {
                normal
            };
            let shade = if tri.unlit {
                1.0
            } else {
                0.42 + 0.58 * facing.dot(light_dir).max(0.0)
            };
            if !shade.is_finite() {
                continue;
            }
            let channel = |c: f32| -> u8 {
                let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
                ((c * shade).clamp(0.0, 1.0) * 255.0) as u8
            };
            let col = [
                channel(tri.color[0]),
                channel(tri.color[1]),
                channel(tri.color[2]),
            ];

            let view_p = [
                view.transform_point3(tri.v[0]),
                view.transform_point3(tri.v[1]),
                view.transform_point3(tri.v[2]),
            ];
            if !view_p.iter().all(|p| p.is_finite()) {
                continue;
            }
            // Clip the triangle against the near plane in view space (z <= -near).
            let mut poly = [Vec3::ZERO; 6];
            let mut n_poly = 0usize;
            for i in 0..3 {
                let a = view_p[i];
                let b = view_p[(i + 1) % 3];
                let da = -near - a.z;
                let db = -near - b.z;
                let a_in = da >= 0.0;
                let b_in = db >= 0.0;
                if a_in && n_poly < poly.len() {
                    poly[n_poly] = a;
                    n_poly += 1;
                }
                if a_in != b_in {
                    let denom = da - db;
                    if denom.is_finite() && denom != 0.0 {
                        let t = (da / denom).clamp(0.0, 1.0);
                        let p = a + (b - a) * t;
                        if p.is_finite() && n_poly < poly.len() {
                            poly[n_poly] = p;
                            n_poly += 1;
                        }
                    }
                }
            }
            if n_poly < 3 {
                continue;
            }
            let mut screen = [(0.0f32, 0.0f32, 0.0f32); 6];
            let mut n_screen = 0usize;
            for p in poly.iter().take(n_poly) {
                let clip: Vec4 = proj * p.extend(1.0);
                if !clip.is_finite() || clip.w <= 1e-6 {
                    continue;
                }
                let ndc = clip.truncate() / clip.w;
                if !ndc.is_finite() || ndc.z < -1.001 || ndc.z > 1.2 {
                    continue;
                }
                let sx = (ndc.x * 0.5 + 0.5) * w as f32;
                let sy = (1.0 - (ndc.y * 0.5 + 0.5)) * h as f32;
                if !sx.is_finite() || !sy.is_finite() {
                    continue;
                }
                if n_screen < screen.len() {
                    screen[n_screen] = (sx, sy, ndc.z);
                    n_screen += 1;
                }
            }
            if n_screen < 3 {
                continue;
            }
            for i in 1..n_screen - 1 {
                raster_triangle(
                    screen[0],
                    screen[i],
                    screen[i + 1],
                    col,
                    w,
                    h,
                    &mut buf,
                    &mut zbuf,
                );
            }
        }
    }
    draw_scene_labels(&mut buf, w, h, &vp, &proj, labels);
    buf
}

fn matrix_finite(m: Mat4) -> bool {
    m.to_cols_array().iter().all(|v| v.is_finite())
}

#[allow(clippy::too_many_arguments)]
fn raster_triangle(
    a: (f32, f32, f32),
    b: (f32, f32, f32),
    c: (f32, f32, f32),
    col: [u8; 3],
    w: usize,
    h: usize,
    buf: &mut [u8],
    zbuf: &mut [f32],
) {
    if !a.0.is_finite()
        || !a.1.is_finite()
        || !b.0.is_finite()
        || !b.1.is_finite()
        || !c.0.is_finite()
        || !c.1.is_finite()
    {
        return;
    }
    let view_max_x = (w - 1) as f32;
    let view_max_y = (h - 1) as f32;
    let min_x_f = a.0.min(b.0).min(c.0).floor();
    let max_x_f = a.0.max(b.0).max(c.0).ceil();
    let min_y_f = a.1.min(b.1).min(c.1).floor();
    let max_y_f = a.1.max(b.1).max(c.1).ceil();
    if !min_x_f.is_finite()
        || !max_x_f.is_finite()
        || !min_y_f.is_finite()
        || !max_y_f.is_finite()
    {
        return;
    }
    let min_x = min_x_f.clamp(0.0, view_max_x) as usize;
    let max_x = max_x_f.clamp(0.0, view_max_x) as usize;
    let min_y = min_y_f.clamp(0.0, view_max_y) as usize;
    let max_y = max_y_f.clamp(0.0, view_max_y) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if !area.is_finite() || area.abs() < 1e-6 {
        return;
    }
    let inv_area = 1.0 / area;
    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let w0 = ((b.0 - fx) * (c.1 - fy) - (b.1 - fy) * (c.0 - fx)) * inv_area;
            let w1 = ((c.0 - fx) * (a.1 - fy) - (c.1 - fy) * (a.0 - fx)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if !(w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0) {
                continue;
            }
            let depth = w0 * a.2 + w1 * b.2 + w2 * c.2;
            if !depth.is_finite() {
                continue;
            }
            let idx = py * w + px;
            if idx >= zbuf.len() {
                continue;
            }
            if depth < zbuf[idx] {
                zbuf[idx] = depth;
                let o = idx * 4;
                if let Some(p) = buf.get_mut(o..o + 4) {
                    p[0] = col[0];
                    p[1] = col[1];
                    p[2] = col[2];
                    p[3] = 255;
                }
            }
        }
    }
}

fn scene_font() -> Option<&'static fontdue::Font> {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        fontdue::Font::from_bytes(
            include_bytes!("../assets/fonts/Rubik.ttf") as &[u8],
            fontdue::FontSettings::default(),
        )
        .ok()
    })
    .as_ref()
}

fn fill_pill(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    color: [u8; 4],
) {
    if !x0.is_finite()
        || !y0.is_finite()
        || !x1.is_finite()
        || !y1.is_finite()
        || !radius.is_finite()
        || radius < 0.0
    {
        return;
    }
    let iy0 = y0.floor().clamp(0.0, h as f32) as usize;
    let iy1 = y1.ceil().clamp(0.0, h as f32) as usize;
    if iy0 >= iy1 {
        return;
    }
    let alpha = color[3] as f32 / 255.0;
    for py in iy0..iy1 {
        let fy = py as f32 + 0.5;
        let inset = if fy < y0 + radius {
            let dy = (y0 + radius) - fy;
            radius - (radius * radius - dy * dy).max(0.0).sqrt()
        } else if fy > y1 - radius {
            let dy = fy - (y1 - radius);
            radius - (radius * radius - dy * dy).max(0.0).sqrt()
        } else {
            0.0
        };
        let lx = (x0 + inset).ceil().clamp(0.0, w as f32) as usize;
        let rx = ((x1 - inset).floor() + 1.0).clamp(0.0, w as f32) as usize;
        if lx >= rx {
            continue;
        }
        for px in lx..rx {
            let idx = (py * w + px) * 4;
            for c in 0..3 {
                if let Some(dst) = buf.get_mut(idx + c) {
                    let d = *dst as f32;
                    *dst = (d * (1.0 - alpha) + color[c] as f32 * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
            if let Some(a) = buf.get_mut(idx + 3) {
                *a = 255;
            }
        }
    }
}

fn draw_scene_labels(
    buf: &mut [u8],
    w: usize,
    h: usize,
    vp: &Mat4,
    proj: &Mat4,
    labels: &[SceneLabel],
) {
    if labels.is_empty() || w == 0 || h == 0 {
        return;
    }
    let Some(font) = scene_font() else { return };
    let proj_y = proj.y_axis.y;
    if !proj_y.is_finite() || proj_y <= 0.0 {
        return;
    }
    for label in labels {
        if !label.position.is_finite() || !label.size.is_finite() || label.size <= 0.0 {
            continue;
        }
        let clip: Vec4 = *vp * label.position.extend(1.0);
        if !clip.is_finite() || clip.w <= 1e-4 {
            continue;
        }
        let ndc = clip.truncate() / clip.w;
        if !ndc.is_finite() || ndc.z < -1.2 || ndc.z > 1.2 {
            continue;
        }
        let sx = (ndc.x * 0.5 + 0.5) * w as f32;
        let sy = (1.0 - (ndc.y * 0.5 + 0.5)) * h as f32;
        if !sx.is_finite() || !sy.is_finite() {
            continue;
        }
        let px = (label.size * proj_y * 0.5 * h as f32 / clip.w).clamp(6.0, 64.0);
        if !px.is_finite() {
            continue;
        }
        let text = match label.text.char_indices().nth(96) {
            Some((idx, _)) => &label.text[..idx],
            None => label.text.as_str(),
        };
        if text.is_empty() {
            continue;
        }
        let mut glyphs = Vec::new();
        let mut pen = 0.0f32;
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, px);
            glyphs.push((metrics, bitmap, pen));
            pen += metrics.advance_width;
        }
        let text_w = glyphs
            .last()
            .map(|(m, _, pen)| pen + m.advance_width)
            .unwrap_or(0.0);
        if !text_w.is_finite() || text_w < 0.0 {
            continue;
        }
        let pad_x = px * 0.45;
        let pill_h = px * 1.6;
        let pill_w = text_w + pad_x * 2.0;
        if !pill_w.is_finite() || !pill_h.is_finite() {
            continue;
        }
        let center_x = sx;
        let bottom_y = sy;
        let top_y = bottom_y - pill_h;
        if center_x + pill_w * 0.5 < 0.0
            || center_x - pill_w * 0.5 > w as f32
            || bottom_y < 0.0
            || top_y > h as f32
        {
            continue;
        }
        fill_pill(
            buf,
            w,
            h,
            center_x - pill_w * 0.5,
            top_y,
            center_x + pill_w * 0.5,
            bottom_y,
            pill_h * 0.5,
            [12, 30, 51, 209],
        );
        let baseline_y = (top_y + bottom_y) * 0.5 + px * 0.35;
        let start_x = center_x - text_w * 0.5;
        for (m, bitmap, pen) in &glyphs {
            let gx = start_x.round() as i32 + pen.round() as i32 + m.xmin;
            let gy = baseline_y.round() as i32 - (m.ymin + m.height as i32);
            for row in 0..m.height {
                for col in 0..m.width {
                    let Some(&cov) = bitmap.get(row * m.width + col) else {
                        continue;
                    };
                    if cov == 0 {
                        continue;
                    }
                    let px_x = gx + col as i32;
                    let px_y = gy + row as i32;
                    if px_x < 0 || px_y < 0 || px_x >= w as i32 || px_y >= h as i32 {
                        continue;
                    }
                    let idx = ((px_y as usize) * w + px_x as usize) * 4;
                    let a = cov as f32 / 255.0;
                    for c in 0..3 {
                        if let Some(dst) = buf.get_mut(idx + c) {
                            let d = *dst as f32;
                            *dst = (d * (1.0 - a) + 255.0 * a)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                        }
                    }
                    if let Some(dst) = buf.get_mut(idx + 3) {
                        *dst = 255;
                    }
                }
            }
        }
    }
}

/// Maps a bounds box to a good auto-fit distance for the orbit camera.
pub fn auto_distance(bounds: (Vec3, Vec3)) -> f32 {
    let (min, max) = bounds;
    if !min.is_finite() || !max.is_finite() {
        return 1.0;
    }
    let dx = max.x as f64 - min.x as f64;
    let dy = max.y as f64 - min.y as f64;
    let dz = max.z as f64 - min.z as f64;
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    let radius = (len * 0.5).max(0.5);
    if !radius.is_finite() || radius <= 0.0 {
        return 1.0;
    }
    let value = radius / (25f64.to_radians().tan()) * 1.15;
    if !value.is_finite() || value <= 0.0 {
        return 1.0;
    }
    (value.min(f32::MAX as f64)).max(1e-3) as f32
}

#[derive(Default)]
struct ViewCache {
    key: String,
    texture: Option<TextureHandle>,
    size: [usize; 2],
}

impl ViewCache {
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        ctx: &egui::Context,
        scene_key: &str,
        tag: &str,
        bounds: (Vec3, Vec3),
        meshes: &[Mesh],
        labels: &[SceneLabel],
        theme: &Theme,
        width: usize,
        height: usize,
        white_bg: bool,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        pan: Vec3,
    ) {
        let px_w = width.clamp(1, MAX_RENDER_DIM);
        let px_h = height.clamp(1, MAX_RENDER_DIM);
        let mut labels_key = String::new();
        for l in labels {
            labels_key.push_str(&l.text);
            labels_key.push('@');
            labels_key.push_str(&format!(
                "{:.3},{:.3},{:.3},{:.3};",
                l.position.x, l.position.y, l.position.z, l.size
            ));
        }
        let key = format!(
            "{scene_key}|{tag}|{yaw:.4}|{pitch:.4}|{zoom:.4}|{:.4},{:.4},{:.4}|{px_w}x{px_h}|{}:{},{},{}:{},{},{}|{white_bg}|{labels_key}",
            pan.x,
            pan.y,
            pan.z,
            theme.dark,
            theme.visualizer_top.r(),
            theme.visualizer_top.g(),
            theme.visualizer_top.b(),
            theme.visualizer_bottom.r(),
            theme.visualizer_bottom.g(),
            theme.visualizer_bottom.b(),
        );
        if self.key == key && self.texture.is_some() && self.size == [px_w, px_h] {
            return;
        }
        let cam = orbit_camera(bounds, yaw, pitch, zoom, pan);
        let settings = RenderSettings {
            width: px_w,
            height: px_h,
            bg_top: [
                theme.visualizer_top.r(),
                theme.visualizer_top.g(),
                theme.visualizer_top.b(),
            ],
            bg_bottom: [
                theme.visualizer_bottom.r(),
                theme.visualizer_bottom.g(),
                theme.visualizer_bottom.b(),
            ],
            white_bg,
        };
        let rgba = render_rgba_with_labels(meshes, bounds, &cam, &settings, labels);
        let image = ColorImage::from_rgba_unmultiplied([px_w, px_h], &rgba);
        let tex = ctx.load_texture(
            format!("scene-{scene_key}-{tag}"),
            image,
            TextureOptions::LINEAR,
        );
        self.texture = Some(tex);
        self.key = key;
        self.size = [px_w, px_h];
    }
}

fn orbit_camera(bounds: (Vec3, Vec3), yaw: f32, pitch: f32, zoom: f32, pan: Vec3) -> OrbitCamera {
    let auto = auto_distance(bounds);
    let mut center = (bounds.0 + bounds.1) * 0.5;
    if !center.is_finite() {
        center = Vec3::ZERO;
    }
    let yaw = if yaw.is_finite() { yaw } else { 0.65 };
    let pitch = if pitch.is_finite() {
        pitch.clamp(-1.5, 1.5)
    } else {
        0.32
    };
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let pan = if pan.is_finite() { pan } else { Vec3::ZERO };
    OrbitCamera {
        yaw,
        pitch,
        zoom,
        target: center + pan * auto,
        distance: auto * zoom,
    }
}

/// Web `STANDARD_VIEW` direction `(0.3, 0.22, 1)` normalised, as yaw/pitch for `OrbitCamera`.
pub fn standard_view_angles() -> (f32, f32) {
    let v = Vec3::new(0.3, 0.22, 1.0).normalize();
    let yaw = v.x.atan2(v.z);
    let pitch = v.y.clamp(-1.0, 1.0).asin();
    (yaw, pitch)
}

fn pan_axes(yaw: f32, pitch: f32) -> (Vec3, Vec3) {
    if !yaw.is_finite() || !pitch.is_finite() {
        return (Vec3::X, Vec3::Y);
    }
    let cp = pitch.cos();
    let dir = Vec3::new(cp * yaw.sin(), pitch.sin(), cp * yaw.cos());
    let forward = -dir;
    let right = forward.cross(Vec3::Y);
    let right = if right.length_squared() > 1e-8 {
        right.normalize()
    } else {
        Vec3::X
    };
    let up = right.cross(forward);
    let up = if up.length_squared() > 1e-8 {
        up.normalize()
    } else {
        Vec3::Y
    };
    (right, up)
}

pub struct SceneViewState {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub expanded: bool,
    inline_cache: ViewCache,
    expanded_cache: ViewCache,
    mesh_key: String,
    meshes: Vec<Mesh>,
    mesh_bounds: (Vec3, Vec3),
    pan: Vec3,
    pub message: Option<String>,
}

impl Default for SceneViewState {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.32,
            zoom: 1.0,
            expanded: false,
            inline_cache: ViewCache::default(),
            expanded_cache: ViewCache::default(),
            mesh_key: String::new(),
            meshes: Vec::new(),
            mesh_bounds: (Vec3::splat(-1.0), Vec3::splat(1.0)),
            pan: Vec3::ZERO,
            message: None,
        }
    }
}

impl SceneViewState {
    pub fn reset_view(&mut self) {
        self.yaw = 0.65;
        self.pitch = 0.32;
        self.zoom = 1.0;
        self.pan = Vec3::ZERO;
    }

    /// Hook kept for scene changes; the view intentionally persists while editing dimensions.
    pub fn reset_view_if_needed(&mut self) {}

    fn ensure_meshes(&mut self, scene_key: &str, build_meshes: &impl Fn() -> Vec<Mesh>) {
        if self.mesh_key != scene_key {
            let meshes = build_meshes();
            self.mesh_bounds = mesh_bounds(&meshes);
            self.meshes = meshes;
            self.mesh_key.clear();
            self.mesh_key.push_str(scene_key);
        }
    }

    fn handle_view_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        viewport_height: f32,
    ) {
        let (shift, pointer_delta, secondary_down, middle_down, primary_down, scroll) =
            ui.input(|i| {
                (
                    i.modifiers.shift,
                    i.pointer.delta(),
                    i.pointer.button_down(egui::PointerButton::Secondary),
                    i.pointer.button_down(egui::PointerButton::Middle),
                    i.pointer.button_down(egui::PointerButton::Primary),
                    i.smooth_scroll_delta.y,
                )
            });
        let secondary_drag = response.dragged_by(egui::PointerButton::Secondary);
        let middle_drag = response.dragged_by(egui::PointerButton::Middle);
        let pan_drag = secondary_drag
            || middle_drag
            || (response.dragged() && shift)
            || (response.hovered()
                && (secondary_down || middle_down || (shift && primary_down)));
        if pan_drag {
            let d = if secondary_drag || middle_drag || response.dragged() {
                response.drag_delta()
            } else {
                pointer_delta
            };
            if d.x.is_finite() && d.y.is_finite() {
                let (right, up) = pan_axes(self.yaw, self.pitch);
                let h = if viewport_height.is_finite() {
                    viewport_height.max(1.0)
                } else {
                    1.0
                };
                let zoom = if self.zoom.is_finite() {
                    self.zoom.clamp(0.25, 6.0)
                } else {
                    1.0
                };
                let factor =
                    2.0 * zoom * (FOV_DEG * 0.5).to_radians().tan() / h;
                self.pan += right * (-d.x * factor) + up * (d.y * factor);
                if !self.pan.is_finite() {
                    self.pan = Vec3::ZERO;
                }
                let len = self.pan.length();
                if len > 8.0 {
                    self.pan *= 8.0 / len;
                }
            }
        } else if response.dragged() {
            let d = response.drag_delta();
            if d.x.is_finite() && d.y.is_finite() {
                self.yaw -= d.x * 0.01;
                self.pitch = (self.pitch + d.y * 0.01).clamp(-1.3, 1.3);
                if !self.yaw.is_finite() {
                    self.yaw = 0.65;
                }
            }
        }
        if response.hovered() && scroll.is_finite() && scroll.abs() > 0.1 {
            let next = (self.zoom * (-scroll * 0.0015).exp()).clamp(0.25, 6.0);
            if next.is_finite() {
                self.zoom = next;
            }
        }
    }

    /// Draws the standard 3D preview widget (title bar, interactive canvas, export controls).
    /// `build_meshes` is called only when meshes need to be rebuilt.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        title: &str,
        ready: bool,
        empty_text: &str,
        scene_key: &str,
        export_name: &str,
        footer: &str,
        build_meshes: impl Fn() -> Vec<Mesh>,
    ) {
        self.show_labeled(
            ui,
            theme,
            title,
            ready,
            empty_text,
            scene_key,
            export_name,
            footer,
            &[],
            build_meshes,
        );
    }

    /// Like `show`, with billboard labels rendered into the scene and its exports.
    #[allow(clippy::too_many_arguments)]
    pub fn show_labeled(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        title: &str,
        ready: bool,
        empty_text: &str,
        scene_key: &str,
        export_name: &str,
        footer: &str,
        labels: &[SceneLabel],
        build_meshes: impl Fn() -> Vec<Mesh>,
    ) {
        if ready {
            self.ensure_meshes(scene_key, &build_meshes);
        }
        let meshes = std::mem::take(&mut self.meshes);
        let bounds = self.mesh_bounds;
        egui::Frame::new()
            .fill(theme.panel_sub)
            .stroke(egui::Stroke::new(1.0_f32, theme.panel_border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .size(17.0)
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Expand").clicked() {
                            self.expanded = true;
                        }
                    });
                });
                if !ready {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 200.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 6.0, theme.panel_bg);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        empty_text,
                        egui::FontId::proportional(14.0),
                        theme.text_muted,
                    );
                    if !footer.is_empty() {
                        ui.label(
                            egui::RichText::new(footer)
                                .size(12.0)
                                .color(theme.text_muted),
                        );
                    }
                    return;
                }
                let ctx = ui.ctx().clone();
                let width = ui.available_width().clamp(220.0, 900.0);
                let height = (width * 0.56).clamp(200.0, 360.0);
                let (rect, response) = ui
                    .allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());
                if self.expanded {
                    ui.painter().rect_filled(rect, 6.0, theme.panel_bg);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Shown in the expanded view",
                        egui::FontId::proportional(14.0),
                        theme.text_muted,
                    );
                } else {
                    self.handle_view_input(ui, &response, rect.height());
                    let px_w = (rect.width() * ctx.pixels_per_point())
                        .round()
                        .clamp(200.0, 1200.0) as usize;
                    let px_h = ((px_w as f32) * rect.height() / rect.width().max(1.0))
                        .round()
                        .clamp(1.0, MAX_RENDER_DIM as f32) as usize;
                    self.inline_cache.render(
                        &ctx,
                        scene_key,
                        "inline",
                        bounds,
                        &meshes,
                        labels,
                        theme,
                        px_w,
                        px_h,
                        false,
                        self.yaw,
                        self.pitch,
                        self.zoom,
                        self.pan,
                    );
                    if let Some(tex) = &self.inline_cache.texture {
                        ui.put(
                            rect,
                            egui::Image::new((tex.id(), rect.size()))
                                .fit_to_exact_size(rect.size()),
                        );
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Drag to rotate · Scroll to zoom · Right-drag to pan")
                            .size(12.0)
                            .color(theme.text_muted),
                    );
                    if ui.small_button("Reset view").clicked() {
                        self.reset_view();
                    }
                    if ui.small_button("Export current view (PNG)").clicked() {
                        self.export_png(
                            &ctx,
                            scene_key,
                            bounds,
                            &meshes,
                            labels,
                            theme,
                            false,
                            export_name,
                        );
                    }
                    if ui.small_button("Export standard view (PNG)").clicked() {
                        self.export_png(
                            &ctx,
                            scene_key,
                            bounds,
                            &meshes,
                            labels,
                            theme,
                            true,
                            export_name,
                        );
                    }
                });
                if !footer.is_empty() {
                    ui.label(
                        egui::RichText::new(footer)
                            .size(12.0)
                            .color(theme.text_muted),
                    );
                }
                if let Some(msg) = &self.message {
                    ui.label(
                        egui::RichText::new(msg)
                            .size(12.0)
                            .color(theme.accent_success),
                    );
                }
            });

        if self.expanded {
            let mut open = true;
            let mut close = false;
            egui::Window::new(format!("{title} — Expanded"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([860.0, 620.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx_of(ui), |ui| {
                    if !ready {
                        ui.label(empty_text);
                        return;
                    }
                    let ctx = ui.ctx().clone();
                    let width = ui.available_width().clamp(300.0, 1100.0);
                    let height = (width * 0.55).clamp(240.0, 520.0);
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(width, height),
                        egui::Sense::click_and_drag(),
                    );
                    self.handle_view_input(ui, &response, rect.height());
                    let px_w = (rect.width() * ctx.pixels_per_point())
                        .round()
                        .clamp(300.0, 1400.0) as usize;
                    let px_h = ((px_w as f32) * rect.height() / rect.width().max(1.0))
                        .round()
                        .clamp(1.0, MAX_RENDER_DIM as f32) as usize;
                    self.expanded_cache.render(
                        &ctx,
                        scene_key,
                        "expanded",
                        bounds,
                        &meshes,
                        labels,
                        theme,
                        px_w,
                        px_h,
                        false,
                        self.yaw,
                        self.pitch,
                        self.zoom,
                        self.pan,
                    );
                    if let Some(tex) = &self.expanded_cache.texture {
                        ui.put(
                            rect,
                            egui::Image::new((tex.id(), rect.size()))
                                .fit_to_exact_size(rect.size()),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Drag to rotate · Scroll to zoom · Right-drag to pan",
                            )
                            .size(12.0)
                            .color(theme.text_muted),
                        );
                        if ui.button("Reset view").clicked() {
                            self.reset_view();
                        }
                        if ui.button("Export current view (PNG)").clicked() {
                            self.export_png(
                                &ctx,
                                scene_key,
                                bounds,
                                &meshes,
                                labels,
                                theme,
                                false,
                                export_name,
                            );
                        }
                        if ui.button("Export standard view (PNG)").clicked() {
                            self.export_png(
                                &ctx,
                                scene_key,
                                bounds,
                                &meshes,
                                labels,
                                theme,
                                true,
                                export_name,
                            );
                        }
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
            if close || !open {
                self.expanded = false;
            }
        }
        self.meshes = meshes;
    }

    #[allow(clippy::too_many_arguments)]
    fn export_png(
        &mut self,
        ctx: &egui::Context,
        scene_key: &str,
        bounds: (Vec3, Vec3),
        meshes: &[Mesh],
        labels: &[SceneLabel],
        theme: &Theme,
        standard: bool,
        export_name: &str,
    ) {
        let suffix = if standard { "standard" } else { "custom" };
        let path = rfd::FileDialog::new()
            .set_file_name(format!("{export_name}_{suffix}.png"))
            .add_filter("PNG image", &["png"])
            .save_file();
        let Some(path) = path else { return };
        let (yaw, pitch, zoom) = if standard {
            let (yaw, pitch) = standard_view_angles();
            (yaw, pitch, 1.0)
        } else {
            (self.yaw, self.pitch, self.zoom)
        };
        let pan = if standard { Vec3::ZERO } else { self.pan };
        let cam = orbit_camera(bounds, yaw, pitch, zoom, pan);
        // Standard view uses a white background and no theme gradient (like the web export).
        let settings = RenderSettings {
            width: 1280,
            height: 720,
            bg_top: [255, 255, 255],
            bg_bottom: [255, 255, 255],
            white_bg: true,
        };
        let _ = (ctx, scene_key, theme);
        let rgba = render_rgba_with_labels(meshes, bounds, &cam, &settings, labels);
        match image::RgbaImage::from_raw(1280, 720, rgba) {
            Some(img) => match img.save(&path) {
                Ok(_) => self.message = Some(format!("Saved {}", path.display())),
                Err(e) => self.message = Some(format!("Could not save image: {e}")),
            },
            None => self.message = Some("Could not build image buffer".to_string()),
        }
    }
}

fn ctx_of(ui: &egui::Ui) -> &egui::Context {
    ui.ctx()
}

/// Small helper to draw a colored swatch + text (used by legends).
pub fn swatch(ui: &mut egui::Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2.0, color);
        ui.label(egui::RichText::new(text).size(12.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::explosion::{build_explosion_meshes, explosion_labels};
    use crate::pages::volume::{build_volume_meshes, VolumeDimensions, VolumeType};

    fn render_for_test(
        meshes: &[Mesh],
        labels: &[SceneLabel],
        width: usize,
        height: usize,
    ) -> Vec<u8> {
        let bounds = mesh_bounds(meshes);
        let cam = OrbitCamera {
            yaw: 0.65,
            pitch: 0.32,
            zoom: 1.0,
            target: (bounds.0 + bounds.1) * 0.5,
            distance: auto_distance(bounds),
        };
        let settings = RenderSettings {
            width,
            height,
            bg_top: [244, 249, 254],
            bg_bottom: [212, 230, 247],
            white_bg: false,
        };
        render_rgba_with_labels(meshes, bounds, &cam, &settings, labels)
    }

    #[test]
    fn extreme_explosion_radii_are_normalised_and_bounded() {
        for &radius in &[
            1e-30_f64,
            1e-3,
            1e12,
            1e30,
            f64::MAX,
            f64::NAN,
            f64::INFINITY,
        ] {
            let meshes = build_explosion_meshes(radius);
            if radius.is_finite() && radius > 0.0 {
                assert!(!meshes.is_empty(), "radius {radius}");
            }
            let bounds = mesh_bounds(&meshes);
            assert!(
                bounds.0.is_finite() && bounds.1.is_finite(),
                "radius {radius}"
            );
            let labels = explosion_labels(radius);
            let rgba = render_for_test(&meshes, &labels, 160, 90);
            assert_eq!(rgba.len(), 160 * 90 * 4, "radius {radius}");
        }
    }

    #[test]
    fn extreme_volume_dimensions_are_finite() {
        for &value in &[
            1e-30_f32,
            1e-3,
            1e12,
            1e30,
            f32::MAX,
            f32::NAN,
            f32::INFINITY,
        ] {
            for vtype in [
                VolumeType::Sphere,
                VolumeType::Cylinder,
                VolumeType::HollowSphere,
            ] {
                let dims = VolumeDimensions {
                    radius: Some(value),
                    height: Some(value),
                    outer_radius: Some(value),
                    inner_radius: Some(value * 0.5),
                    ..Default::default()
                };
                let meshes = build_volume_meshes(vtype, &dims);
                let bounds = mesh_bounds(&meshes);
                assert!(
                    bounds.0.is_finite() && bounds.1.is_finite(),
                    "value {value}"
                );
                let rgba = render_for_test(&meshes, &[], 80, 45);
                assert_eq!(rgba.len(), 80 * 45 * 4);
            }
        }
    }

    #[test]
    fn render_dimensions_are_clamped() {
        let cam = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            target: Vec3::ZERO,
            distance: 1.0,
        };
        let bounds = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let wide = render_rgba(
            &[],
            bounds,
            &cam,
            &RenderSettings {
                width: usize::MAX,
                height: 1,
                bg_top: [0, 0, 0],
                bg_bottom: [0, 0, 0],
                white_bg: true,
            },
        );
        assert_eq!(wide.len(), MAX_RENDER_DIM * 4);
        let tall = render_rgba(
            &[],
            bounds,
            &cam,
            &RenderSettings {
                width: 1,
                height: usize::MAX,
                bg_top: [0, 0, 0],
                bg_bottom: [0, 0, 0],
                white_bg: true,
            },
        );
        assert_eq!(tall.len(), MAX_RENDER_DIM * 4);
        let zero = render_rgba(
            &[],
            bounds,
            &cam,
            &RenderSettings {
                width: 0,
                height: 0,
                bg_top: [0, 0, 0],
                bg_bottom: [0, 0, 0],
                white_bg: true,
            },
        );
        assert_eq!(zero.len(), 4);
    }

    #[test]
    fn skips_non_finite_triangles_and_clips_near_plane() {
        let mut mesh = Mesh::new();
        mesh.tri(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::ZERO,
            Vec3::X,
            [1.0, 0.0, 0.0],
        );
        mesh.tri(
            Vec3::new(-1e30, 0.0, 0.0),
            Vec3::new(1e30, 0.0, 0.0),
            Vec3::new(0.0, 1e30, 0.0),
            [0.0, 1.0, 0.0],
        );
        mesh.tri(
            Vec3::new(-1.0, -1.0, 0.5),
            Vec3::new(1.0, -1.0, 0.5),
            Vec3::new(0.0, 1.0, -2.0),
            [0.0, 0.0, 1.0],
        );
        let bounds = mesh_bounds(&[mesh.clone()]);
        let cam = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            target: Vec3::ZERO,
            distance: 2.0,
        };
        let settings = RenderSettings {
            width: 64,
            height: 64,
            bg_top: [0, 0, 0],
            bg_bottom: [0, 0, 0],
            white_bg: false,
        };
        let rgba = render_rgba(&[mesh], bounds, &cam, &settings);
        assert_eq!(rgba.len(), 64 * 64 * 4);
    }

    #[test]
    fn scene_labels_are_rasterised() {
        let bounds = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let cam = OrbitCamera {
            yaw: 0.65,
            pitch: 0.32,
            zoom: 1.0,
            target: Vec3::ZERO,
            distance: 4.0,
        };
        let settings = RenderSettings {
            width: 320,
            height: 180,
            bg_top: [244, 249, 254],
            bg_bottom: [212, 230, 247],
            white_bg: false,
        };
        let base = render_rgba(&[], bounds, &cam, &settings);
        let labels = [SceneLabel {
            text: "Blast radius: 25 m".to_string(),
            position: Vec3::ZERO,
            size: 0.2,
        }];
        let labelled = render_rgba_with_labels(&[], bounds, &cam, &settings, &labels);
        assert_eq!(labelled.len(), base.len());
        assert_ne!(labelled, base);
    }

    #[test]
    fn standard_view_matches_web_direction() {
        let (yaw, pitch) = standard_view_angles();
        let actual = Vec3::new(
            pitch.cos() * yaw.sin(),
            pitch.sin(),
            pitch.cos() * yaw.cos(),
        );
        let expected = Vec3::new(0.3, 0.22, 1.0).normalize();
        assert!((actual - expected).length() < 1e-5);
    }

    #[test]
    fn hollow_sphere_uses_inner_colour_for_shell_and_cut_faces() {
        let inner = rgb(INNER_COLOR);
        for inner_radius in [2.0_f32, 0.0] {
            let dims = VolumeDimensions {
                outer_radius: Some(4.0),
                inner_radius: Some(inner_radius),
                ..Default::default()
            };
            let meshes = build_volume_meshes(VolumeType::HollowSphere, &dims);
            assert!(meshes
                .iter()
                .flat_map(|m| m.tris.iter())
                .any(|t| t.color == inner));
        }
    }
}
