use egui::{Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::theme::StudioThemeConfig;

pub const HIST_BINS: usize = 64;

/// 64-bin normalized RGB + Luminance histogram computed from the preview image.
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

        // Normalize ignoring extreme 0/63 clip spikes so midtones stay readable
        let max_val = (1..HIST_BINS - 1)
            .map(|i| r[i].max(g[i]).max(b[i]).max(luma[i]))
            .max()
            .unwrap_or(1)
            .max(1) as f32;

        let norm = |arr: &[u32; HIST_BINS]| -> [f32; HIST_BINS] {
            let mut out = [0.0f32; HIST_BINS];
            for i in 0..HIST_BINS {
                out[i] = (arr[i] as f32 / max_val).min(1.0);
            }
            out
        };

        Self {
            r: norm(&r),
            g: norm(&g),
            b: norm(&b),
            luma: norm(&luma),
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, theme: &StudioThemeConfig) {
        painter.rect_filled(
            rect,
            CornerRadius::same(theme.corner_radius),
            Color32::from_rgba_unmultiplied(16, 16, 20, 210),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme.corner_radius),
            Stroke::new(1.0_f32, theme.c_border()),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink2(Vec2::new(6.0, 6.0));
        let bin_w = inner.width() / HIST_BINS as f32;

        // Subtle vertical quarter grid lines
        for q in 1..4 {
            let x = inner.left() + inner.width() * (q as f32 * 0.25);
            painter.line_segment(
                [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
                Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
            );
        }

        let draw_curve = |bins: &[f32; HIST_BINS], fill: Color32, line: Color32| {
            let mut pts = Vec::with_capacity(HIST_BINS);
            for (i, &v) in bins.iter().enumerate() {
                let x = inner.left() + (i as f32 + 0.5) * bin_w;
                let y = inner.bottom() - v * inner.height();
                pts.push(Pos2::new(x, y));
                let bar = Rect::from_min_max(
                    Pos2::new(inner.left() + i as f32 * bin_w, y),
                    Pos2::new(inner.left() + (i as f32 + 1.0) * bin_w, inner.bottom()),
                );
                painter.rect_filled(bar, 0.0, fill);
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.1_f32, line)));
        };

        draw_curve(
            &self.r,
            Color32::from_rgba_unmultiplied(235, 86, 86, 38),
            Color32::from_rgba_unmultiplied(240, 102, 102, 175),
        );
        draw_curve(
            &self.g,
            Color32::from_rgba_unmultiplied(88, 210, 128, 36),
            Color32::from_rgba_unmultiplied(100, 220, 140, 170),
        );
        draw_curve(
            &self.b,
            Color32::from_rgba_unmultiplied(86, 152, 240, 42),
            Color32::from_rgba_unmultiplied(104, 170, 248, 180),
        );
        draw_curve(
            &self.luma,
            Color32::from_rgba_unmultiplied(240, 236, 226, 22),
            Color32::from_rgba_unmultiplied(240, 236, 226, 150),
        );
    }
}
