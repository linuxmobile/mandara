//! The `config set <pointer>` tools the offline agent may call, as data.
//!
//! The settings table lives in Studio (`mandara-studio/src/registry.rs`) and
//! sits *above* both this crate and `mandara-ui` — a slider carries the owning
//! plugin's bounds, a choice carries the AUR helpers actually installed — so the
//! registry cannot move down here. The shell's AI worker does not need the
//! registry, only the resulting metadata, so that metadata is committed beside
//! this file and checked against the registry by a test in Studio
//! (`MANDARA_AGENT_CATALOG_DUMP=1` regenerates it). This is what lets the worker
//! start without linking Studio
//! (docs/architecture/binaries.md#the-registry-cannot-move-down-attempted-reverted).

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::catalog::{Argument, Command};

/// One setting the agent may write, as Studio's registry describes it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SettingMeta {
    /// JSON pointer into the serialized config (`/compositor/look/gaps_inner`).
    pub path: String,
    /// Translation key of the section the setting is shown under.
    pub section: String,
    /// Group inside that section.
    pub group: String,
    /// Translation key of the setting's name.
    pub label: String,
    /// Translation key of the one-sentence help.
    pub help: String,
    /// The argument kind: `bool`, `integer`, `number`, `string` or `value-enum`.
    pub kind: String,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    /// The values a `value-enum` accepts, quoted the way the config writes them.
    #[serde(default)]
    pub values: Vec<serde_json::Value>,
}

/// The committed metadata, parsed once.
pub fn settings() -> &'static [SettingMeta] {
    static SETTINGS: OnceLock<Vec<SettingMeta>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/agent-settings.json")).expect("the committed agent catalog is valid JSON; regenerate it with MANDARA_AGENT_CATALOG_DUMP=1 cargo test -p mandara-studio agent_catalog")
    })
}

/// The catalog handed to `worker_main`: one `config set` tool per setting.
pub fn settings_catalog() -> Vec<Command> {
    settings()
        .iter()
        .map(|meta| Command {
            path: format!("config set {}", meta.path),
            summary: meta.label.clone(),
            args: vec![Argument {
                name: "value".into(),
                kind: meta.kind.clone(),
                required: true,
                description: format!("{} / {} / {}: {}", meta.section, meta.group, meta.label, meta.help),
                choices: Vec::new(),
                values: meta.values.clone(),
                minimum: meta.minimum,
                maximum: meta.maximum,
            }],
            examples: Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_becomes_one_typed_tool() {
        let catalog = settings_catalog();
        assert_eq!(catalog.len(), settings().len(), "one tool per setting");
        for (command, meta) in catalog.iter().zip(settings()) {
            assert_eq!(command.path, format!("config set {}", meta.path));
            assert_eq!(command.summary, meta.label, "the summary is the setting's own name");
            assert_eq!(command.args.len(), 1, "{}: one value argument", meta.path);
            let arg = &command.args[0];
            assert!(arg.required && !arg.description.is_empty(), "{}: the argument says what it does", meta.path);
            assert!(arg.description.contains(&meta.help), "{}: the help reaches the model", meta.path);
        }
    }

    #[test]
    fn bounds_and_enum_values_survive_the_round_trip() {
        let catalog = settings_catalog();
        let slider = catalog.iter().find(|c| c.args[0].kind == "integer").expect("a slider exists");
        assert!(slider.args[0].minimum.is_some() && slider.args[0].maximum.is_some(), "a slider keeps its bounds");
        let choice = catalog.iter().find(|c| c.args[0].kind == "value-enum").expect("a choice exists");
        assert!(!choice.args[0].values.is_empty(), "a choice keeps its values");
    }

    #[test]
    fn no_setting_appears_twice_in_the_same_section() {
        // Three clock settings are deliberately shown under both `General` and
        // `Date, Time & Location`, so a pointer may repeat across sections; the
        // same pointer in the same section is an accident.
        let mut rows: Vec<(&str, &str)> = settings().iter().map(|s| (s.section.as_str(), s.path.as_str())).collect();
        rows.sort_unstable();
        let before = rows.len();
        rows.dedup();
        assert_eq!(rows.len(), before, "no setting appears twice in one section");
    }
}
