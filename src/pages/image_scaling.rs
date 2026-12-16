//! Image Scaling tool (port of `src/pages/ImageScaling.tsx`).
//! Uses the pure-logic port in `crate::image_scaling` and renders the canvas with egui.

use crate::image_scaling::*;
use crate::pages::Actions;
use crate::theme::Theme;
use crate::ui;
use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, RichText, TextureHandle, TextureOptions,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

// ─────────────────────────── Font helper (PNG export) ───────────────────────────

fn export_font() -> &'static fontdue::Font {
    static FONT: OnceLock<fontdue::Font> = OnceLock::new();
    FONT.get_or_init(|| {
        fontdue::Font::from_bytes(
            include_bytes!("../../assets/fonts/Rubik.ttf") as &[u8],
            fontdue::FontSettings::default(),
        )
        .expect("bundled Rubik font must parse")
    })
}

/// Lays out a single line with fontdue's per-glyph rasterizer (pen advances by `advance_width`).
fn layout_glyphs(text: &str, px: f32) -> Vec<(fontdue::Metrics, Vec<u8>, f32)> {
    let font = export_font();
    let mut pen = 0.0f32;
    let mut out = Vec::new();
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px);
        out.push((metrics, bitmap, pen));
        pen += metrics.advance_width;
    }
    out
}

fn draw_text_rgba(
    buf: &mut RgbaImage,
    text: &str,
    x: f32,
    baseline_y: f32,
    px: f32,
    color: [u8; 4],
    centered: bool,
) {
    let glyphs = layout_glyphs(text, px);
    let width: f32 = glyphs
        .last()
        .map(|(m, _, pen)| pen + m.advance_width)
        .unwrap_or(0.0);
    let start_x = if centered { x - width * 0.5 } else { x };
    let w = buf.width() as i32;
    let h = buf.height() as i32;
    for (m, bitmap, pen) in glyphs {
        let gx = start_x.round() as i32 + pen.round() as i32 + m.xmin;
        let gy = baseline_y.round() as i32 - (m.ymin + m.height as i32);
        for row in 0..m.height {
            for col in 0..m.width {
                let a = bitmap[row * m.width + col] as f32 / 255.0 * (color[3] as f32 / 255.0);
                if a <= 0.003 {
                    continue;
                }
                let px_x = gx + col as i32;
                let px_y = gy + row as i32;
                if px_x < 0 || px_y < 0 || px_x >= w || px_y >= h {
                    continue;
                }
                let p = buf.get_pixel_mut(px_x as u32, px_y as u32);
                for c in 0..3 {
                    p[c] = ((p[c] as f32) * (1.0 - a) + (color[c] as f32) * a)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
                p[3] = 255;
            }
        }
    }
}

fn text_width_rgba(text: &str, px: f32) -> f32 {
    let glyphs = layout_glyphs(text, px);
    glyphs
        .last()
        .map(|(m, _, pen)| pen + m.advance_width)
        .unwrap_or(0.0)
}

fn wrap_text(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap());
}

// ─────────────────────────── Colours ───────────────────────────

fn parse_css_color(s: &str) -> [u8; 4] {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return [r, g, b, 255];
            }
        }
    }
    if let Some(inner) = t.strip_prefix("rgba(").or_else(|| t.strip_prefix("rgb(")) {
        let inner = inner.trim_end_matches(')');
        let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
        if parts.len() >= 3 {
            let r = parts[0].parse::<f32>().unwrap_or(0.0).clamp(0.0, 255.0) as u8;
            let g = parts[1].parse::<f32>().unwrap_or(0.0).clamp(0.0, 255.0) as u8;
            let b = parts[2].parse::<f32>().unwrap_or(0.0).clamp(0.0, 255.0) as u8;
            let a = if parts.len() >= 4 {
                (parts[3].parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                255
            };
            return [r, g, b, a];
        }
    }
    [255, 255, 255, 255]
}

fn css_color32(s: &str) -> Color32 {
    let [r, g, b, a] = parse_css_color(s);
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

// ─────────────────────────── Runtime state ───────────────────────────

struct ImageTabRuntime {
    tab: TabState,
    history: UndoHistory<HistoryState>,
    primary_image: Option<RgbaImage>,
    secondary_image: Option<RgbaImage>,
    primary_tex: Option<(String, TextureHandle)>,
    secondary_tex: Option<(String, TextureHandle)>,
    needs_fit: bool,
}

impl ImageTabRuntime {
    fn new(name: &str) -> Self {
        let tab = create_empty_tab_named(name);
        let history = UndoHistory::new(HistoryState::new(Vec::new(), 1));
        Self {
            tab,
            history,
            primary_image: None,
            secondary_image: None,
            primary_tex: None,
            secondary_tex: None,
            needs_fit: false,
        }
    }

    fn save_history(&mut self) {
        self.history
            .push_lines(&self.tab.lines, self.tab.measure_line_counter);
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelKind {
    Name,
    Pixel,
}

#[allow(dead_code)]
enum DragState {
    Draw {
        start: Point,
        current: Point,
    },
    MoveLine {
        line_id: String,
        last_screen: Pos2,
        moved: bool,
    },
    MovePoint {
        line_id: String,
        index: usize,
        moved: bool,
    },
    MoveFrame {
        last_pointer_img: Point,
        moved: bool,
    },
    MoveLabel {
        line_id: String,
        kind: LabelKind,
        grab: Point,
        moved: bool,
    },
    Pan,
}

fn default_label_offset(kind: LabelKind, zoom: f64) -> Point {
    match kind {
        LabelKind::Name => Point {
            x: DEFAULT_NAME_LABEL_OFFSET.x,
            y: DEFAULT_NAME_LABEL_OFFSET.y / zoom,
        },
        LabelKind::Pixel => Point {
            x: DEFAULT_PIXEL_LABEL_OFFSET.x,
            y: DEFAULT_PIXEL_LABEL_OFFSET.y / zoom,
        },
    }
}

#[derive(Clone)]
struct ExportModalState {
    options: ExportOptions,
    include_secondary: bool,
    preview_tex: Option<TextureHandle>,
    preview_key: String,
    preview_bounds: Option<SceneRect>,
    preview_scene_size: Option<[f32; 2]>,
    legend_dragging: bool,
    error: Option<String>,
}

#[derive(Clone)]
struct PendingDropFile {
    path: Option<PathBuf>,
    bytes: Option<Arc<[u8]>>,
    name: String,
}

struct TextModalState {
    text: String,
    copied_at: Option<std::time::Instant>,
}

fn sample_polyline(points: &[Point]) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut padded = Vec::with_capacity(points.len() + 2);
    padded.push(points[0]);
    padded.extend_from_slice(points);
    padded.push(*points.last().unwrap());
    let mut out = Vec::new();
    for i in 0..padded.len() - 3 {
        let p0 = padded[i];
        let p1 = padded[i + 1];
        let p2 = padded[i + 2];
        let p3 = padded[i + 3];
        for step in 0..=20 {
            let t = step as f64 / 20.0;
            out.push(get_point_on_catmull_rom(p0, p1, p2, p3, t));
        }
    }
    out
}

fn apply_brightness(img: &RgbaImage, brightness: f64) -> RgbaImage {
    let shift = get_brightness_filter_value(brightness) * 255.0;
    if shift.abs() < 0.5 {
        return img.clone();
    }
    let mut out = img.clone();
    for p in out.pixels_mut() {
        for c in 0..3 {
            p[c] = ((p[c] as f64 + shift).round()).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn image_to_color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

fn format_line_value(line: &ScalingLine, tab: &TabState, unit: UnitType, sig_figs: i32) -> String {
    let ppm = pixels_per_meter_from_reference(reference_line(&tab.lines));
    match get_real_size(line, ppm) {
        Some(v) => format!("{} {}", format_value(v, unit, sig_figs), unit.as_str()),
        None => format!(
            "{} px",
            js_round(get_measured_px(line, ReferenceMode::Scale))
        ),
    }
}

pub struct ImageScalingPage {
    tabs: Vec<ImageTabRuntime>,
    active_tab: usize,
    tool: ToolType,
    selected_line_id: Option<String>,
    unit: UnitType,
    sig_figs: i32,
    reference_mode: ReferenceMode,
    ang_size_calc_mode: AngSizeCalcMode,
    ang_object_size_input: String,
    ang_distance_input: String,
    brightness: f64,
    brightness_dragging: bool,
    drag: Option<DragState>,
    color_picker_line: Option<String>,
    export_modal: Option<ExportModalState>,
    text_modal: Option<TextModalState>,
    help_open: bool,
    message: Option<String>,
    editing_tab_id: Option<String>,
    editing_tab_name: String,
    editing_tab_needs_focus: bool,
    pending_drop_file: Option<PendingDropFile>,
}

impl Default for ImageScalingPage {
    fn default() -> Self {
        Self {
            tabs: vec![ImageTabRuntime::new("Image 1")],
            active_tab: 0,
            tool: ToolType::Select,
            selected_line_id: None,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: String::new(),
            ang_distance_input: String::new(),
            brightness: DEFAULT_IMAGE_BRIGHTNESS,
            brightness_dragging: false,
            drag: None,
            color_picker_line: None,
            export_modal: None,
            text_modal: None,
            help_open: false,
            message: None,
            editing_tab_id: None,
            editing_tab_name: String::new(),
            editing_tab_needs_focus: false,
            pending_drop_file: None,
        }
    }
}

impl ImageScalingPage {
    fn rt(&self) -> &ImageTabRuntime {
        &self.tabs[self.active_tab.min(self.tabs.len() - 1)]
    }

    fn rt_mut(&mut self) -> &mut ImageTabRuntime {
        let idx = self.active_tab.min(self.tabs.len() - 1);
        &mut self.tabs[idx]
    }

    fn apply_primary_image(&mut self, src: String, rgba: RgbaImage) {
        let size = Size {
            width: rgba.width() as f64,
            height: rgba.height() as f64,
        };
        let rt = self.rt_mut();
        rt.primary_image = Some(rgba);
        rt.primary_tex = None;
        rt.tab.image_src = Some(src);
        rt.tab.image_size = Some(size);
        rt.tab.lines.clear();
        rt.tab.measure_line_counter = 1;
        rt.tab.reference_input.clear();
        rt.tab.scale = 1.0;
        rt.tab.position = Point { x: 0.0, y: 0.0 };
        rt.history = UndoHistory::new(HistoryState::new(Vec::new(), 1));
        rt.needs_fit = true;
        self.selected_line_id = None;
        self.tool = ToolType::Select;
    }

    fn apply_secondary_image(&mut self, src: String, rgba: RgbaImage) {
        let size = Size {
            width: rgba.width() as f64,
            height: rgba.height() as f64,
        };
        let rt = self.rt_mut();
        rt.secondary_image = Some(rgba);
        rt.secondary_tex = None;
        rt.tab.secondary_image = Some(SecondaryImage {
            src,
            size,
            opacity: 0.5,
            position: Point { x: 0.0, y: 0.0 },
        });
        rt.tab.composition_mode = CompositionMode::Overlay;
        rt.tab.active_image_index = 1;
    }

    fn load_primary_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file()
        else {
            return;
        };
        match image::open(&path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                self.apply_primary_image(path.to_string_lossy().to_string(), rgba);
            }
            Err(_) => self.message = Some(IMAGE_LOAD_ERROR_MESSAGE.to_string()),
        }
    }

    fn load_secondary_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file()
        else {
            return;
        };
        match image::open(&path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                self.apply_secondary_image(path.to_string_lossy().to_string(), rgba);
            }
            Err(_) => self.message = Some(IMAGE_LOAD_ERROR_MESSAGE.to_string()),
        }
    }

    fn decode_dropped_file(file: &PendingDropFile) -> Option<RgbaImage> {
        if let Some(bytes) = &file.bytes {
            return image::load_from_memory(bytes.as_ref())
                .ok()
                .map(|img| img.to_rgba8());
        }
        if let Some(path) = &file.path {
            return image::open(path).ok().map(|img| img.to_rgba8());
        }
        None
    }

    fn drop_file_src(file: &PendingDropFile) -> String {
        match &file.path {
            Some(path) => path.to_string_lossy().to_string(),
            None => file.name.clone(),
        }
    }

    fn load_dropped_as_primary(&mut self, file: &PendingDropFile) {
        match Self::decode_dropped_file(file) {
            Some(rgba) => self.apply_primary_image(Self::drop_file_src(file), rgba),
            None => self.message = Some(IMAGE_LOAD_ERROR_MESSAGE.to_string()),
        }
    }

    fn load_dropped_as_secondary(&mut self, file: &PendingDropFile) {
        match Self::decode_dropped_file(file) {
            Some(rgba) => self.apply_secondary_image(Self::drop_file_src(file), rgba),
            None => self.message = Some(IMAGE_LOAD_ERROR_MESSAGE.to_string()),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let is_image = is_image_drop(&file.name, &file.mime);
            let has_image = self.rt().tab.image_size.is_some();
            let has_secondary = self.rt().tab.secondary_image.is_some();
            let drop = PendingDropFile {
                path: file.path,
                bytes: file.bytes,
                name: file.name,
            };
            match drop_file_decision(has_image, has_secondary, is_image) {
                DropDecision::Reject => {
                    self.message = Some(IMAGE_LOAD_ERROR_MESSAGE.to_string());
                }
                DropDecision::AskReplaceOrAdd => {
                    self.pending_drop_file = Some(drop);
                }
                DropDecision::LoadPrimary => {
                    self.load_dropped_as_primary(&drop);
                }
            }
            ctx.request_repaint();
            break;
        }
    }

    fn drop_dialog(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.pending_drop_file.is_none() {
            return;
        }
        let mut choice: Option<u8> = None;
        egui::Window::new("Add Image")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(
                    RichText::new("An image is already loaded. What would you like to do?")
                        .size(14.0)
                        .color(theme.text_primary),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui::primary_button(ui, theme, "Replace Current").clicked() {
                        choice = Some(0);
                    }
                    if ui::secondary_button(ui, theme, "Add as Second Image").clicked() {
                        choice = Some(1);
                    }
                });
                ui.add_space(4.0);
                if ui::secondary_button(ui, theme, "Cancel").clicked() {
                    choice = Some(2);
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(2);
        }
        if let Some(choice) = choice {
            if let Some(file) = self.pending_drop_file.take() {
                match choice {
                    0 => self.load_dropped_as_primary(&file),
                    1 => self.load_dropped_as_secondary(&file),
                    _ => {}
                }
            }
            ctx.request_repaint();
        }
    }

    fn drop_overlay(&self, ctx: &egui::Context, theme: &Theme) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let screen = ctx.input(|i| i.screen_rect);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("img-drop-overlay"),
        ));
        painter.rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(0x10, 0x1F, 0x33, 170),
        );
        painter.rect_stroke(
            screen.shrink(12.0),
            12.0,
            egui::Stroke::new(2.0_f32, theme.accent_primary),
            egui::StrokeKind::Inside,
        );
        painter.text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            "Drop image here",
            egui::FontId::proportional(24.0),
            Color32::WHITE,
        );
    }

    fn fit_to_view(&mut self, viewport: Size, padding: f64) {
        let rt = self.rt_mut();
        let Some(img_size) = rt.tab.image_size else {
            return;
        };
        let fit = fit_image_to_viewport(viewport, img_size, padding);
        rt.tab.scale = fit.scale;
        rt.tab.position = fit.position;
    }

    // ─────────────────────────── UI entry point ───────────────────────────

    pub fn ui(&mut self, ui: &mut egui::Ui, theme: &Theme, actions: &mut Actions) {
        if ui::calculator_header(
            ui,
            theme,
            "Scaling",
            "Image Scaling",
            "Draw lines on a frame to measure real-world sizes from pixels.",
        ) {
            actions.push(crate::pages::PageAction::Navigate(
                crate::route::Route::Home,
            ));
        }
        ui.add_space(6.0);
        self.tabs_bar(ui, theme);
        ui.add_space(6.0);

        let canvas_height = 560.0;
        let total_w = ui.available_width();
        let sidebar_w = 350.0_f32.min((total_w * 0.36).max(300.0));
        let stacked = total_w < 1040.0;

        if stacked {
            self.canvas_area(ui, theme, total_w, canvas_height);
            ui.add_space(10.0);
            self.sidebar(ui, theme);
        } else {
            let canvas_w = total_w - sidebar_w - 16.0 - ui.spacing().item_spacing.x;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(canvas_w, canvas_height + 90.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(canvas_w);
                        self.canvas_area(ui, theme, canvas_w, canvas_height);
                    },
                );
                ui.add_space(16.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(sidebar_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(sidebar_w);
                        self.sidebar(ui, theme);
                    },
                );
            });
        }

        self.handle_dropped_files(ui.ctx());

        if let Some(msg) = &self.message {
            ui.add_space(6.0);
            ui::error_box(ui, theme, msg);
        }

        self.export_modal(ui.ctx(), theme);
        self.text_modal(ui.ctx(), theme);
        self.help_modal(ui.ctx(), theme);
        self.drop_overlay(ui.ctx(), theme);
        self.drop_dialog(ui.ctx(), theme);
    }

    fn tabs_bar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let mut switch_to: Option<usize> = None;
        let mut close_tab: Option<usize> = None;
        let mut start_edit: Option<(String, String)> = None;
        let mut commit_rename: Option<String> = None;
        let mut cancel_rename = false;
        let editing_id = self.editing_tab_id.clone();
        let mut editing_name = self.editing_tab_name.clone();
        let mut focus_edit = self.editing_tab_needs_focus;
        ui.horizontal_wrapped(|ui| {
            for (i, rt) in self.tabs.iter().enumerate() {
                let active = i == self.active_tab;
                if editing_id.as_deref() == Some(rt.tab.id.as_str()) {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut editing_name)
                            .desired_width(110.0)
                            .font(egui::TextStyle::Button),
                    );
                    if focus_edit {
                        resp.request_focus();
                        focus_edit = false;
                    }
                    let escape = ui.input(|inp| inp.key_pressed(egui::Key::Escape));
                    let enter = ui.input(|inp| inp.key_pressed(egui::Key::Enter));
                    if escape && (resp.has_focus() || resp.lost_focus()) {
                        cancel_rename = true;
                    } else if (enter && resp.has_focus()) || resp.lost_focus() {
                        commit_rename = Some(editing_name.clone());
                    }
                } else {
                    let label = RichText::new(&rt.tab.name)
                        .size(14.0)
                        .color(if active {
                            Color32::WHITE
                        } else {
                            theme.text_primary
                        })
                        .strong();
                    let btn = egui::Button::new(label)
                        .fill(if active {
                            theme.accent_primary
                        } else {
                            theme.panel_sub
                        })
                        .stroke(egui::Stroke::new(1.0_f32, theme.panel_border))
                        .corner_radius(egui::CornerRadius::same(6));
                    let resp = ui.add(btn);
                    if resp.clicked() {
                        switch_to = Some(i);
                    }
                    if resp.double_clicked() {
                        start_edit = Some((rt.tab.id.clone(), rt.tab.name.clone()));
                    }
                }
                if self.tabs.len() > 1 && active {
                    if ui
                        .add(egui::Button::new(RichText::new("×").size(12.0)).frame(false))
                        .on_hover_text("Close tab")
                        .clicked()
                    {
                        close_tab = Some(i);
                    }
                }
            }
            if ui::secondary_button(ui, theme, "+ Add image").clicked() {
                let name =
                    next_tab_name(&self.tabs.iter().map(|t| t.tab.clone()).collect::<Vec<_>>());
                self.tabs.push(ImageTabRuntime::new(&name));
                self.active_tab = self.tabs.len() - 1;
                self.selected_line_id = None;
                self.rt_mut().needs_fit = true;
            }
        });
        self.editing_tab_name = editing_name;
        self.editing_tab_needs_focus = focus_edit;
        if cancel_rename {
            self.editing_tab_id = None;
            self.editing_tab_name.clear();
            ui.ctx().request_repaint();
        } else if let Some(name) = commit_rename {
            if let Some(id) = self.editing_tab_id.take() {
                let tabs_snapshot: Vec<TabState> =
                    self.tabs.iter().map(|t| t.tab.clone()).collect();
                if let Some(rt) = self.tabs.iter_mut().find(|t| t.tab.id == id) {
                    let current = rt.tab.name.clone();
                    rt.tab.name = unique_tab_name(&name, &tabs_snapshot, &id, &current);
                }
            }
            self.editing_tab_name.clear();
            ui.ctx().request_repaint();
        }
        if let Some((id, name)) = start_edit {
            if self.editing_tab_id.is_none() {
                self.editing_tab_id = Some(id);
                self.editing_tab_name = name;
                self.editing_tab_needs_focus = true;
                ui.ctx().request_repaint();
            }
        }
        if let Some(i) = close_tab {
            let closing_id = self.tabs.get(i).map(|t| t.tab.id.clone());
            self.tabs.remove(i);
            if let Some(id) = closing_id {
                if self.editing_tab_id.as_deref() == Some(id.as_str()) {
                    self.editing_tab_id = None;
                    self.editing_tab_name.clear();
                }
            }
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
            self.selected_line_id = None;
        }
        if let Some(i) = switch_to {
            self.active_tab = i;
            self.selected_line_id = None;
            self.drag = None;
        }
    }

    // ─────────────────────────── Canvas ───────────────────────────

    fn canvas_area(&mut self, ui: &mut egui::Ui, theme: &Theme, _width: f32, height: f32) {
        // Toolbar.
        let has_image = self.rt().tab.image_size.is_some();
        let can_undo = self.rt().history.can_undo();
        let can_redo = self.rt().history.can_redo();
        let can_measure = can_start_measure(&self.rt().tab.lines, self.reference_mode);
        let mut request_export_image = false;
        let mut request_export_text = false;
        egui::Frame::new()
            .fill(theme.panel_sub)
            .stroke(egui::Stroke::new(1.0_f32, theme.panel_border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let tool_btn =
                        |ui: &mut egui::Ui, label: &str, active: bool, enabled: bool| -> bool {
                            ui.add_enabled(
                                enabled,
                                egui::Button::new(RichText::new(label).size(13.0).color(
                                    if active {
                                        Color32::WHITE
                                    } else {
                                        theme.text_primary
                                    },
                                ))
                                .selected(active)
                                .fill(if active {
                                    theme.accent_primary
                                } else {
                                    theme.panel_sub
                                }),
                            )
                            .clicked()
                        };
                    if tool_btn(ui, "Select (V)", self.tool == ToolType::Select, has_image) {
                        self.tool = ToolType::Select;
                    }
                    if tool_btn(ui, "Pan (H)", self.tool == ToolType::Pan, has_image) {
                        self.tool = ToolType::Pan;
                    }
                    if tool_btn(
                        ui,
                        "Reference (R)",
                        self.tool == ToolType::Reference,
                        has_image,
                    ) {
                        self.tool = ToolType::Reference;
                    }
                    if tool_btn(
                        ui,
                        "Measure (M)",
                        self.tool == ToolType::Measure,
                        has_image && can_measure,
                    ) {
                        self.tool = ToolType::Measure;
                    }
                    ui.separator();
                    if ui.button("Upload").clicked() {
                        self.load_primary_image();
                    }
                    if ui
                        .add_enabled(can_undo, egui::Button::new("Undo"))
                        .clicked()
                    {
                        self.undo();
                    }
                    if ui
                        .add_enabled(can_redo, egui::Button::new("Redo"))
                        .clicked()
                    {
                        self.redo();
                    }
                    if ui
                        .add_enabled(has_image, egui::Button::new("Fit to view"))
                        .clicked()
                    {
                        let viewport = ui
                            .ctx()
                            .memory(|m| {
                                m.data
                                    .get_temp::<[f32; 2]>(egui::Id::new("img-canvas-size"))
                            })
                            .map(|s| Size {
                                width: s[0] as f64,
                                height: s[1] as f64,
                            })
                            .unwrap_or(Size {
                                width: 800.0,
                                height: height as f64,
                            });
                        self.fit_to_view(viewport, 40.0);
                    }
                    if ui
                        .add_enabled(has_image, egui::Button::new("Reset"))
                        .on_hover_text("Remove all lines")
                        .clicked()
                    {
                        let rt = self.rt_mut();
                        reset_tab_document(&mut rt.tab);
                        rt.save_history();
                        self.selected_line_id = None;
                    }
                    if ui
                        .add_enabled(has_image, egui::Button::new("Clear"))
                        .on_hover_text("Remove the image and lines")
                        .clicked()
                    {
                        let rt = self.rt_mut();
                        rt.primary_image = None;
                        rt.primary_tex = None;
                        rt.secondary_image = None;
                        rt.secondary_tex = None;
                        clear_tab_document(&mut rt.tab);
                        rt.history = UndoHistory::new(HistoryState::new(Vec::new(), 1));
                        self.selected_line_id = None;
                    }
                    ui.separator();
                    if ui.button("Export text").clicked() {
                        request_export_text = true;
                    }
                    if ui
                        .add_enabled(has_image, egui::Button::new("Export image"))
                        .clicked()
                    {
                        request_export_image = true;
                    }
                    if ui.button("How to use").clicked() {
                        self.help_open = true;
                    }
                });
            });
        ui.add_space(6.0);

        if request_export_text {
            self.open_text_export();
        }
        if request_export_image {
            let rt = self.rt();
            let options = default_export_options();
            let include_secondary = rt.tab.composition_mode != CompositionMode::Single
                && rt.tab.secondary_image.is_some();
            self.export_modal = Some(ExportModalState {
                options,
                include_secondary,
                preview_tex: None,
                preview_key: String::new(),
                preview_bounds: None,
                preview_scene_size: None,
                legend_dragging: false,
                error: None,
            });
        }

        // Canvas.
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::click_and_drag(),
        );
        ui.ctx().memory_mut(|m| {
            m.data.insert_temp(
                egui::Id::new("img-canvas-size"),
                [rect.width(), rect.height()],
            )
        });
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            8.0,
            if theme.dark {
                Color32::from_rgb(0x10, 0x1F, 0x33)
            } else {
                Color32::from_rgb(0xE8, 0xF0, 0xF8)
            },
        );

        if self.rt().tab.image_size.is_none() || self.rt().primary_image.is_none() {
            let center = rect.center();
            painter.text(
                center - egui::vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                "No image loaded",
                egui::FontId::proportional(18.0),
                theme.text_secondary,
            );
            painter.text(
                center + egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_CENTER,
                "Click below or use the Add image button to start measuring.",
                egui::FontId::proportional(13.0),
                theme.text_muted,
            );
            let btn_rect =
                Rect::from_center_size(center + egui::vec2(0.0, 52.0), egui::vec2(140.0, 34.0));
            let btn = ui.put(
                btn_rect,
                egui::Button::new(RichText::new("Add image").color(Color32::WHITE).strong())
                    .fill(theme.accent_primary)
                    .corner_radius(egui::CornerRadius::same(8)),
            );
            if btn.clicked() {
                self.load_primary_image();
            }
            return;
        }

        // Compute fit on first frame / after loading.
        let viewport = Size {
            width: rect.width() as f64,
            height: rect.height() as f64,
        };
        if self.rt().needs_fit {
            self.fit_to_view(viewport, 0.0);
            self.rt_mut().needs_fit = false;
        }

        // Handle zoom (wheel) and interactions before painting.
        self.handle_canvas_input(ui, rect, &response, theme);

        // Textures (brightness-adjusted, cached by integer percent). Update caches before borrowing the tab.
        let ctx = ui.ctx().clone();
        let brightness_percent_now = brightness_percent(self.brightness);
        let brightness = brightness_percent_now as f64;
        let slider_dragging = self.brightness_dragging;
        let tex_key = brightness_percent_now.to_string();
        {
            let rt_mut = self.rt_mut();
            if let Some(img) = &rt_mut.primary_image {
                let cached = rt_mut
                    .primary_tex
                    .as_ref()
                    .and_then(|(k, _)| k.parse::<i32>().ok());
                if should_process_brightness(
                    cached,
                    brightness_percent_now,
                    slider_dragging,
                    img.width(),
                    img.height(),
                ) {
                    let adjusted = apply_brightness(img, brightness);
                    let tex = ctx.load_texture(
                        format!("img-primary-{}", rt_mut.tab.id),
                        image_to_color_image(&adjusted),
                        TextureOptions::LINEAR,
                    );
                    rt_mut.primary_tex = Some((tex_key.clone(), tex));
                }
            }
            if rt_mut.tab.secondary_image.is_some() {
                if let Some(sec_img) = &rt_mut.secondary_image {
                    let cached = rt_mut
                        .secondary_tex
                        .as_ref()
                        .and_then(|(k, _)| k.parse::<i32>().ok());
                    if should_process_brightness(
                        cached,
                        brightness_percent_now,
                        slider_dragging,
                        sec_img.width(),
                        sec_img.height(),
                    ) {
                        let adjusted = apply_brightness(sec_img, brightness);
                        let tex = ctx.load_texture(
                            format!("img-secondary-{}", rt_mut.tab.id),
                            image_to_color_image(&adjusted),
                            TextureOptions::LINEAR,
                        );
                        rt_mut.secondary_tex = Some((tex_key.clone(), tex));
                    }
                }
            }
        }
        let rt = self.rt();
        let tab = &rt.tab;
        let zoom = tab.scale;
        let pan = tab.position;
        let image_size = tab.image_size.unwrap_or(Size {
            width: 1.0,
            height: 1.0,
        });
        let canvas_origin = Point {
            x: rect.min.x as f64 + pan.x,
            y: rect.min.y as f64 + pan.y,
        };
        let in_composition =
            tab.composition_mode != CompositionMode::Single && tab.secondary_image.is_some();
        let primary_offset = if in_composition {
            tab.primary_image_offset
        } else {
            Point { x: 0.0, y: 0.0 }
        };
        let primary_img_origin = Point {
            x: canvas_origin.x + primary_offset.x * zoom,
            y: canvas_origin.y + primary_offset.y * zoom,
        };

        let primary_tex = rt.primary_tex.as_ref().map(|(_, t)| t.clone());
        let primary_rect = Rect::from_min_size(
            egui::pos2(primary_img_origin.x as f32, primary_img_origin.y as f32),
            egui::vec2(
                (image_size.width * zoom) as f32,
                (image_size.height * zoom) as f32,
            ),
        );
        if let Some(primary_tex) = &primary_tex {
            painter.image(
                primary_tex.id(),
                primary_rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        // Secondary image.
        if let Some(sec) = &tab.secondary_image {
            if in_composition {
                let (sx, sy) = match tab.composition_mode {
                    CompositionMode::SideBySide => (
                        image_size.width + SIDE_BY_SIDE_GAP + sec.position.x,
                        sec.position.y,
                    ),
                    CompositionMode::Overlay => (sec.position.x, sec.position.y),
                    CompositionMode::Single => (sec.position.x, sec.position.y),
                };
                if let Some((_, t)) = &rt.secondary_tex {
                    let sec_rect = Rect::from_min_size(
                        egui::pos2(
                            (canvas_origin.x + sx * zoom) as f32,
                            (canvas_origin.y + sy * zoom) as f32,
                        ),
                        egui::vec2(
                            (sec.size.width * zoom) as f32,
                            (sec.size.height * zoom) as f32,
                        ),
                    );
                    let alpha = if tab.composition_mode == CompositionMode::Overlay {
                        (sec.opacity * 255.0).round().clamp(0.0, 255.0) as u8
                    } else {
                        255
                    };
                    painter.image(
                        t.id(),
                        sec_rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                    );
                }
            }
        }

        // Dashed active-frame indicator in composition mode.
        if in_composition {
            let (fx, fy, fw, fh) = if tab.active_image_index == 1 {
                if let Some(sec) = &tab.secondary_image {
                    let (sx, sy) = match tab.composition_mode {
                        CompositionMode::SideBySide => (
                            image_size.width + SIDE_BY_SIDE_GAP + sec.position.x,
                            sec.position.y,
                        ),
                        _ => (sec.position.x, sec.position.y),
                    };
                    (sx, sy, sec.size.width, sec.size.height)
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                }
            } else {
                (
                    primary_offset.x,
                    primary_offset.y,
                    image_size.width,
                    image_size.height,
                )
            };
            let frame_rect = Rect::from_min_size(
                egui::pos2(
                    (canvas_origin.x + fx * zoom) as f32,
                    (canvas_origin.y + fy * zoom) as f32,
                ),
                egui::vec2((fw * zoom) as f32, (fh * zoom) as f32),
            );
            painter.rect_stroke(
                frame_rect,
                0.0,
                egui::Stroke::new(1.5_f32, theme.accent_warning),
                egui::StrokeKind::Inside,
            );
        }

        // Lines + labels.
        let label_ctx = compute_label_context(
            &tab.lines,
            self.reference_mode,
            self.unit,
            self.sig_figs,
            self.ang_size_calc_mode,
            &self.ang_object_size_input,
            &self.ang_distance_input,
        );
        let to_screen = |p: Point| -> Pos2 {
            egui::pos2(
                (canvas_origin.x + p.x * zoom) as f32,
                (canvas_origin.y + p.y * zoom) as f32,
            )
        };
        let to_image = |p: Pos2| -> Point {
            Point {
                x: (p.x as f64 - canvas_origin.x) / zoom,
                y: (p.y as f64 - canvas_origin.y) / zoom,
            }
        };

        for line in &tab.lines {
            let selected = self.selected_line_id.as_deref() == Some(line.id.as_str());
            let color = css_color32(&line.color);
            let screen_pts: Vec<Pos2> = sample_polyline(&line.points)
                .into_iter()
                .map(to_screen)
                .collect();
            if screen_pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    screen_pts.clone(),
                    egui::Stroke::new(if selected { 3.5_f32 } else { 2.5_f32 }, color),
                ));
            }
            // Endpoints handles for selected line.
            if selected {
                for pt in &line.points {
                    let sp = to_screen(*pt);
                    painter.circle(sp, 5.0, Color32::WHITE, egui::Stroke::new(2.0_f32, color));
                }
            }
            // Labels.
            if let (Some(first), Some(last)) = (line.points.first(), line.points.last()) {
                let anchor = Point {
                    x: (first.x + last.x) * 0.5,
                    y: (first.y + last.y) * 0.5,
                };
                let name_off = line
                    .name_label_offset
                    .unwrap_or_else(|| default_label_offset(LabelKind::Name, zoom));
                let px_off = line
                    .pixel_label_offset
                    .unwrap_or_else(|| default_label_offset(LabelKind::Pixel, zoom));
                let name_pos = to_screen(Point {
                    x: anchor.x + name_off.x,
                    y: anchor.y + name_off.y,
                });
                let px_pos = to_screen(Point {
                    x: anchor.x + px_off.x,
                    y: anchor.y + px_off.y,
                });
                let name_text = get_line_name_label(line, &label_ctx);
                let px_text = get_line_pixel_label(line, self.reference_mode);
                painter.text(
                    name_pos,
                    egui::Align2::CENTER_CENTER,
                    name_text,
                    egui::FontId::proportional(get_name_label_font_size(line) as f32),
                    color,
                );
                painter.text(
                    px_pos,
                    egui::Align2::CENTER_CENTER,
                    px_text,
                    egui::FontId::proportional(get_pixel_label_font_size(line) as f32),
                    color.gamma_multiply(0.9),
                );
            }
        }

        // Draw preview while drawing.
        let snap_label = if let Some(DragState::Draw { start, current }) = &self.drag {
            let axis = get_line_snap_axis(*start, *current, zoom);
            let end = apply_line_snap(*start, *current, zoom);
            let a = to_screen(*start);
            let b = to_screen(end);
            painter.line_segment(
                [a, b],
                egui::Stroke::new(2.5_f32, Color32::from_rgb(0xF1, 0xC4, 0x0F)),
            );
            let _ = to_image;
            axis.map(|ax| match ax {
                SnapAxis::Horizontal => "SNAP H",
                SnapAxis::Vertical => "SNAP V",
            })
        } else {
            None
        };
        if let Some(label) = snap_label {
            painter.text(
                rect.left_top() + egui::vec2(12.0, 12.0),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(0xF1, 0xC4, 0x0F),
            );
        }

        // Zoom indicator.
        painter.text(
            rect.right_bottom() + egui::vec2(-10.0, -8.0),
            egui::Align2::RIGHT_BOTTOM,
            format!("{:.0}%", zoom * 100.0),
            egui::FontId::proportional(12.0),
            theme.text_secondary,
        );
    }

    fn hit_test_label(
        &self,
        ui: &egui::Ui,
        pos: Pos2,
        canvas_origin: Point,
        zoom: f64,
    ) -> Option<(String, LabelKind)> {
        let rt = self.rt();
        let tab = &rt.tab;
        let label_ctx = compute_label_context(
            &tab.lines,
            self.reference_mode,
            self.unit,
            self.sig_figs,
            self.ang_size_calc_mode,
            &self.ang_object_size_input,
            &self.ang_distance_input,
        );
        for line in tab.lines.iter().rev() {
            let (Some(first), Some(last)) = (line.points.first(), line.points.last()) else {
                continue;
            };
            let anchor = Point {
                x: (first.x + last.x) * 0.5,
                y: (first.y + last.y) * 0.5,
            };
            let px_off = line
                .pixel_label_offset
                .unwrap_or_else(|| default_label_offset(LabelKind::Pixel, zoom));
            let px_center = egui::pos2(
                (canvas_origin.x + (anchor.x + px_off.x) * zoom) as f32,
                (canvas_origin.y + (anchor.y + px_off.y) * zoom) as f32,
            );
            let px_text = get_line_pixel_label(line, self.reference_mode);
            let px_font = egui::FontId::proportional(get_pixel_label_font_size(line) as f32);
            let px_size = ui
                .painter()
                .layout_no_wrap(px_text, px_font, Color32::WHITE)
                .size();
            if Rect::from_center_size(px_center, px_size + egui::vec2(8.0, 4.0)).contains(pos) {
                return Some((line.id.clone(), LabelKind::Pixel));
            }

            let name_off = line
                .name_label_offset
                .unwrap_or_else(|| default_label_offset(LabelKind::Name, zoom));
            let name_center = egui::pos2(
                (canvas_origin.x + (anchor.x + name_off.x) * zoom) as f32,
                (canvas_origin.y + (anchor.y + name_off.y) * zoom) as f32,
            );
            let name_text = get_line_name_label(line, &label_ctx);
            let name_font = egui::FontId::proportional(get_name_label_font_size(line) as f32);
            let name_size = ui
                .painter()
                .layout_no_wrap(name_text, name_font, Color32::WHITE)
                .size();
            if Rect::from_center_size(name_center, name_size + egui::vec2(8.0, 4.0)).contains(pos) {
                return Some((line.id.clone(), LabelKind::Name));
            }
        }
        None
    }

    fn handle_canvas_input(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        response: &egui::Response,
        _theme: &Theme,
    ) {
        // Keyboard shortcuts (ignored while typing in a text field).
        let shortcuts_blocked = self.export_modal.is_some()
            || self.text_modal.is_some()
            || self.help_open
            || self.color_picker_line.is_some()
            || self.pending_drop_file.is_some();
        if !ui.ctx().wants_keyboard_input() {
            let (key_v, key_h, key_r, key_m, key_del, undo, redo, save_hint) = ui.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let shift = i.modifiers.shift;
                let plain = !(i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt);
                (
                    plain && i.key_pressed(egui::Key::V),
                    plain && i.key_pressed(egui::Key::H),
                    plain && i.key_pressed(egui::Key::R),
                    plain && i.key_pressed(egui::Key::M),
                    plain && i.key_pressed(egui::Key::Delete),
                    ctrl && !shift && i.key_pressed(egui::Key::Z),
                    ctrl && ((shift && i.key_pressed(egui::Key::Z)) || i.key_pressed(egui::Key::Y)),
                    ctrl && i.key_pressed(egui::Key::S),
                )
            });
            let has_image = self.rt().tab.image_size.is_some();
            if has_image {
                if !shortcuts_blocked {
                    if key_v {
                        self.tool = ToolType::Select;
                    }
                    if key_h {
                        self.tool = ToolType::Pan;
                    }
                    if key_r {
                        self.tool = ToolType::Reference;
                    }
                    if key_m && can_start_measure(&self.rt().tab.lines, self.reference_mode) {
                        self.tool = ToolType::Measure;
                    }
                    if key_del {
                        if let Some(id) = self.selected_line_id.take() {
                            let rt = self.rt_mut();
                            rt.tab.lines.retain(|l| l.id != id);
                            rt.save_history();
                        }
                    }
                }
                if undo {
                    self.undo();
                }
                if redo {
                    self.redo();
                }
                let _ = save_hint;
            }
        }
        if matches!(self.drag, Some(DragState::Draw { .. }))
            && !matches!(self.tool, ToolType::Reference | ToolType::Measure)
        {
            self.drag = None;
        }

        let zoom = self.rt().tab.scale;
        let pan = self.rt().tab.position;
        let image_size = self.rt().tab.image_size.unwrap_or(Size {
            width: 1.0,
            height: 1.0,
        });
        let in_composition = self.rt().tab.composition_mode != CompositionMode::Single
            && self.rt().tab.secondary_image.is_some();
        let primary_offset = if in_composition {
            self.rt().tab.primary_image_offset
        } else {
            Point { x: 0.0, y: 0.0 }
        };
        let scene_origin = Point {
            x: rect.min.x as f64 + pan.x,
            y: rect.min.y as f64 + pan.y,
        };
        let screen_to_scene = |p: Pos2| -> Point {
            Point {
                x: (p.x as f64 - rect.min.x as f64 - pan.x) / zoom,
                y: (p.y as f64 - rect.min.y as f64 - pan.y) / zoom,
            }
        };
        let scene_to_screen = |p: Point| -> Pos2 {
            egui::pos2(
                (scene_origin.x + p.x * zoom) as f32,
                (scene_origin.y + p.y * zoom) as f32,
            )
        };

        // Wheel zoom over the canvas.
        if response.hovered() {
            let (scroll_y, mods) = ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers));
            if scroll_y.abs() > 0.1 && !mods.ctrl {
                if let Some(pointer) = response.hover_pos() {
                    let new_scale = wheel_zoom_scale(zoom, scroll_y as f64, false);
                    let old_pos = self.rt().tab.position;
                    let new_pos = zoom_at_point(
                        Point {
                            x: pointer.x as f64 - rect.min.x as f64,
                            y: pointer.y as f64 - rect.min.y as f64,
                        },
                        old_pos,
                        zoom,
                        new_scale,
                    );
                    let rt = self.rt_mut();
                    rt.tab.scale = new_scale;
                    rt.tab.position = new_pos;
                }
            }
        }

        // Grab cursor when hovering a draggable label with the Pan tool.
        if self.tool == ToolType::Pan && response.hovered() {
            if let Some(pos) = response.hover_pos() {
                let hover_zoom = self.rt().tab.scale;
                let hover_pan = self.rt().tab.position;
                let hover_origin = Point {
                    x: rect.min.x as f64 + hover_pan.x,
                    y: rect.min.y as f64 + hover_pan.y,
                };
                if self
                    .hit_test_label(ui, pos, hover_origin, hover_zoom)
                    .is_some()
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
            }
        }

        // Start drag/click.
        if response.drag_started() || response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let raw_img = screen_to_scene(pos);
                match self.tool {
                    ToolType::Pan => {
                        if let Some((line_id, kind)) =
                            self.hit_test_label(ui, pos, scene_origin, zoom)
                        {
                            let mut grab = Point { x: 0.0, y: 0.0 };
                            if let Some(line) =
                                self.rt().tab.lines.iter().find(|l| l.id == line_id)
                            {
                                if let (Some(first), Some(last)) =
                                    (line.points.first(), line.points.last())
                                {
                                    let anchor = Point {
                                        x: (first.x + last.x) * 0.5,
                                        y: (first.y + last.y) * 0.5,
                                    };
                                    let stored = match kind {
                                        LabelKind::Name => line.name_label_offset,
                                        LabelKind::Pixel => line.pixel_label_offset,
                                    };
                                    let offset =
                                        stored.unwrap_or_else(|| default_label_offset(kind, zoom));
                                    grab = Point {
                                        x: raw_img.x - (anchor.x + offset.x),
                                        y: raw_img.y - (anchor.y + offset.y),
                                    };
                                }
                            }
                            self.drag = Some(DragState::MoveLabel {
                                line_id,
                                kind,
                                grab,
                                moved: false,
                            });
                        } else {
                            self.drag = Some(DragState::Pan);
                        }
                    }
                    ToolType::Reference | ToolType::Measure => {
                        if self.tool == ToolType::Measure
                            && !can_start_measure(&self.rt().tab.lines, self.reference_mode)
                        {
                            self.message = Some("Set a reference line first.".to_string());
                        } else {
                            self.drag = Some(DragState::Draw {
                                start: raw_img,
                                current: raw_img,
                            });
                        }
                    }
                    ToolType::Select => {
                        // Hit testing in screen space (reverse order = topmost first).
                        let mut hit: Option<(String, Option<usize>)> = None;
                        'outer: for line in self.rt().tab.lines.iter().rev() {
                            let selected =
                                self.selected_line_id.as_deref() == Some(line.id.as_str());
                            if selected {
                                for (idx, pt) in line.points.iter().enumerate() {
                                    if scene_to_screen(*pt).distance(pos) <= 9.0 {
                                        hit = Some((line.id.clone(), Some(idx)));
                                        break 'outer;
                                    }
                                }
                            }
                            let pts: Vec<Pos2> = sample_polyline(&line.points)
                                .into_iter()
                                .map(scene_to_screen)
                                .collect();
                            for w in pts.windows(2) {
                                let a = w[0];
                                let b = w[1];
                                let d = distance_to_segment(
                                    Point {
                                        x: pos.x as f64,
                                        y: pos.y as f64,
                                    },
                                    Point {
                                        x: a.x as f64,
                                        y: a.y as f64,
                                    },
                                    Point {
                                        x: b.x as f64,
                                        y: b.y as f64,
                                    },
                                );
                                if d <= 9.0 {
                                    hit = Some((line.id.clone(), None));
                                    break 'outer;
                                }
                            }
                        }
                        if let Some((id, point_idx)) = hit {
                            self.selected_line_id = Some(id.clone());
                            match point_idx {
                                Some(index) => {
                                    self.drag = Some(DragState::MovePoint {
                                        line_id: id,
                                        index,
                                        moved: false,
                                    })
                                }
                                None => {
                                    self.drag = Some(DragState::MoveLine {
                                        line_id: id,
                                        last_screen: pos,
                                        moved: false,
                                    })
                                }
                            }
                        } else if in_composition {
                            // Frame drag for composition.
                            let tab = &self.rt().tab;
                            let active_rect: Option<(f64, f64, f64, f64)> = if tab
                                .active_image_index
                                == 1
                            {
                                tab.secondary_image.as_ref().map(|sec| {
                                    let (sx, sy) = match tab.composition_mode {
                                        CompositionMode::SideBySide => (
                                            image_size.width + SIDE_BY_SIDE_GAP + sec.position.x,
                                            sec.position.y,
                                        ),
                                        _ => (sec.position.x, sec.position.y),
                                    };
                                    (sx, sy, sec.size.width, sec.size.height)
                                })
                            } else {
                                Some((
                                    primary_offset.x,
                                    primary_offset.y,
                                    image_size.width,
                                    image_size.height,
                                ))
                            };
                            let inside = active_rect
                                .map(|(x, y, w, h)| {
                                    raw_img.x >= x
                                        && raw_img.x <= x + w
                                        && raw_img.y >= y
                                        && raw_img.y <= y + h
                                })
                                .unwrap_or(false);
                            if inside {
                                self.drag = Some(DragState::MoveFrame {
                                    last_pointer_img: raw_img,
                                    moved: false,
                                });
                            } else {
                                self.selected_line_id = None;
                            }
                        } else {
                            self.selected_line_id = None;
                        }
                    }
                }
            }
        }

        // Double-click: add a point only when the click hits the selected line (Select tool).
        if response.double_clicked() && self.tool == ToolType::Select {
            if let (Some(pos), Some(id)) = (
                response.interact_pointer_pos(),
                self.selected_line_id.clone(),
            ) {
                let click = screen_to_scene(pos);
                let hits_selected_line = self
                    .rt()
                    .tab
                    .lines
                    .iter()
                    .find(|l| l.id == id)
                    .map(|line| {
                        let pts: Vec<Pos2> = sample_polyline(&line.points)
                            .into_iter()
                            .map(scene_to_screen)
                            .collect();
                        distance_to_polyline(
                            Point {
                                x: pos.x as f64,
                                y: pos.y as f64,
                            },
                            &pts
                                .iter()
                                .map(|p| Point {
                                    x: p.x as f64,
                                    y: p.y as f64,
                                })
                                .collect::<Vec<_>>(),
                        ) <= 10.0
                    })
                    .unwrap_or(false);
                if hits_selected_line {
                    let rt = self.rt_mut();
                    if let Some(line) = rt.tab.lines.iter_mut().find(|l| l.id == id) {
                        line.add_point(click);
                    }
                    rt.save_history();
                }
            }
        }

        // Right-click: remove a point from the selected line (when >2 points).
        if response.secondary_clicked() && self.tool == ToolType::Select {
            if let (Some(pos), Some(id)) = (
                response.interact_pointer_pos(),
                self.selected_line_id.clone(),
            ) {
                let mut removed_idx: Option<usize> = None;
                if let Some(line) = self.rt().tab.lines.iter().find(|l| l.id == id) {
                    for (idx, pt) in line.points.iter().enumerate() {
                        if scene_to_screen(*pt).distance(pos) <= 10.0 {
                            removed_idx = Some(idx);
                            break;
                        }
                    }
                }
                if let Some(idx) = removed_idx {
                    let rt = self.rt_mut();
                    if let Some(line) = rt.tab.lines.iter_mut().find(|l| l.id == id) {
                        if line.remove_point(idx) {
                            rt.save_history();
                        }
                    }
                }
            }
        }

        // Continue drag.
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let delta = response.drag_delta();
                let raw_img = screen_to_scene(pointer);
                let push_history = false;
                let mut drag = self.drag.take();
                if let Some(d) = drag.as_mut() {
                    match d {
                        DragState::Pan => {
                            let rt = self.rt_mut();
                            rt.tab.position.x += delta.x as f64;
                            rt.tab.position.y += delta.y as f64;
                        }
                        DragState::Draw { current, .. } => {
                            *current = raw_img;
                        }
                        DragState::MoveLine {
                            line_id,
                            last_screen,
                            moved,
                        } => {
                            let dx = (pointer.x - last_screen.x) as f64 / zoom;
                            let dy = (pointer.y - last_screen.y) as f64 / zoom;
                            *last_screen = pointer;
                            if should_apply_line_drag(dx, dy) {
                                *moved = true;
                                let id = line_id.clone();
                                if let Some(line) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == id)
                                {
                                    line.translate(dx, dy);
                                }
                            }
                        }
                        DragState::MovePoint {
                            line_id,
                            index,
                            moved,
                        } => {
                            *moved = true;
                            let id = line_id.clone();
                            let idx = *index;
                            if let Some(line) =
                                self.rt_mut().tab.lines.iter_mut().find(|l| l.id == id)
                            {
                                line.set_point(idx, raw_img);
                            }
                        }
                        DragState::MoveLabel {
                            line_id,
                            kind,
                            grab,
                            moved,
                        } => {
                            *moved = true;
                            let id = line_id.clone();
                            let kind = *kind;
                            let node = Point {
                                x: raw_img.x - grab.x,
                                y: raw_img.y - grab.y,
                            };
                            if let Some(line) =
                                self.rt_mut().tab.lines.iter_mut().find(|l| l.id == id)
                            {
                                if let (Some(first), Some(last)) =
                                    (line.points.first(), line.points.last())
                                {
                                    let anchor = Point {
                                        x: (first.x + last.x) * 0.5,
                                        y: (first.y + last.y) * 0.5,
                                    };
                                    let new_offset = dragged_label_offset(anchor, node);
                                    match kind {
                                        LabelKind::Name => {
                                            line.name_label_offset = Some(new_offset)
                                        }
                                        LabelKind::Pixel => {
                                            line.pixel_label_offset = Some(new_offset)
                                        }
                                    }
                                }
                            }
                        }
                        DragState::MoveFrame {
                            last_pointer_img,
                            moved,
                        } => {
                            let dx = raw_img.x - last_pointer_img.x;
                            let dy = raw_img.y - last_pointer_img.y;
                            *last_pointer_img = raw_img;
                            if dx != 0.0 || dy != 0.0 {
                                *moved = true;
                                let rt = self.rt_mut();
                                if rt.tab.active_image_index == 1 {
                                    if let Some(sec) = rt.tab.secondary_image.as_mut() {
                                        sec.position.x += dx;
                                        sec.position.y += dy;
                                    }
                                } else {
                                    rt.tab.primary_image_offset.x += dx;
                                    rt.tab.primary_image_offset.y += dy;
                                }
                            }
                        }
                    }
                }
                self.drag = drag;
                if push_history {
                    self.rt_mut().save_history();
                }
            }
        }

        // Finish drag.
        if response.drag_stopped() {
            if let Some(drag) = self.drag.take() {
                match drag {
                    DragState::Draw { start, current } => {
                        let end = apply_line_snap(start, current, zoom);
                        let points = vec![start, end];
                        let is_ref = self.tool == ToolType::Reference;
                        if is_line_drawable(&points) {
                            let ref_mode = self.reference_mode;
                            let rt = self.rt_mut();
                            let new_line = ScalingLine::from_drawn(
                                generate_id(),
                                is_ref,
                                ref_mode,
                                rt.tab.measure_line_counter,
                                points,
                            );
                            let new_id = new_line.id.clone();
                            let inc = add_drawn_line(&mut rt.tab.lines, new_line, ref_mode);
                            if inc {
                                rt.tab.measure_line_counter += 1;
                            }
                            rt.save_history();
                            self.selected_line_id = Some(new_id);
                            if is_ref {
                                self.tool = ToolType::Measure;
                            }
                        }
                    }
                    DragState::MoveLine { line_id, moved, .. } => {
                        let _ = line_id;
                        if moved {
                            self.rt_mut().save_history();
                        }
                    }
                    DragState::MovePoint { moved, .. } => {
                        if moved {
                            self.rt_mut().save_history();
                        }
                    }
                    DragState::MoveLabel { moved, .. } => {
                        if moved {
                            self.rt_mut().save_history();
                        }
                    }
                    _ => {}
                }
            }
        }

        // Auto-pan while drawing near a canvas edge (time-based, like the web interval).
        if ui.input(|i| i.pointer.primary_down())
            && matches!(self.tool, ToolType::Reference | ToolType::Measure)
            && matches!(self.drag, Some(DragState::Draw { .. }))
        {
            if let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) {
                let local = Point {
                    x: (pointer.x - rect.min.x) as f64,
                    y: (pointer.y - rect.min.y) as f64,
                };
                let viewport = Size {
                    width: rect.width() as f64,
                    height: rect.height() as f64,
                };
                let direction = auto_pan_direction(local, viewport);
                if direction.x != 0.0 || direction.y != 0.0 {
                    let dt = ui.input(|i| i.stable_dt as f64);
                    let delta = auto_pan_delta(direction, dt);
                    let (new_pan, zoom_now) = {
                        let rt = self.rt_mut();
                        rt.tab.position.x += delta.x;
                        rt.tab.position.y += delta.y;
                        (rt.tab.position, rt.tab.scale)
                    };
                    let raw_end = Point {
                        x: (local.x - new_pan.x) / zoom_now,
                        y: (local.y - new_pan.y) / zoom_now,
                    };
                    if let Some(DragState::Draw { start, current }) = self.drag.as_mut() {
                        *current = apply_line_snap(*start, raw_end, zoom_now);
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn undo(&mut self) {
        let rt = self.rt_mut();
        if let Some(state) = rt.history.undo().cloned() {
            rt.tab.lines = state.lines;
            rt.tab.measure_line_counter = state.measure_line_counter;
            self.selected_line_id = None;
        }
    }

    fn redo(&mut self) {
        let rt = self.rt_mut();
        if let Some(state) = rt.history.redo().cloned() {
            rt.tab.lines = state.lines;
            rt.tab.measure_line_counter = state.measure_line_counter;
            self.selected_line_id = None;
        }
    }

    // ─────────────────────────── Sidebar ───────────────────────────

    fn sidebar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        // Reference / Angsize panel.
        ui::panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = if self.reference_mode == ReferenceMode::Angsize { "Angsize Lines" } else { "Reference Scale" };
            ui::h3(ui, theme, title);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let mut mode = self.reference_mode;
                if ui.selectable_label(mode == ReferenceMode::Scale, "Scale").clicked() { mode = ReferenceMode::Scale; }
                if ui.selectable_label(mode == ReferenceMode::Angsize, "Angsize").clicked() { mode = ReferenceMode::Angsize; }
                if mode != self.reference_mode {
                    self.reference_mode = mode;
                    self.tool = ToolType::Select;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Unit:").size(12.0).color(theme.text_muted));
                for u in UNIT_TYPES {
                    if ui.selectable_label(self.unit == u, u.as_str()).clicked() {
                        self.unit = u;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sig figs:").size(12.0).color(theme.text_muted));
                for n in 2..=6 {
                    if ui.selectable_label(self.sig_figs == n, format!("{n}")).clicked() {
                        self.sig_figs = n;
                    }
                }
            });
            ui.separator();

            if self.reference_mode == ReferenceMode::Scale {
                let reference = reference_line(&self.rt().tab.lines).cloned();
                let unit_now = self.unit;
                let sig_now = self.sig_figs;
                if let Some(r) = &reference {
                    ui.label(RichText::new(format!("{}: {} px", r.name, js_round(get_measured_px(r, ReferenceMode::Scale)))).size(13.0).color(theme.text_primary));
                    match valid_real_value(r) {
                        Some(v) => {
                            ui.label(RichText::new(format!("Real size: {} {}", format_value(v, unit_now, sig_now), unit_now.as_str())).size(13.0).color(theme.label_strong).strong());
                        }
                        None => {
                            let mut input_buf = self.rt().tab.reference_input.clone();
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut input_buf).hint_text(crate::ui::hint(format!("Real length ({})", unit_now.as_str()))).desired_width(140.0));
                                if ui::primary_button(ui, theme, "Set").clicked() {
                                    let rt = self.rt_mut();
                                    rt.tab.reference_input = input_buf.clone();
                                    if apply_reference_value(&mut rt.tab.lines, &input_buf, unit_now) {
                                        rt.save_history();
                                    }
                                }
                            });
                            if input_buf != self.rt().tab.reference_input {
                                self.rt_mut().tab.reference_input = input_buf;
                            }
                        }
                    }
                    if let Some(ppm) = pixels_per_meter_from_reference(Some(r)) {
                        if ppm.is_finite() && ppm > 0.0 {
                            ui.label(RichText::new(format!("Scale: {}", format_scale_value(1.0 / ppm * unit_config(self.unit).to_meters))).size(12.0).color(theme.text_muted));
                        }
                    }
                } else {
                    wrap_text(ui, "Draw a Reference line (R) on the image, then set its real length here.", 12.0, theme.text_muted);
                }
            } else {
                // Angsize panel.
                let mode_items = [(AngSizeCalcMode::Distance, "Distance"), (AngSizeCalcMode::ObjectSize, "Object Size")];
                let mut calc_mode = self.ang_size_calc_mode;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Calculate:").size(12.0).color(theme.text_muted));
                    for (m, label) in mode_items {
                        if ui.selectable_label(calc_mode == m, label).clicked() {
                            calc_mode = m;
                        }
                    }
                });
                self.ang_size_calc_mode = calc_mode;
                let comp = compute_angsize_for_lines(&self.rt().tab.lines, self.ang_size_calc_mode, &self.ang_object_size_input, &self.ang_distance_input, self.unit);
                egui::Grid::new("angsize-info").num_columns(2).spacing([8.0, 3.0]).show(ui, |ui| {
                    ui.label(RichText::new("Panel (reference):").size(12.0).color(theme.text_muted));
                    ui.label(RichText::new(format!("{} px", to_fixed_js(comp.panel_px, 2))).size(12.0));
                    ui.end_row();
                    ui.label(RichText::new("Object (measure):").size(12.0).color(theme.text_muted));
                    ui.label(RichText::new(format!("{} px", to_fixed_js(comp.object_px, 2))).size(12.0));
                    ui.end_row();
                    ui.label(RichText::new("Field of view:").size(12.0).color(theme.text_muted));
                    ui.label(RichText::new(format!("{}°", to_fixed_js(ANG_FOV_DEGREES, 0))).size(12.0));
                    ui.end_row();
                    ui.label(RichText::new("Viewing angle:").size(12.0).color(theme.text_muted));
                    ui.label(RichText::new(match comp.viewing_angle_deg { Some(a) => format!("{}°", to_fixed_js(a, 4)), None => "—".into() }).size(12.0));
                    ui.end_row();
                });
                ui.add_space(4.0);
                match self.ang_size_calc_mode {
                    AngSizeCalcMode::Distance => {
                        ui.label(RichText::new(format!("Known Object Size ({})", self.unit.as_str())).size(12.0).color(theme.text_primary).strong());
                        ui.add(egui::TextEdit::singleline(&mut self.ang_object_size_input).desired_width(f32::INFINITY).hint_text(crate::ui::hint("e.g. 1.75")));
                    }
                    AngSizeCalcMode::ObjectSize => {
                        ui.label(RichText::new(format!("Known Distance ({})", self.unit.as_str())).size(12.0).color(theme.text_primary).strong());
                        ui.add(egui::TextEdit::singleline(&mut self.ang_distance_input).desired_width(f32::INFINITY).hint_text(crate::ui::hint("e.g. 100")));
                    }
                }
                if let Some(res) = comp.result_meters {
                    let label = if self.ang_size_calc_mode == AngSizeCalcMode::Distance { "Distance" } else { "Object Size" };
                    ui.label(RichText::new(format!("{label}: {} {}", format_value(res, self.unit, self.sig_figs), self.unit.as_str())).size(15.0).color(theme.label_strong).strong());
                } else {
                    wrap_text(ui, "Draw a panel line (Reference) and an object line (Measure), then enter the known value.", 12.0, theme.text_muted);
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Brightness").size(12.0).color(theme.text_muted));
                let was_dragging = self.brightness_dragging;
                let slider = ui.add(
                    egui::Slider::new(&mut self.brightness, MIN_IMAGE_BRIGHTNESS..=MAX_IMAGE_BRIGHTNESS)
                        .integer()
                        .show_value(false),
                );
                self.brightness_dragging = slider.dragged();
                if slider.changed() || was_dragging != self.brightness_dragging {
                    ui.ctx().request_repaint();
                }
                ui.label(RichText::new(format!("{}%", brightness_percent(self.brightness))).size(12.0));
                if ui.small_button("Reset").clicked() {
                    self.brightness = DEFAULT_IMAGE_BRIGHTNESS;
                    self.brightness_dragging = false;
                    ui.ctx().request_repaint();
                }
            });

            // Composition controls.
            let has_primary = self.rt().tab.image_size.is_some();
            let has_secondary = self.rt().tab.secondary_image.is_some();
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui::secondary_button(ui, theme, if has_secondary { "Replace second image" } else { "Add second image" }).clicked() {
                    self.load_secondary_image();
                }
                if has_secondary && ui.button("Remove second image").clicked() {
                    let rt = self.rt_mut();
                    rt.tab.secondary_image = None;
                    rt.secondary_image = None;
                    rt.secondary_tex = None;
                    rt.tab.composition_mode = CompositionMode::Single;
                    rt.tab.active_image_index = 0;
                }
                let _ = has_primary;
            });
            if has_secondary {
                let rt = self.rt_mut();
                let mut comp_mode = rt.tab.composition_mode;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Mode:").size(12.0).color(theme.text_muted));
                    for (m, l) in [(CompositionMode::Single, "Single"), (CompositionMode::SideBySide, "Side by side"), (CompositionMode::Overlay, "Overlay")] {
                        if ui.selectable_label(comp_mode == m, l).clicked() { comp_mode = m; }
                    }
                });
                rt.tab.composition_mode = comp_mode;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Active frame:").size(12.0).color(theme.text_muted));
                    for (idx, l) in [(0u8, "Image 1"), (1u8, "Image 2")] {
                        if ui.selectable_label(rt.tab.active_image_index == idx, l).clicked() { rt.tab.active_image_index = idx; }
                    }
                });
                if comp_mode == CompositionMode::Overlay {
                    if let Some(sec) = rt.tab.secondary_image.as_mut() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Opacity").size(12.0).color(theme.text_muted));
                            ui.add(egui::Slider::new(&mut sec.opacity, 0.0..=1.0).show_value(true));
                        });
                    }
                }
                wrap_text(ui, "Use Select tool and drag the active frame. Image 2 remains rendered above Image 1 in overlay mode.", 11.0, theme.text_muted);
            }
        });

        ui.add_space(8.0);

        // Measurements panel.
        ui::panel_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let count = measurement_lines(&self.rt().tab.lines).len();
            ui.horizontal(|ui| {
                ui::h3(ui, theme, "Measurements");
                ui.label(
                    RichText::new(format!("{count}"))
                        .size(12.0)
                        .color(theme.text_primary)
                        .background_color(theme.panel_bg),
                );
            });
            ui.separator();

            let lines_snapshot: Vec<ScalingLine> = self.rt().tab.lines.clone();
            if lines_snapshot.is_empty() {
                wrap_text(
                    ui,
                    "No lines yet. Use the Reference and Measure tools on the image.",
                    12.0,
                    theme.text_muted,
                );
                return;
            }
            let mut changed_history = false;
            let mut delete_id: Option<String> = None;
            let mut toggle_color: Option<String> = None;
            let mut select_id: Option<String> = None;
            for line in &lines_snapshot {
                let selected = self.selected_line_id.as_deref() == Some(line.id.as_str());
                let is_ref = line.line_type == LineType::Reference;
                egui::Frame::new()
                    .fill(if selected {
                        theme.panel_bg
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if selected {
                            theme.accent_primary
                        } else {
                            theme.panel_border
                        },
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // Colour swatch button.
                            let swatch = egui::Button::new("")
                                .fill(css_color32(&line.color))
                                .min_size(egui::vec2(18.0, 18.0))
                                .corner_radius(egui::CornerRadius::same(4));
                            if ui.add(swatch).on_hover_text("Change colour").clicked() {
                                toggle_color = Some(line.id.clone());
                            }
                            let mut name = line.name.clone();
                            let name_resp = ui.add(
                                egui::TextEdit::singleline(&mut name)
                                    .desired_width(100.0)
                                    .font(egui::TextStyle::Body),
                            );
                            if name_resp.changed() {
                                if let Some(l) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == line.id)
                                {
                                    l.name = name;
                                }
                                changed_history = true;
                            }
                            if name_resp.clicked() || name_resp.gained_focus() {
                                select_id = Some(line.id.clone());
                            }
                            if ui.small_button("×").on_hover_text("Delete line").clicked() {
                                delete_id = Some(line.id.clone());
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_ref { "Reference" } else { "Measure" })
                                    .size(11.0)
                                    .color(theme.text_muted),
                            );
                            let value_text =
                                format_line_value(line, &self.rt().tab, self.unit, self.sig_figs);
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(value_text)
                                            .size(13.0)
                                            .color(theme.label_strong)
                                            .strong(),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                select_id = Some(line.id.clone());
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Name size")
                                    .size(11.0)
                                    .color(theme.text_muted),
                            );
                            if ui.small_button("A-").clicked() {
                                if let Some(l) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == line.id)
                                {
                                    adjust_line_name_font_size(l, -2.0);
                                }
                                changed_history = true;
                            }
                            if ui.small_button("A+").clicked() {
                                if let Some(l) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == line.id)
                                {
                                    adjust_line_name_font_size(l, 2.0);
                                }
                                changed_history = true;
                            }
                            ui.label(
                                RichText::new("Pixel size")
                                    .size(11.0)
                                    .color(theme.text_muted),
                            );
                            if ui.small_button("A-").clicked() {
                                if let Some(l) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == line.id)
                                {
                                    adjust_line_pixel_font_size(l, -2.0);
                                }
                                changed_history = true;
                            }
                            if ui.small_button("A+").clicked() {
                                if let Some(l) =
                                    self.rt_mut().tab.lines.iter_mut().find(|l| l.id == line.id)
                                {
                                    adjust_line_pixel_font_size(l, 2.0);
                                }
                                changed_history = true;
                            }
                        });
                        if self.color_picker_line.as_deref() == Some(line.id.as_str()) {
                            ui.horizontal_wrapped(|ui| {
                                for preset in COLOR_PRESETS {
                                    let btn = egui::Button::new("")
                                        .fill(css_color32(preset))
                                        .min_size(egui::vec2(20.0, 20.0))
                                        .corner_radius(egui::CornerRadius::same(4))
                                        .stroke(egui::Stroke::new(
                                            if line.color == preset {
                                                2.0_f32
                                            } else {
                                                1.0_f32
                                            },
                                            if line.color == preset {
                                                theme.text_primary
                                            } else {
                                                theme.panel_border
                                            },
                                        ));
                                    if ui.add(btn).clicked() {
                                        if let Some(l) = self
                                            .rt_mut()
                                            .tab
                                            .lines
                                            .iter_mut()
                                            .find(|l| l.id == line.id)
                                        {
                                            l.color = preset.to_string();
                                        }
                                        changed_history = true;
                                        toggle_color = None;
                                    }
                                }
                            });
                        }
                    });
                ui.add_space(4.0);
            }
            if let Some(id) = select_id {
                self.selected_line_id = Some(id);
            }
            if let Some(id) = toggle_color {
                self.color_picker_line = if self.color_picker_line.as_deref() == Some(id.as_str()) {
                    None
                } else {
                    Some(id)
                };
            }
            if let Some(id) = delete_id {
                let rt = self.rt_mut();
                rt.tab.lines.retain(|l| l.id != id);
                rt.save_history();
                if self.selected_line_id.as_deref() == Some(id.as_str()) {
                    self.selected_line_id = None;
                }
            }
            if changed_history {
                self.rt_mut().save_history();
            }
        });
    }

    // ─────────────────────────── Export Text ───────────────────────────

    fn open_text_export(&mut self) {
        let rt = self.rt();
        let comp = compute_angsize_for_lines(
            &rt.tab.lines,
            self.ang_size_calc_mode,
            &self.ang_object_size_input,
            &self.ang_distance_input,
            self.unit,
        );
        let text = build_text_export(&TextExportParams {
            lines: &rt.tab.lines,
            unit: self.unit,
            sig_figs: self.sig_figs,
            reference_mode: self.reference_mode,
            ang_size_calc_mode: self.ang_size_calc_mode,
            ang_object_size_input: &self.ang_object_size_input,
            ang_distance_input: &self.ang_distance_input,
            ang_result_meters: comp.result_meters,
        });
        self.text_modal = Some(TextModalState {
            text,
            copied_at: None,
        });
    }

    fn text_modal(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(modal) = &mut self.text_modal else {
            return;
        };
        let mut open = true;
        let mut close = false;
        let mut copy = false;
        egui::Window::new("Export Text")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([560.0, 420.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Editable text summary of your measurements.")
                        .size(12.0)
                        .color(theme.text_muted),
                );
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut modal.text)
                                .desired_width(f32::INFINITY)
                                .desired_rows(14)
                                .text_color(theme.text_primary)
                                .background_color(theme.input_bg),
                        );
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let copied = modal
                        .copied_at
                        .map(|t| t.elapsed().as_secs_f32() < 2.0)
                        .unwrap_or(false);
                    if ui::primary_button(
                        ui,
                        theme,
                        if copied {
                            "Copied!"
                        } else {
                            "Copy to clipboard"
                        },
                    )
                    .clicked()
                    {
                        copy = true;
                    }
                    if ui::secondary_button(ui, theme, "Close").clicked() {
                        close = true;
                    }
                });
            });
        if copy {
            ctx.copy_text(modal.text.clone());
            modal.copied_at = Some(std::time::Instant::now());
        }
        if close || !open {
            self.text_modal = None;
        }
    }

    // ─────────────────────────── Export Image ───────────────────────────

    fn render_export_rgba(
        &self,
        options: &ExportOptions,
        include_secondary: bool,
    ) -> Option<(RgbaImage, SceneLayout, LegendContent)> {
        let rt = self.rt();
        let primary_img = rt.primary_image.as_ref()?;
        let image_size = rt.tab.image_size?;
        let legend_content = compute_legend_content_for_lines(
            &rt.tab.lines,
            self.reference_mode,
            self.unit,
            self.sig_figs,
            options.legend_scale,
            &options.legend_theme,
        );
        let metrics = legend_content.metrics;
        let legend_rect = SceneRect {
            x: options.legend_position.x,
            y: options.legend_position.y,
            width: metrics.width,
            height: metrics.height,
        };
        let sec_scene = rt
            .tab
            .secondary_image
            .as_ref()
            .map(SceneSecondaryImage::from);
        let layout = compute_scene_layout(&SceneLayoutInput {
            image_size,
            composition_mode: rt.tab.composition_mode,
            secondary_image: sec_scene.as_ref(),
            primary_image_offset: rt.tab.primary_image_offset,
            lines: &rt.tab.lines,
            show_secondary: include_secondary,
            label_gap_scale: 1.0,
            legend: Some(legend_rect),
        });
        let bounds = layout.bounds;
        if !bounds.width.is_finite() || !bounds.height.is_finite() {
            return None;
        }
        let w = bounds.width.ceil().max(1.0) as u32;
        let h = bounds.height.ceil().max(1.0) as u32;
        if w > 12000 || h > 12000 {
            return None;
        }
        let mut canvas = RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));

        // Helper: alpha-blend a source image into the canvas at integer x/y with scale 1 and opacity.
        let blend_image =
            |canvas: &mut RgbaImage, src: &RgbaImage, x: f64, y: f64, opacity: f64, bright: f64| {
                let bright_img = apply_brightness(src, bright);
                let ox = x.round() as i32;
                let oy = y.round() as i32;
                let op = opacity.clamp(0.0, 1.0);
                for sy in 0..bright_img.height() as i32 {
                    for sx in 0..bright_img.width() as i32 {
                        let dx = ox + sx;
                        let dy = oy + sy;
                        if dx < 0
                            || dy < 0
                            || dx >= canvas.width() as i32
                            || dy >= canvas.height() as i32
                        {
                            continue;
                        }
                        let s = bright_img.get_pixel(sx as u32, sy as u32);
                        let d = canvas.get_pixel_mut(dx as u32, dy as u32);
                        let a = (s[3] as f64 / 255.0) * op;
                        for c in 0..3 {
                            d[c] = (d[c] as f64 * (1.0 - a) + s[c] as f64 * a)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                        }
                        d[3] = 255;
                    }
                }
            };

        let off_x = -bounds.x;
        let off_y = -bounds.y;
        blend_image(
            &mut canvas,
            primary_img,
            layout.primary.x + off_x,
            layout.primary.y + off_y,
            1.0,
            brightness_percent(self.brightness) as f64,
        );
        if include_secondary {
            if let (Some(placed), Some(sec_img)) = (&layout.secondary, &rt.secondary_image) {
                blend_image(
                    &mut canvas,
                    sec_img,
                    placed.x + off_x,
                    placed.y + off_y,
                    placed.opacity,
                    brightness_percent(self.brightness) as f64,
                );
            }
        }

        // Lines.
        for (i, line) in rt.tab.lines.iter().enumerate() {
            let col = parse_css_color(&line.color);
            let pts = sample_polyline(&line.points);
            let thick = 3.0_f64;
            for w2 in pts.windows(2) {
                let ax = w2[0].x + off_x;
                let ay = w2[0].y + off_y;
                let bx = w2[1].x + off_x;
                let by = w2[1].y + off_y;
                draw_thick_line(&mut canvas, ax, ay, bx, by, thick, col);
            }
            for p in &line.points {
                draw_circle(&mut canvas, p.x + off_x, p.y + off_y, 4.0, col);
            }
            // Labels.
            if let Some(placed) = layout.labels.get(i) {
                let font_size = get_name_label_font_size(line) as f32;
                let px_size = get_pixel_label_font_size(line) as f32;
                let name_text = get_line_name_label(
                    line,
                    &compute_label_context(
                        &rt.tab.lines,
                        self.reference_mode,
                        self.unit,
                        self.sig_figs,
                        self.ang_size_calc_mode,
                        &self.ang_object_size_input,
                        &self.ang_distance_input,
                    ),
                );
                let px_text = get_line_pixel_label(line, self.reference_mode);
                let nx = (placed.anchor.x + placed.name_offset.x + off_x) as f32;
                let ny = (placed.anchor.y + placed.name_offset.y + off_y) as f32;
                let pxx = (placed.anchor.x + placed.pixel_offset.x + off_x) as f32;
                let pxy = (placed.anchor.y + placed.pixel_offset.y + off_y) as f32;
                draw_text_rgba(
                    &mut canvas,
                    &name_text,
                    nx,
                    ny + font_size * 0.35,
                    font_size,
                    [col[0], col[1], col[2], 255],
                    true,
                );
                draw_text_rgba(
                    &mut canvas,
                    &px_text,
                    pxx,
                    pxy + px_size * 0.35,
                    px_size,
                    [col[0], col[1], col[2], 230],
                    true,
                );
            }
        }

        // Legend.
        let lx = legend_rect.x + off_x;
        let ly = legend_rect.y + off_y;
        let scale = options.legend_scale;
        let theme_bg = parse_css_color(
            &legend_content
                .rows
                .first()
                .map(|_| options.legend_theme.bg)
                .unwrap_or(options.legend_theme.bg),
        );
        let theme_text = parse_css_color(options.legend_theme.text);
        fill_rounded_rect(
            &mut canvas,
            lx,
            ly,
            metrics.width,
            metrics.height,
            8.0 * scale,
            theme_bg,
        );
        draw_text_rgba(
            &mut canvas,
            legend_content.title,
            (lx + metrics.padding) as f32,
            (ly + metrics.padding + 14.0 * scale) as f32,
            (14.0 * scale) as f32,
            [theme_text[0], theme_text[1], theme_text[2], theme_text[3]],
            false,
        );
        for row in &legend_content.rows {
            let rc = parse_css_color(&row.color);
            let row_y = ly + row.y;
            draw_circle(
                &mut canvas,
                lx + metrics.padding + 5.0 * scale,
                row_y + 8.0 * scale,
                5.0 * scale,
                rc,
            );
            draw_text_rgba(
                &mut canvas,
                &row.text,
                (lx + metrics.padding + 18.0 * scale) as f32,
                (row_y + 11.0 * scale) as f32,
                (12.0 * scale) as f32,
                [theme_text[0], theme_text[1], theme_text[2], theme_text[3]],
                false,
            );
        }
        if let Some(scale_label) = &legend_content.scale_label {
            let fill = parse_css_color(legend_scale_label_fill(&options.legend_theme));
            draw_text_rgba(
                &mut canvas,
                scale_label,
                (lx + metrics.padding) as f32,
                (ly + metrics.height - metrics.padding - 3.0 * scale) as f32,
                (10.0 * scale) as f32,
                fill,
                false,
            );
        }
        Some((canvas, layout, legend_content))
    }

    fn export_modal(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(mut modal) = self.export_modal.take() else {
            return;
        };
        let mut open = true;
        let mut close = false;
        let mut do_export = false;

        // Invalidate preview cache when options change.
        let has_secondary = self.rt().tab.secondary_image.is_some();
        egui::Window::new("Export Image").open(&mut open).collapsible(false).resizable(true).default_size([760.0, 620.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Legend size:").size(13.0).color(theme.text_primary).strong());
                for s in LEGEND_SIZE_OPTIONS {
                    if ui.selectable_label((modal.options.legend_scale - s).abs() < 1e-9, format!("{:.0}%", s * 100.0)).clicked() {
                        modal.options.legend_scale = s;
                        modal.preview_key.clear();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Legend theme:").size(13.0).color(theme.text_primary).strong());
                for preset in LEGEND_BG_PRESETS {
                    if ui.selectable_label(modal.options.legend_theme.name == preset.name, preset.name).clicked() {
                        modal.options.legend_theme = preset;
                        modal.preview_key.clear();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Legend position:").size(13.0).color(theme.text_primary).strong());
                let mut x = modal.options.legend_position.x as f32;
                let mut y = modal.options.legend_position.y as f32;
                ui.label("X");
                if ui.add(egui::DragValue::new(&mut x).speed(1.0)).changed() {
                    modal.options.legend_position.x = x as f64;
                    modal.preview_key.clear();
                }
                ui.label("Y");
                if ui.add(egui::DragValue::new(&mut y).speed(1.0)).changed() {
                    modal.options.legend_position.y = y as f64;
                    modal.preview_key.clear();
                }
                if ui.small_button("Reset").clicked() {
                    modal.options.legend_position = DEFAULT_LEGEND_POSITION;
                    modal.preview_key.clear();
                }
                if has_secondary {
                    if ui.checkbox(&mut modal.include_secondary, "Include second image").changed() {
                        modal.preview_key.clear();
                    }
                }
            });
            ui.separator();

            // Preview.
            let preview_key = export_preview_cache_key(
                &self.rt().tab,
                self.brightness,
                self.unit,
                self.sig_figs,
                self.reference_mode,
                self.ang_size_calc_mode,
                &self.ang_object_size_input,
                &self.ang_distance_input,
                modal.include_secondary,
                &modal.options,
            );
            let needs_render = !modal.legend_dragging
                && (modal.preview_key != preview_key || modal.preview_tex.is_none());
            if needs_render {
                match self.render_export_rgba(&modal.options, modal.include_secondary) {
                    Some((img, layout, _legend)) => {
                        modal.preview_bounds = Some(layout.bounds);
                        modal.preview_scene_size = Some([img.width() as f32, img.height() as f32]);
                        let max_w = 700.0_f32;
                        let max_h = 340.0_f32;
                        let scale = (max_w / img.width() as f32).min(max_h / img.height() as f32).min(1.0);
                        let pw = ((img.width() as f32 * scale).round() as u32).max(1);
                        let ph = ((img.height() as f32 * scale).round() as u32).max(1);
                        let resized = image::imageops::resize(&img, pw, ph, image::imageops::FilterType::Triangle);
                        let color_img = ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], resized.as_raw());
                        modal.preview_tex = Some(ctx.load_texture("image-scaling-export-preview", color_img, TextureOptions::LINEAR));
                        modal.preview_key = preview_key;
                        modal.error = None;
                    }
                    None => {
                        modal.error = Some("Could not build the export preview. Try a smaller image or different options.".to_string());
                    }
                }
            }
            ui.label(
                RichText::new("Drag the legend box to position it on the image")
                    .size(12.0)
                    .color(theme.text_muted),
            );
            if let Some((tex_id, size)) = modal.preview_tex.as_ref().map(|t| (t.id(), t.size_vec2())) {
                let fit_w = size.x.min(ui.available_width()).max(1.0);
                let fit_h = size.y * (fit_w / size.x.max(1.0));
                let display_size = egui::vec2(fit_w, fit_h.max(40.0));
                let bounds = modal.preview_bounds;
                let scene_size = modal.preview_scene_size;
                let legend_metrics = get_legend_metrics(
                    modal.options.legend_scale,
                    legend_row_count(&self.rt().tab.lines),
                );
                egui::Frame::new().fill(theme.panel_bg).stroke(egui::Stroke::new(1.0_f32, theme.panel_border)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    let (rect, response) = ui.allocate_exact_size(display_size, egui::Sense::click_and_drag());
                    ui.painter_at(rect).image(
                        tex_id,
                        rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    if let (Some(bounds), Some(scene_size)) = (bounds, scene_size) {
                        let display_scale = if scene_size[0] > 0.0 {
                            rect.width() as f64 / scene_size[0] as f64
                        } else {
                            1.0
                        };
                        let legend_size = Size {
                            width: legend_metrics.width,
                            height: legend_metrics.height,
                        };
                        let legend_local = legend_preview_rect(
                            modal.options.legend_position,
                            legend_size,
                            bounds,
                            display_scale,
                        );
                        let to_local = |p: Pos2| -> Point {
                            Point::new(
                                p.x as f64 - rect.min.x as f64,
                                p.y as f64 - rect.min.y as f64,
                            )
                        };
                        if response.drag_started() {
                            if let Some(p) = response.interact_pointer_pos() {
                                if point_in_scene_rect(to_local(p), legend_local) {
                                    modal.legend_dragging = true;
                                }
                            }
                        }
                        if modal.legend_dragging {
                            if response.dragged() {
                                let delta = response.drag_delta();
                                let scene_delta = preview_drag_delta(
                                    Point::new(delta.x as f64, delta.y as f64),
                                    display_scale,
                                );
                                modal.options.legend_position.x += scene_delta.x;
                                modal.options.legend_position.y += scene_delta.y;
                            }
                            let finished = response.drag_stopped();
                            if finished {
                                modal.legend_dragging = false;
                                modal.preview_key.clear();
                                ui.ctx().request_repaint();
                            }
                            if !finished {
                                let dragged_rect = legend_preview_rect(
                                    modal.options.legend_position,
                                    legend_size,
                                    bounds,
                                    display_scale,
                                );
                                let outline = Rect::from_min_size(
                                    rect.min
                                        + egui::vec2(dragged_rect.x as f32, dragged_rect.y as f32),
                                    egui::vec2(dragged_rect.width as f32, dragged_rect.height as f32),
                                );
                                ui.painter_at(rect).rect_stroke(
                                    outline,
                                    0.0,
                                    egui::Stroke::new(2.0_f32, Color32::from_rgb(0x34, 0x98, 0xdb)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        } else if let Some(hover) = response.hover_pos() {
                            if point_in_scene_rect(to_local(hover), legend_local) {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                        }
                        if modal.legend_dragging {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                    }
                });
            }
            if let Some(err) = &modal.error {
                ui.label(RichText::new(err).size(13.0).color(theme.accent_danger));
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui::primary_button(ui, theme, "Export PNG").clicked() {
                    do_export = true;
                }
                if ui::secondary_button(ui, theme, "Close").clicked() {
                    close = true;
                }
            });
        });

        if do_export {
            if let Some((img, _, _)) =
                self.render_export_rgba(&modal.options, modal.include_secondary)
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("scaled-image.png")
                    .add_filter("PNG image", &["png"])
                    .save_file()
                {
                    match img.save(&path) {
                        Ok(_) => {
                            self.message = Some(format!("Exported {}", path.display()));
                            close = true;
                        }
                        Err(e) => modal.error = Some(format!("Could not save image: {e}")),
                    }
                }
            }
        }
        if !close && open {
            self.export_modal = Some(modal);
        }
    }

    // ─────────────────────────── Help modal ───────────────────────────

    fn help_modal(&mut self, ctx: &egui::Context, theme: &Theme) {
        if !self.help_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Image Scaling - User Guide").open(&mut open).collapsible(false).resizable(true).default_size([620.0, 520.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let text = "Quick Start\n1. Add an image.\n2. Select the Reference tool (R) and draw a line across a known length on the image.\n3. Type that real length in the Reference Scale panel and press Set.\n4. Select the Measure tool (M) and draw lines over the objects you want to measure.\n\nTools\n• Select (V): select, drag and reshape lines. Double-click a selected line to add a point; right-click a point to remove it.\n• Pan (H): move the image around.\n• Reference (R): draw the reference line.\n• Measure (M): draw measurement lines (requires a calibrated reference in Scale mode).\n\nKeyboard Shortcuts\nV Select · H Pan · R Reference · M Measure · Delete remove selected line\nCtrl+Z undo · Ctrl+Shift+Z / Ctrl+Y redo\n\nMulti-Image Composition\nAdd a second image to compare frames. Use Select to drag the active frame; switch Image 1 / Image 2 as the active frame. Overlay keeps Image 2 above Image 1 and has an opacity slider.\n\nAngsize Mode\nSwitch the reference mode to Angsize. Draw a Panel line as reference and an Object line as measurement. Enter the known object size or distance; the viewing angle uses the standard 70° field of view.\n\nExport\nExport text creates an editable summary. Export image renders the composition, lines, labels and legend to a PNG.";
                ui.add(egui::Label::new(RichText::new(text).size(14.0).color(theme.text_primary)).wrap());
            });
        });
        if !open {
            self.help_open = false;
        }
    }
}

// ─────────────────────────── Raster helpers (export PNG) ───────────────────────────

fn blend_pixel(canvas: &mut RgbaImage, x: i32, y: i32, color: [u8; 4], coverage: f64) {
    if x < 0 || y < 0 || x >= canvas.width() as i32 || y >= canvas.height() as i32 {
        return;
    }
    let a = coverage.clamp(0.0, 1.0) * (color[3] as f64 / 255.0);
    if a <= 0.0 {
        return;
    }
    let p = canvas.get_pixel_mut(x as u32, y as u32);
    for c in 0..3 {
        p[c] = (p[c] as f64 * (1.0 - a) + color[c] as f64 * a)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    p[3] = 255;
}

fn draw_thick_line(
    canvas: &mut RgbaImage,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    thickness: f64,
    color: [u8; 4],
) {
    let half = thickness * 0.5;
    let min_x = (ax.min(bx) - half - 1.0).floor() as i32;
    let max_x = (ax.max(bx) + half + 1.0).ceil() as i32;
    let min_y = (ay.min(by) - half - 1.0).floor() as i32;
    let max_y = (ay.max(by) + half + 1.0).ceil() as i32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = distance_to_segment(
                Point {
                    x: x as f64 + 0.5,
                    y: y as f64 + 0.5,
                },
                Point { x: ax, y: ay },
                Point { x: bx, y: by },
            );
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(canvas, x, y, color, cov);
            }
        }
    }
}

fn draw_circle(canvas: &mut RgbaImage, cx: f64, cy: f64, radius: f64, color: [u8; 4]) {
    let r = radius.ceil() as i32 + 1;
    let min_x = (cx.floor() as i32 - r).max(0);
    let max_x = (cx.ceil() as i32 + r).min(canvas.width() as i32 - 1);
    let min_y = (cy.floor() as i32 - r).max(0);
    let max_y = (cy.ceil() as i32 + r).min(canvas.height() as i32 - 1);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(canvas, x, y, color, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect(
    canvas: &mut RgbaImage,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: [u8; 4],
) {
    let min_x = x.floor().max(0.0) as i32;
    let max_x = ((x + w).ceil()).min(canvas.width() as f64) as i32;
    let min_y = y.floor().max(0.0) as i32;
    let max_y = ((y + h).ceil()).min(canvas.height() as f64) as i32;
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    for py in min_y..max_y {
        for px in min_x..max_x {
            let cx = px as f64 + 0.5;
            let cy = py as f64 + 0.5;
            // Signed distance to rounded rect.
            let qx = (cx - (x + w * 0.5)).abs() - (w * 0.5 - r);
            let qy = (cy - (y + h * 0.5)).abs() - (h * 0.5 - r);
            let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let cov = (0.5 - out).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(canvas, px, py, color, cov);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_renders_images_lines_labels_and_legend() {
        let mut page = ImageScalingPage::default();
        let img = RgbaImage::from_pixel(120, 90, image::Rgba([40, 80, 160, 255]));
        {
            let rt = page.rt_mut();
            rt.primary_image = Some(img);
            rt.tab.image_src = Some("memory".into());
            rt.tab.image_size = Some(Size {
                width: 120.0,
                height: 90.0,
            });
            let reference = ScalingLine::from_drawn(
                "ref",
                true,
                ReferenceMode::Scale,
                1,
                vec![Point { x: 10.0, y: 10.0 }, Point { x: 110.0, y: 10.0 }],
            );
            let mut measure = ScalingLine::from_drawn(
                "m1",
                false,
                ReferenceMode::Scale,
                1,
                vec![Point { x: 20.0, y: 30.0 }, Point { x: 60.0, y: 70.0 }],
            );
            measure.pixel_label_font_size = Some(12.0);
            rt.tab.lines.push(reference);
            rt.tab.lines.push(measure);
            rt.tab.measure_line_counter = 2;
            assert!(apply_reference_value(&mut rt.tab.lines, "2", UnitType::M));
        }
        let options = default_export_options();
        let (exported, layout, legend) = page
            .render_export_rgba(&options, false)
            .expect("export render");
        assert!(exported.width() >= 120 && exported.height() >= 90);
        assert!(layout.primary.width >= 120.0);
        assert_eq!(legend.rows.len(), 2);
        assert!(legend.rows[1].text.contains("Line 1"));
        assert!(legend.rows[1].text.contains("1.13 m"));
        assert!(legend.scale_label.is_some());
        // Something other than the source image colour must have been drawn (lines/labels/legend).
        let distinct = exported
            .pixels()
            .filter(|p| p[0] != 40 || p[1] != 80 || p[2] != 160)
            .count();
        assert!(distinct > 1000);
    }

    #[test]
    fn text_export_includes_reference_and_measurement() {
        let mut lines = vec![
            ScalingLine::from_drawn(
                "ref",
                true,
                ReferenceMode::Scale,
                1,
                vec![Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 }],
            ),
            ScalingLine::from_drawn(
                "m1",
                false,
                ReferenceMode::Scale,
                1,
                vec![Point { x: 0.0, y: 0.0 }, Point { x: 50.0, y: 0.0 }],
            ),
        ];
        assert!(apply_reference_value(&mut lines, "4", UnitType::M));
        let text = build_text_export(&TextExportParams {
            lines: &lines,
            unit: UnitType::M,
            sig_figs: 3,
            reference_mode: ReferenceMode::Scale,
            ang_size_calc_mode: AngSizeCalcMode::Distance,
            ang_object_size_input: "",
            ang_distance_input: "",
            ang_result_meters: None,
        });
        assert!(text.contains("Reference: 4 m = 100 px"));
        assert!(text.contains("Line 1: 2 m = 50 px"));
    }

    #[test]
    fn css_colors_parse_hex_and_rgba() {
        assert_eq!(parse_css_color("#e74c3c"), [231, 76, 60, 255]);
        assert_eq!(
            parse_css_color("rgba(30, 60, 114, 0.5)"),
            [30, 60, 114, 128]
        );
        assert_eq!(parse_css_color("unknown"), [255, 255, 255, 255]);
    }
}

#[allow(dead_code)]
fn _keep_text_width_used(text: &str) -> f32 {
    text_width_rgba(text, 12.0)
}
