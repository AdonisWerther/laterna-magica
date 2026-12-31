use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::Lut3D;

/// Parse a CineSpace `.csp` 3D LUT file (`CSPLUTV100` / `3D`, red-fastest order).
pub fn parse_csp_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = cleaned.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(header) = lines.next() else {
        bail!("empty .csp file");
    };
    if !header.eq_ignore_ascii_case("CSPLUTV100") {
        bail!("invalid .csp header: expected CSPLUTV100, got '{header}'");
    }
    let mode = lines.next().unwrap_or("");
    if !mode.eq_ignore_ascii_case("3D") {
        bail!("unsupported .csp LUT mode '{mode}' (only 3D supported)");
    }

    let mut title: Option<String> = None;
    let mut remaining: Vec<&str> = Vec::new();
    let mut in_meta = false;
    for l in lines {
        if l.eq_ignore_ascii_case("BEGIN METADATA") {
            in_meta = true;
            continue;
        }
        if l.eq_ignore_ascii_case("END METADATA") {
            in_meta = false;
            continue;
        }
        if in_meta {
            if let Some(rest) = l.strip_prefix("TITLE").or_else(|| l.strip_prefix("title")) {
                title = Some(rest.trim().trim_matches('"').to_string());
            }
            continue;
        }
        remaining.push(l);
    }

    // Skip 3 pre-LUT curves (each is: count line, input knots line, output knots line = 3 lines per channel)
    let mut idx = 0usize;
    for _ch in 0..3 {
        if idx >= remaining.len() {
            bail!("truncated .csp pre-LUT section");
        }
        let _count: usize = remaining[idx].parse().unwrap_or(0);
        idx += 3;
    }
    if idx >= remaining.len() {
        bail!("missing .csp 3D dimension line");
    }
    let dims: Vec<usize> = remaining[idx]
        .split_whitespace()
        .filter_map(|t| t.parse::<usize>().ok())
        .collect();
    if dims.len() != 3 || dims[0] != dims[1] || dims[1] != dims[2] {
        bail!("unsupported non-cubic .csp dimensions: {dims:?}");
    }
    let size = dims[0];
    idx += 1;

    let mut table = Vec::with_capacity(size * size * size);
    for l in &remaining[idx..] {
        let vals: Vec<f32> = l
            .split_whitespace()
            .filter_map(|t| t.parse::<f32>().ok())
            .collect();
        if vals.len() == 3 {
            table.push([vals[0], vals[1], vals[2]]);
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

/// Write a `Lut3D` as CineSpace `.csp` (`CSPLUTV100`, 3D, identity pre-LUTs, red-fastest order).
pub fn write_csp(lut: &Lut3D, path: &Path) -> Result<()> {
    lut.validate()?;
    if lut.is_1d {
        bail!("cannot write a 1D LUT in .csp format");
    }
    let size = lut.size;
    let mut buf = String::with_capacity(lut.table.len() * 34 + 256);
    let _ = writeln!(buf, "CSPLUTV100");
    let _ = writeln!(buf, "3D");
    buf.push('\n');
    if let Some(title) = &lut.title {
        let _ = writeln!(buf, "BEGIN METADATA");
        let _ = writeln!(buf, "TITLE \"{}\"", title.replace('"', "'"));
        let _ = writeln!(buf, "END METADATA");
        buf.push('\n');
    }
    for _ in 0..3 {
        let _ = writeln!(buf, "2");
        let _ = writeln!(buf, "0.0 1.0");
        let _ = writeln!(buf, "0.0 1.0");
    }
    buf.push('\n');
    let _ = writeln!(buf, "{size} {size} {size}");
    for &[r, g, b] in &lut.table {
        let _ = writeln!(buf, "{r:.7} {g:.7} {b:.7}");
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, buf)
        .with_context(|| format!("failed to write .csp file {}", path.display()))?;
    Ok(())
}
