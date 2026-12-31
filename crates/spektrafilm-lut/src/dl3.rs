use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::Lut3D;

/// Parse an Autodesk/Lustre `.3dl` 3D LUT file (typically 17x17x17 or 33x33x33, blue-fastest order, 12-bit ints `[0..4095]`).
pub fn parse_3dl_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entries: Vec<[f32; 3]> = Vec::new();
    let mut max_val: f32 = 0.0;
    let mut shaper_seen = false;
    let mut title: Option<String> = None;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            if title.is_none() {
                let t = line.trim_start_matches('#').trim();
                if !t.is_empty() {
                    title = Some(t.to_string());
                }
            }
            continue;
        }
        let nums: Vec<f32> = line
            .split_whitespace()
            .filter_map(|t| t.parse::<f32>().ok())
            .collect();
        if nums.is_empty() {
            continue;
        }
        // First non-comment multi-value line with > 3 numbers is the 1D mesh/shaper header (e.g. `0 64 128 ... 1023`).
        if !shaper_seen && nums.len() > 3 {
            shaper_seen = true;
            continue;
        }
        if nums.len() == 3 {
            max_val = max_val.max(nums[0]).max(nums[1]).max(nums[2]);
            entries.push([nums[0], nums[1], nums[2]]);
        }
    }

    if entries.is_empty() {
        bail!("no RGB triples found in .3dl file");
    }

    let size = (entries.len() as f64).cbrt().round() as usize;
    if size < 2 || size * size * size != entries.len() {
        bail!(
            ".3dl entry count {} is not a perfect cube (>= 8)",
            entries.len()
        );
    }

    let scale = if max_val > 1.5 {
        if max_val > 1024.0 {
            1.0 / 4095.0
        } else {
            1.0 / 1023.0
        }
    } else {
        1.0
    };

    // Reorder Autodesk .3dl (r outer, g mid, b inner) -> Lut3D (r inner, g mid, b outer)
    let mut table = vec![[0.0f32; 3]; entries.len()];
    let mut k = 0usize;
    for r in 0..size {
        for g in 0..size {
            for b in 0..size {
                let [rv, gv, bv] = entries[k];
                table[r + size * (g + size * b)] = [rv * scale, gv * scale, bv * scale];
                k += 1;
            }
        }
    }

    let lut = Lut3D {
        title,
        size,
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        photostyle: None,
        table,
        is_1d: false,
    };
    lut.validate()?;
    Ok(lut)
}

/// Write a `Lut3D` as Autodesk/Lustre `.3dl` (12-bit `[0..4095]`, blue-fastest order).
pub fn write_3dl(lut: &Lut3D, path: &Path) -> Result<()> {
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in .3dl format");
    }
    let size = lut.size;
    let mut buf = String::with_capacity(lut.table.len() * 20 + 256);
    if let Some(title) = &lut.title {
        let _ = writeln!(buf, "# {title}");
    }
    // 1D mesh header matching 10-bit [0..1023] grid indices
    let denom = (size - 1) as f32;
    let mesh: Vec<String> = (0..size)
        .map(|i| format!("{}", ((i as f32 / denom) * 1023.0).round() as u32))
        .collect();
    let _ = writeln!(buf, "{}", mesh.join(" "));

    for r in 0..size {
        for g in 0..size {
            for b in 0..size {
                let [rv, gv, bv] = lut.table[r + size * (g + size * b)];
                let _ = writeln!(
                    buf,
                    "{} {} {}",
                    (rv.clamp(0.0, 1.0) * 4095.0).round() as u32,
                    (gv.clamp(0.0, 1.0) * 4095.0).round() as u32,
                    (bv.clamp(0.0, 1.0) * 4095.0).round() as u32,
                );
            }
        }
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .with_context(|| format!("failed to write .3dl file {}", path.display()))?;
    Ok(())
}
