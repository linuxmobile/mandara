//! Compliance verdicts and untrusted-input predicates.
//!
//! Three things every consumer of a downloaded archive needs, and nothing else:
//!
//! * [`Class`] and [`Finding`] — the verdict of the plugin compliance check
//!   (`mandara_plugins::vet`), shown in the plugin store and remembered per
//!   release by the marketplace.
//! * [`safe_relative`] and [`link_stays_inside`] — whether an archive entry or a
//!   symlink target stays inside the folder it is being unpacked into.
//!
//! They live in their own crate because their consumers must not compile the
//! desktop's service actors to use them: `mandara-plugins` needs one verdict
//! type and one path predicate, and depending on `mandara-services` for that
//! cost it 504 packages (`docs/architecture/crate-boundaries.md`).
//!
//! No I/O, no async runtime, no GUI: a caller decides what to do with a verdict.

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

/// Why a release failed the compliance check.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// Impersonates a built-in, reaches outside the sandbox or acts unasked.
    Malicious,
    /// Shows nothing, or is the unchanged example or template.
    Placeholder,
    /// Doesn't load, crashes or runs past its time budget.
    Broken,
}

impl Class {
    /// The class's name, as the plugin store shows it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Malicious => mandara_i18n::t("Malicious"),
            Self::Placeholder => mandara_i18n::t("Placeholder"),
            Self::Broken => mandara_i18n::t("Broken"),
        }
    }

    /// Every class, in the order a report should list them.
    pub const ALL: [Class; 3] = [Class::Malicious, Class::Broken, Class::Placeholder];
}

/// A failed check: its class and a translated reason.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub class: Class,
    pub reason: String,
}

impl Finding {
    pub fn new(class: Class, reason: impl Into<String>) -> Self {
        Self { class, reason: reason.into() }
    }
}

/// Whether `rel` is a plain relative path (no root, no `..`), so it cannot
/// escape the folder it is unpacked into.
pub fn safe_relative(rel: &Path) -> bool {
    !rel.as_os_str().is_empty() && rel.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Whether a symlink at `at` (relative to the root) pointing to `target`
/// stays inside the root.
pub fn link_stays_inside(at: &Path, target: &Path) -> bool {
    if target.is_absolute() {
        return false;
    }
    let mut depth: i64 = at.parent().map(|p| p.components().filter(|c| matches!(c, Component::Normal(_))).count() as i64).unwrap_or(0);
    for c in target.components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_relative_paths_are_safe_and_the_rest_are_not() {
        for ok in ["plugin.toml", "icons/icon.png", "./a", "a/./b"] {
            assert!(safe_relative(Path::new(ok)), "{ok}");
        }
        for bad in ["", "/abs", "../up", "a/../../b", "a//b/../c"] {
            // `a//b/../c` still has a ParentDir component: refused, like the
            // extractors that call this.
            assert!(!safe_relative(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn a_symlink_may_climb_out_of_its_own_depth_and_no_further() {
        let at = Path::new("a/b/link");
        assert!(link_stays_inside(at, Path::new("../target")));
        assert!(link_stays_inside(at, Path::new("../../target")));
        assert!(!link_stays_inside(at, Path::new("../../../target")));
        assert!(!link_stays_inside(at, Path::new("/etc/passwd")));
        assert!(link_stays_inside(Path::new("link"), Path::new("file")));
        assert!(!link_stays_inside(Path::new("link"), Path::new("../file")));
    }

    #[test]
    fn classes_serialize_the_way_the_store_reads_them() {
        assert_eq!(serde_json::to_string(&Class::Malicious).unwrap(), "\"malicious\"");
        assert_eq!(serde_json::to_string(&Class::Placeholder).unwrap(), "\"placeholder\"");
        let finding: Finding = serde_json::from_str(r#"{"class":"broken","reason":"trap"}"#).unwrap();
        assert_eq!(finding, Finding::new(Class::Broken, "trap"));
        assert_eq!(Class::ALL.len(), 3);
    }

    #[test]
    fn every_class_has_a_label() {
        for class in Class::ALL {
            assert!(!class.label().is_empty());
        }
    }
}
