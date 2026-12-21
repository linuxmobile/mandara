//! The build pipeline: scans the desktop's apps and icons, draws each icon,
//! and publishes the theme.
//!
//! This module holds the assets the pipeline reads (own icons, artwork
//! overrides, the theme index) and the pieces that do not depend on the
//! drawing stages.

use std::path::PathBuf;

use crate::assets::Assets;
use crate::error::{DuxError, Result};
use crate::raster;

/// A file to read: from disk, or from the asset tree.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SourceFile {
    pub disk_path: Option<PathBuf>,
    /// Path inside the asset tree (with its `src/` prefix).
    pub src_rel: String,
    pub from_art: bool,
}

impl SourceFile {
    pub fn base_name(&self) -> String {
        match &self.disk_path {
            Some(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            None => self.src_rel.rsplit('/').next().unwrap_or_default().to_string(),
        }
    }
}

/// Curated artwork shipped under a different name than the app.
pub const ART_ALIASES: [(&str, &str); 2] = [("com.slack.Slack", "slack"), ("ghostty", "com.mitchellh.ghostty")];

/// Reads a source file (bounded, as untrusted input).
pub fn read_source_bytes(assets: &Assets, source: &SourceFile) -> Result<Vec<u8>> {
    if let Some(path) = &source.disk_path {
        return raster::read_source(path);
    }
    if source.src_rel.is_empty() {
        return Err(DuxError::skip("unreadable"));
    }
    let data = assets.read(&source.src_rel).ok_or_else(|| DuxError::skip("unreadable"))?;
    if data.len() > raster::MAX_SOURCE_BYTES {
        return Err(DuxError::skip("too-large"));
    }
    Ok(data)
}

/// Reads a UTF-8 text file from the asset tree.
pub fn read_src_utf8(assets: &Assets, rel: &str) -> Result<String> {
    let data = assets.read(rel).ok_or_else(|| DuxError::skip("unreadable"))?;
    String::from_utf8(data).map_err(|_| DuxError::skip("unreadable"))
}

/// One own icon (a Dux-drawn folder, file type or place).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnIconEntry {
    pub context: String,
    pub name: String,
    pub rel: String,
}

/// Every own icon in the asset tree, sorted by path.
pub fn list_own_icons(assets: &Assets) -> Vec<OwnIconEntry> {
    let mut out = Vec::new();
    for context in assets.read_dir("src/own") {
        let context_rel = format!("src/own/{context}");
        for file in assets.read_dir(&context_rel) {
            let Some(name) = file.strip_suffix(".svg") else { continue };
            let rel = format!("{context_rel}/{file}");
            if assets.exists(&rel) {
                out.push(OwnIconEntry { context: context.clone(), name: name.to_string(), rel });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// The curated artwork override for `name`, if the tree ships one.
pub fn art_override(assets: &Assets, name: &str) -> Option<SourceFile> {
    let name = ART_ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, canonical)| *canonical);
    let rel = format!("src/art/apps/{name}.svg");
    if !assets.exists(&rel) {
        return None;
    }
    Some(SourceFile { src_rel: rel, from_art: true, disk_path: None })
}

/// How a source path is shown to people: the checkout path when reading a
/// directory, the asset path otherwise.
pub fn src_display_path(assets: &Assets, rel: &str) -> String {
    match assets.dir() {
        Some(dir) => dir.join(rel).display().to_string(),
        None => format!("src/{rel}"),
    }
}

/// The freedesktop theme index template.
pub fn read_index_template(assets: &Assets) -> Result<String> {
    assets.read_text("index.theme.in").ok_or_else(|| DuxError::build("cannot read index.theme.in"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets {
        Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
    }

    #[test]
    fn own_icons_are_listed() {
        let entries = list_own_icons(&assets());
        assert!(entries.iter().any(|e| e.context == "places" && e.name == "user-home"));
        assert!(entries.iter().any(|e| e.rel == "src/own/mimetypes/text-x-generic.svg"));
        assert!(entries.windows(2).all(|pair| pair[0].rel <= pair[1].rel), "sorted by path");
    }

    #[test]
    fn sources_read_and_refuse() {
        let assets = assets();
        let text = read_src_utf8(&assets, "src/recipe.json").unwrap();
        assert!(text.contains('{'));
        assert_eq!(read_src_utf8(&assets, "src/nope.json").unwrap_err().skip_reason(), Some("unreadable"));
        let source = SourceFile { src_rel: "src/palette.json".to_string(), ..Default::default() };
        assert!(!read_source_bytes(&assets, &source).unwrap().is_empty());
        let missing = SourceFile { src_rel: "src/nope".to_string(), ..Default::default() };
        assert_eq!(read_source_bytes(&assets, &missing).unwrap_err().skip_reason(), Some("unreadable"));
    }

    #[test]
    fn art_overrides_follow_the_tree() {
        let assets = assets();
        assert!(art_override(&assets, "slack").is_none(), "the trimmed tree ships no app artwork");
        assert_eq!(ART_ALIASES.len(), 2);
    }

    #[test]
    fn index_template_is_embedded() {
        let text = read_index_template(&assets()).unwrap();
        assert!(text.contains("[Icon Theme]"));
        assert!(text.contains("@directories"));
    }
}
