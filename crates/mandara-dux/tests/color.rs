//! The colour engine's parity tests, ported from Dux Icons' Go suite.

use std::collections::HashMap;
use std::sync::{Arc, Barrier};

use mandara_dux::color::*;

const HUES: [f64; 4] = [250.0, 30.0, 140.0, 300.0];

const GRAYS: [(&str, &str); 5] = [("#777777", "#888888"), ("#888888", "#777777"), ("#808080", "#808080"), ("#ffffff", "#fafafa"), ("#000000", "#050505")];

type LumaWeight = (f64, f64);

fn tint_arts() -> [(&'static str, &'static [LumaWeight]); 5] {
    [
        ("light marks", &[(0.85, 6.0), (0.95, 3.0), (0.6, 1.0)]),
        ("dark marks", &[(0.08, 6.0), (0.3, 2.0), (0.15, 2.0)]),
        ("iso colors", &[(0.33, 3.0), (0.47, 3.0), (0.6, 2.0), (1.0, 1.0)]),
        ("plate and face", &[(0.42, 10.0), (1.0, 3.0)]),
        ("faint", &[(0.75, 5.0), (0.97, 5.0), (0.6, 0.4)]),
    ]
}

fn scheme(hue: f64, dark: bool) -> Palette {
    let (tile, glyph) = if dark { (lch(80.0, 40.0, hue), lch(20.0, 12.0, hue)) } else { (lch(40.0, 45.0, hue), lch(99.0, 2.0, hue)) };
    let back = darker(&tile).unwrap();
    Palette { tile, glyph, back }
}

fn tone_of(hex: &str) -> f64 {
    rgb_to_lab(parse_hex(hex).unwrap())[0]
}

/// (low, median, high) luminance levels of a weighted tone distribution.
fn tone_levels(tones: &[LumaWeight]) -> [f64; 3] {
    let mut sorted = tones.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = sorted.iter().map(|tw| tw.1).sum();
    let at = |share: f64| {
        let mut seen = 0.0;
        for tw in &sorted {
            seen += tw.1;
            if seen >= share * total {
                return tw.0;
            }
        }
        sorted.last().map_or(0.0, |tw| tw.0)
    };
    [at(TINT_LEVELS[0]), at(0.5), at(TINT_LEVELS[1])]
}

/// Applies every `feColorMatrix` of `markup` to `rgb`, in order.
fn apply_svg_filter(markup: &str, rgb: [f64; 3]) -> [f64; 3] {
    const LEAD: &str = "<feColorMatrix type=\"matrix\" values=\"";
    let mut c = [rgb[0], rgb[1], rgb[2], 1.0];
    let mut rest = markup;
    while let Some(idx) = rest.find(LEAD) {
        let start = idx + LEAD.len();
        let end = start + rest[start..].find('"').expect("closing quote");
        let fields: Vec<f64> = rest[start..end].split_whitespace().map(|f| f.parse().expect("matrix number")).collect();
        assert_eq!(fields.len(), 20, "expected 20 matrix values in {:?}", &rest[start..end]);
        let mut next = [0.0; 4];
        for r in 0..4 {
            let mut sum = fields[r * 5 + 4];
            for col in 0..4 {
                sum += fields[r * 5 + col] * c[col];
            }
            next[r] = sum.clamp(0.0, 1.0);
        }
        c = next;
        rest = &rest[end..];
    }
    [c[0], c[1], c[2]]
}

fn tinted_pairs() -> Vec<Palette> {
    let mut pairs = Vec::new();
    for hue in HUES {
        for dark in [true, false] {
            let s = scheme(hue, dark);
            let delta = if dark { 4.0 } else { -4.0 };
            let close_glyph = toned(&s.tile, tone_of(&s.tile) + delta).unwrap();
            pairs.push(Palette { tile: s.tile.clone(), glyph: close_glyph, back: s.back.clone() });
            pairs.push(s);
        }
    }
    for (tile, glyph) in GRAYS {
        let back = darker(tile).unwrap();
        pairs.push(Palette { tile: tile.into(), glyph: glyph.into(), back });
    }
    pairs
}

#[test]
fn normalize_color_and_hex() {
    assert_eq!(normalize_color("#ABC", "x").unwrap(), "#aabbcc");
    assert_eq!(normalize_color(" #6750A4 ", "x").unwrap(), "#6750a4");
    for bad in ["red", "#12345", "#gggggg", "#fff\"/><script>", ""] {
        let err = normalize_color(bad, "x").unwrap_err();
        assert!(matches!(err, mandara_dux::DuxError::Build(_)), "NormalizeColor({bad:?}) err = {err:?}");
    }
}

#[test]
fn darker_and_lab_round_trip() {
    for hex in ["#6750a4", "#9ecaff", "#0061a4", "#ffb4ab", "#69b2ff"] {
        let before = rgb_to_lab(parse_hex(hex).unwrap());
        let dark = darker(hex).unwrap();
        let after = rgb_to_lab(parse_hex(&dark).unwrap());
        let diff = before[0] - after[0];
        assert!((diff - 12.0).abs() <= 0.6, "{hex}: L* drop = {diff}, want ~12");
        let hue_before = before[2].atan2(before[1]) * 180.0 / std::f64::consts::PI;
        let hue_after = after[2].atan2(after[1]) * 180.0 / std::f64::consts::PI;
        assert!((hue_before - hue_after).abs() <= 3.0, "{hex}: hue shifted {hue_before} -> {hue_after}");
    }
    let d = darker("#2b2b40").unwrap();
    assert!((tone_of(&d) - 10.0).abs() <= 0.6, "Darker(#2b2b40) L* = {}, want ~10", tone_of(&d));
    let d0 = darker("#000000").unwrap();
    assert!(d0 == "#1c1c1c" || tone_of(&d0) >= 9.4, "Darker(#000000) = {d0} (L*={})", tone_of(&d0));
    for hex in ["#000000", "#ffffff", "#6750a4", "#00ff00"] {
        let out = lab_to_rgb_float(rgb_to_lab(parse_hex(hex).unwrap()));
        let got = to_hex([(out[0] * 255.0).round_ties_even() as u8, (out[1] * 255.0).round_ties_even() as u8, (out[2] * 255.0).round_ties_even() as u8]);
        assert_eq!(got, hex, "Lab round trip");
    }
}

#[test]
fn harmonize_turns_toward_the_source() {
    let cases = [(100.0, 120.0, 110.0), (120.0, 100.0, 110.0), (0.0, 100.0, 15.0), (350.0, 10.0, 0.0), (10.0, 350.0, 0.0), (300.0, 100.0, 315.0)];
    for (hue, source, want) in cases {
        let got = harmonize(hue, source);
        assert!((got - want).abs() <= 1e-6, "Harmonize({hue}, {source}) = {got}, want {want}");
    }
}

#[test]
fn mono_matrix_contrast_and_glyph_wrap() {
    for pair in [["#9ecaff", "#003258"], ["#003258", "#9ecaff"]] {
        let matrix = mono_matrix(pair[0], pair[1]).unwrap();
        let vals: Vec<f64> = matrix.split_whitespace().map(|f| f.parse().unwrap()).collect();
        assert_eq!(vals.len(), 20);
        let black = [(vals[4] * 255.0).round_ties_even() as i64, (vals[9] * 255.0).round_ties_even() as i64, (vals[14] * 255.0).round_ties_even() as i64];
        let white = [
            ((vals[0] + vals[1] + vals[2] + vals[4]) * 255.0).round_ties_even() as i64,
            ((vals[5] + vals[6] + vals[7] + vals[9]) * 255.0).round_ties_even() as i64,
            ((vals[10] + vals[11] + vals[12] + vals[14]) * 255.0).round_ties_even() as i64,
        ];
        assert_eq!(black, [0x00, 0x32, 0x58], "{pair:?} black mapped to {black:?}");
        assert_eq!(white, [0x9e, 0xca, 0xff], "{pair:?} white mapped to {white:?}");
        assert_eq!(&vals[15..], &[0.0, 0.0, 0.0, 1.0, 0.0], "alpha row");
    }
    let cm = contrast_matrix(2.0);
    let vals: Vec<f64> = cm.split_whitespace().map(|f| f.parse().unwrap()).collect();
    for (luma, want) in [(0.5, 0.5), (0.25, 0.0), (0.75, 1.0), (0.6, 0.7)] {
        let got = (vals[0] + vals[1] + vals[2]) * luma + vals[4];
        assert!((got - want).abs() <= 1e-4, "ContrastMatrix(2.0) at {luma} = {got}, want {want}");
    }
    let pal = Palette { tile: "#9ecaff".into(), glyph: "#003258".into(), back: "#7ba7db".into() };
    let w1 = mono_wrap("<g/>", &pal, 1.0, "").unwrap();
    assert_eq!(w1.matches("<feColorMatrix").count(), 1);
    let w2 = mono_wrap("<g/>", &pal, 2.0, "back").unwrap();
    assert_eq!(w2.matches("<feColorMatrix").count(), 2);
    let mm = mono_matrix("#7ba7db", "#003258").unwrap();
    assert!(w2.find(&cm) < w2.find(&mm), "contrast matrix should precede mono matrix");
    let solid = glyph_wrap("<g/>", "#e5efff", None).unwrap();
    assert!(solid.contains("values=\"0 0 0 0 0.89804 0 0 0 0 0.93725 0 0 0 0 1 0 0 0 1 0\""), "unexpected solid GlyphWrap: {solid}");
    assert!(!solid.contains("feComposite"));
    let steep = glyph_wrap("<g/>", "#e5efff", Some([3.0, 3.0, 3.0, -1.5, 0.0])).unwrap();
    assert!(steep.contains("values=\"0 0 0 0 0.89804 0 0 0 0 0.93725 0 0 0 0 1 3 3 3 -1.5 0\""), "unexpected steep GlyphWrap: {steep}");
    assert!(steep.contains("<feComposite in2=\"SourceGraphic\" operator=\"in\"/>"));
}

#[test]
fn regex_and_mask_scanning() {
    assert!(find_colors("fill=\"url(#abc)\" x{fill:url(#add)} y=\"url(#123456)\"").is_empty());
    assert_eq!(find_colors("d=\"#111 #222 #334455\" style=\"fill:#abc;stroke:#553C9A}\"").len(), 5);
    assert!(find_colors("#abcd; #12345; #12g").is_empty());

    let css_doc = "<style>.a{fill:#553C9A}.b{fill:#F5F0FF;}.c{fill:#abc}</style><mask id=\"dx-clip\"><rect fill=\"#fff\"/></mask><rect fill=\"url(#add)\" stroke=\"#abc\"/>";
    let light = tone_of("#F5F0FF");
    let dark = tone_of("#553C9A");
    let retoned = retone(css_doc, "#9ecaff", Some(70.0)).unwrap();
    let want_dark = toned("#9ecaff", dark + 70.0 - light).unwrap();
    let want70 = toned("#9ecaff", 70.0).unwrap();
    assert!(retoned.contains(&format!("fill:{want_dark}}}")), "closing-brace CSS rule not retoned: {retoned}");
    assert!(retoned.contains(&format!("fill:{want70};")), "semicolon CSS rule not retoned: {retoned}");
    assert!(retoned.contains("<mask id=\"dx-clip\"><rect fill=\"#fff\"/></mask>"), "mask block was modified: {retoned}");
    assert!(retoned.contains("fill=\"url(#add)\""), "url(#add) was modified: {retoned}");
    assert!(!retoned.contains("stroke=\"#abc\""), "#rgb stroke attribute was not retoned: {retoned}");

    let self_closing = "<mask id=\"m\"/><rect fill=\"#553C9A\"/><mask id=\"n\"><rect fill=\"#000\"/></mask>";
    let retoned_self = retone(self_closing, "#9ecaff", None).unwrap();
    assert!(!retoned_self.contains("#553C9A"), "art after self-closing mask was not retoned: {retoned_self}");
    assert!(retoned_self.contains("<mask id=\"n\"><rect fill=\"#000\"/></mask>"), "paired mask after art was modified: {retoned_self}");

    let masked_art = "<mask id=\"m\"><rect stroke=\"#000\"/></mask><rect width=\"40\" height=\"40\" fill=\"#F5F0FF\" stroke=\"#9F7AEA\" stroke-width=\"3\"/>";
    let rim_l = tone_of("#9F7AEA");
    let cleared = clear_edge(&Tile { tile: "#6750a4".into(), glyph: "#ffffff".into(), back: "#473484".into(), ..Default::default() }, masked_art).unwrap();
    assert!((tone_of(&cleared.tile) - (rim_l - OWN_EDGE_GAP)).abs() <= 0.5, "ClearEdge moved tile to L*={}, want {}", tone_of(&cleared.tile), rim_l - OWN_EDGE_GAP);

    let rgb_stroke = "<mask id=\"m\"><rect stroke=\"#000\"/></mask><rect fill=\"#eee\" stroke=\"#97e\"/>";
    let cleared_rgb = clear_edge(&Tile { tile: "#6750a4".into(), glyph: "#ffffff".into(), back: "#473484".into(), ..Default::default() }, rgb_stroke).unwrap();
    assert!((tone_of(&cleared_rgb.tile) - (tone_of("#97e") - OWN_EDGE_GAP)).abs() <= 0.5, "ClearEdge with #97e stroke moved tile to L*={}", tone_of(&cleared_rgb.tile));

    let floor_stroke = "<mask id=\"m\"><rect stroke=\"#000\"/></mask><rect fill=\"#eee\" stroke=\"#75a\"/>";
    let cleared_floor = clear_edge(&Tile { tile: "#6750a4".into(), glyph: "#ffffff".into(), back: "#473484".into(), ..Default::default() }, floor_stroke).unwrap();
    assert!((tone_of(&cleared_floor.tile) - (tone_of("#75a") + OWN_EDGE_GAP)).abs() <= 0.5, "ClearEdge with #75a floor bounce moved tile to L*={}", tone_of(&cleared_floor.tile));

    let retoned_tile = retone_for_tile("<mask id=\"m\"><rect fill=\"#fff\"/></mask><rect fill=\"#eee\" style=\"stroke:#75a}\" data=\"url(#abc)\"/>", "#9ecaff", "#9ecaff", None).unwrap();
    assert!(retoned_tile.contains("<mask id=\"m\"><rect fill=\"#fff\"/></mask>"), "RetoneForTile modified mask: {retoned_tile}");
    assert!(retoned_tile.contains("data=\"url(#abc)\""), "RetoneForTile modified url(#abc): {retoned_tile}");
    assert!(!retoned_tile.contains("#eee") && !retoned_tile.contains("#75a"), "RetoneForTile missed #rgb: {retoned_tile}");

    let painted = paint_tokens(
        "<a fill=\"@tile\" stroke=\"@glyph\" d=\"@back\"/><b x=\"foo@bar\" y=\"&@ent\" z=\"@bad-tok\"/>",
        &HashMap::from([("tile", "#111111".to_string()), ("glyph", "#222222".to_string()), ("back", "#333333".to_string())]),
    );
    assert!(painted.contains("fill=\"#111111\" stroke=\"#222222\" d=\"#333333\""), "PaintTokens failed: {painted}");
    assert_eq!(find_stray_tokens(&painted), vec!["@bad-tok".to_string()]);
}

#[test]
fn tint_floor_and_contrast_sweep() {
    assert_eq!(contrasting("#243240", &["#99cbff".to_string()], None).unwrap(), "#243240");
    let got = contrasting("#888888", &["#777777".to_string()], None).unwrap();
    assert!(tone_of(&got) > 60.0, "Contrasting(#888888, #777777) = {got}, want L*>60");

    let assert_clears = |c01: [f64; 3], tile_hex: &str, label: &str| {
        let tile01 = rgb01(tile_hex).unwrap();
        let cr = contrast_ratio(c01, tile01);
        assert!(cr >= TINT_CONTRAST - 0.02, "{label}: contrast {cr} < {}", TINT_CONTRAST - 0.02);
    };

    for p in tinted_pairs() {
        let body = contrasting(&p.glyph, std::slice::from_ref(&p.tile), None).unwrap();
        assert_clears(rgb01(&body).unwrap(), &p.tile, &format!("{}/{}", p.tile, p.glyph));
        let tiled = Tile { tile: p.tile.clone(), glyph: p.glyph.clone(), back: p.back.clone(), ..Default::default() };
        for (name, art) in tint_arts() {
            let levels = tone_levels(art);
            let (framed, bare) = tint_vendor("", "", Some(levels), false, &tiled, &p, 2.2, false, None).unwrap();
            assert_clears(apply_svg_filter(&framed, [levels[1], levels[1], levels[1]]), &p.tile, &format!("{name} framed"));
            assert_clears(apply_svg_filter(&bare, [levels[1], levels[1], levels[1]]), &p.glyph, &format!("{name} bare"));
        }
        let one_tone = [0.5, 0.5, 0.52];
        let (framed_one, _) = tint_vendor("", "", Some(one_tone), false, &tiled, &p, 2.2, false, None).unwrap();
        assert_clears(apply_svg_filter(&framed_one, [0.3, 0.6, 0.1]), &p.tile, "one tone");

        let (framed_unread, _) = tint_vendor("", "", None, false, &tiled, &p, 2.2, false, None).unwrap();
        let t01 = rgb01(&p.tile).unwrap();
        let cr0 = contrast_ratio(apply_svg_filter(&framed_unread, [0.0, 0.0, 0.0]), t01);
        let cr1 = contrast_ratio(apply_svg_filter(&framed_unread, [1.0, 1.0, 1.0]), t01);
        assert!(cr0.max(cr1) >= TINT_CONTRAST - 0.02, "unread contrast too low on {p:?}: {cr0} / {cr1}");
    }

    let (tile, glyph) = ("#6f8fb0", "#c0d0e0");
    let back = darker(tile).unwrap();
    let pal = Palette { tile: tile.into(), glyph: glyph.into(), back };
    let tiled = Tile { tile: tile.into(), glyph: glyph.into(), back: pal.back.clone(), ..Default::default() };
    let levels = tone_levels(tint_arts()[0].1);
    let (framed_shaded, _) = tint_vendor("", "", Some(levels), false, &tiled, &pal, 2.2, true, None).unwrap();
    let body_color = apply_svg_filter(&framed_shaded, [levels[1], levels[1], levels[1]]);
    for shade in [tile.to_string(), darker_by(tile, -GRADIENT_TONES[0]).unwrap(), darker_by(tile, GRADIENT_TONES[1]).unwrap()] {
        assert_clears(body_color, &shade, &format!("shaded {shade}"));
    }

    let mut count = 0;
    for hue_idx in 0..24 {
        let hue = (hue_idx * 15) as f64;
        for l_idx in 0..22 {
            let l_val = (5 + l_idx * 4) as f64;
            count += 1;
            let t_hex = lch(l_val, 40.0, hue);
            let g_l = if l_val >= 50.0 { 15.0 } else { 95.0 };
            let g_hex = lch(g_l, 12.0, hue);
            let b_hex = darker(&t_hex).unwrap();
            let p = Palette { tile: t_hex.clone(), glyph: g_hex.clone(), back: b_hex.clone() };
            let td = Tile { tile: t_hex.clone(), glyph: g_hex.clone(), back: b_hex, ..Default::default() };
            let close_glyph = lch((l_val + 4.0).clamp(0.0, 100.0), 30.0, hue);
            for cand in [&g_hex, &close_glyph] {
                let c = contrasting(cand, std::slice::from_ref(&t_hex), None).unwrap();
                assert_clears(rgb01(&c).unwrap(), &t_hex, "528-sweep Contrasting");
            }
            let lvl = tone_levels(tint_arts()[2].1);
            let (fr, ba) = tint_vendor("", "", Some(lvl), false, &td, &p, 2.2, true, None).unwrap();
            assert_clears(apply_svg_filter(&fr, [lvl[1], lvl[1], lvl[1]]), &t_hex, "528-sweep TintVendor framed");
            assert_clears(apply_svg_filter(&ba, [lvl[1], lvl[1], lvl[1]]), &g_hex, "528-sweep TintVendor bare");
            let (fr_u, ba_u) = tint_vendor("", "", None, false, &td, &p, 2.2, false, None).unwrap();
            let t01 = rgb01(&t_hex).unwrap();
            let g01 = rgb01(&g_hex).unwrap();
            let cr = contrast_ratio(apply_svg_filter(&fr_u, [0.0, 0.0, 0.0]), t01).max(contrast_ratio(apply_svg_filter(&fr_u, [1.0, 1.0, 1.0]), t01));
            assert!(cr >= TINT_CONTRAST - 0.02, "528-sweep unread framed contrast {cr} on ({hue}, {l_val})");
            let cr = contrast_ratio(apply_svg_filter(&ba_u, [0.0, 0.0, 0.0]), g01).max(contrast_ratio(apply_svg_filter(&ba_u, [1.0, 1.0, 1.0]), g01));
            assert!(cr >= TINT_CONTRAST - 0.02, "528-sweep unread bare contrast {cr} on ({hue}, {l_val})");
        }
    }
    assert_eq!(count, 528);
}

fn worst_glass_contrast(tile: &Tile) -> f64 {
    let g01 = rgb01(&tile.glyph).unwrap();
    let t01 = rgb01(&tile.tile).unwrap();
    let sheen = GLASS_SHEEN_BASE * (1.0 - (1.0 - GLYPH_SIZE) / 2.0 / GLASS_SHEEN_FADE).max(0.0);
    let alpha = tile.glass;
    let mut worst = f64::INFINITY;
    for back in [0.0, 1.0] {
        for lit in [0.0, sheen] {
            let under = [
                lit + (1.0 - lit) * (alpha * t01[0] + (1.0 - alpha) * back),
                lit + (1.0 - lit) * (alpha * t01[1] + (1.0 - alpha) * back),
                lit + (1.0 - lit) * (alpha * t01[2] + (1.0 - alpha) * back),
            ];
            worst = worst.min(contrast_ratio(g01, under));
        }
    }
    worst
}

#[test]
fn clear_glass() {
    for hue in HUES {
        for dark in [true, false] {
            let pal = scheme(hue, dark);
            let colors = glass_colors(&pal).unwrap();
            assert_eq!(colors.bare, colors.glyph, "GlassColors bare != glyph");
            let tile = glass(&colors, None).unwrap();
            assert!((GLASS_OPACITY[0]..=GLASS_OPACITY[1]).contains(&tile.glass), "glass opacity {} out of range", tile.glass);
            assert!(worst_glass_contrast(&tile) >= 3.0, "glass worst contrast < 3.0");
            assert_eq!(tone_of(&tile.glyph) > tone_of(&tile.tile), dark, "dark={dark} polarity mismatch: glyph={} tile={}", tile.glyph, tile.tile);
            if tile.glass > GLASS_OPACITY[0] {
                let clearer = Tile { glass: ((tile.glass - 0.02) * 100.0).round_ties_even() / 100.0, ..tile.clone() };
                assert!(worst_glass_contrast(&clearer) < GLASS_CONTRAST, "glass not minimal: clearer {} still hits {}", clearer.glass, worst_glass_contrast(&clearer));
            }
        }
    }
    let moved = glass(&Tile { tile: "#1f578a".into(), glyph: "#3a6ea8".into(), back: "#0a4170".into(), ..Default::default() }, None).unwrap();
    assert!(moved.glass == GLASS_OPACITY[1] && moved.glyph != "#3a6ea8" && worst_glass_contrast(&moved) >= 3.0, "unexpected moved glass tile: {moved:?}");

    let base = Tile { tile: "#1f578a".into(), glyph: "#e5efff".into(), back: "#0a4170".into(), ..Default::default() };
    let g0 = glass(&base, Some(0.0)).unwrap();
    let g50 = glass(&base, Some(50.0)).unwrap();
    let g100 = glass(&base, Some(100.0)).unwrap();
    assert!(g0.glass <= g50.glass && g50.glass < g100.glass && g100.glass >= GLASS_FLOORS[2], "unexpected strength progression: {} {} {}", g0.glass, g50.glass, g100.glass);
    assert_eq!(glass_sheen(0.0), 0.0);
    assert_eq!(glass_sheen(100.0), GLASS_SHEEN_CAP.min(2.0 * GLASS_SHEEN_BASE));
}

#[test]
fn folder_and_file_colors() {
    assert_eq!(folder_suffix("folder").as_deref(), Some(""));
    assert_eq!(folder_suffix("folder-documents").as_deref(), Some("-documents"));
    assert_eq!(folder_suffix("user-desktop").as_deref(), Some("-desktop"));
    assert_eq!(folder_suffix("user-home"), None);

    for p in [Palette { tile: "#a6c8ff".into(), glyph: "#273141".into(), ..Default::default() }, Palette { tile: "#2e5ea8".into(), glyph: "#ffffff".into(), ..Default::default() }] {
        for (name, spec) in FOLDER_COLORS {
            let hued = folder_palette(&p, spec).unwrap();
            let gap = (tone_of(&hued.tile) - tone_of(&hued.glyph)).abs();
            assert!(gap > 45.0, "FolderPalette({name}) legibility gap = {gap} <= 45");
        }
    }

    for (tile, hue) in [("#69b2ff", 211.0), ("#8cd790", 181.0)] {
        let tones = color_tones_for("mimetypes", "image-x-generic", &Palette { tile: tile.into(), ..Default::default() }, None, None).unwrap();
        let rim_lch = lch_of(&tones["rim"]).unwrap();
        let mut turned = (rim_lch[2] - hue + 180.0) % 360.0;
        if turned < 0.0 {
            turned += 360.0;
        }
        turned -= 180.0;
        assert!(turned.abs() <= 3.0, "{tile} image-x-generic rim hue = {}, want ~{hue}", rim_lch[2]);
    }
    let gray_tones = color_tones_for("mimetypes", "text-x-generic", &Palette { tile: "#c6c6c6".into(), ..Default::default() }, None, None).unwrap();
    assert!(lch_of(&gray_tones["rim"]).unwrap()[1] < 3.0, "gray theme text-x-generic chroma >= 3");
    let vid_tones = color_tones_for("mimetypes", "video-x-generic", &Palette { tile: "#c6c6c6".into(), ..Default::default() }, None, None).unwrap();
    let want = file_category_spec("video").unwrap().hue;
    assert!((lch_of(&vid_tones["rim"]).unwrap()[2] - want).abs() <= 4.0, "gray theme video hue");
}

#[test]
fn reference_byte_parity() {
    assert_eq!(lch(80.0, 40.0, 250.0), "#82cfff");
    assert_eq!(darker("#6750a4").unwrap(), "#473484");
    assert_eq!(darker_by("#6750a4", -8.0).unwrap(), "#7c63ba");
    assert_eq!(contrasting("#888888", &["#777777".to_string()], None).unwrap(), "#d5d5d5");
    let g = glass(&Tile { tile: "#1f578a".into(), glyph: "#e5efff".into(), back: "#0a4170".into(), ..Default::default() }, None).unwrap();
    assert_eq!((g.glass, g.glyph.as_str(), g.back.as_str()), (0.85, "#e5efff", "#939cab"), "Glass(#1f578a, #e5efff) = {g:?}");
}

fn parse_tile_json(value: serde_json::Value) -> mandara_dux::Result<Tile> {
    let pal = Palette { tile: "#6750a4".into(), glyph: "#ffffff".into(), back: "#473484".into() };
    match value {
        serde_json::Value::Object(spec) => parse_tile(&spec, "apps.alpha", &pal),
        _ => panic!("not an object"),
    }
}

#[test]
fn parse_tile_validation() {
    for bad in [
        serde_json::json!({"glyph": "#112233"}),
        serde_json::json!({"tile": "blue"}),
        serde_json::json!({"tile": "#112233", "back": "#12"}),
        serde_json::json!({"tile": "#112233", "ring": "red"}),
        serde_json::json!({"tile": "#112233", "ring": null}),
        serde_json::json!({"tile": "#112233", "reach": 0}),
        serde_json::json!({"tile": "#112233", "reach": -0.5}),
        serde_json::json!({"tile": "#112233", "reach": "0.8"}),
        serde_json::json!({"tile": "#112233", "reach": true}),
        serde_json::json!({"tile": "#112233", "reach": null}),
    ] {
        assert!(parse_tile_json(bad.clone()).is_err(), "ParseTile({bad}) succeeded, want error");
    }
    let good = parse_tile_json(serde_json::json!({"tile": "#112233", "reach": 0.8})).unwrap();
    assert_eq!(good.reach, 0.8);
}

#[test]
fn concurrent_cache_safety() {
    let barrier = Arc::new(Barrier::new(12));
    let handles: Vec<_> = (0..12).map(|id| {
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            for i in 0..60 {
                let rgb = [((id * 17 + i) % 256) as u8, ((id * 31 + i * 3) % 256) as u8, ((i * 7) % 256) as u8];
                let _ = rgb_to_lab(rgb);
                let hex = lch(20.0 + (i % 60) as f64, 35.0, ((id * 30 + i * 5) % 360) as f64);
                let _ = contrasting(&hex, &["#6750a4".to_string(), "#ffffff".to_string()], None);
                let _ = glass_alpha(&hex, "#ffffff", Some((i % 3) as f64 * 50.0));
            }
        })
    }).collect();
    for handle in handles {
        handle.join().unwrap();
    }
}
