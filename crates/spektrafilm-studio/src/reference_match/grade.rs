//! Pointwise, tile-seamless, LUT-bakeable OKLab residual reference color grade stage (Stage 5b).

use std::f64::consts::{FRAC_PI_3, TAU};

use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::recipe::ReferenceGradeParams;

use super::oklab::{linear_rec2020_to_oklab, oklab_to_linear_rec2020_gamut_safe};

/// Precomputed Fritsch-Carlson monotone cubic Hermite tangents for the 9 uniform OKLab L knots.
struct PreparedGrade {
    strength: f64,
    knots: [f64; 9],
    tangents: [f64; 9],
    shadow_tint: [f64; 2],
    midtone_tint: [f64; 2],
    highlight_tint: [f64; 2],
    chroma_matrix: [[f64; 2]; 2],
    sat_shadow: f64,
    sat_mid: f64,
    sat_highlight: f64,
    hue_shift_rad: [f64; 6],
    hue_sat_gain: [f64; 6],
    has_hue_adjust: bool,
}

impl PreparedGrade {
    fn from_params(raw: &ReferenceGradeParams) -> Self {
        let p = raw.sanitized();
        let mut knots = [0.0_f64; 9];
        for i in 0..9 {
            knots[i] = p.luma_knots[i] as f64;
        }

        // Uniform step h = 1/8 = 0.125; compute secants and Fritsch-Carlson monotone tangents
        let h = 0.125_f64;
        let mut delta = [0.0_f64; 8];
        for i in 0..8 {
            delta[i] = (knots[i + 1] - knots[i]) / h;
        }
        let mut m = [0.0_f64; 9];
        m[0] = delta[0];
        m[8] = delta[7];
        for i in 1..8 {
            if delta[i - 1] <= 0.0 || delta[i] <= 0.0 {
                m[i] = 0.0;
            } else {
                m[i] = 0.5 * (delta[i - 1] + delta[i]);
            }
        }
        // Fritsch-Carlson monotonicity limiter (prevents any overshoot between knots)
        for i in 0..8 {
            let d = delta[i];
            if d.abs() < 1e-9 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
            } else {
                let alpha = m[i] / d;
                let beta = m[i + 1] / d;
                let norm2 = alpha * alpha + beta * beta;
                if norm2 > 9.0 {
                    let tau = 3.0 / norm2.sqrt();
                    m[i] = tau * alpha * d;
                    m[i + 1] = tau * beta * d;
                }
            }
        }

        let mut hue_shift_rad = [0.0_f64; 6];
        let mut hue_sat_gain = [1.0_f64; 6];
        let mut has_hue_adjust = false;
        for i in 0..6 {
            hue_shift_rad[i] = p.hue_shift_rad[i] as f64;
            hue_sat_gain[i] = p.hue_sat_gain[i] as f64;
            if hue_shift_rad[i].abs() > 1e-5 || (hue_sat_gain[i] - 1.0).abs() > 1e-4 {
                has_hue_adjust = true;
            }
        }

        Self {
            strength: p.strength as f64,
            knots,
            tangents: m,
            shadow_tint: [p.shadow_tint[0] as f64, p.shadow_tint[1] as f64],
            midtone_tint: [p.midtone_tint[0] as f64, p.midtone_tint[1] as f64],
            highlight_tint: [p.highlight_tint[0] as f64, p.highlight_tint[1] as f64],
            chroma_matrix: [
                [p.chroma_matrix[0][0] as f64, p.chroma_matrix[0][1] as f64],
                [p.chroma_matrix[1][0] as f64, p.chroma_matrix[1][1] as f64],
            ],
            sat_shadow: p.sat_shadow as f64,
            sat_mid: p.sat_mid as f64,
            sat_highlight: p.sat_highlight as f64,
            hue_shift_rad,
            hue_sat_gain,
            has_hue_adjust,
        }
    }

    #[inline]
    fn eval_luma_curve(&self, l: f64) -> f64 {
        if l <= 0.0 {
            return self.knots[0];
        }
        if l >= 1.0 {
            let tail_slope = ((self.knots[8] - self.knots[7]) * 8.0).clamp(0.4, 1.4);
            return self.knots[8] + (l - 1.0) * tail_slope;
        }
        let scaled = l * 8.0;
        let idx = (scaled.floor() as usize).min(7);
        let t = scaled - idx as f64;
        let h = 0.125_f64;
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        (h00 * self.knots[idx]
            + h10 * h * self.tangents[idx]
            + h01 * self.knots[idx + 1]
            + h11 * h * self.tangents[idx + 1])
            .clamp(0.0, 2.5)
    }

    #[inline]
    fn eval_pixel(&self, rgb_2020: [f64; 3]) -> [f64; 3] {
        let lab = linear_rec2020_to_oklab(rgb_2020);
        let l = lab[0];
        let a = lab[1];
        let b = lab[2];

        let l_prime = self.eval_luma_curve(l);

        // Smooth 3-zone tonal weights summing strictly to 1.0
        let w_sh = 1.0 - smoothstep(0.18, 0.48, l_prime);
        let w_hi = smoothstep(0.52, 0.82, l_prime);
        let w_mid = (1.0 - w_sh - w_hi).max(0.0);
        let w_sum = (w_sh + w_mid + w_hi).max(1e-6);
        let w_sh = w_sh / w_sum;
        let w_mid = w_mid / w_sum;
        let w_hi = w_hi / w_sum;

        // 2x2 regularized Monge-Kantorovich chroma transform + per-zone saturation gain
        let m = &self.chroma_matrix;
        let a1 = m[0][0] * a + m[0][1] * b;
        let b1 = m[1][0] * a + m[1][1] * b;
        let zone_sat = w_sh * self.sat_shadow + w_mid * self.sat_mid + w_hi * self.sat_highlight;
        let mut a2 = a1 * zone_sat;
        let mut b2 = b1 * zone_sat;

        // Coverage-gated 6-sector hue shift & saturation gain (smoothly faded near neutral gray)
        if self.has_hue_adjust {
            let chroma = (a2 * a2 + b2 * b2).sqrt();
            if chroma > 1e-5 {
                let ramp = smoothstep(0.005, 0.025, chroma);
                let mut angle = b2.atan2(a2);
                if angle < 0.0 {
                    angle += TAU;
                }
                let sector_pos = angle / FRAC_PI_3;
                let s0 = (sector_pos.floor() as usize) % 6;
                let s1 = (s0 + 1) % 6;
                let frac = sector_pos - sector_pos.floor();
                // Cosine-smooth blend between adjacent 60-degree sectors
                let blend = 0.5 - 0.5 * (std::f64::consts::PI * frac).cos();
                let d_theta =
                    (self.hue_shift_rad[s0] * (1.0 - blend) + self.hue_shift_rad[s1] * blend)
                        * ramp;
                let d_sat = 1.0
                    + ((self.hue_sat_gain[s0] * (1.0 - blend) + self.hue_sat_gain[s1] * blend)
                        - 1.0)
                        * ramp;
                let (sin_t, cos_t) = d_theta.sin_cos();
                let ra = a2 * cos_t - b2 * sin_t;
                let rb = a2 * sin_t + b2 * cos_t;
                a2 = ra * d_sat;
                b2 = rb * d_sat;
            }
        }

        // 3-zone split-toning shift (attenuate gently only in extreme HDR > 1.05)
        let hdr_fade = 1.0 - smoothstep(1.02, 1.25, l_prime);
        let tint_a = (w_sh * self.shadow_tint[0]
            + w_mid * self.midtone_tint[0]
            + w_hi * self.highlight_tint[0])
            * hdr_fade;
        let tint_b = (w_sh * self.shadow_tint[1]
            + w_mid * self.midtone_tint[1]
            + w_hi * self.highlight_tint[1])
            * hdr_fade;
        let a_prime = a2 + tint_a;
        let b_prime = b2 + tint_b;

        let s = self.strength;
        let out_lab = [
            l + (l_prime - l) * s,
            a + (a_prime - a) * s,
            b + (b_prime - b) * s,
        ];
        oklab_to_linear_rec2020_gamut_safe(out_lab)
    }
}

#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn eval_reference_grade_pixel(rgb_2020: [f64; 3], params: &ReferenceGradeParams) -> [f64; 3] {
    if !params.is_effective() {
        return rgb_2020;
    }
    let prepared = PreparedGrade::from_params(params);
    prepared.eval_pixel(rgb_2020)
}

pub fn apply_reference_grade_in_place(img: &mut ImageBuf, params: &ReferenceGradeParams) {
    if !params.is_effective() {
        return;
    }
    let prepared = PreparedGrade::from_params(params);
    img.data.par_chunks_mut(3).for_each(|px| {
        let rgb = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
        let graded = prepared.eval_pixel(rgb);
        px[0] = from_f64(graded[0]);
        px[1] = from_f64(graded[1]);
        px[2] = from_f64(graded[2]);
    });
}

pub fn apply_reference_grade(img: &ImageBuf, params: &ReferenceGradeParams) -> ImageBuf {
    let mut out = img.clone();
    apply_reference_grade_in_place(&mut out, params);
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use spektrafilm_lut::{Lut3D, LutColorSpace};
    use spektrafilm_math::precision::{from_f64, to_f64};

    use super::*;
    use crate::engine::StudioEngine;
    use crate::lut_bake::bake_lumix_lut;
    use crate::recipe::{ExportBackend, StudioRecipe};
    use crate::store::UserStore;
    use crate::tiled::render_image_tiled;

    fn repo_data_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data")
    }

    fn make_gradient_img(w: u32, h: u32) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let u = x as f64 / (w.saturating_sub(1).max(1)) as f64;
                let v = y as f64 / (h.saturating_sub(1).max(1)) as f64;
                let r = (0.04 + 0.72 * u).powf(1.4);
                let g = (0.05 + 0.68 * v).powf(1.4);
                let b = (0.06 + 0.62 * (1.0 - 0.5 * (u + v))).powf(1.4);
                img.set(x, y, [from_f64(r), from_f64(g), from_f64(b)]);
            }
        }
        img
    }

    fn sample_warm_lifted_grade() -> ReferenceGradeParams {
        ReferenceGradeParams {
            active: true,
            strength: 0.75,
            reference_name: "reala_100_test.jpg".to_string(),
            luma_knots: [0.05, 0.16, 0.28, 0.40, 0.52, 0.64, 0.76, 0.87, 0.96],
            shadow_tint: [-0.012, -0.015],
            midtone_tint: [0.014, 0.022],
            highlight_tint: [0.018, 0.028],
            chroma_matrix: [[1.08, -0.05], [0.04, 1.06]],
            sat_shadow: 0.85,
            sat_mid: 1.08,
            sat_highlight: 0.82,
            hue_shift_rad: [0.06, -0.05, 0.08, -0.04, 0.0, 0.0],
            hue_sat_gain: [1.05, 1.10, 0.94, 1.02, 1.0, 1.0],
        }
    }

    #[test]
    fn test_grade_identity_and_zero_strength_passthrough() {
        let img = make_gradient_img(24, 16);

        let mut id = ReferenceGradeParams::default();
        id.active = true;
        id.strength = 1.0;
        let out_id = apply_reference_grade(&img, &id);
        let mut max_diff = 0.0_f64;
        for (a, b) in img.data.iter().zip(out_id.data.iter()) {
            max_diff = max_diff.max((to_f64(*a) - to_f64(*b)).abs());
        }
        assert!(max_diff < 1e-5, "identity grade drifted: {max_diff}");

        let mut zero_strength = sample_warm_lifted_grade();
        zero_strength.strength = 0.0;
        let out_zero = apply_reference_grade(&img, &zero_strength);
        assert_eq!(out_zero.data, img.data);

        let mut inactive = sample_warm_lifted_grade();
        inactive.active = false;
        let out_off = apply_reference_grade(&img, &inactive);
        assert_eq!(out_off.data, img.data);

        // Backwards compatibility with v1.0 JSON without reference_grade
        let v1_json = r#"{"schema_version":1,"name":"Legacy","film_profile":"kodak_portra_400"}"#;
        let parsed = StudioRecipe::from_json_str(v1_json).expect("v1.0 recipe should deserialize");
        assert!(!parsed.reference_grade.active);
        assert!(StudioRecipe::neutral_original().is_pure_passthrough());
    }

    #[test]
    fn test_grade_sanitizes_nan_and_non_monotonic_knots() {
        let bad = ReferenceGradeParams {
            active: true,
            strength: f32::NAN,
            reference_name: "corrupt".to_string(),
            luma_knots: [0.9, 0.8, f32::NAN, 0.5, f32::INFINITY, 0.3, -1.0, 2.0, 0.1],
            shadow_tint: [f32::NAN, f32::NEG_INFINITY],
            midtone_tint: [5.0, -5.0],
            highlight_tint: [0.5, f32::NAN],
            chroma_matrix: [[f32::NAN, 99.0], [-99.0, f32::INFINITY]],
            sat_shadow: f32::NAN,
            sat_mid: 100.0,
            sat_highlight: -5.0,
            hue_shift_rad: [f32::NAN, 10.0, -10.0, 0.0, f32::INFINITY, 0.0],
            hue_sat_gain: [f32::NAN, 10.0, -2.0, 1.0, 0.0, 1.0],
        };

        let mut sane = bad.sanitized();
        sane.strength = 1.0; // test sanitized curve with full active strength
        let mut prev_luma = -1.0_f64;
        for i in 0..=16 {
            let v = (i as f64 / 16.0).powf(2.2);
            let out = eval_reference_grade_pixel([v, v, v], &sane);
            assert!(
                out.iter().all(|c| c.is_finite() && *c >= 0.0),
                "non-finite/negative output at gray {i}: {out:?}"
            );
            let luma = 0.2627 * out[0] + 0.6780 * out[1] + 0.0593 * out[2];
            assert!(
                luma + 1e-4 >= prev_luma,
                "gray ramp inverted at step {i}: {luma} < {prev_luma}"
            );
            prev_luma = luma;
        }
    }

    #[test]
    fn test_grade_sanitized_prevents_negative_diagonal_chroma_inversion() {
        let mut hostile = ReferenceGradeParams::default();
        hostile.active = true;
        hostile.strength = 1.0;
        hostile.chroma_matrix = [[-1.5, 0.0], [0.0, -1.5]];
        let sane = hostile.sanitized();
        assert!(
            sane.chroma_matrix[0][0] >= 0.0 && sane.chroma_matrix[1][1] >= 0.0,
            "negative chroma_matrix diagonal survived sanitized(): {:?}",
            sane.chroma_matrix
        );
        // Green input must never invert into magenta (positive OKLab a)
        let green = [0.08, 0.36, 0.07];
        let out = eval_reference_grade_pixel(green, &sane);
        let out_lab = linear_rec2020_to_oklab(out);
        assert!(
            out_lab[1] <= 0.01,
            "green pixel inverted into magenta under hostile chroma_matrix: {out_lab:?}"
        );
    }

    #[test]
    fn test_reference_grade_tiled_matches_full_frame_and_bakes_into_lut() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine init");
        let tmp = std::env::temp_dir().join(format!("lm_ref_grade_t1_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let mut recipe = StudioRecipe::neutral_original();
        recipe.reference_grade = sample_warm_lifted_grade();
        assert!(!recipe.is_pure_passthrough());

        let img = make_gradient_img(96, 64);
        let full = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .expect("full render");
        let tiled = render_image_tiled(
            &engine,
            &img,
            &recipe,
            &store,
            32,
            8,
            Some(ExportBackend::CpuF64),
            None,
            None,
        )
        .expect("tiled render");

        let mut max_diff = 0.0_f64;
        for (a, b) in full.linear_rec2020.data.iter().zip(tiled.linear_rec2020.data.iter()) {
            max_diff = max_diff.max((to_f64(*a) - to_f64(*b)).abs());
        }
        assert!(
            max_diff < 1e-4,
            "tiled vs full-frame mismatch with reference_grade: {max_diff}"
        );

        let lut_path = tmp.join("ref_grade_17.cube");
        bake_lumix_lut(&engine, &recipe, &store, LutColorSpace::Srgb, 17, &lut_path)
            .expect("bake_lumix_lut");
        let lut = Lut3D::from_file(&lut_path).expect("parse baked cube");
        let mid = lut.sample_tetrahedral([0.5, 0.5, 0.5]);
        let delta = ((mid[0] - 0.5).abs())
            .max((mid[1] - 0.5).abs())
            .max((mid[2] - 0.5).abs());
        assert!(
            delta > 0.02,
            "baked LUT did not capture reference_grade color shift at midgray: {mid:?}"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
