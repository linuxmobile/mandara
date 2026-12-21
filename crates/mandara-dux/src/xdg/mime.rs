//! MIME type to generic icon name mapping from the shared MIME database.

use std::collections::HashMap;
use std::path::Path;

use crate::raster;

use super::dirs::{Dirs, MIME_FILES, join_path, lossy_text};

/// Maps MIME types (for example `application/pdf`) to generic icon names from
/// the shared MIME database.
pub fn mime_generic_icons(dirs: &Dirs) -> HashMap<String, String> {
    let mut generic: HashMap<String, String> = HashMap::new();
    let mut types: HashMap<String, bool> = HashMap::new();
    let mut aliases: HashMap<String, String> = HashMap::new();

    for base in &dirs.data {
        let mime_dir = join_path(&[base, "mime"]);
        for name in MIME_FILES {
            let Ok(raw) = raster::read_source(Path::new(&join_path(&[&mime_dir, name]))) else {
                continue;
            };
            let text = lossy_text(&raw);

            for line in text.split('\n') {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                match *name {
                    "generic-icons" => {
                        if let Some((kind, icon)) = line.split_once(':')
                            && !icon.is_empty()
                        {
                            generic.entry(kind.trim().to_string()).or_insert_with(|| icon.trim().to_string());
                        }
                    }
                    "types" => {
                        types.insert(line.to_string(), true);
                    }
                    _ => {
                        if let Some((alias, target)) = line.split_once(' ')
                            && !target.is_empty()
                        {
                            aliases.entry(alias.trim().to_string()).or_insert_with(|| target.trim().to_string());
                        }
                    }
                }
            }
        }
    }

    let mut all: HashMap<String, bool> = HashMap::with_capacity(types.len() + generic.len() + aliases.len());
    for k in types.keys().chain(generic.keys()).chain(aliases.keys()) {
        all.insert(k.clone(), true);
    }
    let mut keys: Vec<String> = all.into_keys().collect();
    keys.sort();

    let mut result: HashMap<String, String> = HashMap::with_capacity(keys.len());
    for kind in keys {
        let canonical = aliases.get(&kind).cloned().unwrap_or_else(|| kind.clone());
        let Some((media, _)) = canonical.split_once('/') else {
            continue;
        };
        if !kind.contains('/') {
            continue;
        }
        match generic.get(&canonical) {
            Some(g) if !g.is_empty() => {
                result.insert(kind, g.clone());
            }
            _ => {
                result.insert(kind, format!("{media}-x-generic"));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::test_support::fixture_env;
    use super::*;

    #[test]
    fn mime_generic_icons_maps_types_aliases_and_generics() {
        let (env, _, _, _) = fixture_env("mime");
        let got = mime_generic_icons(&Dirs::new(&env));
        let want: HashMap<&str, &str> = HashMap::from([
            ("application/pdf", "x-office-document"),
            ("application/x-pdf", "x-office-document"),
            ("application/x-foo", "application-x-generic"),
            ("image/png", "image-x-generic"),
            ("inode/directory", "folder"),
            ("text/plain", "text-x-generic"),
            ("text/x-python", "text-x-script"),
        ]);
        assert_eq!(got.len(), want.len(), "MimeGenericIcons = {got:?}");
        for (k, w) in want {
            assert_eq!(got.get(k).map(String::as_str), Some(w), "MimeGenericIcons[{k:?}]");
        }
    }
}
