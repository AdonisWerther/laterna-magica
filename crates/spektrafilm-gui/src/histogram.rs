use egui::{Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::theme::StudioThemeConfig;

pub const HIST_BINS: usize = 64;

/// 64-bin smoothed RGB + Luminance histogram rendered as sleek glowing thin curves
/// inside a recessed obsidian instrument well.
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

        // 3-tap light smoothing gives organic continuous curves (Screenshot 2 curve elegance)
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
        let cr = CornerRadius::same(theme.corner_radius.saturating_add(1));
        if theme.tactile_shadows {
            painter.rect_filled(
                rect.translate(Vec2::new(2.0, 4.0)),
                cr,
                Color32::from_black_alpha(120),
            );
        }
        painter.rect_filled(
            rect,
            cr,
            Color32::from_rgba_unmultiplied(18, 20, 23, 228),
        );
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, theme.c_border()),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink2(Vec2::new(8.0, 8.0));
        let step_x = inner.width() / (HIST_BINS - 1) as f32;

        // Subtle vertical quarter ticks
        for q in 1..4 {
            let x = inner.left() + inner.width() * (q as f32 * 0.25);
            painter.line_segment(
                [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
                Stroke::new(0.6_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
            );
        }

        let draw_glow_curve = |bins: &[f32; HIST_BINS], glow: Color32, line: Color32| {
            let mut pts = Vec::with_capacity(HIST_BINS);
            for (i, &v) in bins.iter().enumerate() {
                let x = inner.left() + i as f32 * step_x;
                let y = inner.bottom() - v * inner.height();
                pts.push(Pos2::new(x, y));
            }
            // Soft outer glow stroke + crisp luminous thin core line
            painter.add(Shape::line(pts.clone(), Stroke::new(3.2_f32, glow)));
            painter.add(Shape::line(pts, Stroke::new(1.3_f32, line)));
        };

        draw_glow_curve(
            &self.r,
            Color32::from_rgba_unmultiplied(240, 96, 96, 44),
            Color32::from_rgba_unmultiplied(245, 114, 114, 210),
        );
        draw_glow_curve(
            &self.g,
            Color32::from_rgba_unmultiplied(92, 212, 134, 40),
            Color32::from_rgba_unmultiplied(106, 224, 148, 205),
        );
        draw_glow_curve(
            &self.b,
            Color32::from_rgba_unmultiplied(94, 160, 245, 46),
            Color32::from_rgba_unmultiplied(114, 178, 252, 215),
        );
        draw_glow_curve(
            &self.luma,
            Color32::from_rgba_unmultiplied(238, 234, 224, 26),
            Color32::from_rgba_unmultiplied(238, 234, 224, 165),
        );
    }
}
