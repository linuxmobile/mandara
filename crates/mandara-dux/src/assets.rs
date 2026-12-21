//! The Dux source tree, embedded at build time.
//!
//! `src/` mirrors the upstream project's asset tree (SVG templates and
//! artwork, the recipe, palette and alias JSON); [`Assets::from_dir`] reads a
//! checkout instead, for development and tests.

use std::path::PathBuf;

/// The Dux source tree.
#[derive(Clone, Debug, Default)]
pub struct Assets {
    /// When set, files are read from this directory instead of the embedded copies.
    dir: Option<PathBuf>,
}

impl Assets {
    /// The copies embedded in the binary.
    pub const EMBEDDED: Self = Self { dir: None };

    /// Reads from `dir` (the upstream `src/` checkout) instead of the embedded copies.
    pub fn from_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: Some(dir.into()) }
    }

    /// The file at `rel` (for example `src/templates/circle.svg`), if any.
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        match &self.dir {
            Some(dir) => std::fs::read(dir.join(rel)).ok(),
            None => FILES.iter().find(|(name, _)| *name == rel).map(|(_, data)| data.to_vec()),
        }
    }

    /// The text file at `rel`, if any.
    pub fn read_text(&self, rel: &str) -> Option<String> {
        self.read(rel).map(|data| String::from_utf8_lossy(&data).into_owned())
    }

    /// Whether `rel` exists.
    pub fn exists(&self, rel: &str) -> bool {
        match &self.dir {
            Some(dir) => dir.join(rel).is_file(),
            None => FILES.iter().any(|(name, _)| *name == rel),
        }
    }

    /// The names of the files and directories directly under `rel_dir`,
    /// sorted.
    pub fn read_dir(&self, rel_dir: &str) -> Vec<String> {
        let prefix = if rel_dir.is_empty() { String::new() } else { format!("{}/", rel_dir.trim_end_matches('/')) };
        let mut names: Vec<String> = match &self.dir {
            Some(dir) => std::fs::read_dir(dir.join(rel_dir))
                .map(|entries| entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
                .unwrap_or_default(),
            None => FILES.iter().filter_map(|(name, _)| name.strip_prefix(&prefix)).filter_map(|rest| rest.split('/').next()).map(str::to_string).collect(),
        };
        names.sort();
        names.dedup();
        names
    }

    /// The directory files are read from, when not embedded.
    pub fn dir(&self) -> Option<&std::path::Path> {
        self.dir.as_deref()
    }
}

/// Every embedded file, by path relative to the source tree.
static FILES: &[(&str, &[u8])] = &[
    ("src/aliases.json", include_bytes!("../assets/src/aliases.json")),
    ("src/own/mimetypes/application-pdf.svg", include_bytes!("../assets/src/own/mimetypes/application-pdf.svg")),
    ("src/own/mimetypes/application-x-executable.svg", include_bytes!("../assets/src/own/mimetypes/application-x-executable.svg")),
    ("src/own/mimetypes/audio-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/audio-x-generic.svg")),
    ("src/own/mimetypes/font-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/font-x-generic.svg")),
    ("src/own/mimetypes/image-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/image-x-generic.svg")),
    ("src/own/mimetypes/media-optical.svg", include_bytes!("../assets/src/own/mimetypes/media-optical.svg")),
    ("src/own/mimetypes/package-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/package-x-generic.svg")),
    ("src/own/mimetypes/text-html.svg", include_bytes!("../assets/src/own/mimetypes/text-html.svg")),
    ("src/own/mimetypes/text-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/text-x-generic.svg")),
    ("src/own/mimetypes/text-x-script.svg", include_bytes!("../assets/src/own/mimetypes/text-x-script.svg")),
    ("src/own/mimetypes/video-x-generic.svg", include_bytes!("../assets/src/own/mimetypes/video-x-generic.svg")),
    ("src/own/mimetypes/x-office-document.svg", include_bytes!("../assets/src/own/mimetypes/x-office-document.svg")),
    ("src/own/mimetypes/x-office-presentation.svg", include_bytes!("../assets/src/own/mimetypes/x-office-presentation.svg")),
    ("src/own/mimetypes/x-office-spreadsheet.svg", include_bytes!("../assets/src/own/mimetypes/x-office-spreadsheet.svg")),
    ("src/own/places/folder-documents.svg", include_bytes!("../assets/src/own/places/folder-documents.svg")),
    ("src/own/places/folder-download.svg", include_bytes!("../assets/src/own/places/folder-download.svg")),
    ("src/own/places/folder-music.svg", include_bytes!("../assets/src/own/places/folder-music.svg")),
    ("src/own/places/folder-pictures.svg", include_bytes!("../assets/src/own/places/folder-pictures.svg")),
    ("src/own/places/folder-projects.svg", include_bytes!("../assets/src/own/places/folder-projects.svg")),
    ("src/own/places/folder-publicshare.svg", include_bytes!("../assets/src/own/places/folder-publicshare.svg")),
    ("src/own/places/folder-remote.svg", include_bytes!("../assets/src/own/places/folder-remote.svg")),
    ("src/own/places/folder-templates.svg", include_bytes!("../assets/src/own/places/folder-templates.svg")),
    ("src/own/places/folder-videos.svg", include_bytes!("../assets/src/own/places/folder-videos.svg")),
    ("src/own/places/folder.svg", include_bytes!("../assets/src/own/places/folder.svg")),
    ("src/own/places/network-server.svg", include_bytes!("../assets/src/own/places/network-server.svg")),
    ("src/own/places/network-workgroup.svg", include_bytes!("../assets/src/own/places/network-workgroup.svg")),
    ("src/own/places/start-here.svg", include_bytes!("../assets/src/own/places/start-here.svg")),
    ("src/own/places/user-bookmarks.svg", include_bytes!("../assets/src/own/places/user-bookmarks.svg")),
    ("src/own/places/user-desktop.svg", include_bytes!("../assets/src/own/places/user-desktop.svg")),
    ("src/own/places/user-home.svg", include_bytes!("../assets/src/own/places/user-home.svg")),
    ("src/own/places/user-trash.svg", include_bytes!("../assets/src/own/places/user-trash.svg")),
    ("src/own/status/folder-open.svg", include_bytes!("../assets/src/own/status/folder-open.svg")),
    ("src/own/status/user-trash-full.svg", include_bytes!("../assets/src/own/status/user-trash-full.svg")),
    ("src/palette.json", include_bytes!("../assets/src/palette.json")),
    ("src/recipe.json", include_bytes!("../assets/src/recipe.json")),
    ("src/templates/circle.svg", include_bytes!("../assets/src/templates/circle.svg")),
    ("src/templates/clover.svg", include_bytes!("../assets/src/templates/clover.svg")),
    ("src/templates/cookie.svg", include_bytes!("../assets/src/templates/cookie.svg")),
    ("src/templates/hexagon.svg", include_bytes!("../assets/src/templates/hexagon.svg")),
    ("src/templates/rounded.svg", include_bytes!("../assets/src/templates/rounded.svg")),
    ("src/templates/square.svg", include_bytes!("../assets/src/templates/square.svg")),
    ("src/templates/squircle.svg", include_bytes!("../assets/src/templates/squircle.svg")),
    ("index.theme.in", include_bytes!("../assets/index.theme.in")),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tree_reads_like_a_directory() {
        let embedded = Assets::EMBEDDED;
        let templates = embedded.read_dir("src/templates");
        assert!(templates.contains(&"circle.svg".to_string()), "{templates:?}");
        assert!(embedded.read("src/templates/circle.svg").is_some());
        assert!(embedded.read("src/nope.svg").is_none());
        assert!(!embedded.exists("src/nope.svg"));

        let dir = Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
        assert_eq!(dir.read_text("src/recipe.json"), embedded.read_text("src/recipe.json"));
        assert_eq!(dir.read_dir("src/templates"), templates);
    }
}
