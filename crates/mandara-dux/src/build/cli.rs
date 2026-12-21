//! Command-line parsing and the help text.

use std::collections::HashMap;

use serde_json::Value;

use crate::color;
use crate::error::{DuxError, Result};

use super::config::*;

pub const PRODUCT: &str = "Dux Icons";
pub const DEFAULT_OUT_NAME: &str = "dux-icons";

const HELP: &str = r##"usage: dux-icons [options]

Build the @product@ theme from the template, own icons and the vendor icons of installed apps.

options:
  -h, --help            show this help message and exit
  --out DIR             directory to publish the theme to (default: $XDG_DATA_HOME/icons/@out@)
  --name NAME           theme name written to index.theme (default: the Name in index.theme.in)
  --palette FILE        JSON with tile, glyph and optionally back colors
  --from-dms            read colors from $XDG_CACHE_HOME/dms/dms-colors.json
  --mode {dark,light}   DMS color mode for --from-dms (default: the file's mode)
  --tile HEX            tile color, e.g. #9ecaff
  --glyph HEX           glyph color, e.g. #003258
  --back HEX            back plate color (default: the tile color 12 tones darker)
  --app-style {color,tinted,themed,monochrome,glass}
                        how app icons are drawn: 'color' keeps each app's own artwork; 'tinted' repaints it in tones
                        between the tile and glyph colors; 'themed' and 'monochrome' draw each as a one-color glyph
                        on its tile, from our own symbolic art, a glyph in src/mono/apps, the app's -symbolic icon,
                        one from an installed icon theme, its SVG without the plate, a --tiles cutout or its SVG
                        tinted when that reads at dock size, else in tones between the tile and glyph colors as
                        'tinted' draws it; the --tiles colors tell themed and monochrome apart; 'glass' draws the
                        same glyphs on a tile of tinted glass, a light glyph on a dark tint in a dark scheme and a
                        dark one on a light tint in a light scheme, the tile as
                        opaque as the glyph needs to read over any backdrop (default: recipe 'appStyle', else tinted
                        when recipe 'mono' is true, else color)
  --auto-cutout, --no-auto-cutout
                        extract a readable glyph from a raster logo when no cutout is supplied (default: on)
  --shape NAME          tile shape, a file in src/templates, or 'none' for app icons without a tile
                        (default: recipe 'template')
  --gradient, --no-gradient
                        shade the tile from lighter at the top to darker at the bottom; a glass app tile has its own
                        sheen instead (default: recipe 'gradient')
  --tiles FILE          JSON {"apps": {"<icon name>": TILE}, "shell": TILE, "dux": TILE} (each key optional), TILE
                        being {"tile": HEX, "glyph": HEX, "back": HEX, "ring": HEX, "reach": N, "cutout": PNG} with only
                        tile required: "apps" colors listed installed apps, "shell" our own app icons in src/own/apps
                        and "dux" installed dev.duxlabs.* apps, both recolored in the color style to the hue of
                        "tint": HEX (default: its tile); glyph defaults to the theme glyph, back to the tile color 12
                        tones darker; ring draws a @ring@-unit line of that color inside the tile edge; reach, above 0, is
                        the icon's farthest opaque pixel from its center as a fraction of its half-size, and grows
                        the icon (up to 2x) to fill the tile, which is then left flat; cutout is the app's mark as a
                        white PNG with the mark in its alpha, drawn by the themed app styles; other own icons and the
                        tile-free copies keep the theme colors
  --own-tone L          CIELAB lightness 0-100 the lightest color of a recolored dev.duxlabs.* app lands on, every
                        other color moving with it (default: each color keeps its own lightness)
  --own-tile {auto,deep,theme}
                        the tile of the installed dev.duxlabs.* apps in the color style: 'deep' moves it a deep tone
                        below their light art, 'theme' keeps the tile every other app wears and retones the art to
                        read on it, 'auto' is deep when --tiles colors apps or our apps and theme otherwise (default:
                        recipe 'ownTile', else theme)
  --initials, --no-initials
                        draw an app whose icon is found nowhere as the first letter or digit of its name on its tile
                        (default: recipe 'initials', else no)
  --files-style {standard,color}
                        how own files, folders and places are drawn: 'standard' on the tile like every other icon, or
                        'color' without it, filling the icon: folders and places in the theme hue, each file type in
                        its own category hue (archives green, video purple, ...) turned toward the theme hue, with a
                        rim that keeps them apart from dark and light panels; own app icons keep the tile in both
                        (default: recipe 'filesStyle', else standard)
  --optical-size, --no-optical-size
                        size and center app art by its visual weight instead of its bounding box, so a solid disc and
                        a thin wordmark look alike in size, and give art drawn on its own plate one margin (color and
                        tinted styles; default: recipe 'opticalSize')
  --plate-bleed, --no-plate-bleed
                        on a --tiles tile without a ring, grow art drawn on its own plate past the tile edge so the
                        plate becomes the tile, instead of a tile inside a tile (color style; default: recipe
                        'plateBleed')
  --min-raster N        when an app's best icon is a raster under N pixels, use a scalable icon of the same name from
                        the recipe's installed 'vendorThemes' instead, if one exists (default: recipe 'minRaster', else
                        0, off)
  --highlight, --no-highlight
                        give tiles a thin rim just inside their edge, lit white at the top and fading to a faint shade
                        at the bottom; a glass app tile always has its light rim (default: recipe 'highlight')
  --shadow, --no-shadow
                        the 3D finish: draw tiles a little smaller over a soft shadow below them; a glass tile shows
                        only the shadow outside it (default: recipe 'shadow')
  --finish-strength N   0-100, how strong the gradient, highlight and shadow are, @strength@ as designed, 0 leaving them off
                        and 100 twice as strong; also how frosted a glass tile is, from clear at 0 to frosted at 100
                        (default: recipe 'finishStrength', else 50)
  --small-sizes, --no-small-sizes
                        also write app icons for 16, 22 and 24 pixel panels: a flat tile, no shading or highlight, the
                        logo grown to fill more of it (default: recipe 'smallSizes')
  --symbolic, --no-symbolic
                        also write <app>-symbolic icons that panels recolor, from our own symbolic art, a glyph in
                        src/mono/apps, the app's -symbolic icon or one from an installed theme, when it is plain
                        filled shapes; never under a name that would stand in for a more specific symbolic icon an app
                        installs (default: recipe 'symbolic')
  --folder-colors, --no-folder-colors
                        also write folder-red, folder-blue, ... and their -open and special-folder variants, which file
                        managers offer as folder colors, drawn like the theme's folders (default: recipe
                        'folderColors')
  --inherits THEMES     comma-separated icon themes to look in, in order, for icons the pack does not draw, such as
                        menu and toolbar actions; themes that are not installed are skipped and hicolor always comes
                        last (default: recipe 'inherits', else hicolor)
  --dump-sources        print JSON {"apps": {"<icon name>": "<source file>"}} for the app icons a build would frame
                        and a tile could color, then exit without building; needs no colors and takes the style
                        options too
  --fingerprint         print a digest of this tool, its src and the installed apps and icons a build reads, which
                        changes whenever a build with the same arguments could come out different, then exit without
                        building; a build prints it last and --dump-sources as its 'fingerprint', each taken before
                        reading anything else
  -v, --verbose         list every skipped icon
"##;

/// The CLI help message.
pub fn help_text() -> String {
    HELP.replace("@product@", PRODUCT)
        .replace("@out@", DEFAULT_OUT_NAME)
        .replace("@ring@", &color::fmt_num(color::RING_WIDTH, 4))
        .replace("@strength@", &color::fmt_num(color::FINISH_STRENGTH, 4))
}

fn parse_range_float(value: &str, kind: &str) -> Result<f64> {
    match value.parse::<f64>() {
        Ok(v) if (0.0..=100.0).contains(&v) => Ok(v),
        _ => Err(DuxError::build(format!("needs a {kind} from 0 to 100, not {value:?}"))),
    }
}

/// Parses GNU-style CLI flags. The boolean reports whether `-h`/`--help` was
/// requested.
pub fn parse_args(args: &[String]) -> Result<(Options, bool)> {
    let mut opts = Options { auto_cutout: true, ..Default::default() };
    let mut extras: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            extras.extend(args[i + 1..].iter().cloned());
            break;
        }
        if arg == "-h" || arg == "--help" {
            return Ok((opts, true));
        }
        if arg == "-v" || arg == "--verbose" {
            opts.verbose = true;
            i += 1;
            continue;
        }
        if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 2 {
            for ch in arg.chars().skip(1) {
                match ch {
                    'h' => return Ok((opts, true)),
                    'v' => opts.verbose = true,
                    _ => return Err(DuxError::build(format!("unrecognized arguments: {arg}"))),
                }
            }
            i += 1;
            continue;
        }
        if !arg.starts_with("--") {
            extras.push(arg.clone());
            i += 1;
            continue;
        }

        let (name, val, has_eq) = match arg.split_once('=') {
            Some((name, val)) => (name, val.to_string(), true),
            None => (arg.as_str(), String::new(), false),
        };
        let next_val = |i: &mut usize| -> Result<String> {
            if has_eq {
                return Ok(val.clone());
            }
            if *i + 1 >= args.len() {
                return Err(DuxError::build(format!("argument {name}: expected one argument")));
            }
            *i += 1;
            Ok(args[*i].clone())
        };
        let no_val = || -> Result<()> {
            if has_eq { Err(DuxError::build(format!("argument {name}: ignored explicit argument {val:?}"))) } else { Ok(()) }
        };

        match name {
            "--out" => opts.out = next_val(&mut i)?,
            "--name" => opts.name = Some(next_val(&mut i)?),
            "--palette" => opts.palette = next_val(&mut i)?,
            "--from-dms" => {
                no_val()?;
                opts.from_dms = true;
            }
            "--mode" => {
                let v = next_val(&mut i)?;
                if v != "dark" && v != "light" {
                    return Err(DuxError::build(format!("argument --mode: invalid choice: {v:?} (choose from dark, light)")));
                }
                opts.mode = v;
            }
            "--tile" | "--badge" => opts.tile = next_val(&mut i)?,
            "--glyph" => opts.glyph = next_val(&mut i)?,
            "--back" => opts.back = next_val(&mut i)?,
            "--app-style" => {
                let v = next_val(&mut i)?;
                if !color::APP_STYLES.contains(&v.as_str()) {
                    return Err(DuxError::build(format!("argument --app-style: invalid choice: {v:?} (choose from {})", color::APP_STYLES.join(", "))));
                }
                opts.app_style = v;
            }
            "--mono" => {
                no_val()?;
                opts.app_style = "tinted".to_string();
            }
            "--no-mono" => {
                no_val()?;
                opts.app_style = "color".to_string();
            }
            "--shape" => opts.shape = next_val(&mut i)?,
            "--gradient" => {
                no_val()?;
                opts.gradient = Some(true);
            }
            "--no-gradient" => {
                no_val()?;
                opts.gradient = Some(false);
            }
            "--tiles" => opts.tiles = next_val(&mut i)?,
            "--own-tone" => {
                let v = next_val(&mut i)?;
                let tone = parse_range_float(&v, "lightness").map_err(|e| DuxError::build(format!("argument --own-tone: {e}")))?;
                opts.own_tone = Some(tone);
            }
            "--own-tile" => {
                let v = next_val(&mut i)?;
                if !color::OWN_TILES.contains(&v.as_str()) {
                    return Err(DuxError::build(format!("argument --own-tile: invalid choice: {v:?} (choose from {})", color::OWN_TILES.join(", "))));
                }
                opts.own_tile = v;
            }
            "--initials" => {
                no_val()?;
                opts.initials = Some(true);
            }
            "--no-initials" => {
                no_val()?;
                opts.initials = Some(false);
            }
            "--files-style" => {
                let v = next_val(&mut i)?;
                if !color::FILES_STYLES.contains(&v.as_str()) {
                    return Err(DuxError::build(format!("argument --files-style: invalid choice: {v:?} (choose from {})", color::FILES_STYLES.join(", "))));
                }
                opts.files_style = v;
            }
            "--optical-size" => {
                no_val()?;
                opts.optical_size = Some(true);
            }
            "--no-optical-size" => {
                no_val()?;
                opts.optical_size = Some(false);
            }
            "--plate-bleed" => {
                no_val()?;
                opts.plate_bleed = Some(true);
            }
            "--no-plate-bleed" => {
                no_val()?;
                opts.plate_bleed = Some(false);
            }
            "--min-raster" => {
                let v = next_val(&mut i)?;
                let n: i64 = v.parse().map_err(|_| DuxError::build(format!("argument --min-raster: invalid int value: {v:?}")))?;
                opts.min_raster = Some(n);
            }
            "--highlight" => {
                no_val()?;
                opts.highlight = Some(true);
            }
            "--no-highlight" => {
                no_val()?;
                opts.highlight = Some(false);
            }
            "--shadow" => {
                no_val()?;
                opts.shadow = Some(true);
            }
            "--no-shadow" => {
                no_val()?;
                opts.shadow = Some(false);
            }
            "--finish-strength" => {
                let v = next_val(&mut i)?;
                let strength = parse_range_float(&v, "strength").map_err(|e| DuxError::build(format!("argument --finish-strength: {e}")))?;
                opts.finish_strength = Some(strength);
            }
            "--small-sizes" => {
                no_val()?;
                opts.small_sizes = Some(true);
            }
            "--no-small-sizes" => {
                no_val()?;
                opts.small_sizes = Some(false);
            }
            "--symbolic" => {
                no_val()?;
                opts.symbolic = Some(true);
            }
            "--no-symbolic" => {
                no_val()?;
                opts.symbolic = Some(false);
            }
            "--folder-colors" => {
                no_val()?;
                opts.folder_colors = Some(true);
            }
            "--no-folder-colors" => {
                no_val()?;
                opts.folder_colors = Some(false);
            }
            "--inherits" => {
                let v = next_val(&mut i)?;
                let themes: Vec<String> = v.split(',').map(str::to_string).collect();
                if inherit_chain(&themes).is_err() {
                    return Err(DuxError::build(format!("argument --inherits: expected comma-separated icon theme names, not {v:?}")));
                }
                opts.inherits = themes;
            }
            "--auto-cutout" | "--no-auto-cutout" => {
                no_val()?;
                opts.auto_cutout = name == "--auto-cutout";
            }
            "--dump-sources" => {
                no_val()?;
                opts.dump_sources = true;
            }
            "--fingerprint" => {
                no_val()?;
                opts.fingerprint = true;
            }
            _ => return Err(DuxError::build(format!("unrecognized arguments: {arg}"))),
        }
        i += 1;
    }
    if !extras.is_empty() {
        return Err(DuxError::build(format!("unrecognized arguments: {}", extras.join(" "))));
    }
    Ok((opts, false))
}

/// The environment as a map: `env` (as `KEY=VALUE` strings), or the process's
/// when `None`.
pub fn env_slice_to_map(env: Option<&[String]>) -> HashMap<String, String> {
    let entries: Vec<String> = match env {
        Some(env) => env.to_vec(),
        None => std::env::vars().map(|(key, value)| format!("{key}={value}")).collect(),
    };
    entries.iter().filter_map(|entry| entry.split_once('=').map(|(k, v)| (k.to_string(), v.to_string()))).collect()
}

/// `value` as indented JSON with one-space indentation and a trailing
/// newline.
pub fn write_indented_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, 0, &mut out);
    out.push('\n');
    out
}

fn write_value(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (key, val)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('\n');
                indent(depth + 1, out);
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push_str(": ");
                write_value(val, depth + 1, out);
            }
            out.push('\n');
            indent(depth, out);
            out.push('}');
        }
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('\n');
                indent(depth + 1, out);
                write_value(item, depth + 1, out);
            }
            out.push('\n');
            indent(depth, out);
            out.push(']');
        }
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

fn indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_flags_and_values() {
        let (opts, help) = parse_args(&args(&["--tile", "#9ecaff", "--glyph=#003258", "--no-gradient", "--app-style", "glass", "-v"])).unwrap();
        assert!(!help);
        assert_eq!(opts.tile, "#9ecaff");
        assert_eq!(opts.glyph, "#003258");
        assert_eq!(opts.gradient, Some(false));
        assert_eq!(opts.app_style, "glass");
        assert!(opts.verbose);
        assert!(opts.auto_cutout, "cutouts are on by default");
        let (opts, help) = parse_args(&args(&["--no-auto-cutout"])).unwrap();
        assert!(!help && !opts.auto_cutout);
    }

    #[test]
    fn help_and_errors() {
        assert!(parse_args(&args(&["-h"])).unwrap().1);
        assert!(parse_args(&args(&["--help"])).unwrap().1);
        assert!(parse_args(&args(&["-hv"])).unwrap().1);
        for bad in [vec!["--nope"], vec!["--tile"], vec!["--mode", "sepia"], vec!["--app-style", "flat"], vec!["--finish-strength", "101"], vec!["--own-tone", "-1"], vec!["--inherits", ".bad"], vec!["extra"]] {
            assert!(parse_args(&args(&bad)).is_err(), "{bad:?} should fail");
        }
        assert!(parse_args(&args(&["--", "extra"])).is_err());
    }

    #[test]
    fn help_text_names_the_product() {
        let help = help_text();
        assert!(help.starts_with("usage: dux-icons [options]"));
        assert!(help.contains(PRODUCT));
        assert!(help.contains("--files-style"));
        assert!(!help.contains("@product@"));
    }

    #[test]
    fn indented_json_uses_one_space() {
        let value = serde_json::json!({"apps": {"a": "x"}, "fingerprint": "f"});
        let text = write_indented_json(&value);
        assert!(text.contains("\n \"apps\": {\n  \"a\": \"x\"\n }"), "{text}");
        assert!(text.ends_with("}\n"));
    }
}
