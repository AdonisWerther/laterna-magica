//! Spectral illuminant resolver supporting D50, D55, D65, T (incandescent),
//! K75P (Kinoton xenon cinema projector), TH-KG3 (enlarger lamp), and Planckian
//! blackbodies `BB<temperature>` (e.g. `BB3200`, `BB3100`).

use std::borrow::Cow;

use spektrafilm_math::spectral::{self, N_WAVELENGTHS};

use crate::enlarger;

fn parse_blackbody_temp(name: &str) -> Option<f64> {
    name.strip_prefix("BB")
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|t| t.is_finite() && *t > 100.0 && *t < 100_000.0)
}

fn blackbody_spectrum_f64(temperature: f64) -> Vec<f64> {
    const C1: f64 = 3.741771e-16;
    const C2: f64 = 1.4388e-2;
    let values: Vec<f64> = (0..N_WAVELENGTHS)
        .map(|i| {
            let wl = (spectral::WAVELENGTH_MIN as f64
                + i as f64 * spectral::WAVELENGTH_STEP as f64)
                * 1e-9;
            let denom = (C2 / (wl * temperature)).exp_m1();
            (C1 * wl.powf(-5.0) / std::f64::consts::PI) / denom
        })
        .collect();
    let mean = values.iter().sum::<f64>() / N_WAVELENGTHS as f64;
    if mean > 0.0 {
        values.into_iter().map(|v| v / mean).collect()
    } else {
        vec![1.0; N_WAVELENGTHS]
    }
}

pub fn select_illuminant_f32(name: &str, fallback_d50: bool) -> Cow<'static, [f32]> {
    match name {
        "D50" => Cow::Borrowed(&spectral::ILLUMINANT_D50[..]),
        "D55" => Cow::Borrowed(&spectral::ILLUMINANT_D55[..]),
        "D65" => Cow::Borrowed(&spectral::ILLUMINANT_D65[..]),
        "T" => Cow::Borrowed(&spectral::ILLUMINANT_T[..]),
        "K75P" => Cow::Borrowed(&spectral::ILLUMINANT_K75P[..]),
        "TH-KG3" | "TH-KG3-L" => Cow::Borrowed(&enlarger::ILLUMINANT_TH_KG3[..]),
        other => {
            if let Some(temp) = parse_blackbody_temp(other) {
                Cow::Owned(
                    blackbody_spectrum_f64(temp)
                        .into_iter()
                        .map(|v| v as f32)
                        .collect(),
                )
            } else if fallback_d50 {
                Cow::Borrowed(&spectral::ILLUMINANT_D50[..])
            } else {
                Cow::Borrowed(&spectral::ILLUMINANT_D55[..])
            }
        }
    }
}

pub fn select_illuminant_f64(name: &str, fallback_d50: bool) -> Cow<'static, [f64]> {
    match name {
        "D50" => Cow::Borrowed(&spectral::ILLUMINANT_D50_F64[..]),
        "D55" => Cow::Borrowed(&spectral::ILLUMINANT_D55_F64[..]),
        "D65" => Cow::Borrowed(&spectral::ILLUMINANT_D65_F64[..]),
        "T" => Cow::Borrowed(&spectral::ILLUMINANT_T_F64[..]),
        "K75P" => Cow::Borrowed(&spectral::ILLUMINANT_K75P_F64[..]),
        "TH-KG3" | "TH-KG3-L" => Cow::Borrowed(&enlarger::ILLUMINANT_TH_KG3_F64[..]),
        other => {
            if let Some(temp) = parse_blackbody_temp(other) {
                Cow::Owned(blackbody_spectrum_f64(temp))
            } else if fallback_d50 {
                Cow::Borrowed(&spectral::ILLUMINANT_D50_F64[..])
            } else {
                Cow::Borrowed(&spectral::ILLUMINANT_D55_F64[..])
            }
        }
    }
}
