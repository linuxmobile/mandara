//! Read the person's own template folders and repositories.
//!
//! A folder is a directory of template documents (`*.toml` in the same
//! format as an imported manifest). Found templates are merged into
//! [`AppThemesConfig::user`] with `directory` set to the folder they came
//! from, so a relative `input_path` keeps resolving. The shell then applies
//! them exactly like templates written in Studio; nothing here changes the
//! apply pipeline.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, ensure};
use mandara_config::app_themes::{AppThemesConfig, TemplateFolder, TemplateFolderKind};
use mandara_theme::templates::custom::Template;

use super::manifest::{MAX_MANIFEST_BYTES, Manifest};
use super::paths::Locations;

/// A repository can hold a few nested folders; deeper trees are ignored.
const MAX_SCAN_DEPTH: usize = 4;
/// Enough documents for a large dotfiles tree, bounded like a catalog.
const MAX_SCAN_FILES: usize = 512;

#[derive(Default)]
pub struct Report {
    pub errors: Vec<String>,
    /// Templates read per folder id.
    pub counts: BTreeMap<String, usize>,
}

/// Re-read every template folder into `config.user`.
///
/// Folder-owned entries are regenerated from disk. A template whose key is
/// read again keeps its switch; a new one starts from its document. A
/// switched-off folder keeps its entries but switches them all off.
pub fn refresh(config: &mut AppThemesConfig, locations: &Locations, cancel: &AtomicBool) -> Report {
    let mut report = Report::default();
    for folder in config.folders.clone() {
        if cancel.load(Ordering::Acquire) {
            report.errors.push("template scan was cancelled".into());
            break;
        }
        let base = match base(&folder, locations) {
            Ok(base) => base,
            Err(error) => {
                report.errors.push(format!("{}: {error:#}", folder.name));
                continue;
            }
        };
        let root = folder_root(&folder, &base);
        if !folder.enabled {
            // Keep what was read before, visibly off, so enabling the folder
            // again does not silently re-enable every template.
            for template in config.user.values_mut().filter(|template| belongs(template, &root)) {
                template.enabled = false;
            }
            continue;
        }
        if folder.kind == TemplateFolderKind::Repository
            && let Err(error) = sync_repository(&folder, &base, cancel)
        {
            report.errors.push(format!("{}: {error:#}", folder.name));
            continue;
        }
        match scan_folder(&folder, &root, cancel) {
            Ok(found) => {
                // A switch follows its key across a reload.
                let switches: BTreeMap<String, bool> = config
                    .user
                    .iter()
                    .filter(|(_, template)| belongs(template, &root))
                    .map(|(key, template)| (key.clone(), template.enabled))
                    .collect();
                config.user.retain(|_, template| !belongs(template, &root));
                report.counts.insert(folder.id.clone(), found.len());
                for (key, mut template) in found {
                    if let Some(enabled) = switches.get(&key) {
                        template.enabled = *enabled;
                    }
                    config.user.insert(key, template);
                }
            }
            Err(error) => report.errors.push(format!("{}: {error:#}", folder.name)),
        }
    }
    report
}

/// The folder or repository clone, before its subfolder.
pub fn base(folder: &TemplateFolder, locations: &Locations) -> Result<PathBuf> {
    if folder.path.trim().is_empty() {
        Ok(locations.data.join("mandara/template-repos").join(&folder.id))
    } else {
        locations.resolve(Path::new(""), Path::new(folder.path.trim()))
    }
}

/// The directory a folder reads: the local path, or the clone plus its
/// subfolder.
pub fn root(folder: &TemplateFolder, locations: &Locations) -> Result<PathBuf> {
    let base = base(folder, locations)?;
    Ok(folder_root(folder, &base))
}

fn folder_root(folder: &TemplateFolder, base: &Path) -> PathBuf {
    match folder.kind {
        TemplateFolderKind::Local => base.to_path_buf(),
        TemplateFolderKind::Repository if folder.subfolder.trim().is_empty() => base.to_path_buf(),
        TemplateFolderKind::Repository => base.join(folder.subfolder.trim()),
    }
}

fn belongs(template: &Template, root: &Path) -> bool {
    template.directory.as_deref().is_some_and(|directory| directory.starts_with(root))
}

fn scan_folder(
    folder: &TemplateFolder,
    root: &Path,
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Template>> {
    ensure!(root.is_dir(), "the folder does not exist: {}", root.display());
    let mut documents = Vec::new();
    collect_documents(root, 0, &mut documents);
    let mut found = BTreeMap::new();
    let mut used = BTreeSet::new();
    for document in documents {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let meta = std::fs::metadata(&document)?;
        ensure!(
            meta.len() as usize <= MAX_MANIFEST_BYTES,
            "{}: template document is too large",
            document.display()
        );
        let text = std::fs::read_to_string(&document)
            .with_context(|| format!("reading {}", document.display()))?;
        let manifest = Manifest::parse_user(&text)
            .with_context(|| format!("reading {}", document.display()))?;
        let parent = document.parent().unwrap_or(root);
        for (id, mut template) in manifest.templates {
            template.directory = Some(match template.directory.take() {
                Some(directory) if directory.is_relative() => parent.join(directory),
                Some(directory) => directory,
                None => parent.to_path_buf(),
            });
            let base = format!("{}_{}", folder.id, id);
            let mut key = base.clone();
            let mut suffix = 2;
            while !used.insert(key.clone()) {
                key = format!("{base}_{suffix}");
                suffix += 1;
            }
            found.insert(key, template);
        }
    }
    Ok(found)
}

fn collect_documents(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_SCAN_DEPTH || out.len() >= MAX_SCAN_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_SCAN_FILES {
            return;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        // Only real files and folders: a symlinked tree could loop.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_documents(&path, depth + 1, out);
        } else if meta.is_file() && path.extension().is_some_and(|ext| ext == "toml") {
            out.push(path);
        }
    }
}

/// Clone the repository once, then fast-forward it when it updates
/// automatically.
fn sync_repository(folder: &TemplateFolder, clone: &Path, cancel: &AtomicBool) -> Result<()> {
    ensure!(folder.url.starts_with("https://"), "template repositories use HTTPS");
    ensure!(!folder.branch.trim().is_empty(), "template repositories need a branch");
    let clone_text = clone.to_string_lossy().into_owned();
    if clone.join(".git").is_dir() {
        if folder.auto_update && !cancel.load(Ordering::Acquire) {
            git(&["-C", &clone_text, "pull", "--ff-only"])?;
        }
        return Ok(());
    }
    if let Some(parent) = clone.parent() {
        std::fs::create_dir_all(parent)?;
    }
    git(&[
        "clone",
        "--depth",
        "1",
        "--branch",
        folder.branch.trim(),
        &folder.url,
        &clone_text,
    ])
}

fn git(args: &[&str]) -> Result<()> {
    let output = std::process::Command::new("git")
        .args(args)
        .output()
        .context("git is not installed")?;
    ensure!(
        output.status.success(),
        "git {}: {}",
        args.first().copied().unwrap_or_default(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locations(root: &Path) -> Locations {
        Locations {
            home: root.into(),
            config: root.join("config"),
            data: root.join("data"),
            cache: root.join("cache"),
            state: root.join("state"),
        }
    }

    #[test]
    fn a_folder_merges_its_documents_and_keeps_switches_by_key() {
        let temp = tempfile::tempdir().unwrap();
        let locations = locations(temp.path());
        let folder = temp.path().join("templates/kitty");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("template.toml"),
            "[templates.kitty]\ninput_path = 'kitty.conf'\noutput_path = '~/kitty/kitty.conf'\n",
        )
        .unwrap();
        let mut config = AppThemesConfig {
            folders: vec![TemplateFolder::local(
                "personal",
                "Personal",
                temp.path().join("templates").to_string_lossy().as_ref(),
            )],
            ..Default::default()
        };
        let report = refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.counts["personal"], 1);
        let entry = &config.user["personal_kitty"];
        assert_eq!(entry.directory.as_deref(), Some(folder.as_path()));
        assert_eq!(entry.input_path, Path::new("kitty.conf"));
        // The switch follows the key, not the document's default.
        config.user.get_mut("personal_kitty").unwrap().enabled = true;
        let report = refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(config.user["personal_kitty"].enabled);
        // A removed document leaves the map on the next scan.
        std::fs::remove_file(folder.join("template.toml")).unwrap();
        let report = refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(!config.user.contains_key("personal_kitty"));
    }

    #[test]
    fn a_switched_off_folder_keeps_its_templates_off() {
        let temp = tempfile::tempdir().unwrap();
        let locations = locations(temp.path());
        let folder = temp.path().join("templates");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("app.toml"),
            "[templates.app]\nenabled = true\ninput_path = 'app.css'\noutput_path = '~/app.css'\n",
        )
        .unwrap();
        let mut config = AppThemesConfig {
            folders: vec![TemplateFolder::local(
                "mine",
                "Mine",
                folder.to_string_lossy().as_ref(),
            )],
            ..Default::default()
        };
        refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(config.user["mine_app"].enabled);
        config.folders[0].enabled = false;
        refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(config.user.contains_key("mine_app"));
        assert!(!config.user["mine_app"].enabled);
        config.folders[0].enabled = true;
        refresh(&mut config, &locations, &AtomicBool::new(false));
        assert!(!config.user["mine_app"].enabled, "a switch stays where the person left it");
    }
}
