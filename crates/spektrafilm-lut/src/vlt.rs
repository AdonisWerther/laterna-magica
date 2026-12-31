use std::path::Path;

use anyhow::{Result, bail};

use crate::{LumixPhotoStyle, Lut3D};

/// Parse a Panasonic `.vlt` 3D LUT file (typically 17x17x17 with 12-bit integer `[0..4095]` or float `[0..1]` entries).
pub fn parse_vlt_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut title: Option<String> = None;
    let mut size: usize = 17;
    let mut domain_min = [0.0_f32; 3];
    let mut domain_max = [1.0_f32; 3];
    let mut raw_entries: Vec<[f32; 3]> = Vec::with_capacity(17 * 17 * 17);
    let mut max_val: f32 = 0.0;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.eq_ignore_ascii_case("VLT") {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        match first.to_ascii_uppercase().as_str() {
            "TITLE" => {
                let rest = line[first.len()..].trim();
                title = Some(rest.trim_matches('"').to_string());
            }
            "LUT_3D_SIZE" => {
                if let Some(n_str) = parts.next() {
                    size = n_str.parse()?;
                }
            }
            "LUT_3D_INPUT_RANGE" => {
                if let (Some(lo), Some(hi)) = (parts.next(), parts.next()) {
                    let lo_v: f32 = lo.parse()?;
                    let hi_v: f32 = hi.parse()?;
                    domain_min = [lo_v, lo_v, lo_v];
                    domain_max = [hi_v, hi_v, hi_v];
                }
            }
            "DOMAIN_MIN" => {
                if let (Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next()) {
                    domain_min = [a.parse()?, b.parse()?, c.parse()?];
                }
            }
            "DOMAIN_MAX" => {
                if let (Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next()) {
                    domain_max = [a.parse()?, b.parse()?, c.parse()?];
                }
            }
            _ => {
                if let (Ok(r), Some(g_s), Some(b_s)) = (first.parse::<f32>(), parts.next(), parts.next()) {
                    if let (Ok(g), Ok(b)) = (g_s.parse::<f32>(), b_s.parse::<f32>()) {
                        max_val = max_val.max(r).max(g).max(b);
                        raw_entries.push([r, g, b]);
                    }
                }
            }
        }
    }

    if raw_entries.is_empty() {
        bail!("no RGB data entries found in .vlt file");
    }

    // Panasonic .vlt typically stores 12-bit integers [0..4095] (or occasionally 10-bit [0..1023] / floats [0..1]).
    let scale: f32 = if max_val > 1.5 {
        if max_val > 1024.0 {
            1.0 / 4095.0
        } else {
            1.0 / 1023.0
        }
    } else {
        1.0
    };

    let table: Vec<[f32; 3]> = if (scale - 1.0).abs() > f32::EPSILON {
        raw_entries
            .into_iter()
            .map(|[r, g, b]| [r * scale, g * scale, b * scale])
            .collect()
    } else {
        raw_entries
    };

    let lut = Lut3D {
        title,
        size,
        domain_min,
        domain_max,
        photostyle: Some(LumixPhotoStyle::VLog),
        table,
        is_1d: false,
    };
    lut.validate()?;
    Ok(lut)
}

/// Write a `Lut3D` as a Panasonic `.vlt` 3D LUT file (12-bit integer entries `[0..4095]`).
pub fn write_vlt(lut: &Lut3D, path: &Path) -> Result<()> {
    use std::fmt::Write as _;
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in .vlt format");
    }
    let mut buf = String::with_capacity(lut.table.len() * 18 + 256);
    let _ = writeln!(buf, "VLT");
    if let Some(title) = &lut.title {
        let _ = writeln!(buf, "TITLE \"{}\"", title.replace('"', "'"));
    }
    let _ = writeln!(buf, "LUT_3D_SIZE {}", lut.size);
    let _ = writeln!(
        buf,
        "LUT_3D_INPUT_RANGE {:.6} {:.6}",
        lut.domain_min[0], lut.domain_max[0]
    );
    buf.push('\n');
    for &[r, g, b] in &lut.table {
        let _ = writeln!(
            buf,
            "{} {} {}",
            (r.clamp(0.0, 1.0) * 4095.0).round() as u32,
            (g.clamp(0.0, 1.0) * 4095.0).round() as u32,
            (b.clamp(0.0, 1.0) * 4095.0).round() as u32,
        );
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .map_err(|e| anyhow::anyhow!("failed to write .vlt file {}: {e}", path.display()))?;
    Ok(())
}
