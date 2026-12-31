use egui::{Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Stroke, TextureHandle};

use crate::theme::StudioThemeConfig;

/// Cached tiny CPU-blurred backdrop textures driving the 3-layer Milchglas material stack:
/// - Layer 01: `ambient_tex` painted softly across the entire window behind the workspace.
/// - Layer 02: `canvas_blur_tex` sampled at exact screen-space coordinates under frosted panels
///   whenever a floating panel overlaps the displayed photograph (`img_rect`).
#[derive(Default)]
pub struct GlassBackdrop {
    pub ambient_tex: Option<TextureHandle>,
    pub canvas_blur_tex: Option<TextureHandle>,
    pub img_rect: Option<Rect>,
}

/// Downsample `src` to `<= max_dim` and apply `passes` separable `f32` box blurs
/// (3 passes approximate a smooth Gaussian blur in `< 1 ms` on a ~160 px thumbnail).
pub fn build_blurred_color_image(
    src: &ColorImage,
    max_dim: usize,
    radius: usize,
    passes: usize,
) -> ColorImage {
    let sw = src.size[0];
    let sh = src.size[1];
    if sw == 0 || sh == 0 {
        return ColorImage {
            size: [1, 1],
            pixels: vec![Color32::BLACK],
        };
    }

    let long = sw.max(sh);
    let target_max = max_dim.max(8);
    let (dw, dh) = if long > target_max {
        let scale = target_max as f32 / long as f32;
        (
            ((sw as f32 * scale).round() as usize).max(1),
            ((sh as f32 * scale).round() as usize).max(1),
        )
    } else {
        (sw, sh)
    };

    // Bilinear downsample into flat linear-ish RGB f32 buffer (0..255).
    let mut cur = vec![[0.0f32; 3]; dw * dh];
    let sx_ratio = sw as f32 / dw as f32;
    let sy_ratio = sh as f32 / dh as f32;
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;

    for y in 0..dh {
        let sy = ((y as f32 + 0.5) * sy_ratio - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f32;
        for x in 0..dw {
            let sx = ((x as f32 + 0.5) * sx_ratio - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f32;

            let p00 = src.pixels[y0 * sw + x0];
            let p10 = src.pixels[y0 * sw + x1];
            let p01 = src.pixels[y1 * sw + x0];
            let p11 = src.pixels[y1 * sw + x1];

            let mix = |a: u8, b: u8, c: u8, d: u8| -> f32 {
                let top = a as f32 * (1.0 - fx) + b as f32 * fx;
                let bot = c as f32 * (1.0 - fx) + d as f32 * fx;
                top * (1.0 - fy) + bot * fy
            };
            cur[y * dw + x] = [
                mix(p00.r(), p10.r(), p01.r(), p11.r()),
                mix(p00.g(), p10.g(), p01.g(), p11.g()),
                mix(p00.b(), p10.b(), p01.b(), p11.b()),
            ];
        }
    }

    if radius > 0 && passes > 0 {
        let mut tmp = vec![[0.0f32; 3]; dw * dh];
        let win = (radius * 2 + 1) as f32;
        let inv_win = 1.0 / win;

        for _ in 0..passes {
            // Horizontal pass with running sum and edge clamping.
            for y in 0..dh {
                let row = y * dw;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                for k in -(radius as isize)..=(radius as isize) {
                    let cx = k.clamp(0, (dw - 1) as isize) as usize;
                    let px = cur[row + cx];
                    sr += px[0];
                    sg += px[1];
                    sb += px[2];
                }
                tmp[row] = [sr * inv_win, sg * inv_win, sb * inv_win];
                for x in 1..dw {
                    let add_x = (x + radius).min(dw - 1);
                    let sub_x = x.saturating_sub(radius + 1);
                    let pa = cur[row + add_x];
                    let ps = cur[row + sub_x];
                    sr += pa[0] - ps[0];
                    sg += pa[1] - ps[1];
                    sb += pa[2] - ps[2];
                    tmp[row + x] = [sr * inv_win, sg * inv_win, sb * inv_win];
                }
            }

            // Vertical pass with running sum and edge clamping.
            for x in 0..dw {
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                for k in -(radius as isize)..=(radius as isize) {
                    let cy = k.clamp(0, (dh - 1) as isize) as usize;
                    let px = tmp[cy * dw + x];
                    sr += px[0];
                    sg += px[1];
                    sb += px[2];
                }
                cur[x] = [sr * inv_win, sg * inv_win, sb * inv_win];
                for y in 1..dh {
                    let add_y = (y + radius).min(dh - 1);
                    let sub_y = y.saturating_sub(radius + 1);
                    let pa = tmp[add_y * dw + x];
                    let ps = tmp[sub_y * dw + x];
                    sr += pa[0] - ps[0];
                    sg += pa[1] - ps[1];
                    sb += pa[2] - ps[2];
                    cur[y * dw + x] = [sr * inv_win, sg * inv_win, sb * inv_win];
                }
            }
        }
    }

    let pixels = cur
        .into_iter()
        .map(|p| {
            Color32::from_rgb(
                p[0].round().clamp(0.0, 255.0) as u8,
                p[1].round().clamp(0.0, 255.0) as u8,
                p[2].round().clamp(0.0, 255.0) as u8,
            )
        })
        .collect();
    ColorImage {
        size: [dw, dh],
        pixels,
    }
}

/// Compute cover-fit UV rectangle for `target_rect` within `viewport` so an image texture
/// fills `viewport` uniformly without stretching.
fn cover_uv_for_subrect(viewport: Rect, target_rect: Rect, tex_size: egui::Vec2) -> Rect {
    let vp_w = viewport.width().max(1.0);
    let vp_h = viewport.height().max(1.0);
    let vp_aspect = vp_w / vp_h;
    let tex_aspect = tex_size.x.max(1.0) / tex_size.y.max(1.0);
    let (uv_w, uv_h) = if tex_aspect > vp_aspect {
        (vp_aspect / tex_aspect, 1.0)
    } else {
        (1.0, tex_aspect / vp_aspect)
    };
    let uv_x0 = (1.0 - uv_w) * 0.5;
    let uv_y0 = (1.0 - uv_h) * 0.5;

    let nx0 = ((target_rect.left() - viewport.left()) / vp_w).clamp(0.0, 1.0);
    let nx1 = ((target_rect.right() - viewport.left()) / vp_w).clamp(0.0, 1.0);
    let ny0 = ((target_rect.top() - viewport.top()) / vp_h).clamp(0.0, 1.0);
    let ny1 = ((target_rect.bottom() - viewport.top()) / vp_h).clamp(0.0, 1.0);

    Rect::from_min_max(
        Pos2::new(uv_x0 + nx0 * uv_w, uv_y0 + ny0 * uv_h),
        Pos2::new(uv_x0 + nx1 * uv_w, uv_y0 + ny1 * uv_h),
    )
}

/// Layer 01: Neutral darkroom base + softly blurred active photograph spanning the full viewport.
pub fn paint_ambient_background(
    painter: &Painter,
    viewport: Rect,
    backdrop: &GlassBackdrop,
    theme: &StudioThemeConfig,
) {
    painter.rect_filled(viewport, 0.0, theme.c_canvas());
    let opacity = theme.ambient_bg_opacity.clamp(0.0, 0.20);
    if opacity <= 0.001 {
        return;
    }
    if let Some(tex) = &backdrop.ambient_tex {
        let uv = cover_uv_for_subrect(viewport, viewport, tex.size_vec2());
        let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        painter.image(
            tex.id(),
            viewport,
            uv,
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
        );
    }
}

/// Layer 02: True frosted Milchglas panel backing built from the screen-space slice of
/// `ambient_tex`, any overlapping blurred canvas slice (`canvas_blur_tex`), a milky smoked-glass
/// tint, a 1 px top specular highlight, and a crisp 1 px border.
pub fn paint_frosted_panel(
    painter: &Painter,
    rect: Rect,
    cr: CornerRadius,
    backdrop: &GlassBackdrop,
    theme: &StudioThemeConfig,
) {
    if !rect.is_positive() {
        return;
    }
    let vp = painter.ctx().screen_rect();
    let inner_clip = painter.with_clip_rect(rect.shrink(0.5));

    // Base dark backing so translucent panel tint mixes predictably across backends.
    inner_clip.rect_filled(rect, cr, theme.c_canvas());

    // Screen-space cover-UV ambient backdrop slice (slightly richer inside glass panels).
    let amb_opacity = (theme.ambient_bg_opacity.clamp(0.0, 0.20) * 1.45).clamp(0.0, 0.28);
    if amb_opacity > 0.001 {
        if let Some(tex) = &backdrop.ambient_tex {
            let uv = cover_uv_for_subrect(vp, rect, tex.size_vec2());
            let a = (amb_opacity * 255.0).round().clamp(0.0, 255.0) as u8;
            inner_clip.image(
                tex.id(),
                rect,
                uv,
                Color32::from_rgba_unmultiplied(255, 255, 255, a),
            );
        }
    }

    // Intersecting blurred photograph slice when the zoomed/panned photo extends behind the panel.
    if let (Some(btex), Some(img_rect)) = (&backdrop.canvas_blur_tex, backdrop.img_rect) {
        let inter = rect.intersect(img_rect);
        if inter.is_positive() && img_rect.width() > 1.0 && img_rect.height() > 1.0 {
            let uv = Rect::from_min_max(
                Pos2::new(
                    ((inter.left() - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0),
                    ((inter.top() - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0),
                ),
                Pos2::new(
                    ((inter.right() - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0),
                    ((inter.bottom() - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0),
                ),
            );
            inner_clip.image(
                btex.id(),
                inter,
                uv,
                Color32::from_rgba_unmultiplied(255, 255, 255, 195),
            );
        }
    }

    // Milky smoked-glass tint overlay (subtle cool-white veil lifts black panel glass).
    painter.rect_filled(rect, cr, theme.c_panel_surface());
    painter.rect_filled(rect, cr, Color32::from_rgba_unmultiplied(245, 248, 255, 8));

    // Top 1 px specular glass highlight.
    let inset = (cr.nw as f32).max(4.0).min(rect.width() * 0.25);
    painter.line_segment(
        [
            Pos2::new(rect.left() + inset, rect.top() + 0.9),
            Pos2::new(rect.right() - inset, rect.top() + 0.9),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
    );

    // Crisp 1 px frosted outer rim.
    painter.rect_stroke(rect, cr, Stroke::new(1.0_f32, theme.c_glass_border()), egui::StrokeKind::Inside);
}
