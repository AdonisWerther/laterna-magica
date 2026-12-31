use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::Lut3D;

/// Parse an Academy/ASC Common LUT Format (`.clf`) XML file containing a `<LUT3D>` node.
/// Note: CLF stores 3D LUTs in blue-fastest order (`r` outer, `g` mid, `b` inner).
pub fn parse_clf_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    let title = extract_attr(cleaned, "name");

    let lut3d_start = cleaned
        .find("<LUT3D")
        .ok_or_else(|| anyhow::anyhow!("no <LUT3D> element found in .clf file"))?;
    let lut3d_slice = &cleaned[lut3d_start..];
    let array_start = lut3d_slice
        .find("<Array")
        .ok_or_else(|| anyhow::anyhow!("no <Array> element inside <LUT3D> in .clf file"))?;
    let array_slice = &lut3d_slice[array_start..];
    let dim_attr = extract_attr(array_slice, "dim");
    let gt = array_slice
        .find('>')
        .ok_or_else(|| anyhow::anyhow!("malformed <Array> opening tag in .clf"))?;
    let end = array_slice[gt + 1..]
        .find("</Array>")
        .ok_or_else(|| anyhow::anyhow!("missing </Array> closing tag in .clf"))?
        + gt
        + 1;
    let body = &array_slice[gt + 1..end];
    let nums: Vec<f32> = body
        .split_whitespace()
        .filter_map(|t| t.parse::<f32>().ok())
        .collect();
    if nums.is_empty() || nums.len() % 3 != 0 {
        bail!("invalid .clf <Array> float count: {}", nums.len());
    }
    let count = nums.len() / 3;
    let size = dim_attr
        .and_then(|d| d.split_whitespace().next().and_then(|s| s.parse::<usize>().ok()))
        .unwrap_or_else(|| (count as f64).cbrt().round() as usize);
    if size < 2 || size * size * size != count {
        bail!("non-cubic or mismatched .clf LUT3D count {count} vs size {size}");
    }

    // Reorder CLF (r outer, g mid, b inner) -> Lut3D (r inner, g mid, b outer)
    let mut table = vec![[0.0f32; 3]; count];
    let mut k = 0usize;
    for r in 0..size {
        for g in 0..size {
            for b in 0..size {
                table[r + size * (g + size * b)] =
                    [nums[k * 3], nums[k * 3 + 1], nums[k * 3 + 2]];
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

fn extract_attr(xml: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let pos = xml.find(&needle)?;
    let rest = &xml[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Write a `Lut3D` as an Academy/ASC Common LUT Format (`.clf`) XML file (blue-fastest order).
pub fn write_clf(lut: &Lut3D, path: &Path) -> Result<()> {
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in .clf LUT3D format");
    }
    let size = lut.size;
    let title = lut
        .title
        .as_deref()
        .unwrap_or("Laterna Magica LUT")
        .replace('"', "'")
        .replace('<', "")
        .replace('>', "");
    let mut buf = String::with_capacity(lut.table.len() * 30 + 512);
    let _ = writeln!(buf, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        buf,
        "<ProcessList id=\"laterna_magica\" name=\"{title}\" compCLFversion=\"3.0\" xmlns=\"urn:AMPAS:CLF:v3.0\">"
    );
    let _ = writeln!(
        buf,
        "  <LUT3D id=\"lut3d_0\" name=\"{title}\" interpolation=\"tetrahedral\" inBitDepth=\"32f\" outBitDepth=\"32f\">"
    );
    let _ = writeln!(buf, "    <Array dim=\"{size} {size} {size} 3\">");
    for r in 0..size {
        for g in 0..size {
            for b in 0..size {
                let [rv, gv, bv] = lut.table[r + size * (g + size * b)];
                let _ = writeln!(buf, "{rv:.6} {gv:.6} {bv:.6}");
            }
        }
    }
    let _ = writeln!(buf, "    </Array>");
    let _ = writeln!(buf, "  </LUT3D>");
    let _ = writeln!(buf, "</ProcessList>");
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .with_context(|| format!("failed to write .clf file {}", path.display()))?;
    Ok(())
}
