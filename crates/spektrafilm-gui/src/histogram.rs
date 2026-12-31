use egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    TextureId, Vec2, epaint::WHITE_UV,
};

use crate::theme::StudioThemeConfig;

pub const HIST_BINS: usize = 64;

/// 64-bin smoothed RGB + Luminance histogram rendered as translucent filled curves
/// with luminous outlines inside a frosted darkroom instrument well.
#[derive(Debug, Clone)]
pub struct PreviewHistogram {
    pub r: [f32; HIST_BINS],
    pub g: [f32; HIST_BINS],
    pub b: [f32; HIST_BINS],
    pub luma: [f32; HIST_BINS],
}

impl PreviewHistogram {
    pub fn from_color_image(img: &ColorImage) -> Self {
        let mut r = [0u32; HIST_BINS];
        let mut g = [0u32; HIST_BINS];
        let mut b = [0u32; HIST_BINS];
        let mut luma = [0u32; HIST_BINS];

        let step = (img.pixels.len() / 65_536).max(1);
        for px in img.pixels.iter().step_by(step) {
            let ri = (px.r() as usize * (HIST_BINS - 1)) / 255;
            let gi = (px.g() as usize * (HIST_BINS - 1)) / 255;
            let bi = (px.b() as usize * (HIST_BINS - 1)) / 255;
            let l = (0.2126 * px.r() as f32 + 0.7152 * px.g() as f32 + 0.0722 * px.b() as f32) as usize;
            let li = (l.min(255) * (HIST_BINS - 1)) / 255;
            r[ri] += 1;
            g[gi] += 1;
            b[bi] += 1;
            luma[li] += 1;
        }

        let max_val = (1..HIST_BINS - 1)
            .map(|i| r[i].max(g[i]).max(b[i]).max(luma[i]))
            .max()
            .unwrap_or(1)
            .max(1) as f32;

        // 3-tap light smoothing gives organic continuous curves
        let norm_smooth = |arr: &[u32; HIST_BINS]| -> [f32; HIST_BINS] {
            let mut raw = [0.0f32; HIST_BINS];
            for i in 0..HIST_BINS {
                raw[i] = (arr[i] as f32 / max_val).min(1.0);
            }
            let mut out = raw;
            for i in 1..HIST_BINS - 1 {
                out[i] = 0.22 * raw[i - 1] + 0.56 * raw[i] + 0.22 * raw[i + 1];
            }
            out
        };

        Self {
            r: norm_smooth(&r),
            g: norm_smooth(&g),
            b: norm_smooth(&b),
            luma: norm_smooth(&luma),
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, theme: &StudioThemeConfig) {
        self.paint_with_label(painter, rect, "RGB Histogram", theme);
    }

    pub fn paint_with_label(
        &self,
        painter: &Painter,
        rect: Rect,
        label: &str,
        theme: &StudioThemeConfig,
    ) {
        let inner = paint_well_chrome(painter, rect, label, theme);
        let step_x = inner.width() / (HIST_BINS - 1) as f32;

        let draw_filled_curve = |bins: &[f32; HIST_BINS], fill_top: Color32, line: Color32, line_w: f32| {
            let mut pts = Vec::with_capacity(HIST_BINS);
            for (i, &v) in bins.iter().enumerate() {
                let x = inner.left() + i as f32 * step_x;
                let y = inner.bottom() - v.clamp(0.0, 1.0) * inner.height();
                pts.push(Pos2::new(x, y));
            }

            // Build concave-safe triangle strip mesh using WHITE_UV so filled area never self-intersects.
            let mut mesh = Mesh::with_texture(TextureId::default());
            let base_y = inner.bottom();
            let fill_bot = Color32::from_rgba_unmultiplied(fill_top.r(), fill_top.g(), fill_top.b(), 6);
            for &pt in &pts {
                mesh.colored_vertex(Pos2::new(pt.x, base_y), fill_bot);
                mesh.colored_vertex(pt, fill_top);
            }
            for i in 0..(pts.len().saturating_sub(1)) as u32 {
                let b0 = i * 2;
                let t0 = b0 + 1;
                let b1 = b0 + 2;
                let t1 = b0 + 3;
                mesh.add_triangle(b0, t0, b1);
                mesh.add_triangle(t0, t1, b1);
            }
            for v in &mut mesh.vertices {
                v.uv = WHITE_UV;
            }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::line(pts, Stroke::new(line_w, line)));
        };

        draw_filled_curve(
            &self.b,
            Color32::from_rgba_unmultiplied(70, 148, 255, 72),
            Color32::from_rgba_unmultiplied(110, 178, 255, 220),
            1.25,
        );
        draw_filled_curve(
            &self.g,
            Color32::from_rgba_unmultiplied(72, 206, 130, 68),
            Color32::from_rgba_unmultiplied(102, 226, 152, 215),
            1.25,
        );
        draw_filled_curve(
            &self.r,
            Color32::from_rgba_unmultiplied(240, 86, 86, 72),
            Color32::from_rgba_unmultiplied(248, 114, 114, 220),
            1.25,
        );
        draw_filled_curve(
            &self.luma,
            Color32::from_rgba_unmultiplied(238, 236, 228, 30),
            Color32::from_rgba_unmultiplied(242, 240, 234, 175),
            1.0,
        );
    }
}

/// Paint an empty frosted histogram well (used when no photo/video frame is loaded yet).
pub fn paint_empty_histogram(
    painter: &Painter,
    rect: Rect,
    label: &str,
    empty_hint: &str,
    theme: &StudioThemeConfig,
) {
    let inner = paint_well_chrome(painter, rect, label, theme);
    painter.line_segment(
        [
            Pos2::new(inner.left(), inner.bottom() - 1.0),
            Pos2::new(inner.right(), inner.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
    painter.text(
        inner.center(),
        Align2::CENTER_CENTER,
        empty_hint,
        FontId::proportional(10.5),
        Color32::from_rgba_unmultiplied(theme.text_muted[0], theme.text_muted[1], theme.text_muted[2], 145),
    );
}

fn paint_well_chrome(
    painter: &Painter,
    rect: Rect,
    label: &str,
    theme: &StudioThemeConfig,
) -> Rect {
    let cr = CornerRadius::same(theme.corner_radius);
    painter.rect_filled(rect, cr, Color32::from_rgba_unmultiplied(14, 16, 20, 178));
    // Subtle top sheen
    let inset = (cr.nw as f32).min(rect.width() * 0.25);
    painter.line_segment(
        [
            Pos2::new(rect.left() + inset, rect.top() + 0.8),
            Pos2::new(rect.right() - inset, rect.top() + 0.8),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, theme.c_glass_border()),
        egui::StrokeKind::Inside,
    );

    if !label.is_empty() {
        painter.text(
            Pos2::new(rect.left() + 9.0, rect.top() + 7.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(10.0),
            Color32::from_rgba_unmultiplied(
                theme.text_muted[0],
                theme.text_muted[1],
                theme.text_muted[2],
                205,
            ),
        );
    }

    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 8.0, rect.top() + if label.is_empty() { 8.0 } else { 21.0 }),
        Pos2::new(rect.right() - 8.0, rect.bottom() - 6.0),
    );

    // Subtle vertical quarter ticks + horizontal midlines
    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 13);
    for q in 1..4 {
        let x = inner.left() + inner.width() * (q as f32 * 0.25);
        painter.line_segment(
            [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
            Stroke::new(0.6_f32, grid_col),
        );
    }
    for h in [0.33f32, 0.66f32] {
        let y = inner.top() + inner.height() * h;
        painter.line_segment(
            [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
            Stroke::new(0.6_f32, grid_col),
        );
    }
    inner
}
