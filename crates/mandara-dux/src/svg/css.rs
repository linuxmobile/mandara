//! CSS scoping and the simple-selector stylesheet engine.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::error::{DuxError, Result};

use super::{Document, NodeId};

fn is_css_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c | 0x0b)
}

fn is_css_ident_rune(ch: char) -> bool {
    ch == '_' || ch == '-' || ch.is_alphabetic() || ch.is_numeric()
}

/// Strips CSS comments and HTML comment markers (each becomes a space).
pub fn skip_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < css.len() {
        let rest = &css[i..];
        let next = ["/*", "<!--", "-->"].iter().filter_map(|pat| rest.find(pat).map(|at| (at, *pat))).min_by_key(|(at, _)| *at);
        match next {
            None => {
                out.push_str(rest);
                break;
            }
            Some((at, "/*")) => {
                out.push_str(&rest[..at]);
                match rest[at + 2..].find("*/") {
                    Some(end) => {
                        out.push(' ');
                        i += at + 2 + end + 2;
                    }
                    None => {
                        out.push_str(&rest[at..]);
                        break;
                    }
                }
            }
            Some((at, pat)) => {
                out.push_str(&rest[..at]);
                out.push(' ');
                i += at + pat.len();
            }
        }
    }
    out
}

/// Byte spans of protected CSS regions: quoted strings and `[…]` attribute selectors.
fn protected_spans(selector: &str) -> Vec<(usize, usize)> {
    let bytes = selector.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            quote @ (b'"' | b'\'') => {
                let mut end = i + 1;
                while end < bytes.len() && bytes[end] != quote {
                    if bytes[end] == b'\\' { end += 2 } else { end += 1 }
                }
                let end = end.min(bytes.len());
                spans.push((i, end));
                i = end;
            }
            b'[' => {
                let end = selector[i..].find(']').map(|at| i + at).unwrap_or(bytes.len());
                spans.push((i, end));
                i = end;
            }
            _ => i += 1,
        }
        i += 1;
    }
    spans
}

/// Finds every `url(#id)` in `value`, calling `visit(start, end, id)` with the
/// match's byte span.
pub fn scan_url_refs(value: &str, mut visit: impl FnMut(usize, usize, &str)) {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(idx) = value[i..].find("url(") else { break };
        let start = i + idx;
        let mut p = start + 4;
        while p < bytes.len() && is_css_space(bytes[p]) {
            p += 1;
        }
        let mut quote = None;
        if p < bytes.len() && (bytes[p] == b'\'' || bytes[p] == b'"') {
            quote = Some(bytes[p]);
            p += 1;
        }
        if p >= bytes.len() || bytes[p] != b'#' {
            i = start + 4;
            continue;
        }
        let id_start = p + 1;
        let mut id_end = id_start;
        let mut matched = false;
        if let Some(quote) = quote {
            while id_end < bytes.len() && bytes[id_end] != quote && bytes[id_end] != b')' {
                id_end += 1;
            }
            if id_end < bytes.len() && bytes[id_end] == quote {
                let mut q = id_end + 1;
                while q < bytes.len() && is_css_space(bytes[q]) {
                    q += 1;
                }
                if q < bytes.len() && bytes[q] == b')' {
                    p = q + 1;
                    matched = true;
                }
            }
        } else {
            while id_end < bytes.len() && bytes[id_end] != b')' && bytes[id_end] != b'\'' && bytes[id_end] != b'"' {
                id_end += 1;
            }
            if id_end < bytes.len() && bytes[id_end] == b')' {
                let mut trimmed = id_end;
                while trimmed > id_start && is_css_space(bytes[trimmed - 1]) {
                    trimmed -= 1;
                }
                id_end = trimmed;
                p = id_end;
                while p < bytes.len() && is_css_space(bytes[p]) {
                    p += 1;
                }
                if p < bytes.len() && bytes[p] == b')' {
                    p += 1;
                    matched = true;
                }
            }
        }
        if !matched {
            i = start + 4;
            continue;
        }
        visit(start, p, &value[id_start..id_end]);
        i = p;
    }
}

/// Rewrites every `url(#id)` in `value` to `url(#prefix+id)`.
pub fn rewrite_url_refs(value: &str, prefix: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut changed = false;
    scan_url_refs(value, |start, end, id| {
        changed = true;
        out.push_str(&value[last..start]);
        out.push_str("url(#");
        out.push_str(prefix);
        out.push_str(id);
        out.push(')');
        last = end;
    });
    if !changed {
        return value.to_string();
    }
    out.push_str(&value[last..]);
    out
}

/// The ids of every `url(#id)` in `value`.
pub fn find_url_ref_ids(value: &str) -> Vec<String> {
    let mut ids = Vec::new();
    scan_url_refs(value, |_, _, id| ids.push(id.to_string()));
    ids
}

/// The first `url(#id)` in `value`.
pub fn first_url_ref_id(value: &str) -> Option<String> {
    let mut found = None;
    scan_url_refs(value, |_, _, id| {
        if found.is_none() {
            found = Some(id.to_string());
        }
    });
    found
}

fn is_name_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || (ch as u32 >= 0x80 && (ch as u32) <= 0xffff)
}

fn is_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || (ch as u32 >= 0x80 && (ch as u32) <= 0xffff)
}

/// The length of a CSS class/id name at the start of `text` (`-?[A-Za-z_…][\w-]*`), or 0.
fn css_name_len(text: &str) -> usize {
    let mut chars = text.char_indices().peekable();
    if let Some((_, '-')) = chars.peek() {
        chars.next();
    }
    let mut end = match chars.peek() {
        Some((i, ch)) if is_name_start(*ch) => {
            let end = i + ch.len_utf8();
            chars.next();
            end
        }
        _ => return 0,
    };
    while let Some((i, ch)) = chars.peek() {
        if !is_name_char(*ch) {
            break;
        }
        end = i + ch.len_utf8();
        chars.next();
    }
    end
}

/// Prefixes every `.class` and `#id` name in `segment`.
fn prefix_css_names(segment: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    let mut i = 0;
    while i < segment.len() {
        let ch = segment[i..].chars().next().unwrap_or('\0');
        if ch == '.' || ch == '#' {
            let after = i + ch.len_utf8();
            let name_len = css_name_len(&segment[after..]);
            if name_len > 0 {
                out.push(ch);
                out.push_str(prefix);
                out.push_str(&segment[after..after + name_len]);
                i = after + name_len;
                continue;
            }
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Splits a stylesheet on protected regions, applying `f` to the unprotected ones.
fn map_unprotected(selector: &str, mut f: impl FnMut(&str) -> String) -> String {
    let spans = protected_spans(selector);
    let mut out = String::with_capacity(selector.len());
    let mut last = 0;
    for (start, end) in spans {
        out.push_str(&f(&selector[last..start]));
        out.push_str(&selector[start..end]);
        last = end;
    }
    out.push_str(&f(&selector[last..]));
    out
}

/// Scopes one selector to `#scope`, prefixing its class and id names.
pub fn scope_css_selector(selector: &str, scope: &str, prefix: &str) -> Result<String> {
    let selector = selector.split_whitespace().collect::<Vec<_>>().join(" ");
    if selector.is_empty() {
        return Err(DuxError::skip("css"));
    }
    let selector = map_unprotected(&selector, |segment| prefix_css_names(segment, prefix));
    if let Some(end) = match_css_root(&selector) {
        return Ok(format!("#{scope}{}", &selector[end..]));
    }
    Ok(format!("#{scope} {selector}"))
}

/// Rewrites a stylesheet so its rules apply only inside `#scope`, with class
/// and id names prefixed.
pub fn scope_css(css: &str, scope: &str, prefix: &str, clips: Option<&super::clip::ClipState>) -> Result<String> {
    let css = skip_css(css);
    let mut out = String::new();
    let mut i = 0;
    while i < css.len() {
        let ch = css[i..].chars().next().unwrap_or('\0');
        if ch.is_whitespace() || ch == ';' {
            i += ch.len_utf8();
            continue;
        }
        let Some(stop) = css_find(&css, i, "{;}") else {
            if !css[i..].trim().is_empty() {
                return Err(DuxError::skip("css"));
            }
            break;
        };
        let prelude = css[i..stop].trim();
        if css.as_bytes()[stop] == b'}' {
            return Err(DuxError::skip("css"));
        }
        if css.as_bytes()[stop] == b';' {
            if !prelude.starts_with('@') {
                return Err(DuxError::skip("css"));
            }
            i = stop + 1;
            continue;
        }
        let end = css_block_end(&css, stop)?;
        let body = &css[stop + 1..end];
        if prelude.starts_with('@') {
            let keyword = at_keyword(prelude);
            if keyword == "@media" || keyword == "@supports" {
                let inner = scope_css(body, scope, prefix, clips)?;
                out.push_str(&format!("{prelude}{{{inner}}}"));
            } else {
                out.push_str(&format!("{prelude}{{{}}}", body.trim()));
            }
        } else {
            let mut selectors = Vec::new();
            let mut start = 0;
            loop {
                let comma = css_find(prelude, start, ",");
                let piece = match comma {
                    Some(comma) => &prelude[start..comma],
                    None => &prelude[start..],
                };
                selectors.push(scope_css_selector(piece, scope, prefix)?);
                match comma {
                    Some(comma) => start = comma + 1,
                    None => break,
                }
            }
            let mut decls = body.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(clips) = clips {
                decls = clips.omit_converted_clips(&decls);
            }
            if !decls.is_empty() {
                out.push_str(&format!("{}{{{}}}", selectors.join(","), rewrite_url_refs(&decls, prefix)));
            }
        }
        i = end + 1;
    }
    Ok(out)
}

fn match_css_root(selector: &str) -> Option<usize> {
    if selector.len() >= 5 && selector[..5].eq_ignore_ascii_case(":root") {
        return Some(5);
    }
    if selector.len() >= 3 && selector[..3].eq_ignore_ascii_case("svg") {
        if selector.len() == 3 {
            return Some(3);
        }
        let next = selector[3..].chars().next().unwrap_or('\0');
        if !is_css_ident_rune(next) {
            return Some(3);
        }
    }
    None
}

pub(super) fn css_find(css: &str, start: usize, stops: &str) -> Option<usize> {
    let bytes = css.as_bytes();
    let mut depth = 0i32;
    let mut i = start;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'"' || ch == b'\'' {
            let mut end = i + 1;
            while end < bytes.len() && bytes[end] != ch {
                if bytes[end] == b'\\' { end += 2 } else { end += 1 }
            }
            i = end;
        } else if ch == b'(' || ch == b'[' {
            depth += 1;
        } else if ch == b')' || ch == b']' {
            depth = (depth - 1).max(0);
        } else if depth == 0 && stops.as_bytes().contains(&ch) {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn css_block_end(css: &str, open_brace: usize) -> Result<usize> {
    let bytes = css.as_bytes();
    let mut depth = 0i32;
    let mut i = open_brace;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'"' || ch == b'\'' {
            let mut end = i + 1;
            while end < bytes.len() && bytes[end] != ch {
                if bytes[end] == b'\\' { end += 2 } else { end += 1 }
            }
            i = end;
        } else if ch == b'{' {
            depth += 1;
        } else if ch == b'}' {
            depth -= 1;
            if depth == 0 {
                return Ok(i);
            }
        }
        i += 1;
    }
    Err(DuxError::skip("css"))
}

/// The `@keyword` at the start of `prelude`, lowercased.
pub(super) fn at_keyword(prelude: &str) -> String {
    let rest = prelude.strip_prefix('@').unwrap_or("");
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(rest.len());
    format!("@{}", &rest[..end]).to_lowercase()
}

fn css_blocks(css: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let pieces: Vec<&str> = css.split('}').collect();
    for piece in &pieces[..pieces.len().saturating_sub(1)] {
        let Some(idx) = piece.rfind('{') else { continue };
        let (mut head, body) = (&piece[..idx], &piece[idx + 1..]);
        if let Some(inner) = head.rfind('{') {
            head = &head[inner + 1..];
        }
        blocks.push((head.to_string(), body.to_string()));
    }
    blocks
}

pub(super) fn moves_geometry(props: &HashMap<String, String>) -> bool {
    props.iter().any(|(key, val)| is_geometry_prop(key) && !val.trim().eq_ignore_ascii_case("none"))
}

pub fn is_geometry_prop(name: &str) -> bool {
    matches!(
        name,
        "transform" | "d" | "x" | "y" | "cx" | "cy" | "r" | "rx" | "ry" | "width" | "height" | "vector-effect" | "marker" | "marker-start" | "marker-mid" | "marker-end"
    )
}

pub fn is_drawing_prop(name: &str) -> bool {
    matches!(name, "fill" | "stroke" | "stroke-width" | "visibility" | "fill-opacity" | "stroke-opacity" | "fill-rule" | "opacity" | "display" | "clip-path" | "clip-rule" | "mask")
}

/// The properties that inherit down the tree.
pub const INHERITED_PROPS: [&str; 7] = ["fill", "stroke", "stroke-width", "visibility", "fill-opacity", "stroke-opacity", "fill-rule"];

/// Splits declarations into normal and `!important` maps.
pub fn cascade(text: &str) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut normal = HashMap::new();
    let mut important = HashMap::new();
    for decl in text.split(';') {
        let Some((key, val)) = decl.split_once(':') else { continue };
        let key = key.trim().to_lowercase();
        match important_at(val) {
            Some(at) => {
                important.insert(key, val[..at].trim().to_string());
            }
            None => {
                normal.insert(key, val.trim().to_string());
            }
        }
    }
    (normal, important)
}

/// The byte index of `!` in a trailing `! important`, if present.
fn important_at(value: &str) -> Option<usize> {
    let trimmed = value.trim_end();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower.strip_suffix("important")?;
    let rest = rest.trim_end();
    rest.strip_suffix('!')?;
    Some(rest.len() - 1)
}

pub fn declarations(text: &str) -> HashMap<String, String> {
    let (normal, important) = cascade(text);
    let mut out = normal;
    out.extend(important);
    out
}

#[derive(Clone, Debug)]
struct StyleRule {
    spec: [i32; 3],
    order: usize,
    tag: String,
    names: HashSet<String>,
    normal: HashMap<String, String>,
    important: HashMap<String, String>,
}

#[derive(Default)]
struct StylesState {
    work: i64,
    matched: HashMap<NodeId, (HashMap<String, String>, HashMap<String, String>)>,
}

/// The simple-selector stylesheet rules of one SVG document, under a work
/// budget.
pub struct Styles {
    certain: bool,
    index: HashMap<String, Vec<StyleRule>>,
    state: Mutex<StylesState>,
}

impl Styles {
    /// Parses the simple-selector rules in `root`'s `<style>` elements under
    /// [`super::SVG_WORK`].
    pub fn new(doc: &Document, root: NodeId) -> Result<Self> {
        let mut styles = Self { certain: true, index: HashMap::new(), state: Mutex::new(StylesState { work: super::SVG_WORK as i64, matched: HashMap::new() }) };
        let mut order = 0;
        for el in doc.iter_from(root) {
            if doc.element(el).local != "style" {
                continue;
            }
            let css = skip_css(&doc.iter_text(el));
            let nested = css.contains('@');
            for (head, body) in css_blocks(&css) {
                let (normal_all, important_all) = cascade(&body);
                if moves_geometry(&normal_all) || moves_geometry(&important_all) {
                    styles.certain = false;
                }
                let normal: HashMap<String, String> = normal_all.into_iter().filter(|(k, _)| is_drawing_prop(k)).collect();
                let important: HashMap<String, String> = important_all.into_iter().filter(|(k, _)| is_drawing_prop(k)).collect();
                if normal.is_empty() && important.is_empty() {
                    continue;
                }
                for raw_sel in head.split(',') {
                    styles.spend(1)?;
                    let sel = raw_sel.trim();
                    let Some((tag, names_text)) = match_css_simple(sel) else {
                        styles.certain = false;
                        continue;
                    };
                    if nested || sel.is_empty() {
                        styles.certain = false;
                        continue;
                    }
                    let tag = if tag == "*" { String::new() } else { tag };
                    let mut names = HashSet::new();
                    let mut ids = 0;
                    let mut key = String::new();
                    for name in simple_names(&names_text) {
                        if names.insert(name.clone()) {
                            if name.starts_with('#') {
                                ids += 1;
                            }
                            let better = key.is_empty()
                                || (name.starts_with('#') && !key.starts_with('#'))
                                || (name.starts_with('#') == key.starts_with('#') && name < key);
                            if better {
                                key = name;
                            }
                        }
                    }
                    if key.is_empty() {
                        key = if tag.is_empty() { "*".to_string() } else { tag.clone() };
                    }
                    let tag_weight = i32::from(!tag.is_empty());
                    styles.index.entry(key).or_default().push(StyleRule {
                        spec: [ids, names.len() as i32 - ids, tag_weight],
                        order,
                        tag,
                        names,
                        normal: normal.clone(),
                        important: important.clone(),
                    });
                    order += 1;
                }
            }
        }
        Ok(styles)
    }

    fn spend(&self, work: i64) -> Result<()> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.work -= work;
        if state.work < 0 { Err(DuxError::skip("svg-complex")) } else { Ok(()) }
    }

    /// Whether all drawing rules could be matched without geometry side
    /// effects.
    pub fn certain(&self) -> bool {
        self.certain
    }

    /// The normal and `!important` properties matching `el`, in cascade
    /// order.
    pub fn match_element(&self, doc: &Document, id: NodeId) -> Result<(HashMap<String, String>, HashMap<String, String>)> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.work < 0 {
            return Err(DuxError::skip("svg-complex"));
        }
        if let Some(found) = state.matched.get(&id) {
            return Ok(found.clone());
        }
        let el = doc.element(id);
        let mut keys: Vec<String> = Vec::with_capacity(4);
        let mut seen = HashSet::with_capacity(4);
        let add_key = |key: String, keys: &mut Vec<String>, seen: &mut HashSet<String>| {
            if seen.insert(key.clone()) {
                keys.push(key);
            }
        };
        add_key("*".to_string(), &mut keys, &mut seen);
        add_key(el.local.clone(), &mut keys, &mut seen);
        let mut names = HashSet::new();
        for class in doc.attr(id, "class").split_whitespace() {
            let key = format!(".{class}");
            add_key(key.clone(), &mut keys, &mut seen);
            names.insert(key);
        }
        let el_id = doc.attr(id, "id");
        if !el_id.is_empty() {
            let key = format!("#{el_id}");
            add_key(key.clone(), &mut keys, &mut seen);
            names.insert(key);
        }
        let mut candidates: Vec<&StyleRule> = Vec::new();
        for key in &keys {
            if let Some(rules) = self.index.get(key) {
                candidates.extend(rules);
            }
        }
        state.work -= candidates.len() as i64;
        if state.work < 0 {
            return Err(DuxError::skip("svg-complex"));
        }
        candidates.sort_by(|a, b| a.spec.cmp(&b.spec).then(a.order.cmp(&b.order)));
        let mut normal = HashMap::new();
        let mut important = HashMap::new();
        for rule in candidates {
            if (rule.tag.is_empty() || rule.tag == el.local) && rule.names.is_subset(&names) {
                normal.extend(rule.normal.clone());
                important.extend(rule.important.clone());
            }
        }
        state.matched.insert(id, (normal.clone(), important.clone()));
        Ok((normal, important))
    }
}

/// Matches `^(\*|[A-Za-z][\w-]*)?((?:[.#]-?[A-Za-z_][\w-]*)*)$`: the tag and names of a simple selector.
fn match_css_simple(sel: &str) -> Option<(String, String)> {
    let b = sel.as_bytes();
    let mut i = 0;
    let tag;
    if b.first() == Some(&b'*') {
        tag = "*".to_string();
        i = 1;
    } else if b.first().is_some_and(|c| c.is_ascii_alphabetic()) {
        let mut j = 1;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'-') {
            j += 1;
        }
        tag = sel[..j].to_string();
        i = j;
    } else {
        tag = String::new();
    }
    let names_start = i;
    loop {
        if i >= b.len() || (b[i] != b'.' && b[i] != b'#') {
            break;
        }
        let mut j = i + 1;
        if j < b.len() && b[j] == b'-' {
            j += 1;
        }
        if !(j < b.len() && (b[j].is_ascii_alphabetic() || b[j] == b'_')) {
            return None;
        }
        j += 1;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'-') {
            j += 1;
        }
        i = j;
    }
    if i != b.len() {
        return None;
    }
    Some((tag, sel[names_start..i].to_string()))
}

/// Every `[.#]name` in `text`.
fn simple_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let b = text.as_bytes()[i];
        if b == b'.' || b == b'#' {
            let after = i + 1;
            let len = css_name_len(&text[after..]);
            if len > 0 {
                out.push(text[i..after + len].to_string());
                i = after + len;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// The cascaded properties of `el`: inherited paint attributes, its style
/// attribute, and the stylesheet's rules in cascade order.
pub fn props_of(doc: &Document, id: NodeId, styles: Option<&Styles>) -> Result<HashMap<String, String>> {
    let mut props = HashMap::new();
    for key in INHERITED_PROPS {
        if let Some(value) = doc.lookup_attr(id, key) {
            props.insert(key.to_string(), value.to_string());
        }
    }
    for key in ["opacity", "display"] {
        if let Some(value) = doc.lookup_attr(id, key) {
            props.insert(key.to_string(), value.to_string());
        }
    }
    let (inline, marked) = cascade(doc.attr(id, "style"));
    if let Some(styles) = styles {
        let (normal, important) = styles.match_element(doc, id)?;
        props.extend(normal);
        props.extend(inline);
        props.extend(important);
        props.extend(marked);
    } else {
        props.extend(inline);
        props.extend(marked);
    }
    Ok(props)
}

/// The declarations of a style attribute, split on unquoted semicolons.
pub fn style_decls(style: &str) -> Vec<String> {
    let mut decls = Vec::new();
    let mut start = 0;
    while start < style.len() {
        let end = css_find(style, start, ";").unwrap_or(style.len());
        let decl = style[start..end].trim();
        if !decl.is_empty() {
            decls.push(decl.to_string());
        }
        start = end + 1;
    }
    decls
}

/// The lowercase property name of a declaration.
pub fn decl_name(decl: &str) -> String {
    decl.split_once(':').map(|(name, _)| name).unwrap_or(decl).trim().to_lowercase()
}

/// Whether an `overflow` declaration in `style` keeps content visible.
pub fn overflow_visible_style(style: &str) -> bool {
    let mut from = 0;
    while from <= style.len() {
        let end = style[from..].find(';').map(|e| from + e).unwrap_or(style.len());
        let segment = style[from..end].trim_start();
        if let Some(rest) = segment.strip_prefix("overflow") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix(':') {
                let rest = rest.trim_start();
                if rest.starts_with("visible") || rest.starts_with("auto") {
                    return true;
                }
            }
        }
        if end >= style.len() {
            break;
        }
        from = end + 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_references_are_scanned() {
        let mut found = Vec::new();
        scan_url_refs("fill:url(#a) url( #b ) url('#c') url(\\\"#d\\\")", |_, _, id| found.push(id.to_string()));
        assert_eq!(found, ["a", "b", "c"]);
        assert_eq!(rewrite_url_refs("fill:url(#a);mask:url(#b)", "p-"), "fill:url(#p-a);mask:url(#p-b)");
        assert_eq!(rewrite_url_refs("fill:#fff", "p-"), "fill:#fff");
        assert_eq!(first_url_ref_id("x url(#z) url(#y)"), Some("z".to_string()));
    }

    #[test]
    fn selectors_are_scoped() {
        assert_eq!(scope_css_selector("rect.cls", "s", "p-").unwrap(), "#s rect.p-cls");
        assert_eq!(scope_css_selector(":root .a", "s", "p-").unwrap(), "#s .p-a");
        assert_eq!(scope_css_selector("svg > g#x", "s", "p-").unwrap(), "#s > g#p-x");
        assert_eq!(scope_css_selector("[data-x=\\\".a\\\"] .b", "s", "p-").unwrap(), "#s [data-x=\\\".a\\\"] .p-b");
        assert!(scope_css_selector("  ", "s", "p-").is_err());
    }

    #[test]
    fn stylesheet_scoping() {
        let css = "/* c */ .a { fill: #fff; } @media (min-width: 1px) { .b{stroke:url(#g)} }";
        let out = scope_css(css, "s", "p-", None).unwrap();
        assert!(out.contains("#s .p-a{fill: #fff;}"), "{out}");
        assert!(out.contains("@media (min-width: 1px){#s .p-b{stroke:url(#p-g)}}"), "{out}");
    }

    #[test]
    fn simple_selectors_parse() {
        assert_eq!(match_css_simple("rect.a#b"), Some(("rect".to_string(), ".a#b".to_string())));
        assert_eq!(match_css_simple("*"), Some(("*".to_string(), String::new())));
        assert_eq!(match_css_simple(".a"), Some((String::new(), ".a".to_string())));
        assert_eq!(match_css_simple("g .a"), None);
        assert_eq!(match_css_simple("rect > g"), None);
        assert_eq!(simple_names(".a#b.c"), [".a", "#b", ".c"]);
    }

    #[test]
    fn cascades_split_important() {
        let (normal, important) = cascade("fill:#fff; stroke : #000 ! important; bogus");
        assert_eq!(normal["fill"], "#fff");
        assert!(!normal.contains_key("stroke"));
        assert_eq!(important.get("stroke"), Some(&"#000".to_string()));
        assert_eq!(decl_name(" Fill : #fff"), "fill");
        assert_eq!(style_decls("fill:#fff;;stroke:url(a;b)"), ["fill:#fff", "stroke:url(a;b)"]);
        assert!(overflow_visible_style("overflow:visible"));
        assert!(overflow_visible_style("x:y; overflow : auto "));
        assert!(!overflow_visible_style("overflow:hidden"));
        assert!(!overflow_visible_style("overflow-x:visible"));
    }
}
