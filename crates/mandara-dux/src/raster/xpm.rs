//! XPM3 pixmap parsing: the C array-of-strings format many older icon themes
//! ship.

use std::collections::HashMap;

use image::RgbaImage;

use crate::error::{DuxError, Result};

use super::{MAX_DECODE_PIXELS, MAX_RASTER_SIDE, encode_png};

fn named_color(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" => [0, 255, 255],
        "magenta" => [255, 0, 255],
        "gray" | "grey" => [190, 190, 190],
        _ => return None,
    })
}

/// The `"…"` strings of an XPM file, comments skipped.
fn xpm_strings(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let n = data.len();
    let mut i = 0;
    while i < n {
        if i + 1 < n && data[i] == b'/' && data[i + 1] == b'*' {
            let end = (i + 2..n.saturating_sub(1)).find(|&j| data[j] == b'*' && data[j + 1] == b'/');
            match end {
                Some(end) => i = end + 2,
                None => i = n,
            }
        } else if data[i] == b'"' {
            let mut end = i + 1;
            let mut buf = Vec::new();
            while end < n && data[end] != b'"' {
                if data[end] == b'\\' && end + 1 < n {
                    end += 1;
                }
                buf.push(data[end]);
                end += 1;
            }
            out.push(buf);
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn xpm_color(spec: &str) -> Result<[u8; 4]> {
    let name = spec.trim();
    if name.eq_ignore_ascii_case("none") {
        return Ok([0, 0, 0, 0]);
    }
    if let Some(digits) = name.strip_prefix('#') {
        if matches!(digits.len(), 3 | 6 | 12) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            let step = digits.len() / 3;
            let mut rgba = [0u8; 4];
            for i in 0..3 {
                let c = &digits[i * step..(i + 1) * step];
                let pair = format!("{c}{c}");
                rgba[i] = u8::from_str_radix(&pair[..2], 16).map_err(|_| DuxError::skip("xpm-color"))?;
            }
            rgba[3] = 255;
            return Ok(rgba);
        }
        return Err(DuxError::skip("xpm-color"));
    }
    let lowered: String = name.to_lowercase().chars().filter(|c| *c != ' ').collect();
    if let Some(pct) = lowered.strip_prefix("gray").or_else(|| lowered.strip_prefix("grey"))
        && (1..=3).contains(&pct.len())
        && pct.bytes().all(|b| b.is_ascii_digit())
        && let Ok(pct) = pct.parse::<u32>()
        && pct <= 100
    {
        let level = (f64::from(pct) * 255.0 / 100.0).round_ties_even() as u8;
        return Ok([level, level, level, 255]);
    }
    if let Some(rgb) = named_color(&lowered) {
        return Ok([rgb[0], rgb[1], rgb[2], 255]);
    }
    Err(DuxError::skip("xpm-color"))
}

/// The width and height of an XPM3 header string.
pub fn xpm_size(data: &[u8]) -> Result<(usize, usize)> {
    let strs = xpm_strings(data);
    let Some(first) = strs.first() else {
        return Err(DuxError::skip("bad-xpm"));
    };
    let text = String::from_utf8_lossy(first);
    let fields: Vec<&str> = text.split_whitespace().collect();
    if fields.len() < 2 {
        return Err(DuxError::skip("bad-xpm"));
    }
    let width = fields[0].parse().map_err(|_| DuxError::skip("bad-xpm"))?;
    let height = fields[1].parse().map_err(|_| DuxError::skip("bad-xpm"))?;
    Ok((width, height))
}

/// Decodes an XPM3 pixmap into straight 8-bit RGBA.
pub fn xpm_rgba(data: &[u8]) -> Result<(usize, usize, Vec<u8>)> {
    let strs = xpm_strings(data);
    let Some(first) = strs.first() else {
        return Err(DuxError::skip("bad-xpm"));
    };
    let text = String::from_utf8_lossy(first);
    let fields: Vec<&str> = text.split_whitespace().collect();
    if fields.len() < 4 {
        return Err(DuxError::skip("bad-xpm"));
    }
    let parse = |i: usize| -> Result<i64> { fields[i].parse().map_err(|_| DuxError::skip("bad-xpm")) };
    let width = parse(0)?;
    let height = parse(1)?;
    let colors = parse(2)?;
    let cpp = parse(3)?;
    if width <= 0 || width > i64::from(MAX_RASTER_SIDE) || height <= 0 || height > i64::from(MAX_RASTER_SIDE) || !(1..=4).contains(&cpp) || colors <= 0 {
        return Err(DuxError::skip("bad-xpm"));
    }
    if (strs.len() as i64) < 1 + colors + height {
        return Err(DuxError::skip("bad-xpm"));
    }
    let (width, height, cpp) = (width as usize, height as usize, cpp as usize);

    let mut table: HashMap<Vec<u8>, [u8; 4]> = HashMap::with_capacity(colors as usize);
    for line in &strs[1..1 + colors as usize] {
        let (key, rest) = if line.len() >= cpp { (line[..cpp].to_vec(), &line[cpp..]) } else { (line.clone(), &[][..]) };
        let mut values: HashMap<String, String> = HashMap::new();
        let mut current = String::new();
        let rest_text = String::from_utf8_lossy(rest);
        for word in rest_text.split_whitespace() {
            if matches!(word, "c" | "m" | "g" | "g4" | "s") && (current.is_empty() || values.get(&current).is_some_and(|v| !v.is_empty())) {
                current = word.to_string();
            } else if !current.is_empty() {
                match values.get_mut(&current) {
                    Some(prev) if !prev.is_empty() => {
                        prev.push(' ');
                        prev.push_str(word);
                    }
                    Some(prev) => *prev = word.to_string(),
                    None => {
                        values.insert(current.clone(), word.to_string());
                    }
                }
            }
        }
        let spec = ["c", "g", "m"].iter().find_map(|key| values.get(*key).filter(|s| !s.is_empty())).ok_or_else(|| DuxError::skip("bad-xpm"))?;
        table.insert(key, xpm_color(spec)?);
    }

    let mut rgba = Vec::with_capacity(width * height * 4);
    for line in &strs[1 + colors as usize..1 + colors as usize + height] {
        if line.len() < width * cpp {
            return Err(DuxError::skip("bad-xpm"));
        }
        for x in (0..width * cpp).step_by(cpp) {
            let Some(px) = table.get(&line[x..x + cpp]) else {
                return Err(DuxError::skip("bad-xpm"));
            };
            rgba.extend_from_slice(px);
        }
    }
    Ok((width, height, rgba))
}

/// Decodes an XPM3 pixmap and re-encodes it as an 8-bit RGBA PNG.
pub fn xpm_to_png(data: &[u8]) -> Result<(Vec<u8>, usize, usize)> {
    let (w, h, rgba) = xpm_rgba(data)?;
    let png = encode_png(w as u32, h as u32, &rgba)?;
    Ok((png, w, h))
}

/// Decodes an XPM3 pixmap into an RGBA image, enforcing
/// [`MAX_DECODE_PIXELS`].
pub fn decode_xpm(data: &[u8]) -> Result<RgbaImage> {
    let (w, h, rgba) = xpm_rgba(data)?;
    if (w as u64) * (h as u64) > MAX_DECODE_PIXELS {
        return Err(DuxError::skip("bad-image-size"));
    }
    RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or_else(|| DuxError::skip("bad-xpm"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &[u8] = br#"/* XPM */
static char *folder[] = {
"4 2 3 1",
"  c None",
". c #FFCC00",
"+ c grey50",
" .+ ",
"...."
};
"#;

    #[test]
    fn parses_header_and_pixels() {
        assert_eq!(xpm_size(FOLDER).unwrap(), (4, 2));
        let (w, h, rgba) = xpm_rgba(FOLDER).unwrap();
        assert_eq!((w, h), (4, 2));
        assert_eq!(&rgba[..4], &[0, 0, 0, 0]);
        assert_eq!(&rgba[4..8], &[255, 204, 0, 255]);
        assert_eq!(rgba[8..12], [128, 128, 128, 255]);
        let image = decode_xpm(FOLDER).unwrap();
        assert_eq!(image.dimensions(), (4, 2));
    }

    #[test]
    fn rejects_broken_pixmaps() {
        assert!(xpm_size(b"/* XPM */").is_err());
        let short = br#"/* XPM */
static char *x[] = {
"2 2 1 1",
"a c #000000",
"aa"
};
"#;
        assert!(xpm_rgba(short).is_err());
    }
}
