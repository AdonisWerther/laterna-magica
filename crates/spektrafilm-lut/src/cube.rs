use anyhow::{Result, bail};

use crate::{LumixPhotoStyle, Lut3D};

/// Parse an Adobe `.cube` file (1D or 3D) tolerating UTF-8 BOM, CRLF, comments, and `#LUMIXPHOTOSTYLE`.
pub fn parse_cube_str(text: &str) -> Result<Lut3D> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut title: Option<String> = None;
    let mut photostyle: Option<LumixPhotoStyle> = None;
    let mut size_3d: Option<usize> = None;
    let mut size_1d: Option<usize> = None;
    let mut domain_min = [0.0_f32, 0.0, 0.0];
    let mut domain_max = [1.0_f32, 1.0, 1.0];
    let mut table: Vec<[f32; 3]> = Vec::new();

    for (line_idx, raw_line) in cleaned.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            let trimmed = comment.trim();
            if let Some(rest) = trimmed
                .strip_prefix("LUMIXPHOTOSTYLE")
                .or_else(|| trimmed.strip_prefix("lumixphotostyle"))
            {
                let tag = rest.trim().trim_matches('"');
                if !tag.is_empty() {
                    photostyle = Some(LumixPhotoStyle::from_tag(tag));
                }
            }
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
                let n: usize = parts
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("line {}: missing LUT_3D_SIZE value", line_idx + 1))?
                    .parse()?;
                if !(2..=129).contains(&n) {
                    bail!("line {}: unsupported LUT_3D_SIZE {n}", line_idx + 1);
                }
                size_3d = Some(n);
                table.reserve(n * n * n);
            }
            "LUT_1D_SIZE" => {
                let n: usize = parts
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("line {}: missing LUT_1D_SIZE value", line_idx + 1))?
                    .parse()?;
                if !(2..=65536).contains(&n) {
                    bail!("line {}: unsupported LUT_1D_SIZE {n}", line_idx + 1);
                }
                size_1d = Some(n);
                table.reserve(n);
            }
            "DOMAIN_MIN" => {
                domain_min = parse_triple_from_iter(parts, line_idx + 1)?;
            }
            "DOMAIN_MAX" => {
                domain_max = parse_triple_from_iter(parts, line_idx + 1)?;
            }
            "LUT_3D_INPUT_RANGE" | "LUT_1D_INPUT_RANGE" => {
                if let (Some(lo), Some(hi)) = (parts.next(), parts.next()) {
                    let lo_v: f32 = lo.parse()?;
                    let hi_v: f32 = hi.parse()?;
                    domain_min = [lo_v, lo_v, lo_v];
                    domain_max = [hi_v, hi_v, hi_v];
                }
            }
            _ => {
                // Data row: r g b
                if let Ok(r) = first.parse::<f32>() {
                    let g: f32 = parts
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("line {}: missing G value", line_idx + 1))?
                        .parse()?;
                    let b: f32 = parts
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("line {}: missing B value", line_idx + 1))?
                        .parse()?;
                    table.push([r, g, b]);
                }
            }
        }
    }

    let (size, is_1d) = match (size_3d, size_1d) {
        (Some(n), _) => (n, false),
        (None, Some(n)) => (n, true),
        (None, None) => bail!("missing LUT_3D_SIZE or LUT_1D_SIZE in .cube file"),
    };

    let lut = Lut3D {
        title,
        size,
        domain_min,
        domain_max,
        photostyle,
        table,
        is_1d,
    };
    lut.validate()?;
    Ok(lut)
}

fn parse_triple_from_iter<'a>(
    mut parts: impl Iterator<Item = &'a str>,
    line_num: usize,
) -> Result<[f32; 3]> {
    let a: f32 = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("line {line_num}: expected 3 floats"))?
        .parse()?;
    let b: f32 = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("line {line_num}: expected 3 floats"))?
        .parse()?;
    let c: f32 = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("line {line_num}: expected 3 floats"))?
        .parse()?;
    Ok([a, b, c])
}
