//! Inlining an SVG document: scoping its CSS, rewriting ids and references,
//! and rendering it into one or more slots.

use std::collections::HashSet;

use crate::color::{self, Slot};
use crate::error::{DuxError, Result};

use super::clip::ClipState;
use super::css::{overflow_visible_style, rewrite_url_refs, scope_css};
use super::{Attr, Document, NodeId, is_drop_element};

/// The root's presentation attributes that do not carry into the inlined
/// output.
const ROOT_DROP_ATTRS: [&str; 14] = [
    "viewBox",
    "width",
    "height",
    "x",
    "y",
    "preserveAspectRatio",
    "version",
    "baseProfile",
    "zoomAndPan",
    "contentScriptType",
    "contentStyleType",
    "transform",
    "id",
    "overflow",
];

pub(super) fn is_text_element(local: &str) -> bool {
    matches!(local, "text" | "tspan" | "textPath" | "tref" | "altGlyph")
}

fn has_local_href(local: &str) -> bool {
    matches!(local, "use" | "image" | "feImage" | "tref" | "textPath" | "mpath" | "linearGradient" | "radialGradient" | "pattern" | "filter")
}

/// Where an element sits while it is inlined.
#[derive(Clone, Debug, Default)]
pub(super) struct InlineCtx {
    pub text: bool,
    pub defs: bool,
    pub clip: bool,
    pub clip_rule: String,
    pub depth: usize,
}

/// Renders one document into slots, collecting its stylesheets as it walks.
pub(super) struct SvgInliner<'a> {
    pub doc: &'a Document,
    pub prefix: &'a str,
    pub css: Vec<String>,
    pub out: String,
    pub drawn: usize,
    pub copied: usize,
    pub clips: ClipState,
}

impl<'a> SvgInliner<'a> {
    pub fn new(doc: &'a Document, root: NodeId) -> Self {
        Self { doc, prefix: color::ID_PREFIX, css: Vec::new(), out: String::new(), drawn: 0, copied: 0, clips: ClipState::new(doc, root) }
    }

    /// The output attributes of `id`: namespaces qualified, ids and classes
    /// prefixed, references rewritten, unsafe attributes dropped.
    pub fn attrs(&self, id: NodeId, local: &str, skip: Option<&HashSet<&str>>) -> Result<Vec<Attr>> {
        let mut res = Vec::with_capacity(self.doc.element(id).attrs.len());
        for a in &self.doc.element(id).attrs {
            let qual = match a.space.as_str() {
                color::XLINK_NS => format!("xlink:{}", a.name),
                color::XML_NS => format!("xml:{}", a.name),
                "" => a.name.clone(),
                _ => continue,
            };
            if a.space.is_empty() && (skip.is_some_and(|skip| skip.contains(a.name.as_str())) || a.name.to_lowercase().starts_with("on")) {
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
                val = rewrite_url_refs(&val, self.prefix);
            }
            res.push(Attr { space: String::new(), name: qual, value: val });
        }
        Ok(res)
    }

    pub fn children(&mut self, id: NodeId, ctx: &InlineCtx) -> Result<()> {
        if ctx.text {
            let text = self.doc.element(id).text.clone();
            if !text.is_empty() {
                self.out.push_str(&color::esc_text(&text));
            }
        }
        let children = self.doc.element(id).children.clone();
        for child in children {
            self.element(child, ctx)?;
            if ctx.text {
                let tail = self.doc.element(child).tail.clone();
                if !tail.is_empty() {
                    self.out.push_str(&color::esc_text(&tail));
                }
            }
        }
        Ok(())
    }

    pub fn write_attrs(&mut self, attrs: &[Attr]) {
        for a in attrs {
            self.out.push(' ');
            self.out.push_str(&a.name);
            self.out.push_str("=\"");
            self.out.push_str(&color::esc_attr(&a.value));
            self.out.push('"');
        }
    }

    /// Writes `id`'s start tag, its children and its end tag.
    pub fn open(&mut self, id: NodeId, attrs: &[Attr], ctx: &InlineCtx) -> Result<()> {
        let local = self.doc.element(id).local.clone();
        self.out.push('<');
        self.out.push_str(&local);
        self.write_attrs(attrs);
        let before = self.out.len();
        self.out.push('>');
        self.children(id, ctx)?;
        if self.out.len() == before + 1 {
            self.out.truncate(self.out.len() - 1);
            self.out.push_str("/>");
        } else {
            self.out.push_str("</");
            self.out.push_str(&local);
            self.out.push('>');
        }
        Ok(())
    }

    pub fn element(&mut self, id: NodeId, ctx: &InlineCtx) -> Result<()> {
        let el = self.doc.element(id);
        if !el.space.is_empty() && el.space != color::SVG_NS {
            return Ok(());
        }
        let local = el.local.clone();
        if local == "style" {
            let kind = self.doc.attr(id, "type").trim().to_lowercase();
            let kind = if kind.is_empty() { "text/css".to_string() } else { kind };
            if kind == "text/css" {
                self.css.push(self.doc.iter_text(id));
            }
            return Ok(());
        }
        if is_drop_element(&local) {
            return Ok(());
        }
        if ctx.clip {
            return self.clip_content(id, ctx);
        }
        if local == "clipPath" {
            return self.clip_mask(id, ctx);
        }
        self.drawn += 1;
        let mut attrs = self.attrs(id, &local, None)?;
        let mut ctx = ctx.clone();
        let mut wrap = None;
        if self.clips.active {
            let (next_attrs, next_wrap) = self.clip_refs(id, attrs);
            attrs = next_attrs;
            let rule = self.clips.prop(self.doc, id, "clip-rule");
            if !rule.is_empty() {
                ctx.clip_rule = rule;
            }
            wrap = next_wrap;
        }
        if let Some(wrap) = &wrap {
            self.out.push_str("<g");
            self.write_attrs(wrap);
            self.out.push('>');
        }
        ctx.text = ctx.text || is_text_element(&local);
        ctx.defs = ctx.defs || local == "defs";
        self.open(id, &attrs, &ctx)?;
        if wrap.is_some() {
            self.out.push_str("</g>");
        }
        Ok(())
    }
}

/// Whether the root's `overflow` keeps content visible.
fn overflow_visible(doc: &Document, root: NodeId) -> bool {
    let overflow = doc.attr(root, "overflow").trim();
    if overflow == "visible" || overflow == "auto" {
        return true;
    }
    overflow_visible_style(doc.attr(root, "style"))
}

/// Renders `root` inside `slot` with optional viewport clipping.
pub fn inline_svg(doc: &Document, slot: Slot, clip: bool) -> Result<String> {
    Ok(inline_svg_slots(doc, &[slot], clip)?.remove(0))
}

/// Walks `root` once and renders it for each slot.
pub fn inline_svg_slots(doc: &Document, slots: &[Slot], clip: bool) -> Result<Vec<String>> {
    let root = doc.root();
    let mut placed = Vec::with_capacity(slots.len());
    for slot in slots {
        placed.push(doc.place_viewport(root, *slot)?);
    }
    let mut inliner = SvgInliner::new(doc, root);
    inliner.children(root, &InlineCtx::default())?;
    if inliner.drawn == 0 {
        return Err(DuxError::skip("empty"));
    }
    let scope = {
        let root_id = doc.attr(root, "id");
        if root_id.is_empty() { color::SCOPE_ID.to_string() } else { format!("{}{root_id}", color::ID_PREFIX) }
    };
    let root_skip: HashSet<&str> = ROOT_DROP_ATTRS.iter().copied().collect();
    let root_attrs = inliner.attrs(root, "svg", Some(&root_skip))?;
    let (root_attrs, root_clip) = if inliner.clips.active { inliner.root_clip(root, root_attrs) } else { (root_attrs, String::new()) };
    let attrs: String = root_attrs.iter().map(|a| format!(" {}=\"{}\"", a.name, color::esc_attr(&a.value))).collect();
    let mut css = String::new();
    for sheet in &inliner.css {
        css.push_str(&scope_css(sheet, &scope, color::ID_PREFIX, Some(&inliner.clips))?);
    }
    let mut inner = std::mem::take(&mut inliner.out);
    if !root_clip.is_empty() {
        inner = format!("<g mask=\"url(#{})\">{inner}</g>", color::esc_attr(&root_clip));
    }
    let overflow_visible = overflow_visible(doc, root);
    let mut found = Vec::with_capacity(placed.len());
    for (transform, viewport) in placed {
        let mut parts = String::new();
        if !css.is_empty() {
            parts.push_str(&format!("<style type=\"text/css\">{}</style>", color::esc_text(&css)));
        }
        let mut body = format!("<g id=\"{}\" transform=\"{transform}\"{attrs}>{inner}</g>", color::esc_attr(&scope));
        if clip && !overflow_visible {
            let [x, y, w, h] = viewport.map(|v| color::fmt_num(v, 4));
            parts.push_str(&format!(
                "<mask id=\"{}\" maskUnits=\"userSpaceOnUse\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\"><rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#fff\"/></mask>",
                color::CLIP_ID
            ));
            body = format!("<g mask=\"url(#{})\">{body}</g>", color::CLIP_ID);
        }
        parts.push_str(&body);
        found.push(parts);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <style>.st0 { fill: #ff0000 }</style>
  <g id="g1" class="st0" onclick="alert(1)" fill="url(#grad)">
    <rect x="4" y="4" width="20" height="10"/>
    <path d="M0 0h10v10z" style="stroke:#000"/>
  </g>
  <linearGradient id="grad"><stop offset="0" stop-color="#fff"/></linearGradient>
</svg>"##;

    #[test]
    fn inlines_and_prefixes() {
        let doc = Document::parse(DOC.as_bytes()).unwrap();
        let out = inline_svg(&doc, Slot { x: 0.0, y: 0.0, size: 64.0 }, true).unwrap();
        assert!(out.contains("<style type=\"text/css\">#dx-content .c-st0{fill: #ff0000}</style>"), "{out}");
        assert!(out.contains("id=\"c-g1\""), "{out}");
        assert!(out.contains("class=\"c-st0\""), "{out}");
        assert!(out.contains("fill=\"url(#c-grad)\""), "{out}");
        assert!(!out.contains("onclick"), "event handlers are dropped: {out}");
        assert!(out.contains("<linearGradient id=\"c-grad\">"), "{out}");
    }

    #[test]
    fn external_references_are_refused() {
        let doc = Document::parse(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><image href="https://example.com/x.png"/></svg>"#).unwrap();
        let err = inline_svg(&doc, Slot { x: 0.0, y: 0.0, size: 64.0 }, false).unwrap_err();
        assert_eq!(err.skip_reason(), Some("external-ref"));
    }

    #[test]
    fn empty_documents_are_skipped() {
        let doc = Document::parse(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><title>x</title></svg>"#).unwrap();
        let err = inline_svg(&doc, Slot { x: 0.0, y: 0.0, size: 64.0 }, false).unwrap_err();
        assert_eq!(err.skip_reason(), Some("empty"));
    }
}
