use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::Lut3D;

/// Sanitize a LUT base filename to Panasonic Lumix S9 / LUMIX Lab requirements:
/// half-width ASCII alphanumeric + `_` and `-`, maximum 95 characters.
pub fn sanitize_lumix_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(95));
    let mut prev_underscore = false;

    for ch in raw.chars() {
        let mapped = match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' => {
                prev_underscore = false;
                Some(ch)
            }
            '_' | ' ' | '.' => {
                if prev_underscore || out.is_empty() {
                    None
                } else {
                    prev_underscore = true;
                    Some('_')
                }
            }
            _ => None,
        };
        if let Some(c) = mapped {
            if out.len() >= 95 {
                break;
            }
            out.push(c);
        }
    }

    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "spektrafilm_lut".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Write a Panasonic Lumix-strict `.cube` 3D LUT file matching upstream `formats/lumix.py`:
/// `TITLE`, `#LUMIXPHOTOSTYLE <TAG>`, `LUT_3D_SIZE`, `DOMAIN_MIN`, `DOMAIN_MAX`, blank line, 6-decimal RGB rows.
pub fn write_lumix_cube(lut: &Lut3D, photostyle_tag: Option<&str>, path: &Path) -> Result<()> {
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in Lumix 3D .cube format");
    }

    let mut buf = String::with_capacity(lut.table.len() * 30 + 256);
    if let Some(title) = &lut.title {
        let clean_title = title.replace('"', "'");
        let _ = writeln!(buf, "TITLE \"{clean_title}\"");
    }
    if let Some(tag) = photostyle_tag {
        let clean_tag = tag.trim();
        if !clean_tag.is_empty() {
            let _ = writeln!(buf, "#LUMIXPHOTOSTYLE {clean_tag}");
        }
    }
    let _ = writeln!(buf, "LUT_3D_SIZE {}", lut.size);
    let _ = writeln!(
        buf,
        "DOMAIN_MIN {:.6} {:.6} {:.6}",
        lut.domain_min[0], lut.domain_min[1], lut.domain_min[2]
    );
    let _ = writeln!(
        buf,
        "DOMAIN_MAX {:.6} {:.6} {:.6}",
        lut.domain_max[0], lut.domain_max[1], lut.domain_max[2]
    );
    buf.push('\n');

    for &[r, g, b] in &lut.table {
        let _ = writeln!(
            buf,
            "{:.6} {:.6} {:.6}",
            r.clamp(0.0, 1.0),
            g.clamp(0.0, 1.0),
            b.clamp(0.0, 1.0)
        );
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .with_context(|| format!("failed to write Lumix .cube file {}", path.display()))?;
    Ok(())
}
