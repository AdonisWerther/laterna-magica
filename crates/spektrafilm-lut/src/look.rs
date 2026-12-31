use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::Lut3D;

/// Parse an Adobe/IRIDAS `.look` XML LUT file (`<LUT><data>...</data></LUT>`).
/// Supports embedded ASCII float triplets inside `<data>` or `<Table>` (or falls back to raw cube text).
pub fn parse_look_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !cleaned.contains('<') {
        return crate::cube::parse_cube_str(cleaned);
    }

    let extract_tag = |tag: &str| -> Option<String> {
        let open = format!("<{tag}");
        let close = format!("</{tag}>");
        let start_idx = cleaned.find(&open)?;
        let gt = cleaned[start_idx..].find('>')? + start_idx + 1;
        let end_idx = cleaned[gt..].find(&close)? + gt;
        Some(cleaned[gt..end_idx].trim().to_string())
    };

    let title = extract_tag("name").or_else(|| extract_tag("title"));
    let size_opt = extract_tag("size")
        .and_then(|s| s.split_whitespace().next().and_then(|n| n.parse::<usize>().ok()));
    let raw_data = extract_tag("data")
        .or_else(|| extract_tag("Table"))
        .or_else(|| extract_tag("Array"))
        .ok_or_else(|| anyhow::anyhow!("no <data>/<Table> LUT payload found in .look XML"))?;

    // Check hex-encoded IRIDAS float32 blobs (common in Premiere/SpeedGrade .look files) vs ASCII floats
    let mut table: Vec<[f32; 3]> = Vec::new();
    let trimmed = raw_data.replace('"', "").replace('\n', " ").replace('\r', " ");
    let is_ascii_triplets = trimmed
        .split_whitespace()
        .take(6)
        .all(|tok| tok.parse::<f32>().is_ok())
        && trimmed.split_whitespace().count() >= 24;

    if is_ascii_triplets {
        let nums: Vec<f32> = trimmed
            .split_whitespace()
            .filter_map(|t| t.parse::<f32>().ok())
            .collect();
        for chunk in nums.chunks_exact(3) {
            table.push([chunk[0], chunk[1], chunk[2]]);
        }
    } else {
        // Pure hex stream (little-endian f32 triples)
        let hex: String = raw_data.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() < 24 || hex.len() % 24 != 0 {
            bail!("unsupported .look binary/text <data> format ({} hex chars)", hex.len());
        }
        for i in (0..hex.len()).step_by(24) {
            let read_f32 = |off: usize| -> Result<f32> {
                let b0 = u8::from_str_radix(&hex[off..off + 2], 16)?;
                let b1 = u8::from_str_radix(&hex[off + 2..off + 4], 16)?;
                let b2 = u8::from_str_radix(&hex[off + 4..off + 6], 16)?;
                let b3 = u8::from_str_radix(&hex[off + 6..off + 8], 16)?;
                Ok(f32::from_le_bytes([b0, b1, b2, b3]))
            };
            table.push([read_f32(i)?, read_f32(i + 8)?, read_f32(i + 16)?]);
        }
    }

    let size = size_opt.unwrap_or_else(|| (table.len() as f64).cbrt().round() as usize);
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

/// Write a `Lut3D` as an Adobe/IRIDAS `.look` XML file (ASCII float triplets).
pub fn write_look(lut: &Lut3D, path: &Path) -> Result<()> {
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in .look format");
    }
    let title = lut
        .title
        .as_deref()
        .unwrap_or("Laterna Magica LUT")
        .replace('<', "")
        .replace('>', "");
    let mut buf = String::with_capacity(lut.table.len() * 30 + 512);
    let _ = writeln!(buf, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(buf, "<look>");
    let _ = writeln!(buf, "  <name>{title}</name>");
    let _ = writeln!(buf, "  <LUT>");
    let _ = writeln!(buf, "    <size>{}</size>", lut.size);
    let _ = writeln!(buf, "    <data>");
    for &[r, g, b] in &lut.table {
        let _ = writeln!(buf, "{r:.6} {g:.6} {b:.6}");
    }
    let _ = writeln!(buf, "    </data>");
    let _ = writeln!(buf, "  </LUT>");
    let _ = writeln!(buf, "</look>");
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .with_context(|| format!("failed to write .look file {}", path.display()))?;
    Ok(())
}
