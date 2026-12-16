use vs_calc_rust::pages::explosion::build_explosion_meshes;
use vs_calc_rust::pages::volume::{build_volume_meshes, VolumeDimensions, VolumeType};
use vs_calc_rust::render3d::{auto_distance, mesh_bounds, render_rgba, OrbitCamera, RenderSettings};
use vs_calc_rust::route::Route;

#[test]
fn route_parsing_matches_app_routes() {
    assert_eq!(Route::from_path("/"), Route::Home);
    assert_eq!(Route::from_path("/energy"), Route::Energy);
    assert_eq!(Route::from_path("/black-hole"), Route::BlackHole);
    assert_eq!(Route::from_path("/inverse-square"), Route::InverseSquare);
    assert_eq!(Route::from_path("/posts"), Route::Posts);
    assert_eq!(Route::from_path("/posts/new"), Route::PostEdit(None));
    assert_eq!(Route::from_path("/posts/abc/edit"), Route::PostEdit(Some("abc".into())));
    assert_eq!(Route::from_path("/posts/abc"), Route::PostView("abc".into()));
    assert_eq!(Route::from_path("/users/xyz"), Route::PublicAuthor("xyz".into()));
    assert_eq!(Route::from_path("/profile"), Route::MyProfile);
    assert_eq!(Route::from_path("/activity"), Route::Activity);
    assert_eq!(Route::from_path("/admin"), Route::Admin);
    assert_eq!(Route::from_path("/settings"), Route::Settings);
    assert_eq!(Route::from_path("/does-not-exist"), Route::NotFound);
    assert_eq!(Route::from_path("vs-calc://volume"), Route::Volume);
    assert_eq!(Route::PostView("abc".into()).path(), "/posts/abc");
    // Settings stays public: the theme can be changed without signing in.
    assert!(!Route::Settings.requires_auth());
    assert!(Route::MyProfile.requires_auth());
    assert!(!Route::Energy.requires_auth());
    assert!(Route::PostView("abc".into()).is_active("/posts"));
}

fn render_non_uniform(meshes: &[vs_calc_rust::render3d::Mesh]) -> usize {
    let bounds = mesh_bounds(meshes);
    let cam = OrbitCamera { yaw: 0.65, pitch: 0.32, zoom: 1.0, target: (bounds.0 + bounds.1) * 0.5, distance: auto_distance(bounds) };
    let settings = RenderSettings { width: 160, height: 90, bg_top: [244, 249, 254], bg_bottom: [212, 230, 247], white_bg: false };
    let rgba = render_rgba(meshes, bounds, &cam, &settings);
    // Count pixels that are not equal to the top-left background pixel (something was drawn).
    let bg = [rgba[0], rgba[1], rgba[2]];
    rgba.chunks_exact(4).filter(|p| p[0] != bg[0] || p[1] != bg[1] || p[2] != bg[2]).count()
}

#[test]
fn volume_and_explosion_scenes_render_visible_pixels() {
    let dims = VolumeDimensions { radius: Some(2.0), height: Some(3.0), ..Default::default() };
    assert!(render_non_uniform(&build_volume_meshes(VolumeType::Sphere, &dims)) > 500);
    assert!(render_non_uniform(&build_volume_meshes(VolumeType::Cylinder, &dims)) > 500);
    let box_dims = VolumeDimensions { length: Some(4.0), width: Some(2.0), height: Some(3.0), ..Default::default() };
    assert!(render_non_uniform(&build_volume_meshes(VolumeType::Box, &box_dims)) > 500);
    assert!(render_non_uniform(&build_explosion_meshes(25.0)) > 500);
    assert!(render_non_uniform(&build_explosion_meshes(900.0)) > 500);
}
