//! GTK imports and their generated stylesheet share the same sandbox visibility.

use std::io;
use std::path::{Component, Path, PathBuf};

use super::{Ledger, Placement};

/// These GTK 4 clients have their own Flatpak configuration namespace.
const GTK_FLATPAKS: [&str; 2] = ["io.github.screwys.Rufin", "io.github.celluloid_player.Celluloid"];

/// Find existing app homes without creating configuration for unused clients.
/// `home` is explicit so exports and tests never consult another user's state.
pub fn gtk_flatpak_directories(home: &Path, version: &str) -> io::Result<Vec<PathBuf>> {
    if version != "gtk-4.0" { return Ok(Vec::new()); }
    let mut directories = Vec::with_capacity(GTK_FLATPAKS.len());
    for app in GTK_FLATPAKS {
        let root = home.join(".var/app").join(app);
        match std::fs::metadata(&root) {
            Ok(metadata) if metadata.is_dir() => directories.push(root.join("config").join(version)),
            Ok(_) => return Err(io::Error::new(io::ErrorKind::NotADirectory, format!("{} is not an app directory", root.display()))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
    }
    Ok(directories)
}

/// First line of the forwarding file that stands in for a symlinked
/// `gtk.css` Mandara cannot edit in place. Its presence is how a later
/// sync recognises the file as Mandara's stub (rather than personal CSS
/// that happens to import the same theme), whoever owns the stub.
const STUB_MARKER: &str = "/* Mandara Shell: this gtk.css imports a theme file Mandara cannot edit in place. */";

fn escaped_css_path(path: &Path) -> io::Result<String> {
    Ok(path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "GTK stylesheet path is not UTF-8"))?
        .replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\a ").replace('\r', "\\d ").replace('\u{c}', "\\c "))
}

fn stub_body(target: &Path, line: &str) -> io::Result<String> {
    Ok(format!("{STUB_MARKER}\n@import url(\"file://{}\");\n{line}\n", escaped_css_path(target)?))
}

/// The stub's owner when `import` is the forwarding file an earlier sync
/// wrote for this slot. A second theme owner adds its import to that
/// same file (under the stub owner's name) instead of fighting it for
/// the slot.
fn stub_owner(ledger: &Ledger, import: &Path) -> Option<String> {
    let body = super::file_io::read(import).ok()?;
    if !body.starts_with(STUB_MARKER) {
        return None;
    }
    let slot = super::destination::slot(import).ok()?;
    ledger
        .files
        .iter()
        .find(|(key, _)| super::destination::slot(Path::new(key)).is_ok_and(|path| path == slot))
        .map(|(_, entry)| entry.app.clone())
}

/// The target of `import` when it is a symlink Mandara cannot edit in
/// place. Theme installers commonly link `gtk.css` to a root-owned file
/// under `/usr/share`, where neither the import line nor its backup can
/// be created; writing through the link then failed every sync with
/// Permission denied. Probed by creating a temporary file beside the
/// target, which is exactly what editing through the link would do.
fn uneditable_symlink_target(import: &Path) -> Option<PathBuf> {
    let metadata = std::fs::symlink_metadata(import).ok()?;
    if !metadata.file_type().is_symlink() {
        return None;
    }
    let target = std::fs::canonicalize(import).ok()?;
    if !target.is_file() {
        return None;
    }
    let parent = target.parent()?;
    match tempfile::Builder::new().prefix(".mandara-theme-probe-").tempfile_in(parent) {
        Ok(_) => None,
        Err(_) => Some(target),
    }
}

/// Install an owned stylesheet beside `gtk.css`, preserving personal CSS and Undo.
pub fn install_gtk_stylesheet(
    ledger: &mut Ledger,
    owner: &str,
    directory: &Path,
    filename: &str,
    body: &str,
) -> io::Result<[PathBuf; 2]> {
    let mut components = Path::new(filename).components();
    if !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
        || filename == "gtk.css"
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid GTK stylesheet name"));
    }
    let path = directory.join(filename);
    let import = directory.join("gtk.css");
    let line = format!("@import url(\"{}\");", escaped_css_path(&path)?);
    // A symlinked gtk.css whose target Mandara may not edit gets a
    // forwarding file in the link's place: it imports the theme file
    // (whose own relative imports keep resolving beside it) and then
    // Mandara's colours. The ledger's whole-file undo moves the link
    // back, untouched, when theming stops. The system file itself is
    // never written.
    if let Some(stub_owner) = stub_owner(ledger, &import) {
        ledger.put_file(owner, &path, body)?;
        let current = super::file_io::read(&import)?;
        if !current.lines().any(|existing| existing.trim() == line.trim()) {
            let next = super::block_body(&current, &[&line], Placement::AfterImports);
            ledger.put_file(&stub_owner, &import, &next)?;
        }
        return Ok([path, import]);
    }
    if let Some(target) = uneditable_symlink_target(&import) {
        ledger.take_back_block(owner, &import)?;
        ledger.put_file(owner, &import, &stub_body(&target, &line)?)?;
        ledger.put_file(owner, &path, body)?;
        return Ok([path, import]);
    }
    ledger.put_file(owner, &path, body)?;
    ledger.put_block(owner, &import, &[&line], Placement::AfterImports)?;
    Ok([path, import])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_styles_follow_only_existing_gtk4_app_homes_and_undo_personal_css() {
        let root = tempfile::tempdir().unwrap();
        assert!(gtk_flatpak_directories(root.path(), "gtk-4.0").unwrap().is_empty());
        let app = root.path().join(".var/app").join(GTK_FLATPAKS[0]);
        std::fs::create_dir_all(&app).unwrap();
        let directories = gtk_flatpak_directories(root.path(), "gtk-4.0").unwrap();
        assert_eq!(directories, [app.join("config/gtk-4.0")]);
        assert!(gtk_flatpak_directories(root.path(), "gtk-3.0").unwrap().is_empty());
        let directory = &directories[0];
        std::fs::create_dir_all(directory).unwrap();
        let original = "/* personal */\nlabel { padding: 2px; }\n";
        std::fs::write(directory.join("gtk.css"), original).unwrap();
        let mut ledger = Ledger::default();
        install_gtk_stylesheet(&mut ledger, "gtk", directory, "mandara-colors.css", "/* Mandara Shell */\n").unwrap();
        assert!(std::fs::read_to_string(directory.join("gtk.css")).unwrap().contains(directory.join("mandara-colors.css").to_str().unwrap()));
        assert!(!root.path().join(".var/app").join(GTK_FLATPAKS[1]).exists());
        assert!(ledger.take_back_checked("gtk").errors.is_empty());
        assert_eq!(std::fs::read_to_string(directory.join("gtk.css")).unwrap(), original);
        assert!(!directory.join("mandara-colors.css").exists());
        std::fs::write(root.path().join(".var/app").join(GTK_FLATPAKS[1]), "not a directory").unwrap();
        assert_eq!(gtk_flatpak_directories(root.path(), "gtk-4.0").unwrap_err().kind(), io::ErrorKind::NotADirectory);
    }

    #[test]
    fn names_cannot_escape_the_gtk_directory_or_replace_the_import() {
        let mut ledger = Ledger::default();
        for filename in ["", "../colors.css", "nested/colors.css", "/colors.css", "gtk.css", "."] {
            assert!(install_gtk_stylesheet(&mut ledger, "gtk", Path::new("/unused"), filename, "").is_err());
        }
        assert!(ledger.is_empty());
    }

    #[test]
    fn paths_are_lossless_and_css_line_breaks_cannot_escape_the_import() {
        use std::os::unix::ffi::OsStringExt as _;
        let root = tempfile::tempdir().unwrap();
        let invalid = root.path().join(std::ffi::OsString::from_vec(vec![b'g', 0xff]));
        let mut ledger = Ledger::default();
        assert!(install_gtk_stylesheet(&mut ledger, "gtk", &invalid, "colors.css", "colors").is_err());
        assert!(!invalid.exists());
        assert!(ledger.is_empty());
        let directory = root.path().join("quoted\"\\\n\r\u{c}");
        install_gtk_stylesheet(&mut ledger, "gtk", &directory, "colors.css", "colors").unwrap();
        let import = std::fs::read_to_string(directory.join("gtk.css")).unwrap();
        assert_eq!(import.lines().count(), 1);
        for escaped in ["\\\"", "\\\\", "\\a ", "\\d ", "\\c "] { assert!(import.contains(escaped)); }
    }

    #[test]
    fn a_symlinked_system_theme_is_forwarded_instead_of_edited() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("gtk-4.0");
        std::fs::create_dir_all(&directory).unwrap();
        let import = directory.join("gtk.css");
        std::fs::write(&import, "/* personal */\n").unwrap();
        // An earlier Mandara recorded its import line in the regular file.
        let mut ledger = Ledger::default();
        let colours = directory.join("mandara-colors.css");
        let line = format!("@import url(\"{}\");", colours.display());
        ledger.put_block("gtk", &import, &[&line], Placement::AfterImports).unwrap();
        // A theme installer (adw-gtk3 does this) then replaces gtk.css
        // with a symlink to a root-owned theme under /usr/share.
        let system = root.path().join("system");
        std::fs::create_dir_all(&system).unwrap();
        let theme = system.join("gtk.css");
        let theme_body = "@import url('libadwaita.css');\n";
        std::fs::write(&theme, theme_body).unwrap();
        std::fs::write(system.join("libadwaita.css"), "/* theme */\n").unwrap();
        std::fs::remove_file(&import).unwrap();
        symlink(&theme, &import).unwrap();
        std::fs::set_permissions(&system, std::fs::Permissions::from_mode(0o555)).unwrap();

        install_gtk_stylesheet(&mut ledger, "gtk", &directory, "mandara-colors.css", "/* Mandara Shell */\n").unwrap();
        // A palette change re-exports, and a second theme owner joins:
        // both update the same forwarding file, once each.
        install_gtk_stylesheet(&mut ledger, "gtk", &directory, "mandara-colors.css", "/* Mandara Shell v2 */\n").unwrap();
        install_gtk_stylesheet(&mut ledger, "community:example/gtk", &directory, "mandara-example.css", "/* example */\n").unwrap();
        std::fs::set_permissions(&system, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(std::fs::read_to_string(&theme).unwrap(), theme_body, "the system file is never written");
        assert!(!std::fs::symlink_metadata(&import).unwrap().file_type().is_symlink());
        let stub = std::fs::read_to_string(&import).unwrap();
        let canonical = std::fs::canonicalize(&theme).unwrap();
        assert!(stub.starts_with(STUB_MARKER), "{stub}");
        assert!(stub.contains(&format!("@import url(\"file://{}\");", canonical.display())), "{stub}");
        assert_eq!(stub.matches(&line).count(), 1, "{stub}");
        assert!(stub.contains("mandara-example.css"), "{stub}");
        assert_eq!(std::fs::read_to_string(&colours).unwrap(), "/* Mandara Shell v2 */\n");

        // Switching the stub owner off puts the untouched link back.
        assert!(ledger.take_back_checked("gtk").errors.is_empty());
        assert_eq!(std::fs::read_link(&import).unwrap(), theme);
        assert_eq!(std::fs::read_to_string(&theme).unwrap(), theme_body);
        assert!(!colours.exists());
        assert!(ledger.take_back_checked("community:example/gtk").errors.is_empty());
        assert!(!directory.join("mandara-example.css").exists());
    }

    #[test]
    fn legacy_import_migrates_without_losing_personal_css_or_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("gtk-4.0");
        std::fs::create_dir(&directory).unwrap();
        let personal = root.path().join("personal.css");
        let original = "/* my theme */\n@import 'my-colors.css';\nbutton { padding: 3px; }\n";
        std::fs::write(&personal, original).unwrap();
        let import = directory.join("gtk.css");
        std::os::unix::fs::symlink(&personal, &import).unwrap();
        let mut ledger = Ledger::default();
        let legacy = "@import url(\"file:///unavailable/cache/gtk.css\");";
        ledger.put_block("gtk", &import, &[legacy], Placement::AfterImports).unwrap();
        let local = directory.join("mandara-colors.css");
        let personal_colors = "/* my existing file */\n";
        std::fs::write(&local, personal_colors).unwrap();
        install_gtk_stylesheet(&mut ledger, "gtk", &directory, "mandara-colors.css", "/* Mandara Shell */\n@define-color accent_color red;\n").unwrap();
        let migrated = std::fs::read_to_string(&personal).unwrap();
        assert!(!migrated.contains(legacy));
        assert!(migrated.contains(local.to_str().unwrap()));
        assert!(migrated.contains("button { padding: 3px; }"));
        assert_eq!(std::fs::read_link(&import).unwrap(), personal);
        assert!(local.is_file(), "the config-visible stylesheet does not depend on cache access");
        assert!(ledger.take_back_checked("gtk").errors.is_empty());
        assert_eq!(std::fs::read_to_string(&personal).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&local).unwrap(), personal_colors);
        assert!(ledger.is_empty());
    }
}
