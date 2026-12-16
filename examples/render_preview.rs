//! Dev helper: renders the 3D visualizer meshes to PNG files for visual inspection.
//! Usage: `cargo run --example render_preview -- [output_dir]`

use glam::Vec3;
use vs_calc_rust::pages::explosion::{build_explosion_meshes, explosion_labels};
use vs_calc_rust::pages::volume::{build_volume_meshes, VolumeDimensions, VolumeType};
use vs_calc_rust::render3d::*;

fn render(meshes: &[Mesh], labels: &[SceneLabel], name: &str, out_dir: &str, white: bool) {
    let (yaw, pitch) = if white {
        standard_view_angles()
    } else {
        (0.65, 0.32)
    };
    let bounds = mesh_bounds(meshes);
    let cam = OrbitCamera {
        yaw,
        pitch,
        zoom: 1.0,
        target: (bounds.0 + bounds.1) * 0.5,
        distance: auto_distance(bounds),
    };
    let (w, h) = if white { (1280, 720) } else { (800, 450) };
    let settings = RenderSettings {
        width: w,
        height: h,
        bg_top: if white {
            [255, 255, 255]
        } else {
            [244, 249, 254]
        },
        bg_bottom: if white {
            [255, 255, 255]
        } else {
            [212, 230, 247]
        },
        white_bg: white,
    };
    let rgba = render_rgba_with_labels(meshes, bounds, &cam, &settings, labels);
    let path = format!("{out_dir}/{name}.png");
    match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
        Ok(_) => println!("wrote {path}"),
        Err(e) => eprintln!("could not write {path}: {e}"),
    }
}

fn main() {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| ".".to_string());
    let dims = VolumeDimensions {
        radius: Some(2.0),
        ..Default::default()
    };
    let sphere = build_volume_meshes(VolumeType::Sphere, &dims);
    render(&sphere, &[], "volume_sphere", &out_dir, false);
    render(&sphere, &[], "volume_sphere_standard", &out_dir, true);
    let box_dims = VolumeDimensions {
        length: Some(4.0),
        width: Some(2.0),
        height: Some(3.0),
        ..Default::default()
    };
    render(
        &build_volume_meshes(VolumeType::Box, &box_dims),
        &[],
        "volume_box",
        &out_dir,
        false,
    );
    let explosion_small = build_explosion_meshes(25.0);
    render(
        &explosion_small,
        &explosion_labels(25.0),
        "explosion_small",
        &out_dir,
        false,
    );
    let explosion_large = build_explosion_meshes(900.0);
    render(
        &explosion_large,
        &explosion_labels(900.0),
        "explosion_large",
        &out_dir,
        false,
    );
    let _ = Vec3::ZERO;
}
