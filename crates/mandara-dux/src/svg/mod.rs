//! Untrusted-safe SVG parsing: a strict XML reader into an arena DOM with
//! namespace resolution, plus viewport mapping and element dropping.
//!
//! The rest of Dux's SVG work (CSS scoping, inlining, geometry analysis and
//! ink rendering) builds on [`Document`].

use std::collections::HashMap;

use flate2::read::GzDecoder;

use crate::color::{self, Slot};
use crate::error::{DuxError, Result};
use crate::raster::MAX_SOURCE_BYTES;

mod clip;
mod css;
mod analyze;
mod geometry;
mod inline;

pub use clip::*;
pub use css::*;
pub use analyze::*;
pub use geometry::*;
pub use inline::*;

/// Caps element walks, `<use>` expansions and stylesheet rule matching per
/// document.
pub const SVG_WORK: usize = 20000;
/// Caps ink grid cell visits per SVG.
pub const SVG_GRID_WORK: u64 = 2_000_000;
/// Line segments each Bezier curve is sampled into for outlines.
pub const CURVE_STEPS: usize = 8;
/// Maximum nested `<use>` expansion depth.
pub const MAX_USE_DEPTH: usize = 8;

/// One attribute of an SVG element, with its namespace and original order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attr {
    /// The namespace URI (`""` for none).
    pub space: String,
    /// The local name.
    pub name: String,
    pub value: String,
}

/// An element in a [`Document`]'s arena.
#[derive(Clone, Debug)]
pub struct Element {
    pub space: String,
    pub local: String,
    pub attrs: Vec<Attr>,
    pub text: String,
    pub tail: String,
    pub children: Vec<NodeId>,
    pub parent: Option<NodeId>,
}

/// Address of an element in its [`Document`].
pub type NodeId = usize;

/// A parsed SVG document: an arena of elements addressed by [`NodeId`].
#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Element>,
    root: NodeId,
}

/// Where a document's user space lands in a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub tx: f64,
    pub ty: f64,
    pub sx: f64,
    pub sy: f64,
    /// The canvas rectangle: x, y, width, height.
    pub rect: [f64; 4],
}

/// Whether `local` is an element stripped during inlining.
pub fn is_drop_element(local: &str) -> bool {
    matches!(local, "metadata" | "title" | "desc" | "script" | "foreignObject" | "style")
}

/// Whether `local` is an element whose children never draw where they
/// stand.
pub fn is_no_render(local: &str) -> bool {
    matches!(
        local,
        "defs"
            | "clipPath"
            | "mask"
            | "pattern"
            | "symbol"
            | "marker"
            | "linearGradient"
            | "radialGradient"
            | "filter"
            | "metadata"
            | "title"
            | "desc"
            | "script"
            | "foreignObject"
            | "style"
    )
}

impl Document {
    /// Parses an SVG or gzip-compressed (`.svgz`) document.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let data = if data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b {
            use std::io::Read as _;
            let mut out = Vec::new();
            GzDecoder::new(data).take(MAX_SOURCE_BYTES as u64 + 1).read_to_end(&mut out).map_err(|_| DuxError::skip("bad-gzip"))?;
            if out.len() > MAX_SOURCE_BYTES {
                return Err(DuxError::skip("too-large"));
            }
            out
        } else {
            data.to_vec()
        };
        let document = parse_xml_document(&data)?;
        let root = document.root();
        let root_el = document.element(root);
        if root_el.local != "svg" || (!root_el.space.is_empty() && root_el.space != color::SVG_NS) {
            return Err(DuxError::skip("not-svg"));
        }
        Ok(document)
    }

    /// The document's root element.
    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn element(&self, id: NodeId) -> &Element {
        &self.nodes[id]
    }

    pub fn element_mut(&mut self, id: NodeId) -> &mut Element {
        &mut self.nodes[id]
    }

    /// The value of unnamespaced attribute `name`, if present.
    pub fn lookup_attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.lookup_attr_ns(id, "", name)
    }

    /// The value of unnamespaced attribute `name`, or `""`.
    pub fn attr(&self, id: NodeId, name: &str) -> &str {
        self.lookup_attr(id, name).unwrap_or("")
    }

    /// The value of attribute `(space, name)`, if present.
    pub fn lookup_attr_ns(&self, id: NodeId, space: &str, name: &str) -> Option<&str> {
        self.nodes[id].attrs.iter().find(|a| a.space == space && a.name == name).map(|a| a.value.as_str())
    }

    /// The value of attribute `(space, name)`, or `""`.
    pub fn attr_ns(&self, id: NodeId, space: &str, name: &str) -> &str {
        self.lookup_attr_ns(id, space, name).unwrap_or("")
    }

    /// Updates or appends unnamespaced attribute `name`.
    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        let attrs = &mut self.nodes[id].attrs;
        if let Some(attr) = attrs.iter_mut().find(|a| a.space.is_empty() && a.name == name) {
            attr.value = value.to_string();
            return;
        }
        attrs.push(Attr { space: String::new(), name: name.to_string(), value: value.to_string() });
    }

    /// The trimmed `href` or `xlink:href` attribute.
    pub fn href(&self, id: NodeId) -> String {
        let href = self.attr(id, "href");
        if !href.is_empty() {
            return href.trim().to_string();
        }
        self.attr_ns(id, color::XLINK_NS, "href").trim().to_string()
    }

    /// Concatenated text inside `id` and its descendants (excluding its own
    /// tail).
    pub fn iter_text(&self, id: NodeId) -> String {
        fn walk(doc: &Document, id: NodeId, out: &mut String) {
            out.push_str(&doc.nodes[id].text);
            for &child in &doc.nodes[id].children {
                walk(doc, child, out);
                out.push_str(&doc.nodes[child].tail);
            }
        }
        let mut out = String::new();
        walk(self, id, &mut out);
        out
    }

    /// `id` and all its descendants in pre-order.
    pub fn iter_from(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            out.push(node);
            stack.extend(self.nodes[node].children.iter().rev().copied());
        }
        out
    }

    /// The whole document in pre-order.
    pub fn iter(&self) -> Vec<NodeId> {
        self.iter_from(self.root)
    }

    /// Element ids to their address (a later duplicate wins).
    pub fn id_map(&self) -> HashMap<String, NodeId> {
        let mut ids = HashMap::new();
        for node in self.iter() {
            let id = self.attr(node, "id");
            if !id.is_empty() {
                ids.insert(id.to_string(), node);
            }
        }
        ids
    }

    /// Removes the elements at `indices` (in [`Document::iter`] pre-order)
    /// from the tree.
    pub fn drop_elements(&mut self, indices: &[usize]) -> Result<()> {
        let elements = self.iter();
        let mut seen = vec![false; elements.len()];
        let mut doomed = Vec::with_capacity(indices.len());
        for &idx in indices {
            if idx >= elements.len() {
                return Err(DuxError::skip("mark"));
            }
            let node = elements[idx];
            if self.nodes[node].parent.is_none() || seen[idx] {
                return Err(DuxError::skip("mark"));
            }
            seen[idx] = true;
            doomed.push(node);
        }
        for node in doomed {
            let parent = self.nodes[node].parent.ok_or_else(|| DuxError::skip("mark"))?;
            if !self.remove_child(parent, node) {
                return Err(DuxError::skip("mark"));
            }
        }
        Ok(())
    }

    /// Appends a shallow copy of `id` (its attributes, no text or children)
    /// to the arena without a parent, and returns its address.
    pub fn shallow_copy(&mut self, id: NodeId) -> NodeId {
        let mut node = self.nodes[id].clone();
        node.children = Vec::new();
        node.parent = None;
        node.text = String::new();
        node.tail = String::new();
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub(super) fn remove_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        let children = &mut self.nodes[parent].children;
        if let Some(pos) = children.iter().position(|&c| c == child) {
            children.remove(pos);
            return true;
        }
        false
    }

    /// `(tx, ty, sx, sy, viewport)` mapping document user space into `slot`.
    pub fn viewport_map(&self, id: NodeId, slot: Slot) -> Result<Viewport> {
        let vb = match parse_finite_view_box(self.attr(id, "viewBox")) {
            Some(vb) => {
                if vb[2] == 0.0 || vb[3] == 0.0 {
                    return Err(DuxError::skip("empty-viewbox"));
                }
                vb
            }
            None => {
                let (Some(w), Some(h)) = (parse_length(self.attr(id, "width")), parse_length(self.attr(id, "height"))) else {
                    return Err(DuxError::skip("no-size"));
                };
                [0.0, 0.0, w, h]
            }
        };
        let (w, h) = match (parse_length(self.attr(id, "width")), parse_length(self.attr(id, "height"))) {
            (None, None) => (vb[2], vb[3]),
            (None, Some(h)) => (h * vb[2] / vb[3], h),
            (Some(w), None) => (w, w * vb[3] / vb[2]),
            (Some(w), Some(h)) => (w, h),
        };
        if w <= 0.0 || h <= 0.0 {
            return Err(DuxError::skip("no-size"));
        }
        let (vx, vy, vw, vh) = slot.fit_box(w, h);
        let (mut sx, mut sy) = (vw / vb[2], vh / vb[3]);
        let (align, slice) = parse_aspect(self.attr(id, "preserveAspectRatio"));
        let (mut tx, mut ty) = (vx, vy);
        if align != "none" {
            let mut scale = sx.min(sy);
            if slice {
                scale = sx.max(sy);
            }
            let ax = match &align[..4] {
                "xMin" => 0.0,
                "xMid" => 0.5,
                _ => 1.0,
            };
            let ay = match &align[4..] {
                "YMin" => 0.0,
                "YMid" => 0.5,
                _ => 1.0,
            };
            tx += (vw - vb[2] * scale) * ax;
            ty += (vh - vb[3] * scale) * ay;
            sx = scale;
            sy = scale;
        }
        tx -= vb[0] * sx;
        ty -= vb[1] * sy;
        Ok(Viewport { tx, ty, sx, sy, rect: [vx, vy, vw, vh] })
    }

    /// The SVG transform string and canvas viewport rectangle placing `id`
    /// inside `slot`.
    pub fn place_viewport(&self, id: NodeId, slot: Slot) -> Result<(String, [f64; 4])> {
        let vp = self.viewport_map(id, slot)?;
        let scale = if vp.sx != vp.sy { format!("{} {}", color::fmt_num(vp.sx, 6), color::fmt_num(vp.sy, 6)) } else { color::fmt_num(vp.sx, 6) };
        Ok((format!("translate({} {}) scale({scale})", color::fmt_num(vp.tx, 4), color::fmt_num(vp.ty, 4)), vp.rect))
    }

    /// The SVG viewBox as `(x0, y0, x1, y1)`, falling back to
    /// `(0, 0, width, height)`.
    pub fn document_box(&self, id: NodeId) -> Option<[f64; 4]> {
        if let Some(vb) = parse_finite_view_box(self.attr(id, "viewBox")) {
            return Some([vb[0], vb[1], vb[0] + vb[2], vb[1] + vb[3]]);
        }
        let w = parse_length(self.attr(id, "width"));
        let h = parse_length(self.attr(id, "height"));
        match (w, h) {
            (Some(w), Some(h)) if w != 0.0 && h != 0.0 => Some([0.0, 0.0, w, h]),
            _ => None,
        }
    }
}

/// Parses an absolute SVG length into pixels; `None` for missing, relative
/// or invalid values.
pub fn parse_length(value: &str) -> Option<f64> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let (number, unit) = ["px", "pt", "pc", "mm", "cm", "in"].iter().find_map(|unit| text.strip_suffix(unit).map(|rest| (rest, *unit))).unwrap_or((text, ""));
    let number: f64 = number.trim().parse().ok()?;
    if !number.is_finite() {
        return None;
    }
    let factor = match unit {
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "mm" => 96.0 / 25.4,
        "cm" => 96.0 / 2.54,
        "in" => 96.0,
        _ => 1.0,
    };
    Some(number * factor)
}

fn parse_finite_view_box(value: &str) -> Option<[f64; 4]> {
    let vb = color::parse_view_box(value)?;
    if vb.iter().all(|v| v.is_finite()) { Some(vb) } else { None }
}

/// Parses `preserveAspectRatio` into `(align, slice)`.
pub fn parse_aspect(value: &str) -> (String, bool) {
    let mut align = "xMidYMid";
    let mut slice = false;
    for word in value.split_whitespace() {
        if word == "none" || is_aspect_align(word) {
            align = word;
        } else if word == "slice" {
            slice = true;
        }
    }
    (align.to_string(), slice)
}

fn is_aspect_align(word: &str) -> bool {
    let bytes = word.as_bytes();
    if bytes.len() != 8 || bytes[0] != b'x' || bytes[4] != b'Y' {
        return false;
    }
    let valid = |s: &str| matches!(s, "Min" | "Mid" | "Max");
    valid(&word[1..4]) && valid(&word[5..8])
}

pub(super) fn parse_xml_document(data: &[u8]) -> Result<Document> {
    let text = std::str::from_utf8(data).map_err(|_| DuxError::skip("invalid-xml"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = XmlParser { text, pos: 0, entities: HashMap::new(), nodes: Vec::new(), root: None };
    parser.parse()
}

struct XmlParser<'a> {
    text: &'a str,
    pos: usize,
    entities: HashMap<String, String>,
    nodes: Vec<Element>,
    root: Option<NodeId>,
}

impl XmlParser<'_> {
    fn parse(&mut self) -> Result<Document> {
        let mut stack: Vec<NodeId> = Vec::new();
        let mut scopes: Vec<HashMap<String, String>> = vec![HashMap::new()];
        while self.pos < self.text.len() {
            let rest = &self.text[self.pos..];
            if let Some(after) = rest.strip_prefix("<!--") {
                let Some(end) = after.find("-->") else { return Err(invalid()) };
                self.pos += 4 + end + 3;
            } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
                let Some(end) = after.find("]]>") else { return Err(invalid()) };
                let content = after[..end].to_string();
                self.char_data(&content, &mut stack)?;
                self.pos += 9 + end + 3;
            } else if rest.starts_with("<?") {
                let Some(end) = rest.find("?>") else { return Err(invalid()) };
                self.pos += end + 2;
            } else if rest.starts_with("<!") {
                let end = self.directive_end().ok_or_else(invalid)?;
                let directive = &self.text[self.pos + 2..end];
                if !parse_safe_entities(directive.as_bytes(), &mut self.entities) {
                    return Err(invalid());
                }
                self.pos = end + 1;
            } else if let Some(after) = rest.strip_prefix("</") {
                let mut cursor = Cursor { text: after, pos: 0 };
                let name = cursor.name().ok_or_else(invalid)?;
                self.pos = self.text.len() - after.len() + cursor.pos;
                self.skip_ws();
                if !self.text[self.pos..].starts_with('>') {
                    return Err(invalid());
                }
                self.pos += 1;
                let Some(node) = stack.pop() else { return Err(invalid()) };
                scopes.pop();
                let local = &self.nodes[node].local;
                let local = local.clone();
                if local != local_of(&name) {
                    return Err(invalid());
                }
            } else if rest.starts_with('<') {
                self.start_tag(&mut stack, &mut scopes)?;
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let raw = rest[..end].to_string();
                self.char_data(&raw, &mut stack)?;
                self.pos += end;
            }
        }
        if !stack.is_empty() {
            return Err(invalid());
        }
        let Some(root) = self.root else { return Err(invalid()) };
        Ok(Document { nodes: std::mem::take(&mut self.nodes), root })
    }

    fn start_tag(&mut self, stack: &mut Vec<NodeId>, scopes: &mut Vec<HashMap<String, String>>) -> Result<()> {
        let mut cursor = Cursor { text: &self.text[self.pos + 1..], pos: 0 };
        let name = cursor.name().ok_or_else(invalid)?;
        let mut raw_attrs: Vec<(String, String)> = Vec::new();
        let self_closing = loop {
            cursor.skip_ws();
            match cursor.peek() {
                Some(b'>') => {
                    cursor.pos += 1;
                    break false;
                }
                Some(b'/') if cursor.text[cursor.pos..].starts_with("/>") => {
                    cursor.pos += 2;
                    break true;
                }
                Some(_) => {
                    let attr = cursor.name().ok_or_else(invalid)?;
                    cursor.skip_ws();
                    if cursor.peek() != Some(b'=') {
                        return Err(invalid());
                    }
                    cursor.pos += 1;
                    cursor.skip_ws();
                    let quote = match cursor.peek() {
                        Some(q @ (b'"' | b'\'')) => q,
                        _ => return Err(invalid()),
                    };
                    cursor.pos += 1;
                    let start = cursor.pos;
                    while cursor.peek() != Some(quote) {
                        if cursor.pos >= cursor.text.len() {
                            return Err(invalid());
                        }
                        cursor.pos += 1;
                    }
                    let raw = &cursor.text[start..cursor.pos];
                    cursor.pos += 1;
                    let value = decode_entities(raw, &self.entities).ok_or_else(invalid)?;
                    if raw_attrs.iter().any(|(seen, _)| *seen == attr) {
                        return Err(invalid());
                    }
                    raw_attrs.push((attr, normalize_attr(&value)));
                }
                None => return Err(invalid()),
            }
        };
        self.pos = self.text.len() - cursor.text.len() + cursor.pos;

        let mut scope = scopes.last().cloned().unwrap_or_default();
        for (name, value) in &raw_attrs {
            if name == "xmlns" {
                scope.insert(String::new(), value.clone());
            } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                scope.insert(prefix.to_string(), value.clone());
            }
        }
        let (space, local) = resolve_name(&name, &scope, true);
        let attrs = raw_attrs
            .iter()
            .filter(|(name, _)| name != "xmlns" && !name.starts_with("xmlns:"))
            .map(|(name, value)| {
                let (space, local) = resolve_name(name, &scope, false);
                Attr { space, name: local, value: value.clone() }
            })
            .collect();
        let id = self.nodes.len();
        self.nodes.push(Element { space, local, attrs, text: String::new(), tail: String::new(), children: Vec::new(), parent: stack.last().copied() });
        if let Some(parent) = stack.last() {
            self.nodes[*parent].children.push(id);
        } else if self.root.replace(id).is_some() {
            return Err(invalid());
        }
        if !self_closing {
            stack.push(id);
            scopes.push(scope);
        }
        Ok(())
    }

    fn char_data(&mut self, raw: &str, stack: &mut [NodeId]) -> Result<()> {
        let text = decode_entities(raw, &self.entities).ok_or_else(invalid)?;
        let text = normalize_lines(&text);
        if stack.is_empty() {
            if text.trim().is_empty() {
                return Ok(());
            }
            return Err(invalid());
        }
        let parent = *stack.last().expect("non-empty stack");
        let parent_el = &mut self.nodes[parent];
        if parent_el.children.is_empty() {
            parent_el.text.push_str(&text);
        } else if let Some(&last) = parent_el.children.last() {
            self.nodes[last].tail.push_str(&text);
        }
        Ok(())
    }

    fn directive_end(&self) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut depth = 0usize;
        let mut i = self.pos + 2;
        while i < bytes.len() {
            match bytes[i] {
                b'[' => depth += 1,
                b']' => depth = depth.saturating_sub(1),
                b'>' if depth == 0 => return Some(i),
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn skip_ws(&mut self) {
        let rest = &self.text[self.pos..];
        self.pos += rest.len() - rest.trim_start().len();
    }
}

struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn name(&mut self) -> Option<String> {
        let bytes = self.text.as_bytes();
        let start = self.pos;
        if !bytes.get(start).is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'_' | b':')) {
            return None;
        }
        self.pos += 1;
        while bytes.get(self.pos).is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')) {
            self.pos += 1;
        }
        Some(self.text[start..self.pos].to_string())
    }
}

fn invalid() -> DuxError {
    DuxError::skip("invalid-xml")
}

fn local_of(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Resolves a qualified name against the namespace scope: elements take the
/// default namespace, attributes only a prefix's.
fn resolve_name(name: &str, scope: &HashMap<String, String>, is_element: bool) -> (String, String) {
    match name.split_once(':') {
        Some((prefix, local)) => (scope.get(prefix).cloned().unwrap_or_else(|| prefix.to_string()), local.to_string()),
        None => {
            let space = if is_element { scope.get("").cloned().unwrap_or_default() } else { String::new() };
            (space, name.to_string())
        }
    }
}

fn normalize_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn normalize_attr(text: &str) -> String {
    normalize_lines(text).replace(['\t', '\n'], " ")
}

fn decode_entities(text: &str, entities: &HashMap<String, String>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 1..];
        let end = after.find(';')?;
        let name = &after[..end];
        let replacement = match name {
            "amp" => "&".to_string(),
            "lt" => "<".to_string(),
            "gt" => ">".to_string(),
            "quot" => "\"".to_string(),
            "apos" => "'".to_string(),
            _ if name.starts_with("#x") || name.starts_with("#X") => char::from_u32(u32::from_str_radix(&name[2..], 16).ok()?)?.to_string(),
            _ if name.starts_with('#') => char::from_u32(name[1..].parse().ok()?)?.to_string(),
            _ => entities.get(name)?.clone(),
        };
        out.push_str(&replacement);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Collects literal `<!ENTITY name "value">` declarations; refuses anything
/// else (indirection, external entities) so untrusted XML cannot expand.
fn parse_safe_entities(directive: &[u8], dst: &mut HashMap<String, String>) -> bool {
    let text = String::from_utf8_lossy(directive);
    if !text.to_uppercase().contains("<!ENTITY") {
        return true;
    }
    let mut matched: Vec<(usize, usize, String, String)> = Vec::new();
    let mut from = 0;
    while let Some(idx) = text[from..].find("<!ENTITY") {
        let at = from + idx;
        match literal_entity(&text, at) {
            Some((end, name, value)) => {
                matched.push((at, end, name.to_string(), value.to_string()));
                from = end;
            }
            None => from = at + "<!ENTITY".len(),
        }
    }
    if matched.is_empty() {
        return false;
    }
    let mut rest = String::new();
    let mut last = 0;
    for (start, end, name, value) in &matched {
        rest.push_str(&text[last..*start]);
        last = *end;
        if dst.len() >= 64 || value.len() > 4096 || value.contains('&') || value.contains('%') {
            return false;
        }
        dst.insert(name.clone(), value.clone());
    }
    rest.push_str(&text[last..]);
    !rest.to_uppercase().contains("<!ENTITY")
}

/// `<!ENTITY ws name ws ("value"|'value') ws '>'` starting at `at`:
/// `(end, name, value)`.
fn literal_entity(text: &str, at: usize) -> Option<(usize, &str, &str)> {
    let rest = text.get(at..)?.strip_prefix("<!ENTITY")?;
    let rest = rest.trim_start();
    let name_len = rest.find(|c: char| c.is_whitespace() || c == '"' || c == '\'')?;
    let name = &rest[..name_len];
    let mut chars = name.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_' || first == ':') {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-')) {
        return None;
    }
    let rest = rest[name_len..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &rest[1..];
    let value_len = rest.find(quote)?;
    let value = &rest[..value_len];
    let rest = rest[value_len + 1..].trim_start();
    let rest = rest.strip_prefix('>')?;
    let end = text.len() - rest.len();
    Some((end, name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r##"<?xml version="1.0"?>
<!-- a comment -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 64 64" width="64" height="64">
  <defs><linearGradient id="g"><stop offset="0" stop-color="#fff"/></linearGradient></defs>
  <g id="layer" fill="&quot;red&quot;">
    <rect x="4" y="4" width="20" height="10" fill="#abc"/>
    text &amp; more
    <use xlink:href="#g"/>
  </g>
</svg>
"##;

    #[test]
    fn parses_namespaces_and_entities() {
        let doc = Document::parse(DOC.as_bytes()).unwrap();
        let root = doc.root();
        assert_eq!(doc.element(root).local, "svg");
        assert_eq!(doc.element(root).space, color::SVG_NS);
        let ids = doc.id_map();
        let layer = ids["layer"];
        assert_eq!(doc.attr(layer, "fill"), "\"red\"");
        let all = doc.iter();
        let use_node = all.iter().copied().find(|&n| doc.element(n).local == "use").unwrap();
        assert_eq!(doc.href(use_node), "#g");
        let rect = all.iter().copied().find(|&n| doc.element(n).local == "rect").unwrap();
        assert_eq!(doc.element(rect).parent, Some(layer));
        assert!(doc.iter_text(layer).contains("text & more"));
    }

    #[test]
    fn rejects_malformed_documents() {
        for bad in ["<svg><g></svg>", "<svg></g>", "text<svg/>", "<svg><g></g><g></g>", "<svg attr=noquote/>", "<svg>&nope;</svg>"] {
            assert!(Document::parse(bad.as_bytes()).is_err(), "{bad:?} should fail");
        }
        assert!(matches!(Document::parse(b"<html/>"), Err(DuxError::Skip(reason)) if reason == "not-svg"));
    }

    #[test]
    fn reads_gzip_documents() {
        use std::io::Write as _;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(DOC.as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let doc = Document::parse(&compressed).unwrap();
        assert_eq!(doc.element(doc.root()).local, "svg");
    }

    #[test]
    fn safe_entities_only_literal() {
        let mut entities = HashMap::new();
        assert!(parse_safe_entities(b"<!ENTITY logo \"<path/>\">", &mut entities));
        assert_eq!(entities["logo"], "<path/>");
        assert!(!parse_safe_entities(b"<!ENTITY a \"&b;\">", &mut HashMap::new()));
        assert!(!parse_safe_entities(b"<!ENTITY a SYSTEM \"file:///etc/passwd\">", &mut HashMap::new()));
        assert!(!parse_safe_entities(b"<!ENTITY % x \"y\">", &mut HashMap::new()));
    }

    #[test]
    fn lengths_and_aspect() {
        assert_eq!(parse_length(" 12.5px "), Some(12.5));
        assert_eq!(parse_length("1in"), Some(96.0));
        assert_eq!(parse_length("2.54cm"), Some(96.0));
        assert_eq!(parse_length("10em"), None);
        assert_eq!(parse_length(""), None);
        assert_eq!(parse_length("px"), None);
        assert_eq!(parse_length("1e3"), Some(1000.0));
        assert_eq!(parse_aspect("xMinYMax slice"), ("xMinYMax".to_string(), true));
        assert_eq!(parse_aspect("none"), ("none".to_string(), false));
        assert_eq!(parse_aspect(""), ("xMidYMid".to_string(), false));
        assert_eq!(parse_aspect("wat"), ("xMidYMid".to_string(), false));
    }

    #[test]
    fn viewport_fits_a_slot() {
        let doc = Document::parse(DOC.as_bytes()).unwrap();
        let root = doc.root();
        let slot = Slot { x: 4.0, y: 4.0, size: 56.0 };
        let vp = doc.viewport_map(root, slot).unwrap();
        assert_eq!(vp.rect, [4.0, 4.0, 56.0, 56.0]);
        assert_eq!((vp.sx, vp.sy), (56.0 / 64.0, 56.0 / 64.0));
        assert_eq!((vp.tx, vp.ty), (4.0, 4.0));
        let (transform, rect) = doc.place_viewport(root, slot).unwrap();
        assert_eq!(transform, "translate(4 4) scale(0.875)");
        assert_eq!(rect, [4.0, 4.0, 56.0, 56.0]);
        assert_eq!(doc.document_box(root), Some([0.0, 0.0, 64.0, 64.0]));
    }

    #[test]
    fn dropping_elements_unlinks_subtrees() {
        let mut doc = Document::parse(DOC.as_bytes()).unwrap();
        let all = doc.iter();
        let defs = all.iter().position(|&n| doc.element(n).local == "defs").unwrap();
        doc.drop_elements(&[defs]).unwrap();
        assert!(!doc.iter().iter().any(|&n| doc.element(n).local == "defs"));
        assert!(doc.drop_elements(&[0]).is_err(), "the root cannot be dropped");
        assert!(doc.drop_elements(&[9999]).is_err());
    }
}
