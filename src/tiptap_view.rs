//! Read-only TipTap document renderer (port of `PostDocument.tsx`) and the
//! plain-text markdown editor toolbar (port of `EditorToolbar.tsx`).

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout, Margin,
    RichText, Sense, Stroke, TextFormat, Ui,
};
use serde_json::Value;
use url::Url;

use crate::remote_image::{self, RemoteImage};
use crate::theme::Theme;

const MAX_DEPTH: usize = 32;

const MAX_TABLE_ROWS: usize = 256;
const MAX_TABLE_COLS: usize = 64;
const MAX_TABLE_SPAN: usize = 16;

const LINK_PROTOCOLS: &[&str] = &["http", "https", "mailto"];
const IMAGE_PROTOCOLS: &[&str] = &["http", "https"];

const IMAGE_URL_ERROR: &str =
    "Enter a valid image address that starts with http:// or https://.";

// ─────────────────────────────────────────────────────────────────────────────
// URL helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Only absolute URLs with an allowed protocol are accepted, so unsafe stored
/// hrefs/srcs never reach the browser or the network layer.
fn safe_url(value: &str, protocols: &[&str]) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    let scheme = parsed.scheme();
    if !protocols.iter().any(|allowed| scheme.eq_ignore_ascii_case(allowed)) {
        return None;
    }
    Some(parsed.to_string())
}

/// Read-only renderer for TipTap documents (port of PostDocument.tsx).
#[derive(Default)]
pub struct DocumentView {
    table_seq: usize,
}

impl DocumentView {
    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, document: &Value) {
        self.table_seq = 0;
        match document {
            Value::String(text) => render_plain_lines(ui, theme, text),
            Value::Object(obj) => {
                if let Some(content) = obj.get("content").and_then(Value::as_array) {
                    for node in content {
                        self.render_block_node(ui, theme, node, 0, false);
                    }
                } else if let Some(text) = obj.get("text").and_then(Value::as_str) {
                    render_plain_lines(ui, theme, text);
                }
            }
            _ => {}
        }
    }

    fn render_list_node(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        node: &Value,
        ordered: bool,
        depth: usize,
        header: bool,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        let Some(items) = node.get("content").and_then(Value::as_array) else {
            return;
        };
        let start = node
            .get("attrs")
            .and_then(|attrs| attrs.get("start"))
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .max(1);
        let indent = (depth as f32) * 18.0 + 4.0;
        let marker_color = if header { theme.table_head_fg } else { theme.text_secondary };
        for (idx, item) in items.iter().enumerate() {
            let marker = if ordered {
                format!("{}.", start.saturating_add(idx as u64))
            } else {
                "•".to_string()
            };
            let mut first_paragraph = true;
            if let Some(children) = item.get("content").and_then(Value::as_array) {
                for child in children {
                    let kind = child.get("type").and_then(Value::as_str).unwrap_or("");
                    if kind == "paragraph" {
                        ui.horizontal_top(|ui| {
                            ui.add_space(indent);
                            if first_paragraph {
                                ui.label(
                                    RichText::new(&marker)
                                        .size(14.5)
                                        .color(marker_color)
                                        .strong(),
                                );
                            } else {
                                ui.add_space(18.0);
                            }
                            inline_label_with(
                                ui,
                                theme,
                                child.get("content").and_then(Value::as_array),
                                15.0,
                                header,
                            );
                        });
                        first_paragraph = false;
                    } else if kind == "bulletList" || kind == "orderedList" {
                        self.render_list_node(
                            ui,
                            theme,
                            child,
                            kind == "orderedList",
                            depth + 1,
                            header,
                        );
                    } else {
                        ui.horizontal_top(|ui| {
                            ui.add_space(indent + 18.0);
                            ui.vertical(|ui| {
                                self.render_block_node(ui, theme, child, depth + 1, header);
                            });
                        });
                    }
                }
            }
            if first_paragraph {
                ui.horizontal_top(|ui| {
                    ui.add_space(indent);
                    ui.label(
                        RichText::new(&marker)
                            .size(14.5)
                            .color(marker_color)
                            .strong(),
                    );
                });
            }
            ui.add_space(2.0);
        }
    }

    fn render_image(&mut self, ui: &mut Ui, theme: &Theme, node: &Value, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        let attrs = node.get("attrs");
        let src = attrs.and_then(|a| a.get("src")).and_then(Value::as_str).unwrap_or("");
        let Some(url) = safe_url(src, IMAGE_PROTOCOLS) else {
            return;
        };
        let alt = attrs.and_then(|a| a.get("alt")).and_then(Value::as_str).unwrap_or("");
        let width_attr = attrs
            .and_then(|a| a.get("width"))
            .and_then(Value::as_f64)
            .filter(|w| w.is_finite() && *w > 0.0)
            .map(|w| w.clamp(1.0, 8192.0) as f32);
        let display = remote_image::get(ui.ctx(), &url, remote_image::LARGE);
        match display {
            RemoteImage::Loading => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(16.0));
                    if !alt.is_empty() {
                        ui.label(RichText::new(alt).size(13.0).color(theme.text_muted));
                    }
                });
            }
            RemoteImage::Ready(texture) => {
                let natural_w = texture.size_vec2().x.max(1.0);
                let natural_h = texture.size_vec2().y.max(1.0);
                let available = ui.available_width().max(1.0);
                let wanted = width_attr.unwrap_or(natural_w);
                let draw_w = wanted.min(available).max(1.0);
                let draw_h = (draw_w * natural_h / natural_w).max(1.0);
                egui::Frame::new()
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(2))
                    .show(ui, |ui| {
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                            texture.id(),
                            egui::vec2(draw_w, draw_h),
                        )));
                    });
                ui.add_space(4.0);
            }
            RemoteImage::Failed(error) => {
                render_image_fallback(ui, theme, alt, &url, Some(error.as_str()));
            }
            RemoteImage::Skipped => {
                render_image_fallback(ui, theme, alt, &url, None);
            }
        }
    }

    fn render_table(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        node: &Value,
        depth: usize,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        let Some(row_values) = node.get("content").and_then(Value::as_array) else {
            return;
        };
        if row_values.is_empty() {
            return;
        }
        let row_count = row_values.len().min(MAX_TABLE_ROWS);
        let mut occupied: Vec<Vec<bool>> = Vec::with_capacity(row_count);
        let mut rows: Vec<Vec<TablePlacement<'_>>> = Vec::with_capacity(row_count);
        let mut total_cols = 0usize;

        for r in 0..row_count {
            let Some(row) = row_values.get(r) else {
                break;
            };
            let mut placements: Vec<TablePlacement<'_>> = Vec::new();
            if let Some(cells) = row.get("content").and_then(Value::as_array) {
                let mut col = 0usize;
                for cell in cells {
                    while col < MAX_TABLE_COLS && occupancy_at(&occupied, r, col) {
                        col += 1;
                    }
                    if col >= MAX_TABLE_COLS {
                        break;
                    }
                    let attrs = cell.get("attrs");
                    let col_span = attrs
                        .and_then(|a| a.get("colspan"))
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .clamp(1, MAX_TABLE_SPAN as u64) as usize;
                    let col_span = col_span.min(MAX_TABLE_COLS - col);
                    let row_span = attrs
                        .and_then(|a| a.get("rowspan"))
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .clamp(1, MAX_TABLE_SPAN as u64) as usize;
                    let row_span = row_span.min(row_count.saturating_sub(r));
                    for rr in r..r.saturating_add(row_span) {
                        while occupied.len() <= rr {
                            occupied.push(Vec::new());
                        }
                        if let Some(occ_row) = occupied.get_mut(rr) {
                            if occ_row.len() < col + col_span {
                                occ_row.resize(col + col_span, false);
                            }
                            for cc in col..col + col_span {
                                if let Some(slot) = occ_row.get_mut(cc) {
                                    *slot = true;
                                }
                            }
                        }
                    }
                    let is_header = cell.get("type").and_then(Value::as_str) == Some("tableHeader");
                    placements.push(TablePlacement {
                        col,
                        col_span,
                        node: cell,
                        is_header,
                    });
                    total_cols = total_cols.max(col + col_span);
                    col += col_span;
                }
            }
            rows.push(placements);
        }
        if total_cols == 0 {
            return;
        }
        total_cols = total_cols.min(MAX_TABLE_COLS);

        let mut natural = vec![80.0_f32; total_cols];
        for placements in &rows {
            for placement in placements {
                let width = estimate_cell_width(placement.node, depth);
                let share = (width / placement.col_span as f32).max(40.0);
                let end = (placement.col + placement.col_span).min(total_cols);
                for slot in natural.iter_mut().take(end).skip(placement.col) {
                    if share > *slot {
                        *slot = share;
                    }
                }
            }
        }
        let mut columns: Vec<f32> = natural.iter().map(|w| w.clamp(80.0, 420.0)).collect();
        let total_desired: f32 = columns.iter().sum();
        let available = ui.available_width().max(80.0);
        let wide = total_desired > available + 0.5;
        if !wide && total_desired > 0.0 {
            let extra = (available - total_desired).max(0.0);
            for width in &mut columns {
                *width += extra * (*width / total_desired);
            }
        }
        let total_width: f32 = columns.iter().sum();
        let unique_id = ui.id().with(("tiptap-table", self.table_seq));
        self.table_seq = self.table_seq.wrapping_add(1);

        if wide {
            egui::ScrollArea::horizontal()
                .id_salt(unique_id)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_min_width(total_width);
                    self.render_table_grid(ui, theme, &rows, &columns, total_cols, depth);
                });
        } else {
            self.render_table_grid(ui, theme, &rows, &columns, total_cols, depth);
        }
        ui.add_space(6.0);
    }

    fn render_table_grid(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        rows: &[Vec<TablePlacement<'_>>],
        columns: &[f32],
        total_cols: usize,
        depth: usize,
    ) {
        ui.spacing_mut().item_spacing.y = 0.0;
        for placements in rows {
            let row_top = ui.cursor().top();
            let mut metas: Vec<CellMeta> = Vec::new();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let mut col = 0usize;
                let mut placement_index = 0usize;
                while col < total_cols {
                    let placement = placements.get(placement_index);
                    if let Some(placement) = placement {
                        if placement.col == col {
                            let width: f32 = columns
                                .iter()
                                .skip(col)
                                .take(placement.col_span)
                                .sum();
                            let width = width.max(1.0);
                            let inner_width = (width - 24.0).max(0.0);
                            let header = placement.is_header;
                            let fill = if header { theme.table_head_bg } else { theme.table_cell_bg };
                            let inner = ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    egui::Frame::new()
                                        .fill(fill)
                                        .inner_margin(Margin::symmetric(12, 8))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_width);
                                            let children = placement
                                                .node
                                                .get("content")
                                                .and_then(Value::as_array);
                                            match children {
                                                Some(children) if !children.is_empty() => {
                                                    for child in children {
                                                        self.render_block_node(
                                                            ui,
                                                            theme,
                                                            child,
                                                            depth + 1,
                                                            header,
                                                        );
                                                    }
                                                }
                                                _ => {
                                                    ui.add_space(1.0);
                                                }
                                            }
                                        });
                                },
                            );
                            let rect = inner.response.rect;
                            metas.push(CellMeta {
                                x: rect.left(),
                                width: rect.width().max(width),
                                content_bottom: rect.bottom(),
                                fill,
                            });
                            placement_index += 1;
                            col += placement.col_span;
                            continue;
                        }
                    }
                    if let Some(placement) = placement {
                        if placement.col > col {
                            let width = columns.get(col).copied().unwrap_or(80.0);
                            let inner = ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    ui.add_space(1.0);
                                },
                            );
                            let rect = inner.response.rect;
                            metas.push(CellMeta {
                                x: rect.left(),
                                width,
                                content_bottom: rect.bottom(),
                                fill: theme.panel_sub,
                            });
                            col += 1;
                            continue;
                        }
                    }
                    let width = columns.get(col).copied().unwrap_or(80.0);
                    let inner = ui.allocate_ui_with_layout(
                        egui::vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.add_space(1.0);
                        },
                    );
                    let rect = inner.response.rect;
                    metas.push(CellMeta {
                        x: rect.left(),
                        width,
                        content_bottom: rect.bottom(),
                        fill: theme.panel_sub,
                    });
                    col += 1;
                }
            });
            let row_bottom = metas
                .iter()
                .fold(row_top + 1.0, |acc, meta| acc.max(meta.content_bottom));
            let painter = ui.painter();
            let border = Stroke::new(1.0_f32, theme.panel_border);
            for meta in &metas {
                let left = meta.x;
                let right = meta.x + meta.width;
                let bottom = row_bottom;
                if meta.content_bottom < bottom {
                    let fill_rect = egui::Rect::from_min_max(
                        egui::pos2(left, meta.content_bottom),
                        egui::pos2(right, bottom),
                    );
                    painter.rect_filled(fill_rect, 0.0, meta.fill);
                }
                painter.line_segment([egui::pos2(left, row_top), egui::pos2(left, bottom)], border);
                painter.line_segment(
                    [egui::pos2(right, row_top), egui::pos2(right, bottom)],
                    border,
                );
                painter.line_segment(
                    [egui::pos2(left, row_top), egui::pos2(right, row_top)],
                    border,
                );
                painter.line_segment(
                    [egui::pos2(left, bottom), egui::pos2(right, bottom)],
                    border,
                );
            }
        }
    }

    fn render_block_node(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        node: &Value,
        depth: usize,
        header: bool,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        let Some(obj) = node.as_object() else {
            return;
        };
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "heading" => {
                let level = obj
                    .get("attrs")
                    .and_then(|a| a.get("level"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 6) as usize;
                let size = match level {
                    1 => 25.0,
                    2 => 20.5,
                    3 => 17.5,
                    4 => 16.0,
                    _ => 15.0,
                };
                ui.add_space(6.0);
                let color = if header { theme.table_head_fg } else { theme.text_primary };
                let base = TextFormat {
                    font_id: FontId::new(size, FontFamily::Proportional),
                    color,
                    line_height: Some((size * 1.35).round()),
                    ..Default::default()
                };
                let (job, links) = build_inline_job(
                    theme,
                    obj.get("content").and_then(Value::as_array),
                    &base,
                    header,
                );
                if job.sections.is_empty() {
                    ui.add_space(size * 0.6);
                } else {
                    paint_inline_job(ui, job, links, color);
                }
                ui.add_space(2.0);
            }
            "paragraph" => {
                let has_content = obj
                    .get("content")
                    .and_then(Value::as_array)
                    .map(|content| !content.is_empty())
                    .unwrap_or(false);
                if !has_content {
                    ui.add_space(8.0);
                } else {
                    inline_label_with(
                        ui,
                        theme,
                        obj.get("content").and_then(Value::as_array),
                        15.0,
                        header,
                    );
                    ui.add_space(4.0);
                }
            }
            "bulletList" | "orderedList" => {
                self.render_list_node(ui, theme, node, kind == "orderedList", depth, header);
            }
            "codeBlock" => {
                let code = node_plain_text(node);
                egui::Frame::new()
                    .fill(theme.table_cell_bg)
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(code)
                                    .font(FontId::new(13.0, FontFamily::Monospace))
                                    .color(theme.text_primary),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(6.0);
            }
            "blockquote" => {
                egui::Frame::new()
                    .fill(theme.panel_bg)
                    .stroke(Stroke::new(1.0_f32, theme.panel_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(children) = obj.get("content").and_then(Value::as_array) {
                            for child in children {
                                self.render_block_node(ui, theme, child, depth + 1, header);
                            }
                        }
                    });
                ui.add_space(6.0);
            }
            "horizontalRule" => {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            "image" => {
                self.render_image(ui, theme, node, depth);
            }
            "table" => {
                self.render_table(ui, theme, node, depth);
            }
            _ => {
                if let Some(text) = obj.get("text").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        let color = if header { theme.table_head_fg } else { theme.text_primary };
                        ui.add(
                            egui::Label::new(RichText::new(text).size(15.0).color(color)).wrap(),
                        );
                    }
                } else if let Some(children) = obj.get("content").and_then(Value::as_array) {
                    for child in children {
                        self.render_block_node(ui, theme, child, depth + 1, header);
                    }
                }
            }
        }
    }
}

struct TablePlacement<'a> {
    col: usize,
    col_span: usize,
    node: &'a Value,
    is_header: bool,
}

struct CellMeta {
    x: f32,
    width: f32,
    content_bottom: f32,
    fill: Color32,
}

fn occupancy_at(occupied: &[Vec<bool>], row: usize, col: usize) -> bool {
    occupied
        .get(row)
        .and_then(|cells| cells.get(col))
        .copied()
        .unwrap_or(false)
}

fn estimate_cell_width(node: &Value, depth: usize) -> f32 {
    if depth >= MAX_DEPTH {
        return 80.0;
    }
    let mut width = 80.0_f32;
    if node.get("type").and_then(Value::as_str) == Some("image") {
        if let Some(w) = node
            .get("attrs")
            .and_then(|a| a.get("width"))
            .and_then(Value::as_f64)
            .filter(|w| w.is_finite() && *w > 0.0)
        {
            width = width.max(w.clamp(80.0, 440.0) as f32);
        }
    }
    let text = node_plain_text(node);
    for line in text.lines() {
        let chars = line.chars().count().min(60) as f32;
        let approx = chars * 8.0 + 36.0;
        if approx > width {
            width = approx;
        }
    }
    width.clamp(80.0, 440.0)
}

// ─────────────────────────────────────────────────────────────────────────────
// Inline formatting and links
// ─────────────────────────────────────────────────────────────────────────────

struct LinkSpan {
    start: usize,
    end: usize,
    url: String,
}

fn base_text_format(size: f32, color: Color32) -> TextFormat {
    TextFormat {
        font_id: FontId::new(size, FontFamily::Proportional),
        color,
        line_height: Some((size * 1.45).round()),
        ..Default::default()
    }
}

fn collect_inline_job(
    theme: &Theme,
    node: &Value,
    fmt: &TextFormat,
    job: &mut egui::text::LayoutJob,
    links: &mut Vec<LinkSpan>,
    char_cursor: &mut usize,
    header: bool,
    depth: usize,
) {
    if depth >= MAX_DEPTH {
        return;
    }
    let Some(obj) = node.as_object() else {
        return;
    };
    match obj.get("type").and_then(Value::as_str) {
        Some("text") => {
            let text = obj.get("text").and_then(Value::as_str).unwrap_or("");
            if text.is_empty() {
                return;
            }
            let mut format = fmt.clone();
            let base_size = fmt.font_id.size;
            let base_color = fmt.color;
            let mut link_href: Option<String> = None;
            if let Some(marks) = obj.get("marks").and_then(Value::as_array) {
                for mark in marks {
                    match mark.get("type").and_then(Value::as_str) {
                        Some("bold") => {
                            format.font_id =
                                FontId::new(base_size + 0.5, FontFamily::Proportional);
                            format.color = if header { base_color } else { theme.label_strong };
                        }
                        Some("italic") => {
                            format.italics = true;
                        }
                        Some("strike") => {
                            format.strikethrough = Stroke::new(1.0_f32, format.color);
                        }
                        Some("underline") => {
                            format.underline = Stroke::new(1.0_f32, format.color);
                        }
                        Some("code") => {
                            format.font_id =
                                FontId::new((base_size - 1.0).max(10.0), FontFamily::Monospace);
                            format.background = theme.table_cell_bg;
                            format.color = if header { base_color } else { theme.text_primary };
                        }
                        Some("link") => {
                            let href = mark
                                .get("attrs")
                                .and_then(|attrs| attrs.get("href"))
                                .and_then(Value::as_str);
                            if let Some(url) =
                                href.and_then(|href| safe_url(href, LINK_PROTOCOLS))
                            {
                                format.color = if header { base_color } else { theme.text_link };
                                format.underline = Stroke::new(1.0_f32, format.color);
                                link_href = Some(url);
                            }
                        }
                        _ => {}
                    }
                }
            }
            let start = *char_cursor;
            job.append(text, 0.0, format);
            let char_count = text.chars().count();
            *char_cursor += char_count;
            if char_count > 0 {
                if let Some(url) = link_href {
                    links.push(LinkSpan {
                        start,
                        end: start + char_count,
                        url,
                    });
                }
            }
        }
        Some("hardBreak") => {
            job.append("\n", 0.0, fmt.clone());
            *char_cursor += 1;
        }
        _ => {
            if let Some(content) = obj.get("content").and_then(Value::as_array) {
                for child in content {
                    collect_inline_job(
                        theme,
                        child,
                        fmt,
                        job,
                        links,
                        char_cursor,
                        header,
                        depth + 1,
                    );
                }
            }
        }
    }
}

fn build_inline_job(
    theme: &Theme,
    content: Option<&Vec<Value>>,
    base: &TextFormat,
    header: bool,
) -> (egui::text::LayoutJob, Vec<LinkSpan>) {
    let mut job = egui::text::LayoutJob::default();
    let mut links = Vec::new();
    let mut char_cursor = 0usize;
    if let Some(content) = content {
        for child in content {
            collect_inline_job(
                theme,
                child,
                base,
                &mut job,
                &mut links,
                &mut char_cursor,
                header,
                0,
            );
        }
    }
    (job, links)
}

fn link_index_at(galley: &egui::Galley, links: &[LinkSpan], pos: egui::Vec2) -> Option<usize> {
    if links.is_empty() {
        return None;
    }
    let cursor = galley.cursor_from_pos(pos);
    let index = cursor.index;
    for (i, link) in links.iter().enumerate() {
        if index >= link.start && index < link.end {
            return Some(i);
        }
    }
    if index > 0 {
        let previous = index - 1;
        for (i, link) in links.iter().enumerate() {
            if previous >= link.start && previous < link.end {
                return Some(i);
            }
        }
    }
    None
}

fn paint_inline_job(
    ui: &mut Ui,
    mut job: egui::text::LayoutJob,
    links: Vec<LinkSpan>,
    fallback_color: Color32,
) {
    if job.sections.is_empty() {
        return;
    }
    if links.is_empty() {
        ui.add(egui::Label::new(job).wrap());
        return;
    }
    job.wrap.max_width = ui.available_width().max(1.0);
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let size = galley.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().galley(rect.min, galley.clone(), fallback_color);
    let hovered = response
        .hover_pos()
        .and_then(|pos| link_index_at(&galley, &links, pos - rect.min));
    if let Some(index) = hovered {
        if let Some(link) = links.get(index) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            response.clone().on_hover_text(link.url.as_str());
        }
    }
    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if let Some(index) = link_index_at(&galley, &links, pos - rect.min) {
                if let Some(link) = links.get(index) {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(link.url.as_str()));
                }
            }
        }
    }
}

fn inline_label_with(
    ui: &mut Ui,
    theme: &Theme,
    content: Option<&Vec<Value>>,
    size: f32,
    header: bool,
) {
    let color = if header { theme.table_head_fg } else { theme.text_primary };
    let base = base_text_format(size, color);
    let (job, links) = build_inline_job(theme, content, &base, header);
    if job.sections.is_empty() {
        ui.add_space(4.0);
    } else {
        paint_inline_job(ui, job, links, color);
    }
}

fn render_plain_lines(ui: &mut Ui, theme: &Theme, text: &str) {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            ui.add_space(6.0);
        } else {
            ui.add(
                egui::Label::new(
                    RichText::new(trimmed)
                        .size(15.0)
                        .color(theme.text_primary),
                )
                .wrap(),
            );
        }
    }
}

fn render_image_fallback(
    ui: &mut Ui,
    theme: &Theme,
    alt: &str,
    url: &str,
    error: Option<&str>,
) {
    ui.horizontal_wrapped(|ui| {
        if !alt.is_empty() {
            let alt_resp = ui.add(
                egui::Label::new(
                    RichText::new(alt)
                        .size(13.5)
                        .color(theme.text_secondary),
                )
                .wrap(),
            );
            if let Some(error) = error {
                alt_resp.on_hover_text(error);
            }
        }
        link_label(ui, theme, url, url, 13.0);
    });
}

fn link_label(ui: &mut Ui, theme: &Theme, text: &str, url: &str, size: f32) -> egui::Response {
    let response = ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(size)
                .color(theme.text_link)
                .underline(),
        )
        .wrap()
        .sense(Sense::click()),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        response.clone().on_hover_text(url);
    }
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    response
}

fn node_plain_text(node: &Value) -> String {
    let mut out = String::new();
    node_plain_text_rec(node, &mut out, 0);
    out
}

fn node_plain_text_rec(node: &Value, out: &mut String, depth: usize) {
    if depth >= MAX_DEPTH {
        return;
    }
    let Some(obj) = node.as_object() else {
        return;
    };
    if let Some(text) = obj.get("text").and_then(Value::as_str) {
        out.push_str(text);
    }
    if let Some(content) = obj.get("content").and_then(Value::as_array) {
        for child in content {
            node_plain_text_rec(child, out, depth + 1);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Editor toolbar
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct ToolbarState {
    show_image_form: bool,
    image_url: String,
    image_alt: String,
    image_error: Option<String>,
}

#[derive(Clone, Copy)]
enum ToolbarAction {
    Inline(&'static str),
    Heading(u8),
    BulletList,
    OrderedList,
    Quote,
    CodeBlock,
    Table,
    HorizontalRule,
}

#[derive(Clone)]
struct CharEdit {
    at: usize,
    remove: usize,
    insert: String,
}

fn clamp_selection(chars: &[char], selection: (usize, usize)) -> (usize, usize) {
    let len = chars.len();
    let a = selection.0.min(len);
    let b = selection.1.min(len);
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn map_pos_with_bias(pos: usize, edits: &[CharEdit], shift_at_equal: bool) -> usize {
    let mut delta: isize = 0;
    for edit in edits {
        let insert_len = edit.insert.chars().count();
        if pos < edit.at {
            break;
        }
        if edit.remove > 0 && pos < edit.at + edit.remove {
            return (edit.at as isize + delta + insert_len as isize).max(0) as usize;
        }
        if edit.remove == 0 && pos == edit.at && !shift_at_equal {
            return (pos as isize + delta).max(0) as usize;
        }
        delta += insert_len as isize - edit.remove as isize;
    }
    (pos as isize + delta).max(0) as usize
}

fn apply_edits_to_chars(chars: &[char], edits: &[CharEdit]) -> Vec<char> {
    let mut sorted: Vec<&CharEdit> = edits.iter().collect();
    sorted.sort_by_key(|edit| edit.at);
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut last = 0usize;
    for edit in sorted {
        let at = edit.at.min(chars.len());
        if at < last {
            continue;
        }
        out.extend_from_slice(&chars[last..at]);
        out.extend(edit.insert.chars());
        let remove_end = at.saturating_add(edit.remove).min(chars.len());
        last = remove_end;
    }
    if last < chars.len() {
        out.extend_from_slice(&chars[last..]);
    }
    out
}

fn apply_transform(
    chars: &[char],
    mut edits: Vec<CharEdit>,
    start: usize,
    end: usize,
) -> (String, (usize, usize)) {
    edits.sort_by_key(|edit| edit.at);
    let new_start = map_pos_with_bias(start, &edits, true);
    let new_end = if start == end {
        new_start
    } else {
        map_pos_with_bias(end, &edits, false)
    };
    let new_chars = apply_edits_to_chars(chars, &edits);
    let new_text: String = new_chars.into_iter().collect();
    if new_start <= new_end {
        (new_text, (new_start, new_end))
    } else {
        (new_text, (new_end, new_start))
    }
}

fn char_slice_matches(chars: &[char], start: usize, end: usize, pattern: &[char]) -> bool {
    if end > chars.len() || end < start || end - start != pattern.len() {
        return false;
    }
    chars.get(start..end).map(|slice| slice == pattern).unwrap_or(false)
}

fn toggle_inline_mark(text: &str, selection: (usize, usize), marker: &str) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let marker_chars: Vec<char> = marker.chars().collect();
    let marker_len = marker_chars.len();
    if marker_len == 0 {
        return (text.to_string(), (start, end));
    }
    if marker == "*" {
        return toggle_italic_mark(&chars, start, end);
    }
    if end - start >= 2 * marker_len
        && char_slice_matches(&chars, start, start + marker_len, &marker_chars)
        && char_slice_matches(&chars, end - marker_len, end, &marker_chars)
    {
        let edits = vec![
            CharEdit { at: start, remove: marker_len, insert: String::new() },
            CharEdit { at: end - marker_len, remove: marker_len, insert: String::new() },
        ];
        return apply_transform(&chars, edits, start, end);
    }
    if start >= marker_len
        && end + marker_len <= chars.len()
        && char_slice_matches(&chars, start - marker_len, start, &marker_chars)
        && char_slice_matches(&chars, end, end + marker_len, &marker_chars)
    {
        let edits = vec![
            CharEdit { at: start - marker_len, remove: marker_len, insert: String::new() },
            CharEdit { at: end, remove: marker_len, insert: String::new() },
        ];
        let (new_text, new_range) = apply_transform(&chars, edits, start, end);
        return if start == end {
            (new_text, (new_range.0, new_range.0))
        } else {
            (new_text, new_range)
        };
    }
    if start == end {
        let pair = format!("{marker}{marker}");
        let edits = vec![CharEdit { at: start, remove: 0, insert: pair }];
        let (new_text, _) = apply_transform(&chars, edits, start, end);
        return (new_text, (start + marker_len, start + marker_len));
    }
    let edits = vec![
        CharEdit { at: start, remove: 0, insert: marker.to_string() },
        CharEdit { at: end, remove: 0, insert: marker.to_string() },
    ];
    apply_transform(&chars, edits, start, end)
}

fn toggle_italic_mark(chars: &[char], start: usize, end: usize) -> (String, (usize, usize)) {
    let mut prefix_run = 0usize;
    while start + prefix_run < end && chars.get(start + prefix_run) == Some(&'*') {
        prefix_run += 1;
    }
    let mut suffix_run = 0usize;
    while end > start + suffix_run && chars.get(end - 1 - suffix_run) == Some(&'*') {
        suffix_run += 1;
    }
    if end - start >= 2
        && prefix_run % 2 == 1
        && suffix_run % 2 == 1
        && prefix_run + suffix_run <= end - start
    {
        let edits = vec![
            CharEdit { at: start, remove: 1, insert: String::new() },
            CharEdit { at: end - 1, remove: 1, insert: String::new() },
        ];
        return apply_transform(chars, edits, start, end);
    }
    let mut left_run = 0usize;
    while start > left_run && chars.get(start - 1 - left_run) == Some(&'*') {
        left_run += 1;
    }
    let mut right_run = 0usize;
    while end + right_run < chars.len() && chars.get(end + right_run) == Some(&'*') {
        right_run += 1;
    }
    if left_run % 2 == 1 && right_run % 2 == 1 {
        let edits = vec![
            CharEdit { at: start - 1, remove: 1, insert: String::new() },
            CharEdit { at: end, remove: 1, insert: String::new() },
        ];
        let (new_text, new_range) = apply_transform(chars, edits, start, end);
        return if start == end {
            (new_text, (new_range.0, new_range.0))
        } else {
            (new_text, new_range)
        };
    }
    if start == end {
        let edits = vec![CharEdit { at: start, remove: 0, insert: "**".to_string() }];
        let (new_text, _) = apply_transform(chars, edits, start, end);
        return (new_text, (start + 1, start + 1));
    }
    let edits = vec![
        CharEdit { at: start, remove: 0, insert: "*".to_string() },
        CharEdit { at: end, remove: 0, insert: "*".to_string() },
    ];
    apply_transform(chars, edits, start, end)
}

fn line_spans(chars: &[char]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let len = chars.len();
    let mut start = 0usize;
    let mut i = 0usize;
    while i <= len {
        if i == len {
            spans.push((start, len));
            break;
        }
        if chars.get(i) == Some(&'\n') {
            spans.push((start, i));
            start = i + 1;
        }
        i += 1;
    }
    spans
}

fn line_index_at(spans: &[(usize, usize)], pos: usize) -> usize {
    for (index, &(start, end)) in spans.iter().enumerate() {
        if pos >= start && pos <= end {
            return index;
        }
    }
    spans.len().saturating_sub(1)
}

fn touched_line_range(spans: &[(usize, usize)], start: usize, end: usize) -> (usize, usize) {
    let first = line_index_at(spans, start);
    let last_pos = if end > start { end - 1 } else { start };
    let last = line_index_at(spans, last_pos);
    if first <= last {
        (first, last)
    } else {
        (last, first)
    }
}

fn active_line_indices(
    spans: &[(usize, usize)],
    start: usize,
    end: usize,
) -> Vec<usize> {
    let (first, last) = touched_line_range(spans, start, end);
    let mut active: Vec<usize> = (first..=last)
        .filter(|&index| {
            spans
                .get(index)
                .map(|&(line_start, line_end)| line_start < line_end)
                .unwrap_or(false)
        })
        .collect();
    if active.is_empty() {
        active = (first..=last).collect();
    }
    active
}

fn line_is_blank(span: (usize, usize)) -> bool {
    span.0 >= span.1
}

fn line_has_prefix(chars: &[char], span: (usize, usize), prefix: &[char]) -> bool {
    if prefix.is_empty() {
        return false;
    }
    let (start, end) = span;
    if end < start || start + prefix.len() > end {
        return false;
    }
    chars
        .get(start..start + prefix.len())
        .map(|slice| slice == prefix)
        .unwrap_or(false)
}

fn line_starts_with_str(chars: &[char], span: (usize, usize), prefix: &str) -> bool {
    let pattern: Vec<char> = prefix.chars().collect();
    line_has_prefix(chars, span, &pattern)
}

fn heading_prefix_len(chars: &[char], span: (usize, usize)) -> Option<usize> {
    let (start, end) = span;
    let mut count = 0usize;
    while start + count < end
        && count < 6
        && chars.get(start + count) == Some(&'#')
    {
        count += 1;
    }
    if count == 0 || count >= 6 && start + count < end && chars.get(start + count) == Some(&'#') {
        return None;
    }
    if start + count < end && chars.get(start + count) == Some(&' ') {
        Some(count + 1)
    } else {
        None
    }
}

fn ordered_prefix_len(chars: &[char], span: (usize, usize)) -> Option<usize> {
    let (start, end) = span;
    let mut pos = start;
    let mut digits = 0usize;
    while pos < end && chars.get(pos).map(|c| c.is_ascii_digit()).unwrap_or(false) {
        digits += 1;
        pos += 1;
        if digits > 9 {
            return None;
        }
    }
    if digits == 0 || pos + 1 >= end {
        return None;
    }
    if chars.get(pos) == Some(&'.') && chars.get(pos + 1) == Some(&' ') {
        Some(pos + 2 - start)
    } else {
        None
    }
}

fn bullet_prefix_len(chars: &[char], span: (usize, usize)) -> Option<usize> {
    let (start, end) = span;
    if start + 1 >= end {
        return None;
    }
    if matches!(chars.get(start), Some('-' | '*')) && chars.get(start + 1) == Some(&' ') {
        Some(2)
    } else {
        None
    }
}

fn toggle_heading(text: &str, selection: (usize, usize), level: u8) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    let active = active_line_indices(&spans, start, end);
    if active.is_empty() {
        return (text.to_string(), (start, end));
    }
    let level = level.clamp(1, 6) as usize;
    let target = format!("{} ", "#".repeat(level));
    let target_chars: Vec<char> = target.chars().collect();
    let all_target = active.iter().all(|&index| {
        spans
            .get(index)
            .map(|&span| line_starts_with_str(&chars, span, &target))
            .unwrap_or(false)
    });
    let mut edits = Vec::new();
    for &index in &active {
        let Some(&span) = spans.get(index) else { continue };
        if line_is_blank(span) && active.len() > 1 {
            continue;
        }
        let old_len = if all_target {
            target_chars.len().min(span.1.saturating_sub(span.0))
        } else {
            heading_prefix_len(&chars, span).unwrap_or(0)
        };
        let insert = if all_target { String::new() } else { target.clone() };
        edits.push(CharEdit { at: span.0, remove: old_len, insert });
    }
    apply_transform(&chars, edits, start, end)
}

fn toggle_bullet_list(text: &str, selection: (usize, usize)) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    let active = active_line_indices(&spans, start, end);
    if active.is_empty() {
        return (text.to_string(), (start, end));
    }
    let all_bullet = active.iter().all(|&index| {
        spans
            .get(index)
            .map(|&span| bullet_prefix_len(&chars, span).is_some())
            .unwrap_or(false)
    });
    let mut edits = Vec::new();
    for &index in &active {
        let Some(&span) = spans.get(index) else { continue };
        if line_is_blank(span) && active.len() > 1 {
            continue;
        }
        let old_len = if all_bullet {
            bullet_prefix_len(&chars, span).unwrap_or(0)
        } else if line_has_prefix(&chars, span, &['-', ' ']) {
            0
        } else {
            bullet_prefix_len(&chars, span).unwrap_or(0)
        };
        let insert = if all_bullet { String::new() } else { "- ".to_string() };
        if old_len == 0 && insert.is_empty() {
            continue;
        }
        edits.push(CharEdit { at: span.0, remove: old_len, insert });
    }
    apply_transform(&chars, edits, start, end)
}

fn toggle_ordered_list(text: &str, selection: (usize, usize)) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    let active = active_line_indices(&spans, start, end);
    if active.is_empty() {
        return (text.to_string(), (start, end));
    }
    let all_ordered = active.iter().all(|&index| {
        spans
            .get(index)
            .map(|&span| ordered_prefix_len(&chars, span).is_some())
            .unwrap_or(false)
    });
    let mut edits = Vec::new();
    let mut number = 1usize;
    for &index in &active {
        let Some(&span) = spans.get(index) else { continue };
        if line_is_blank(span) && active.len() > 1 {
            continue;
        }
        let old_len = ordered_prefix_len(&chars, span).unwrap_or(0);
        let insert = if all_ordered {
            String::new()
        } else {
            let marker = format!("{number}. ");
            number += 1;
            marker
        };
        edits.push(CharEdit { at: span.0, remove: old_len, insert });
    }
    apply_transform(&chars, edits, start, end)
}

fn toggle_quote(text: &str, selection: (usize, usize)) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    let active = active_line_indices(&spans, start, end);
    if active.is_empty() {
        return (text.to_string(), (start, end));
    }
    let all_quote = active.iter().all(|&index| {
        spans
            .get(index)
            .map(|&span| line_has_prefix(&chars, span, &['>', ' ']))
            .unwrap_or(false)
    });
    let mut edits = Vec::new();
    for &index in &active {
        let Some(&span) = spans.get(index) else { continue };
        if line_is_blank(span) && active.len() > 1 {
            continue;
        }
        let has_quote = line_has_prefix(&chars, span, &['>', ' ']);
        if all_quote {
            if has_quote {
                edits.push(CharEdit { at: span.0, remove: 2, insert: String::new() });
            }
        } else if !has_quote {
            edits.push(CharEdit { at: span.0, remove: 0, insert: "> ".to_string() });
        }
    }
    apply_transform(&chars, edits, start, end)
}

fn fence_pairs(chars: &[char], spans: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut fences = Vec::new();
    for (index, &(start, end)) in spans.iter().enumerate() {
        let mut pos = start;
        while pos < end && chars.get(pos).map(|c| c.is_whitespace()).unwrap_or(false) {
            pos += 1;
        }
        if pos + 3 <= end
            && chars.get(pos) == Some(&'`')
            && chars.get(pos + 1) == Some(&'`')
            && chars.get(pos + 2) == Some(&'`')
        {
            fences.push(index);
        }
    }
    let mut pairs = Vec::new();
    let mut index = 0usize;
    while index + 1 < fences.len() {
        if let (Some(&open), Some(&close)) = (fences.get(index), fences.get(index + 1)) {
            pairs.push((open, close));
        }
        index += 2;
    }
    pairs
}

fn selected_fence_pair(chars: &[char], start: usize, end: usize) -> Option<((usize, usize), usize, usize)> {
    let spans = line_spans(chars);
    let (first, last) = touched_line_range(&spans, start, end);
    let pairs = fence_pairs(chars, &spans);
    for (open, close) in pairs {
        if first >= open && last <= close {
            return Some(((open, close), first, last));
        }
    }
    None
}

fn toggle_code_block(text: &str, selection: (usize, usize)) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    if let Some(((open, close), _first, _last)) = selected_fence_pair(&chars, start, end) {
        let Some(&(open_start, open_end)) = spans.get(open) else {
            return (text.to_string(), (start, end));
        };
        let Some(&(close_start, close_end)) = spans.get(close) else {
            return (text.to_string(), (start, end));
        };
        let open_next = if chars.get(open_end) == Some(&'\n') {
            open_end + 1
        } else {
            open_end
        };
        let mut edits = vec![CharEdit {
            at: open_start,
            remove: open_next.saturating_sub(open_start),
            insert: String::new(),
        }];
        if close_start < open_next {
            return (text.to_string(), (start, end));
        }
        let close_edit = if chars.get(close_end) == Some(&'\n') {
            CharEdit {
                at: close_start,
                remove: close_end + 1 - close_start,
                insert: String::new(),
            }
        } else if close_start > 0
            && chars.get(close_start - 1) == Some(&'\n')
            && close_start - 1 >= open_next
        {
            CharEdit {
                at: close_start - 1,
                remove: close_end.saturating_sub(close_start - 1),
                insert: String::new(),
            }
        } else {
            CharEdit {
                at: close_start,
                remove: close_end.saturating_sub(close_start),
                insert: String::new(),
            }
        };
        edits.push(close_edit);
        return apply_transform(&chars, edits, start, end);
    }
    let (first, last) = touched_line_range(&spans, start, end);
    let Some(&(block_start, _)) = spans.get(first) else {
        return (text.to_string(), (start, end));
    };
    let Some(&(_, block_end)) = spans.get(last) else {
        return (text.to_string(), (start, end));
    };
    if first == last && block_start == block_end {
        let block = "```\n\n```";
        let edit = CharEdit { at: block_start, remove: 0, insert: block.to_string() };
        let new_chars = apply_edits_to_chars(&chars, &[edit]);
        let new_text: String = new_chars.into_iter().collect();
        let cursor = block_start + 4;
        return (new_text, (cursor, cursor));
    }
    let edits = vec![
        CharEdit { at: block_start, remove: 0, insert: "```\n".to_string() },
        CharEdit { at: block_end, remove: 0, insert: "\n```".to_string() },
    ];
    let (new_text, new_range) = apply_transform(&chars, edits, start, end);
    if start == end {
        let cursor = start + 4;
        (new_text, (cursor, cursor))
    } else {
        (new_text, new_range)
    }
}

fn insert_block(text: &str, selection: (usize, usize), block: &str) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let before_needs_newline = start > 0 && chars.get(start - 1) != Some(&'\n');
    let after_needs_newline = end < chars.len() && chars.get(end) != Some(&'\n');
    let mut insert = String::new();
    if before_needs_newline {
        insert.push('\n');
    }
    insert.push_str(block);
    if after_needs_newline {
        insert.push('\n');
    }
    let edit = CharEdit { at: start, remove: end - start, insert };
    let new_chars = apply_edits_to_chars(&chars, &[edit]);
    let new_text: String = new_chars.into_iter().collect();
    let prefix_chars = usize::from(before_needs_newline);
    let cursor = start + prefix_chars + block.chars().count();
    (new_text, (cursor, cursor))
}

fn table_markdown() -> String {
    let mut out = String::new();
    out.push_str("| Header 1 | Header 2 | Header 3 |\n");
    out.push_str("| --- | --- | --- |\n");
    out.push_str("|  |  |  |\n");
    out.push_str("|  |  |  |");
    out
}

fn insert_image_markdown(
    text: &str,
    selection: (usize, usize),
    url: &str,
    alt: &str,
) -> Result<(String, (usize, usize)), &'static str> {
    let validated = safe_url(url, IMAGE_PROTOCOLS).ok_or(IMAGE_URL_ERROR)?;
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let alt_clean: String = alt
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .take(200)
        .collect();
    let markdown = format!("![{alt_clean}]({validated})");
    let len = markdown.chars().count();
    let edit = CharEdit { at: start, remove: end - start, insert: markdown };
    let new_chars = apply_edits_to_chars(&chars, &[edit]);
    let new_text: String = new_chars.into_iter().collect();
    let cursor = start + len;
    Ok((new_text, (cursor, cursor)))
}

fn apply_toolbar_action(action: ToolbarAction, text: &str, selection: (usize, usize)) -> (String, (usize, usize)) {
    match action {
        ToolbarAction::Inline(marker) => toggle_inline_mark(text, selection, marker),
        ToolbarAction::Heading(level) => toggle_heading(text, selection, level),
        ToolbarAction::BulletList => toggle_bullet_list(text, selection),
        ToolbarAction::OrderedList => toggle_ordered_list(text, selection),
        ToolbarAction::Quote => toggle_quote(text, selection),
        ToolbarAction::CodeBlock => toggle_code_block(text, selection),
        ToolbarAction::Table => insert_block(text, selection, &table_markdown()),
        ToolbarAction::HorizontalRule => insert_block(text, selection, "---"),
    }
}

fn inline_mark_active(text: &str, selection: (usize, usize), marker: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let marker_chars: Vec<char> = marker.chars().collect();
    let marker_len = marker_chars.len();
    if marker_len == 0 {
        return false;
    }
    if marker == "*" {
        let mut prefix_run = 0usize;
        while start + prefix_run < end && chars.get(start + prefix_run) == Some(&'*') {
            prefix_run += 1;
        }
        let mut suffix_run = 0usize;
        while end > start + suffix_run && chars.get(end - 1 - suffix_run) == Some(&'*') {
            suffix_run += 1;
        }
        if end - start >= 2
            && prefix_run % 2 == 1
            && suffix_run % 2 == 1
            && prefix_run + suffix_run <= end - start
        {
            return true;
        }
        let mut left_run = 0usize;
        while start > left_run && chars.get(start - 1 - left_run) == Some(&'*') {
            left_run += 1;
        }
        let mut right_run = 0usize;
        while end + right_run < chars.len() && chars.get(end + right_run) == Some(&'*') {
            right_run += 1;
        }
        return left_run % 2 == 1 && right_run % 2 == 1;
    }
    if end - start >= 2 * marker_len
        && char_slice_matches(&chars, start, start + marker_len, &marker_chars)
        && char_slice_matches(&chars, end - marker_len, end, &marker_chars)
    {
        return true;
    }
    start >= marker_len
        && end + marker_len <= chars.len()
        && char_slice_matches(&chars, start - marker_len, start, &marker_chars)
        && char_slice_matches(&chars, end, end + marker_len, &marker_chars)
}

fn lines_all_have_prefix(chars: &[char], spans: &[(usize, usize)], active: &[usize], prefix: &str) -> bool {
    !active.is_empty()
        && active.iter().all(|&index| {
            spans
                .get(index)
                .map(|&span| line_starts_with_str(chars, span, prefix))
                .unwrap_or(false)
        })
}

fn line_block_active(text: &str, selection: (usize, usize), action: ToolbarAction) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = clamp_selection(&chars, selection);
    let spans = line_spans(&chars);
    let active = active_line_indices(&spans, start, end);
    match action {
        ToolbarAction::Heading(level) => {
            let prefix = format!("{} ", "#".repeat(level.clamp(1, 6) as usize));
            lines_all_have_prefix(&chars, &spans, &active, &prefix)
        }
        ToolbarAction::BulletList => !active.is_empty()
            && active.iter().all(|&index| {
                spans
                    .get(index)
                    .map(|&span| bullet_prefix_len(&chars, span).is_some())
                    .unwrap_or(false)
            }),
        ToolbarAction::OrderedList => !active.is_empty()
            && active.iter().all(|&index| {
                spans
                    .get(index)
                    .map(|&span| ordered_prefix_len(&chars, span).is_some())
                    .unwrap_or(false)
            }),
        ToolbarAction::Quote => lines_all_have_prefix(&chars, &spans, &active, "> "),
        ToolbarAction::CodeBlock => selected_fence_pair(&chars, start, end).is_some(),
        _ => false,
    }
}

fn load_selection(ctx: &egui::Context, id: egui::Id, char_len: usize) -> (usize, usize) {
    let Some(state) = egui::text_edit::TextEditState::load(ctx, id) else {
        return (char_len, char_len);
    };
    let Some(range) = state.cursor.char_range() else {
        return (char_len, char_len);
    };
    let a = range.primary.index.min(char_len);
    let b = range.secondary.index.min(char_len);
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn store_selection(ctx: &egui::Context, id: egui::Id, selection: (usize, usize)) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::new(selection.0),
        egui::text::CCursor::new(selection.1),
    )));
    state.store(ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

fn toolbar_button(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    tooltip: &str,
    active: bool,
) -> bool {
    let fill = if active { theme.accent_primary } else { Color32::TRANSPARENT };
    let text_color = if active { Color32::WHITE } else { theme.text_secondary };
    let stroke_color = if active { theme.accent_primary } else { Color32::TRANSPARENT };
    let button = egui::Button::new(RichText::new(label).size(13.0).color(text_color).strong())
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke_color))
        .corner_radius(CornerRadius::same(4))
        .min_size(egui::vec2(32.0, 32.0));
    let response = ui.add(button).on_hover_text(tooltip);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

pub fn editor_toolbar(
    ui: &mut Ui,
    theme: &Theme,
    text: &mut String,
    text_edit_id: egui::Id,
    state: &mut ToolbarState,
) -> bool {
    let ctx = ui.ctx().clone();
    let char_len = text.chars().count();
    let selection = load_selection(&ctx, text_edit_id, char_len);
    let mut changed = false;
    let mut new_selection: Option<(usize, usize)> = None;

    let bold_active = inline_mark_active(text, selection, "**");
    let italic_active = inline_mark_active(text, selection, "*");
    let strike_active = inline_mark_active(text, selection, "~~");
    let code_active = inline_mark_active(text, selection, "`");
    let h1_active = line_block_active(text, selection, ToolbarAction::Heading(1));
    let h2_active = line_block_active(text, selection, ToolbarAction::Heading(2));
    let h3_active = line_block_active(text, selection, ToolbarAction::Heading(3));
    let bullet_active = line_block_active(text, selection, ToolbarAction::BulletList);
    let ordered_active = line_block_active(text, selection, ToolbarAction::OrderedList);
    let quote_active = line_block_active(text, selection, ToolbarAction::Quote);
    let code_block_active = line_block_active(text, selection, ToolbarAction::CodeBlock);

    egui::Frame::new()
        .fill(theme.panel_sub)
        .stroke(Stroke::new(1.0_f32, theme.panel_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut clicked_action: Option<ToolbarAction> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                if toolbar_button(ui, theme, "B", "Bold", bold_active) {
                    clicked_action = Some(ToolbarAction::Inline("**"));
                }
                if toolbar_button(ui, theme, "I", "Italic", italic_active) {
                    clicked_action = Some(ToolbarAction::Inline("*"));
                }
                if toolbar_button(ui, theme, "S", "Strikethrough", strike_active) {
                    clicked_action = Some(ToolbarAction::Inline("~~"));
                }
                if toolbar_button(ui, theme, "`", "Code", code_active) {
                    clicked_action = Some(ToolbarAction::Inline("`"));
                }
                ui.separator();
                if toolbar_button(ui, theme, "H1", "Heading 1", h1_active) {
                    clicked_action = Some(ToolbarAction::Heading(1));
                }
                if toolbar_button(ui, theme, "H2", "Heading 2", h2_active) {
                    clicked_action = Some(ToolbarAction::Heading(2));
                }
                if toolbar_button(ui, theme, "H3", "Heading 3", h3_active) {
                    clicked_action = Some(ToolbarAction::Heading(3));
                }
                ui.separator();
                if toolbar_button(ui, theme, "• List", "Bullet List", bullet_active) {
                    clicked_action = Some(ToolbarAction::BulletList);
                }
                if toolbar_button(ui, theme, "1. List", "Ordered List", ordered_active) {
                    clicked_action = Some(ToolbarAction::OrderedList);
                }
                if toolbar_button(ui, theme, "> Quote", "Quote", quote_active) {
                    clicked_action = Some(ToolbarAction::Quote);
                }
                if toolbar_button(ui, theme, "```", "Code Block", code_block_active) {
                    clicked_action = Some(ToolbarAction::CodeBlock);
                }
                ui.separator();
                if toolbar_button(ui, theme, "Table", "Insert Table", false) {
                    clicked_action = Some(ToolbarAction::Table);
                }
                if toolbar_button(ui, theme, "Image", "Insert image by URL", state.show_image_form) {
                    state.show_image_form = !state.show_image_form;
                    if state.show_image_form {
                        state.image_error = None;
                    }
                }
                if toolbar_button(ui, theme, "---", "Horizontal Rule", false) {
                    clicked_action = Some(ToolbarAction::HorizontalRule);
                }
            });
            if let Some(action) = clicked_action {
                let (new_text, new_range) = apply_toolbar_action(action, text, selection);
                if new_text != *text {
                    *text = new_text;
                    changed = true;
                }
                new_selection = Some(new_range);
            }
            if state.show_image_form {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let url_response = ui.add(
                        egui::TextEdit::singleline(&mut state.image_url)
                            .hint_text(crate::ui::hint("https://example.com/image.png"))
                            .desired_width(280.0)
                            .text_color(theme.text_primary)
                            .background_color(theme.input_bg),
                    );
                    if url_response.changed() {
                        state.image_error = None;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut state.image_alt)
                            .hint_text(crate::ui::hint("Alt text (describe the image)"))
                            .char_limit(200)
                            .desired_width(200.0)
                            .text_color(theme.text_primary)
                            .background_color(theme.input_bg),
                    );
                    let can_insert = !state.image_url.trim().is_empty();
                    let mut insert_clicked = false;
                    ui.add_enabled_ui(can_insert, |ui| {
                        let button = egui::Button::new(
                            RichText::new("Insert")
                                .size(13.0)
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(theme.accent_primary)
                        .stroke(Stroke::new(1.0_f32, theme.accent_primary_dark))
                        .corner_radius(CornerRadius::same(4));
                        if ui.add(button).clicked() {
                            insert_clicked = true;
                        }
                    });
                    if insert_clicked {
                        match insert_image_markdown(
                            text,
                            selection,
                            &state.image_url,
                            &state.image_alt,
                        ) {
                            Ok((new_text, new_range)) => {
                                if new_text != *text {
                                    *text = new_text;
                                    changed = true;
                                }
                                new_selection = Some(new_range);
                                state.image_url.clear();
                                state.image_alt.clear();
                                state.image_error = None;
                                state.show_image_form = false;
                            }
                            Err(message) => {
                                state.image_error = Some(message.to_string());
                            }
                        }
                    }
                });
                if let Some(error) = &state.image_error {
                    ui.label(RichText::new(error).size(12.0).color(theme.accent_danger));
                }
            }
        });

    if let Some(selection) = new_selection {
        store_selection(&ctx, text_edit_id, selection);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_url_allows_only_expected_protocols() {
        assert_eq!(
            safe_url("https://example.com/a", LINK_PROTOCOLS).as_deref(),
            Some("https://example.com/a")
        );
        assert!(safe_url("http://example.com", LINK_PROTOCOLS).is_some());
        assert!(safe_url("mailto:user@example.com", LINK_PROTOCOLS).is_some());
        assert!(safe_url("javascript:alert(1)", LINK_PROTOCOLS).is_none());
        assert!(safe_url("data:text/html,hi", LINK_PROTOCOLS).is_none());
        assert!(safe_url("file:///tmp/x", LINK_PROTOCOLS).is_none());
        assert!(safe_url("/relative", LINK_PROTOCOLS).is_none());
        assert!(safe_url("mailto:user@example.com", IMAGE_PROTOCOLS).is_none());
        assert!(safe_url(" https://example.com/pic.png ", IMAGE_PROTOCOLS).is_some());
    }

    #[test]
    fn bold_wraps_and_unwraps_non_ascii_selection() {
        let (text, selection) = toggle_inline_mark("olá mundo", (0, 3), "**");
        assert_eq!(text, "**olá** mundo");
        assert_eq!(selection, (2, 5));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "**");
        assert_eq!(text2, "olá mundo");
        assert_eq!(selection2, (0, 3));
    }

    #[test]
    fn italic_and_bold_nesting_toggles_cleanly() {
        let (text, selection) = toggle_inline_mark("**bold**", (0, 8), "*");
        assert_eq!(text, "***bold***");
        assert_eq!(selection, (1, 9));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "*");
        assert_eq!(text2, "**bold**");
        assert_eq!(selection2, (0, 8));

        let (text, selection) = toggle_inline_mark("*bold*", (0, 6), "**");
        assert_eq!(text, "***bold***");
        assert_eq!(selection, (2, 8));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "**");
        assert_eq!(text2, "*bold*");
        assert_eq!(selection2, (0, 6));
    }

    #[test]
    fn code_mark_handles_emoji_and_collapsed_cursor() {
        let (text, selection) = toggle_inline_mark("a😀b", (1, 2), "`");
        assert_eq!(text, "a`😀`b");
        assert_eq!(selection, (2, 3));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "`");
        assert_eq!(text2, "a😀b");
        assert_eq!(selection2, (1, 2));

        let (text, selection) = toggle_inline_mark("ab", (1, 1), "**");
        assert_eq!(text, "a****b");
        assert_eq!(selection, (3, 3));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "**");
        assert_eq!(text2, "ab");
        assert_eq!(selection2, (1, 1));
    }

    #[test]
    fn strike_toggles_on_non_ascii_text() {
        let (text, selection) = toggle_inline_mark("ação", (1, 4), "~~");
        assert_eq!(text, "a~~ção~~");
        assert_eq!(selection, (3, 6));
        let (text2, selection2) = toggle_inline_mark(&text, selection, "~~");
        assert_eq!(text2, "ação");
        assert_eq!(selection2, (1, 4));
    }

    #[test]
    fn stale_selection_is_clamped_to_char_length() {
        let (text, selection) = toggle_inline_mark("olá", (99, 120), "**");
        assert_eq!(text, "olá****");
        assert_eq!(selection, (5, 5));
    }

    #[test]
    fn headings_switch_and_toggle_with_non_ascii() {
        let (text, selection) = toggle_heading("olá\nmundo", (5, 5), 2);
        assert_eq!(text, "olá\n## mundo");
        assert_eq!(selection, (8, 8));
        let (text2, selection2) = toggle_heading(&text, selection, 2);
        assert_eq!(text2, "olá\nmundo");
        assert_eq!(selection2, (5, 5));

        let (text, selection) = toggle_heading("# title", (0, 0), 2);
        assert_eq!(text, "## title");
        assert_eq!(selection, (3, 3));
    }

    #[test]
    fn bullet_list_toggles_across_lines() {
        let (text, selection) = toggle_bullet_list("olá\nmundo", (0, 9));
        assert_eq!(text, "- olá\n- mundo");
        assert_eq!(selection, (2, 13));
        let (text2, selection2) = toggle_bullet_list(&text, selection);
        assert_eq!(text2, "olá\nmundo");
        assert_eq!(selection2, (0, 9));
    }

    #[test]
    fn ordered_list_numbers_and_toggles_off() {
        let (text, selection) = toggle_ordered_list("a\nb", (0, 3));
        assert_eq!(text, "1. a\n2. b");
        assert_eq!(selection, (3, 9));
        let (text2, selection2) = toggle_ordered_list(&text, selection);
        assert_eq!(text2, "a\nb");
        assert_eq!(selection2, (0, 3));
    }

    #[test]
    fn quote_prefix_toggles_on_selected_line() {
        let (text, selection) = toggle_quote("ação", (2, 2));
        assert_eq!(text, "> ação");
        assert_eq!(selection, (4, 4));
        let (text2, selection2) = toggle_quote(&text, selection);
        assert_eq!(text2, "ação");
        assert_eq!(selection2, (2, 2));
    }

    #[test]
    fn code_block_wraps_and_unwraps_with_cursor_inside() {
        let (text, selection) = toggle_code_block("olá", (1, 1));
        assert_eq!(text, "```\nolá\n```");
        assert_eq!(selection, (5, 5));
        let (text2, selection2) = toggle_code_block(&text, selection);
        assert_eq!(text2, "olá");
        assert_eq!(selection2, (1, 1));

        let (text, selection) = toggle_code_block("", (0, 0));
        assert_eq!(text, "```\n\n```");
        assert_eq!(selection, (4, 4));
        let (text2, selection2) = toggle_code_block(&text, selection);
        assert_eq!(text2, "");
        assert_eq!(selection2, (0, 0));
    }

    #[test]
    fn table_and_rule_insert_on_their_own_lines() {
        let table = table_markdown();
        let (text, selection) = insert_block("olá", (3, 3), &table);
        assert!(text.starts_with("olá\n| Header 1 | Header 2 | Header 3 |\n| --- | --- | --- |\n"));
        assert!(text.contains("|  |  |  |\n|  |  |  |"));
        let end = text.chars().count();
        assert_eq!(selection, (end, end));

        let (rule, rule_selection) = insert_block("olá", (3, 3), "---");
        assert_eq!(rule, "olá\n---");
        assert_eq!(rule_selection, (7, 7));
    }

    #[test]
    fn image_markdown_validates_url_and_keeps_char_indices() {
        let (text, selection) =
            insert_image_markdown("olá", (3, 3), "https://example.com/a.png", "figura").unwrap();
        assert_eq!(text, "olá![figura](https://example.com/a.png)");
        assert_eq!(selection, (text.chars().count(), text.chars().count()));
        assert_eq!(
            insert_image_markdown("", (0, 0), "javascript:alert(1)", "x").unwrap_err(),
            IMAGE_URL_ERROR
        );
        assert_eq!(
            insert_image_markdown("", (0, 0), "data:image/png;base64,abc", "x").unwrap_err(),
            IMAGE_URL_ERROR
        );
    }
}
