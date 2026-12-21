//! Own-icon rendering: Dux's hand-drawn folders, file types and places,
//! painted in the theme colours.

use std::collections::{HashMap, HashSet};

use crate::color::{self, FolderSpec, Palette, Slot};
use crate::error::{DuxError, Result};

use super::constants::*;
use super::{ColorRule, ElementRole, GradientStop, assemble, folder_def};
use crate::svg::{Attr, Document, NodeId};

/// The namespace of a plain, unnamespaced attribute.
const NO_NS: &str = "";

/// Serializes `id` without id attributes, replacing palette tokens via
/// `paint` and appending `extra` attributes.
pub fn markup(doc: &Document, id: NodeId, paint: Option<&dyn Fn(&str) -> String>, extra: &str) -> String {
    let el = doc.element(id);
    if !el.space.is_empty() && el.space != color::SVG_NS {
        return String::new();
    }
    let mut out = String::new();
    out.push('<');
    out.push_str(&el.local);
    for attr in &el.attrs {
        if attr.name == "id" || (!attr.space.is_empty() && attr.space != color::XLINK_NS) {
            continue;
        }
        let mut val = attr.value.clone();
        if let Some(paint) = paint {
            val = color::paint_tokens_with(&val, |token| Some(paint(token)));
        }
        out.push(' ');
        if attr.space == color::XLINK_NS {
            out.push_str("xlink:");
        }
        out.push_str(&attr.name);
        out.push_str("=\"");
        out.push_str(&color::esc_attr(&val));
        out.push('"');
    }
    out.push_str(extra);
    let children: String = el.children.iter().map(|&child| markup(doc, child, paint, "")).collect();
    let text = if !children.is_empty() || !el.text.trim().is_empty() { color::esc_text(&el.text) } else { String::new() };
    if !children.is_empty() || !text.is_empty() {
        out.push('>');
        out.push_str(&text);
        out.push_str(&children);
        out.push_str("</");
        out.push_str(&el.local);
        out.push('>');
    } else {
        out.push_str("/>");
    }
    out
}

/// Glob matching where `*` and `?` also match `/`.
pub fn match_glob(pattern: &str, name: &str) -> bool {
    let (pat, text) = (pattern.as_bytes(), name.as_bytes());
    let (mut pi, mut si) = (0usize, 0usize);
    let (mut star_p, mut star_s) = (None::<usize>, 0usize);
    while si < text.len() {
        if pi < pat.len() && pat[pi] == b'*' {
            star_p = Some(pi);
            star_s = si;
            pi += 1;
        } else if pi < pat.len() && pat[pi] == b'?' {
            pi += 1;
            si += 1;
        } else if pi < pat.len() && pat[pi] == b'[' {
            match match_char_class(&pattern[pi..], text[si]) {
                Some(next) => {
                    pi += next;
                    si += 1;
                }
                None => match star_p {
                    Some(sp) => {
                        pi = sp + 1;
                        star_s += 1;
                        si = star_s;
                    }
                    None => return false,
                },
            }
        } else if pi < pat.len() && pat[pi] == text[si] {
            pi += 1;
            si += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_s += 1;
            si = star_s;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == b'*' {
        pi += 1;
    }
    pi == pat.len()
}

/// The length of a `[...]` class matching `ch`, or `None`.
fn match_char_class(pattern: &str, ch: u8) -> Option<usize> {
    let pat = pattern.as_bytes();
    let i = 1;
    if i >= pat.len() {
        return None;
    }
    let negate = pat[i] == b'!';
    let mut matched = false;
    let start = if negate { 2 } else { 1 };
    let mut j = start;
    while j < pat.len() {
        if pat[j] == b']' && j > start {
            let ok = if negate { !matched } else { matched };
            return ok.then_some(j + 1);
        }
        if j + 2 < pat.len() && pat[j + 1] == b'-' && pat[j + 2] != b']' {
            if pat[j] <= ch && ch <= pat[j + 2] {
                matched = true;
            }
            j += 3;
        } else {
            if pat[j] == ch {
                matched = true;
            }
            j += 1;
        }
    }
    None
}

/// The first [`color_rules`] entry matching `rel` (`context/name`).
pub fn color_rule_for(rel: &str) -> ColorRule {
    for (patterns, rule) in color_rules() {
        if patterns.iter().any(|pattern| match_glob(pattern, rel)) {
            return rule;
        }
    }
    ColorRule::default()
}

/// The palette token name (`tile`, `glyph`, `back`) if `id`'s fill is an
/// exact token.
pub fn token_of(doc: &Document, id: NodeId) -> Option<&'static str> {
    match doc.attr(id, "fill").trim() {
        "@tile" => Some("tile"),
        "@glyph" => Some("glyph"),
        "@back" => Some("back"),
        _ => None,
    }
}

/// A `userSpaceOnUse` `<linearGradient>` with stops coloured from `tones`.
pub fn linear_gradient(id: &str, x1: f64, y1: f64, x2: f64, y2: f64, stops: &[GradientStop], tones: &HashMap<&'static str, String>) -> String {
    let mut out = format!(
        "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
        color::fmt_num(x1, 4),
        color::fmt_num(y1, 4),
        color::fmt_num(x2, 4),
        color::fmt_num(y2, 4)
    );
    for stop in stops {
        out.push_str(&format!("<stop offset=\"{}\" stop-color=\"{}\"", color::fmt_num(stop.offset, 4), tones.get(stop.role).map_or("", String::as_str)));
        if stop.has_opacity {
            out.push_str(&format!(" stop-opacity=\"{}\"", color::fmt_num(stop.opacity, 4)));
        }
        out.push_str("/>");
    }
    out.push_str("</linearGradient>");
    out
}

fn split_subpaths(d: &str) -> Vec<String> {
    let d = d.trim();
    if d.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0;
    for (i, ch) in d.char_indices() {
        if ch == 'M' && i > start {
            let piece = d[start..i].trim();
            if !piece.is_empty() {
                out.push(piece.to_string());
            }
            start = i;
        }
    }
    let piece = d[start..].trim();
    if !piece.is_empty() {
        out.push(piece.to_string());
    }
    out
}

fn filtered_children(doc: &Document, root: NodeId) -> Vec<NodeId> {
    doc.element(root)
        .children
        .iter()
        .copied()
        .filter(|&child| {
            let local = &doc.element(child).local;
            local != "defs" && !crate::svg::is_drop_element(local)
        })
        .collect()
}

fn render_folder_layer(tmpl: &str, back: &str, front: &str, tones: &HashMap<&'static str, String>) -> String {
    let mut out = tmpl.replace("{back}", back).replace("{front}", front);
    for (role, hex) in tones {
        out = out.replace(&format!("{{{role}}}"), hex);
    }
    out
}

/// Renders a color-style folder icon (`closed` or `open`) from `root`'s
/// marks.
pub fn color_folder(doc: &Document, root: NodeId, kind: &str, context: &str, name: &str, palette: &Palette, tint: Option<&FolderSpec>) -> Result<String> {
    let Some(folder) = folder_def(kind) else {
        return Err(DuxError::build(format!("unknown folder kind: {kind:?}")));
    };
    let tones = color::color_tones_for(context, name, palette, Some(color::FOLDER_TONES), tint)?;
    let mut gradients = folder.gradients.clone();
    let elements = filtered_children(doc, root);
    let marks: Vec<NodeId> = if kind == "closed" && elements.len() > 2 { elements[2..].to_vec() } else { Vec::new() };
    let factor = FOLDER_MARK_SCALE;
    let (fx, fy) = (FOLDER_MARK_FROM[0], FOLDER_MARK_FROM[1]);
    let (tx, ty) = (FOLDER_MARK_TO[0], FOLDER_MARK_TO[1]);
    let local = |x: f64, y: f64| ((x - tx) / factor + fx, (y - ty) / factor + fy);
    if !marks.is_empty()
        && let Some(g) = gradients.iter().find(|g| g.id == "front").cloned()
    {
        let (lx1, ly1) = local(g.x1, g.y1);
        let (lx2, ly2) = local(g.x2, g.y2);
        gradients.push(GradientDef { id: "cut", x1: lx1, y1: ly1, x2: lx2, y2: ly2, stops: g.stops });
    }
    let size = color::fmt_num(color::CANVAS, 4);
    let mut defs = String::new();
    for g in &gradients {
        defs.push_str(&linear_gradient(g.id, g.x1, g.y1, g.x2, g.y2, &g.stops, &tones));
    }
    for (part, d) in [("back", folder.back), ("front", folder.front)] {
        defs.push_str(&format!(
            "<mask id=\"m-{part}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\"><path d=\"{d}\" fill=\"#fff\"/></mask>"
        ));
    }
    let mut layers = String::new();
    for layer in &folder.layers {
        layers.push_str(&render_folder_layer(layer, folder.back, folder.front, &tones));
    }
    let mark_paint = |token: &str| -> String {
        if token == "tile" { "url(#cut)".to_string() } else { tones.get("mark").cloned().unwrap_or_default() }
    };
    let drawn: String = marks.iter().map(|&mark| markup(doc, mark, Some(&mark_paint), "")).collect();
    if !drawn.is_empty() {
        layers.push_str(&format!(
            "<g transform=\"translate({} {}) scale({}) translate({} {})\">{drawn}</g>",
            color::fmt_num(tx, 4),
            color::fmt_num(ty, 4),
            color::fmt_num(factor, 4),
            color::fmt_num(-fx, 4),
            color::fmt_num(-fy, 4)
        ));
    }
    let svg = format!("<svg xmlns=\"{}\" viewBox=\"0 0 {size} {size}\"><defs>{defs}</defs>{layers}</svg>", color::SVG_NS);
    let parsed = Document::parse(svg.as_bytes())?;
    let slot = Slot::new(0.0, [0.0, 0.0])?;
    let inlined = inline_svg_no_clip(&parsed, slot)?;
    Ok(assemble(color::BARE_TEMPLATE, &inlined))
}

/// Renders an own icon (places, mimetypes, status) in the tile-free color
/// style.
pub fn color_icon(text: &str, context: &str, name: &str, palette: &Palette, tint: Option<&FolderSpec>) -> Result<String> {
    let mut doc = Document::parse(text.as_bytes())?;
    let root = doc.root();
    let rule = color_rule_for(&format!("{context}/{name}"));
    if !rule.folder.is_empty() {
        return color_folder(&doc, root, rule.folder, context, name, palette, tint);
    }
    let tones = color::color_tones_for(context, name, palette, Some(color::COLOR_TONES), tint)?;
    let viewbox = color::parse_view_box(doc.attr(root, "viewBox")).unwrap_or([0.0, 0.0, 24.0, 24.0]);
    let bbox = rule.box_.unwrap_or([viewbox[0], viewbox[1], viewbox[0] + viewbox[2], viewbox[1] + viewbox[3]]);
    let (x0, y0, x1, y1) = (bbox[0], bbox[1], bbox[2], bbox[3]);
    let scale = color::CANVAS * color::COLOR_FILL / (x1 - x0).max(y1 - y0);
    let size = viewbox[2].max(viewbox[3]) * scale;
    let inset = (color::CANVAS - size) / 2.0;
    let slot = Slot::new(
        inset / color::CANVAS,
        [
            color::CANVAS / 2.0 - inset - ((x0 + x1) / 2.0 - viewbox[0]) * scale,
            color::CANVAS / 2.0 - inset - ((y0 + y1) / 2.0 - viewbox[1]) * scale,
        ],
    )?;
    let rim = color::fmt_num(2.0 * color::COLOR_RIM / scale, 4);
    let span = [
        color::fmt_num(viewbox[0] - viewbox[2], 4),
        color::fmt_num(viewbox[1] - viewbox[3], 4),
        color::fmt_num(3.0 * viewbox[2], 4),
        color::fmt_num(3.0 * viewbox[3], 4),
    ];

    let mut elements = filtered_children(&doc, root);
    if rule.split && !elements.is_empty() && !doc.attr(elements[0], "d").is_empty() {
        let first = elements[0];
        let rest = elements[1..].to_vec();
        let mut expanded = Vec::new();
        for sub in split_subpaths(doc.attr(first, "d")) {
            let copy = doc.shallow_copy(first);
            doc.set_attr(copy, "d", &sub);
            expanded.push(copy);
        }
        expanded.extend(rest);
        elements = expanded;
    }

    let mut frame = rule.frame.clone();
    frame.truncate(elements.len());
    let mut body_token = "glyph";
    for (idx, role) in frame.iter().enumerate() {
        if *role == ElementRole::Body
            && let Some(token) = token_of(&doc, elements[idx])
        {
            body_token = token;
            break;
        }
    }
    let fills = |role: ElementRole| -> String {
        match role {
            ElementRole::Body => "url(#body)".to_string(),
            ElementRole::Back => tones.get("back").cloned().unwrap_or_default(),
            ElementRole::Fold => tones.get("fold").cloned().unwrap_or_default(),
            ElementRole::Solid => tones.get("rim").cloned().unwrap_or_default(),
            ElementRole::Drop => String::new(),
        }
    };

    let mut parts = format!(
        "<defs><linearGradient id=\"body\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>",
        color::fmt_num(x0, 4),
        color::fmt_num(y0, 4),
        color::fmt_num(x1, 4),
        color::fmt_num(y1, 4),
        tones.get("top").map_or("", String::as_str),
        tones.get("bottom").map_or("", String::as_str)
    );

    let mut body_el = None;
    for (index, role) in frame.iter().enumerate() {
        if *role == ElementRole::Drop {
            continue;
        }
        let el = elements[index];
        if *role == ElementRole::Body && body_el.is_none() {
            body_el = Some(el);
        }
        let fill = fills(*role);
        if *role == ElementRole::Body || *role == ElementRole::Back {
            let white = |_: &str| "#fff".to_string();
            parts.push_str(&format!(
                "<mask id=\"rim{index}\" maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\">{}</mask>",
                span[0],
                span[1],
                span[2],
                span[3],
                markup(&doc, el, Some(&white), "")
            ));
            let extra = format!(" stroke=\"{}\" stroke-width=\"{rim}\" stroke-linejoin=\"round\" mask=\"url(#rim{index})\"", tones.get("rim").map_or("", String::as_str));
            let paint = |_: &str| fill.clone();
            parts.push_str(&markup(&doc, el, Some(&paint), &extra));
        } else {
            let paint = |_: &str| fill.clone();
            parts.push_str(&markup(&doc, el, Some(&paint), ""));
        }
    }

    let mut marks_map: HashMap<&'static str, String> = HashMap::from([("glyph", tones.get("mark").cloned().unwrap_or_default()), ("tile", tones.get("mark").cloned().unwrap_or_default()), ("back", tones.get("fold").cloned().unwrap_or_default())]);
    marks_map.insert(body_token, "url(#body)".to_string());
    let mut rest = String::new();
    for &el in &elements[frame.len()..] {
        rest.push_str(&markup(&doc, el, Some(&|token: &str| marks_map.get(token).cloned().unwrap_or_default()), ""));
    }
    if !rest.is_empty()
        && let Some(body_el) = body_el
    {
        let white = |_: &str| "#fff".to_string();
        let cut = format!(" stroke=\"#000\" stroke-width=\"{rim}\" stroke-linejoin=\"round\"");
        parts.push_str(&format!(
            "<mask id=\"marks\" maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\">{}</mask>",
            span[0],
            span[1],
            span[2],
            span[3],
            markup(&doc, body_el, Some(&white), &cut)
        ));
        rest = format!("<g mask=\"url(#marks)\">{rest}</g>");
    }
    parts.push_str(&rest);

    let svg = format!(
        "<svg xmlns=\"{}\" viewBox=\"{} {} {} {}\">{parts}</svg>",
        color::SVG_NS,
        color::fmt_num(viewbox[0], 4),
        color::fmt_num(viewbox[1], 4),
        color::fmt_num(viewbox[2], 4),
        color::fmt_num(viewbox[3], 4)
    );
    let parsed = Document::parse(svg.as_bytes())?;
    let inlined = inline_svg_no_clip(&parsed, slot)?;
    Ok(assemble(color::BARE_TEMPLATE, &inlined))
}

struct NoClipInliner<'a> {
    prefix: &'a str,
    out: String,
    drawn: usize,
}

impl NoClipInliner<'_> {
    fn attrs(&self, doc: &Document, id: NodeId, local: &str, skip: Option<&HashSet<&str>>) -> Result<Vec<Attr>> {
        let mut res = Vec::with_capacity(doc.element(id).attrs.len());
        for a in &doc.element(id).attrs {
            let qual = match a.space.as_str() {
                color::XLINK_NS => format!("xlink:{}", a.name),
                color::XML_NS => format!("xml:{}", a.name),
                NO_NS => a.name.clone(),
                _ => continue,
            };
            if a.space.is_empty() && (skip.is_some_and(|skip| skip.contains(a.name.as_str())) || a.name.starts_with("on")) {
                continue;
            }
            let mut val = a.value.clone();
            if qual == "href" || qual == "xlink:href" {
                val = val.trim().to_string();
                if let Some(rest) = val.strip_prefix('#') {
                    val = format!("#{}{rest}", self.prefix);
                } else if has_local_href(local) && !((local == "image" || local == "feImage") && val.get(..5).is_some_and(|head| head.eq_ignore_ascii_case("data:"))) {
                    return Err(DuxError::skip("external-ref"));
                }
            } else if qual == "id" {
                val = format!("{}{val}", self.prefix);
            } else if qual == "class" {
                val = val.split_whitespace().map(|field| format!("{}{field}", self.prefix)).collect::<Vec<_>>().join(" ");
            } else if val.contains("url(") {
                val = crate::svg::rewrite_url_refs(&val, self.prefix);
            }
            res.push(Attr { space: String::new(), name: qual, value: val });
        }
        Ok(res)
    }

    fn children(&mut self, doc: &Document, id: NodeId, in_text: bool, in_defs: bool) -> Result<()> {
        if in_text {
            let text = doc.element(id).text.clone();
            if !text.is_empty() {
                self.out.push_str(&color::esc_text(&text));
            }
        }
        for child in doc.element(id).children.clone() {
            self.element(doc, child, in_text, in_defs)?;
            if in_text {
                let tail = doc.element(child).tail.clone();
                if !tail.is_empty() {
                    self.out.push_str(&color::esc_text(&tail));
                }
            }
        }
        Ok(())
    }

    fn element(&mut self, doc: &Document, id: NodeId, in_text: bool, in_defs: bool) -> Result<()> {
        let el = doc.element(id);
        if !el.space.is_empty() && el.space != color::SVG_NS {
            return Ok(());
        }
        let local = el.local.clone();
        if crate::svg::is_drop_element(&local) {
            return Ok(());
        }
        self.drawn += 1;
        let wrap = local == "clipPath" && !in_defs;
        if wrap {
            self.out.push_str("<defs><");
        } else {
            self.out.push('<');
        }
        self.out.push_str(&local);
        let attrs = self.attrs(doc, id, &local, None)?;
        for a in &attrs {
            self.out.push(' ');
            self.out.push_str(&a.name);
            self.out.push_str("=\"");
            self.out.push_str(&color::esc_attr(&a.value));
            self.out.push('"');
        }
        let before = self.out.len();
        self.out.push('>');
        let child_in_text = in_text || is_text_element(&local);
        let child_in_defs = in_defs || wrap || local == "defs";
        self.children(doc, id, child_in_text, child_in_defs)?;
        if self.out.len() == before + 1 {
            self.out.truncate(self.out.len() - 1);
            self.out.push_str("/>");
        } else {
            self.out.push_str("</");
            self.out.push_str(&local);
            self.out.push('>');
        }
        if wrap {
            self.out.push_str("</defs>");
        }
        Ok(())
    }
}

fn has_local_href(local: &str) -> bool {
    matches!(local, "use" | "image" | "feImage" | "tref" | "textPath" | "mpath" | "linearGradient" | "radialGradient" | "pattern" | "filter")
}

fn is_text_element(local: &str) -> bool {
    matches!(local, "text" | "tspan" | "textPath" | "tref" | "altGlyph")
}

/// The root attributes that do not carry into the inlined output.
fn root_drop_attr(name: &str) -> bool {
    matches!(
        name,
        "viewBox" | "width" | "height" | "x" | "y" | "preserveAspectRatio" | "version" | "baseProfile" | "zoomAndPan" | "contentScriptType" | "contentStyleType" | "transform" | "id" | "overflow"
    )
}

/// Renders `root` inside `slot` without clip conversion.
pub fn inline_svg_no_clip(doc: &Document, slot: Slot) -> Result<String> {
    let root = doc.root();
    let (transform, _) = doc.place_viewport(root, slot)?;
    let mut inliner = NoClipInliner { prefix: color::ID_PREFIX, out: String::new(), drawn: 0 };
    inliner.children(doc, root, false, false)?;
    if inliner.drawn == 0 {
        return Err(DuxError::skip("empty"));
    }
    let root_id = doc.attr(root, "id");
    let scope = if root_id.is_empty() { color::SCOPE_ID.to_string() } else { format!("{}{root_id}", color::ID_PREFIX) };
    let root_attrs = inliner.attrs(doc, root, "svg", None)?;
    let mut out = format!("<g id=\"{}\" transform=\"{transform}\"", color::esc_attr(&scope));
    for a in &root_attrs {
        if root_drop_attr(&a.name) {
            continue;
        }
        out.push(' ');
        out.push_str(&a.name);
        out.push_str("=\"");
        out.push_str(&color::esc_attr(&a.value));
        out.push('"');
    }
    out.push('>');
    out.push_str(&inliner.out);
    out.push_str("</g>");
    Ok(out)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;

    fn assets() -> Assets {
        Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
    }

    #[test]
    fn globs_match_like_fnmatch() {
        assert!(match_glob("mimetypes/*", "mimetypes/text-x-generic"));
        assert!(match_glob("places/folder-*", "places/folder-documents"));
        assert!(!match_glob("places/folder-*", "apps/folder"));
        assert!(match_glob("a?c", "abc"));
        assert!(!match_glob("a?c", "ac"));
        assert!(match_glob("[ab]x", "ax"));
        assert!(!match_glob("[!ab]x", "ax"));
        assert!(match_glob("*", "anything/with/slashes"));
    }

    #[test]
    fn rules_pick_the_first_match() {
        assert_eq!(color_rule_for("places/folder").folder, "closed");
        assert_eq!(color_rule_for("status/folder-open").folder, "open");
        assert_eq!(color_rule_for("apps/foo").frame, vec![ElementRole::Body]);
        assert!(color_rule_for("mimetypes/application-pdf").box_.is_some());
    }

    #[test]
    fn own_icons_render_in_the_palette() {
        let assets = assets();
        let palette = Palette { tile: "#9ecaff".into(), glyph: "#003258".into(), back: "#7ba7db".into() };
        let text = assets.read_text("src/own/mimetypes/text-x-generic.svg").unwrap();
        let out = color_icon(&text, "mimetypes", "text-x-generic", &palette, None).unwrap();
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink"), "{out}");
        assert!(out.contains("dx-content"));
        assert!(!out.contains("@tile"));
        let folder = assets.read_text("src/own/places/user-home.svg").unwrap();
        let out = color_icon(&folder, "places", "user-home", &palette, None).unwrap();
        assert!(out.contains("linearGradient"), "the folder is drawn from gradients");
    }
}
