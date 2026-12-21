//! `clipPath` conversion: QtSvg ignores `clip-path`, so every `<clipPath>`
//! becomes a luminance `<mask>` of the same geometry painted white, and every
//! `clip-path` reference becomes a mask reference.

use std::collections::{HashMap, HashSet};

use crate::color;
use crate::error::{DuxError, Result};

use super::css::{Styles, cascade, decl_name, first_url_ref_id, find_url_ref_ids, style_decls};
use super::inline::{InlineCtx, SvgInliner, is_text_element};
use super::{Attr, Document, MAX_USE_DEPTH, NodeId, SVG_WORK, is_no_render, parse_length};

/// How many document sizes a converted mask's region reaches past the
/// document on each side, so it never crops what the clip would keep.
pub const CLIP_MASK_REACH: f64 = 100.0;
/// Caps the clipPaths visited when checking one clip for reference cycles.
pub const CLIP_CYCLE_WORK: usize = 1000;
/// Paints clip geometry as an opaque white mask whatever the vendor painted.
pub const CLIP_PAINT: &str = "fill:#fff;fill-opacity:1;stroke:none;opacity:1";
pub const CLIP_GROUP_OPACITY: &str = "opacity:1!important";

fn is_clip_shape(local: &str) -> bool {
    matches!(local, "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "text" | "use")
}

fn is_clip_drop_prop(name: &str) -> bool {
    matches!(
        name,
        "fill" | "fill-opacity" | "fill-rule" | "opacity" | "filter" | "mask" | "clip-path" | "clip-rule" | "paint-order" | "marker" | "marker-start" | "marker-mid" | "marker-end"
    )
}

/// Resolves clip references for one document being inlined.
pub struct ClipState {
    pub ids: HashMap<String, NodeId>,
    /// id → element local name, for the references checked in stylesheets.
    pub locals: HashMap<String, String>,
    pub root: NodeId,
    pub active: bool,
    pub styles: Option<Styles>,
    pub css: HashSet<&'static str>,
    pub refs: Option<HashSet<String>>,
    pub region: String,
    edges: HashMap<String, Vec<String>>,
    cyclic: HashMap<String, bool>,
}

impl ClipState {
    pub fn new(doc: &Document, root: NodeId) -> Self {
        let mut state = Self {
            ids: HashMap::new(),
            locals: HashMap::new(),
            root,
            active: false,
            styles: None,
            css: HashSet::new(),
            refs: None,
            region: String::new(),
            edges: HashMap::new(),
            cyclic: HashMap::new(),
        };
        let elements = doc.iter_from(root);
        state.active = elements.iter().any(|&id| doc.element(id).local == "clipPath");
        if !state.active {
            return state;
        }
        state.ids = doc.id_map();
        state.locals = state.ids.iter().map(|(id, &node)| (id.clone(), doc.element(node).local.clone())).collect();
        for &id in &elements {
            if doc.element(id).local == "style" {
                let text = doc.iter_text(id);
                for name in ["clip-path", "clip-rule", "mask", "display", "visibility"] {
                    if text.contains(name) {
                        state.css.insert(name);
                    }
                }
            }
        }
        if !state.css.is_empty()
            && let Ok(styles) = Styles::new(doc, root)
        {
            state.styles = Some(styles);
        }
        let mut rect = [0.0; 4];
        let mut size = 0.0;
        if let Some(b) = doc.document_box(root) {
            rect = [b[0], b[1], b[2] - b[0], b[3] - b[1]];
            size = rect[2].max(rect[3]);
        }
        if size <= 0.0 || !size.is_finite() {
            rect = [0.0; 4];
            size = color::CANVAS;
        }
        let pad = size * CLIP_MASK_REACH;
        state.region = format!(
            "maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            color::fmt_num(rect[0] - pad, 4),
            color::fmt_num(rect[1] - pad, 4),
            color::fmt_num(rect[2] + 2.0 * pad, 4),
            color::fmt_num(rect[3] + 2.0 * pad, 4)
        );
        state
    }

    /// `id`'s cascaded value for `name`, from its attribute, the stylesheet
    /// and its style.
    pub fn prop(&self, doc: &Document, id: NodeId, name: &str) -> String {
        let mut val = doc.attr(id, name).to_string();
        let (mut css_normal, mut css_important) = (HashMap::new(), HashMap::new());
        if self.styles.is_some()
            && self.css.contains(name)
            && let Some(styles) = &self.styles
            && let Ok((normal, important)) = styles.match_element(doc, id)
        {
            css_normal = normal;
            css_important = important;
        }
        let (inline, marked) = cascade(doc.attr(id, "style"));
        for layer in [&css_normal, &inline, &css_important, &marked] {
            if let Some(v) = layer.get(name) {
                val = v.clone();
            }
        }
        let val = val.trim();
        if val == "inherit" { String::new() } else { val.to_string() }
    }

    /// The id of the `<clipPath>` `id` is clipped by.
    pub fn clip_id(&self, doc: &Document, id: NodeId) -> Option<String> {
        let clip = first_url_ref_id(&self.prop(doc, id, "clip-path"))?;
        if self.locals.get(&clip).is_some_and(|local| local == "clipPath") { Some(clip) } else { None }
    }

    /// `id`'s mask property when it masks anything.
    pub fn mask_value(&self, doc: &Document, id: NodeId) -> String {
        let value = self.prop(doc, id, "mask");
        if value == "none" { String::new() } else { value }
    }

    /// The clipPaths the mask made from clipPath `id` refers to.
    fn clip_edges(&mut self, doc: &Document, id: &str) -> Vec<String> {
        if let Some(found) = self.edges.get(id) {
            return found.clone();
        }
        let mut found = Vec::new();
        let Some(&node) = self.ids.get(id) else {
            self.edges.insert(id.to_string(), found.clone());
            return found;
        };
        for el in doc.iter_from(node) {
            let mut node = Some(el);
            let mut depth = 0;
            while let Some(current) = node {
                if depth > MAX_USE_DEPTH {
                    break;
                }
                if let Some(reference) = self.clip_id(doc, current) {
                    found.push(reference);
                }
                if doc.element(current).local != "use" {
                    break;
                }
                let href = doc.href(current);
                node = href.strip_prefix('#').and_then(|target| self.ids.get(target).copied());
                depth += 1;
            }
        }
        self.edges.insert(id.to_string(), found.clone());
        found
    }

    /// Whether clipPath `id` reaches itself through clip references.
    fn is_cyclic(&mut self, doc: &Document, id: &str) -> bool {
        if let Some(found) = self.cyclic.get(id) {
            return *found;
        }
        let mut seen = HashSet::new();
        let mut stack = self.clip_edges(doc, id);
        let mut found = false;
        let mut work = 0;
        while let Some(next) = stack.pop() {
            if work > CLIP_CYCLE_WORK {
                found = true;
                break;
            }
            work += 1;
            if next == id {
                found = true;
                break;
            }
            if !seen.insert(next.clone()) {
                continue;
            }
            stack.extend(self.clip_edges(doc, &next));
        }
        self.cyclic.insert(id.to_string(), found);
        found
    }

    /// Whether any element in `id`'s subtree has an id something refers to.
    fn referenced(&mut self, doc: &Document, id: NodeId) -> bool {
        let refs = self.refs.get_or_insert_with(|| referenced_ids(doc));
        for node in doc.iter_from(id) {
            let node_id = doc.attr(node, "id");
            if !node_id.is_empty() && refs.contains(node_id) {
                return true;
            }
        }
        false
    }

    /// Drops the clip references handled by the masks on individual
    /// elements from a declaration block.
    pub fn omit_converted_clips(&self, block: &str) -> String {
        if !block.contains("clip-path") {
            return block.to_string();
        }
        let kept: Vec<String> = style_decls(block)
            .into_iter()
            .filter(|decl| {
                if decl_name(decl) == "clip-path"
                    && let Some((_, value)) = decl.split_once(':')
                    && let Some(id) = first_url_ref_id(value)
                    && self.locals.get(&id).is_some_and(|local| local == "clipPath")
                {
                    return false;
                }
                true
            })
            .collect();
        kept.join(";")
    }
}

/// The ids something in the document refers to: `#id` hrefs, `url(#id)` in
/// attributes and stylesheets.
pub fn referenced_ids(doc: &Document) -> HashSet<String> {
    let mut found = HashSet::new();
    for id in doc.iter() {
        let href = doc.href(id);
        if let Some(target) = href.strip_prefix('#') {
            found.insert(target.to_string());
        }
        for attr in &doc.element(id).attrs {
            found.extend(find_url_ref_ids(&attr.value));
        }
        if doc.element(id).local == "style" {
            found.extend(find_url_ref_ids(&doc.iter_text(id)));
        }
    }
    found
}

/// Drops attributes and style declarations named in `drop`, then appends
/// `style` and `extra`. A style it does not change is kept as written.
pub fn edit_attrs(attrs: Vec<Attr>, drop: impl Fn(&str) -> bool, mut style: String, extra: Vec<Attr>) -> Vec<Attr> {
    let mut out = Vec::with_capacity(attrs.len() + extra.len() + 1);
    for attr in attrs {
        if attr.name == "style" {
            let decls = style_decls(&attr.value);
            let mut kept: Vec<String> = decls.iter().filter(|decl| !drop(&decl_name(decl))).cloned().collect();
            if !style.is_empty() {
                kept.push(std::mem::take(&mut style));
            } else if kept.len() == decls.len() {
                kept = vec![attr.value.clone()];
            }
            if !kept.is_empty() {
                out.push(Attr { space: String::new(), name: "style".to_string(), value: kept.join(";") });
            }
            continue;
        }
        if !drop(&attr.name) {
            out.push(attr);
        }
    }
    if !style.is_empty() {
        out.push(Attr { space: String::new(), name: "style".to_string(), value: style });
    }
    out.extend(extra);
    out
}

impl SvgInliner<'_> {
    fn mask_ref(&self, id: &str) -> String {
        format!("url(#{}{id})", self.prefix)
    }

    /// Makes `reference` the element's only mask, inline when a stylesheet
    /// could override the attribute.
    fn set_mask(&self, attrs: Vec<Attr>, reference: &str) -> Vec<Attr> {
        let drop = |name: &str| name == "mask" || name == "clip-path";
        if self.clips.styles.is_some() && (self.clips.css.contains("clip-path") || self.clips.css.contains("mask")) {
            return edit_attrs(attrs, drop, format!("mask:{reference}!important"), Vec::new());
        }
        edit_attrs(attrs, drop, String::new(), vec![Attr { space: String::new(), name: "mask".to_string(), value: reference.to_string() }])
    }

    /// Turns `id`'s clip-path into a mask. When it already has a mask, the
    /// clip moves to a wrapping group that takes over its transform.
    pub(super) fn clip_refs(&mut self, id: NodeId, mut attrs: Vec<Attr>) -> (Vec<Attr>, Option<Vec<Attr>>) {
        let Some(clip_id) = self.clips.clip_id(self.doc, id) else {
            return (attrs, None);
        };
        let mask = self.clips.mask_value(self.doc, id);
        if mask.is_empty() {
            let reference = self.mask_ref(&clip_id);
            return (self.set_mask(attrs, &reference), None);
        }
        let mut wrap = Vec::new();
        if let Some(pos) = attrs.iter().position(|a| a.name == "transform") {
            wrap.push(attrs.remove(pos));
        }
        wrap.push(Attr { space: String::new(), name: "mask".to_string(), value: self.mask_ref(&clip_id) });
        (self.set_mask(attrs, &super::rewrite_url_refs(&mask, self.prefix)), Some(wrap))
    }

    /// Strips the root's clip-path and returns the mask id its content
    /// should wear.
    pub(super) fn root_clip(&self, root: NodeId, attrs: Vec<Attr>) -> (Vec<Attr>, String) {
        let Some(id) = self.clips.clip_id(self.doc, root) else {
            return (attrs, String::new());
        };
        (edit_attrs(attrs, |name| name == "clip-path", String::new(), Vec::new()), format!("{}{id}", self.prefix))
    }

    /// Writes `<clipPath>` `id` as a `<mask>` of its geometry painted white.
    pub(super) fn clip_mask(&mut self, id: NodeId, ctx: &InlineCtx) -> Result<()> {
        let clip_id = self.doc.attr(id, "id").to_string();
        if clip_id.is_empty() {
            return Ok(());
        }
        self.drawn += 1;
        let units = if self.doc.attr(id, "clipPathUnits").trim() == "objectBoundingBox" { "objectBoundingBox" } else { "userSpaceOnUse" };
        let mut rule = self.clips.prop(self.doc, id, "clip-rule");
        if rule.is_empty() {
            rule = ctx.clip_rule.clone();
        }
        if rule.is_empty() {
            rule = "nonzero".to_string();
        }
        let mut group = vec![Attr { space: String::new(), name: "fill-rule".to_string(), value: rule }];
        group.push(clip_group_style(&[]));
        if let Some(t) = self.doc.lookup_attr(id, "transform") {
            group.push(Attr { space: String::new(), name: "transform".to_string(), value: t.to_string() });
        }
        let reference = self.clips.clip_id(self.doc, id);
        if let Some(reference) = reference
            && !self.clips.is_cyclic(self.doc, &reference)
        {
            group.push(Attr { space: String::new(), name: "mask".to_string(), value: self.mask_ref(&reference) });
        }
        if !ctx.defs {
            self.out.push_str("<defs>");
        }
        self.out.push_str(&format!(
            "<mask id=\"{}\" {} maskContentUnits=\"{units}\"><g",
            color::esc_attr(&format!("{}{clip_id}", self.prefix)),
            self.clips.region
        ));
        self.write_attrs(&group);
        self.out.push('>');
        let inner = InlineCtx { defs: true, clip: true, depth: ctx.depth, ..Default::default() };
        self.children(id, &inner)?;
        self.out.push_str("</g></mask>");
        // Ids inside the clip stay usable by whatever else refers to them.
        let children = self.doc.element(id).children.clone();
        for child in children {
            if self.clips.referenced(self.doc, child) {
                self.element(child, &InlineCtx { defs: true, ..Default::default() })?;
            }
        }
        if !ctx.defs {
            self.out.push_str("</defs>");
        }
        Ok(())
    }

    /// `id`'s clip-rule and the attributes carrying the rest of its clip
    /// behaviour onto its mask copy.
    fn clip_geometry(&mut self, id: NodeId) -> (String, Vec<Attr>) {
        let mut attrs = Vec::new();
        for key in ["display", "visibility"] {
            let value = self.clips.prop(self.doc, id, key);
            if !value.is_empty() {
                attrs.push(Attr { space: String::new(), name: key.to_string(), value });
            }
        }
        let reference = self.clips.clip_id(self.doc, id);
        if let Some(reference) = reference
            && !self.clips.is_cyclic(self.doc, &reference)
        {
            attrs.push(Attr { space: String::new(), name: "mask".to_string(), value: self.mask_ref(&reference) });
        }
        (self.clips.prop(self.doc, id, "clip-rule"), attrs)
    }

    /// Writes one element of a clipPath as white mask geometry.
    pub(super) fn clip_content(&mut self, id: NodeId, ctx: &InlineCtx) -> Result<()> {
        let local = self.doc.element(id).local.clone();
        if is_no_render(&local) {
            return Ok(());
        }
        if local == "use" && self.clip_use(id, ctx)? {
            return Ok(());
        }
        self.drawn += 1;
        let attrs = self.attrs(id, &local, None)?;
        let (rule, geometry) = self.clip_geometry(id);
        let mut paint = CLIP_PAINT.to_string();
        if !rule.is_empty() {
            paint.push_str(";fill-rule:");
            paint.push_str(&rule);
        }
        let drop = |name: &str| is_clip_drop_prop(name) || name.starts_with("stroke") || matches!(name, "id" | "class" | "display" | "visibility");
        let attrs = edit_attrs(attrs, drop, paint.clone(), geometry);
        let mut ctx = ctx.clone();
        ctx.text = ctx.text || is_text_element(&local);
        self.open(id, &attrs, &ctx)
    }

    /// Writes a `<use>` inside a clipPath as a copy of the shape it shows, so
    /// the copy is white whatever paint the original carries. Returns whether
    /// it handled the element.
    fn clip_use(&mut self, id: NodeId, ctx: &InlineCtx) -> Result<bool> {
        let href = self.doc.href(id);
        let Some(target_id) = href.strip_prefix('#') else { return Ok(false) };
        if ctx.depth >= MAX_USE_DEPTH {
            return Ok(false);
        }
        let Some(&target) = self.clips.ids.get(target_id) else { return Ok(false) };
        let target_el = self.doc.element(target);
        if !is_clip_shape(&target_el.local) || (!target_el.space.is_empty() && target_el.space != color::SVG_NS) {
            return Ok(false);
        }
        self.drawn += 1;
        self.copied += self.doc.iter_from(target).len();
        if self.copied > SVG_WORK {
            return Err(DuxError::skip("svg-complex"));
        }
        let mut transform = self.doc.attr(id, "transform").trim().to_string();
        let x = parse_length(self.doc.attr(id, "x")).unwrap_or(0.0);
        let y = parse_length(self.doc.attr(id, "y")).unwrap_or(0.0);
        if x != 0.0 || y != 0.0 {
            transform = format!("{transform} translate({} {})", color::fmt_num(x, 4), color::fmt_num(y, 4)).trim().to_string();
        }
        let mut group = Vec::new();
        if !transform.is_empty() {
            group.push(Attr { space: String::new(), name: "transform".to_string(), value: transform });
        }
        let (rule, geometry) = self.clip_geometry(id);
        if !rule.is_empty() {
            group.push(Attr { space: String::new(), name: "fill-rule".to_string(), value: rule });
        }
        group.extend(geometry.iter().cloned());
        group.push(clip_group_style(&geometry));
        self.out.push_str("<g");
        self.write_attrs(&group);
        self.out.push('>');
        let inner = InlineCtx { depth: ctx.depth + 1, ..ctx.clone() };
        self.element(target, &inner)?;
        self.out.push_str("</g>");
        Ok(true)
    }
}

/// Keeps vendor `g` rules off a synthetic group and preserves visibility
/// resolved for the source element, when the group is a copy of a use.
pub fn clip_group_style(geometry: &[Attr]) -> Attr {
    let mut display = "inline";
    let mut visibility = "visible";
    for attr in geometry {
        match attr.name.as_str() {
            "display" => display = &attr.value,
            "visibility" => visibility = &attr.value,
            _ => {}
        }
    }
    Attr {
        space: String::new(),
        name: "style".to_string(),
        value: format!("{CLIP_GROUP_OPACITY};display:{display}!important;visibility:{visibility}!important"),
    }
}
