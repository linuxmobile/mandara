#[cfg(test)]
use crate::registry;

#[cfg(test)]
pub use mandara_services::command_agent::catalog_file::SettingMeta;
pub use mandara_services::command_agent::catalog_file::settings_catalog;

/// The metadata Studio's registry describes, in the order the registry lists it.
///
/// This is the single derivation: the committed table
/// (`crates/mandara-services/data/agent-settings.json`) is written from it and
/// checked against it, so the worker's tools cannot drift from Studio's labels,
/// choices or numeric bounds.
#[cfg(test)]
pub fn derived_metas() -> Vec<SettingMeta> {
    use registry::Control;
    registry::settings()
        .iter()
        .filter_map(|setting| {
            let mut meta = SettingMeta {
                path: setting.path.into(),
                section: setting.section.title().into(),
                group: setting.group.into(),
                label: setting.label.into(),
                help: setting.help.into(),
                kind: "string".into(),
                minimum: None,
                maximum: None,
                values: Vec::new(),
            };
            match &setting.control {
                Control::Toggle => meta.kind = "bool".into(),
                Control::Slider { min, max, step, .. } | Control::OptionalSlider { min, max, step, .. } => {
                    meta.kind = if step.fract() == 0.0 { "integer" } else { "number" }.into();
                    meta.minimum = Some(*min);
                    meta.maximum = Some(*max);
                }
                Control::Number { min, max } => {
                    meta.kind = "number".into();
                    meta.minimum = Some(*min);
                    meta.maximum = Some(*max);
                }
                Control::Choice(choices) => {
                    meta.kind = "value-enum".into();
                    meta.values = choices.iter().map(|(value, _)| serde_json::from_str(value).unwrap_or_else(|_| serde_json::Value::from(*value))).collect();
                }
                Control::Placement => {
                    meta.kind = "value-enum".into();
                    meta.values = crate::registry::PLACEMENTS.iter().map(|value| serde_json::Value::from(*value)).collect();
                }
                Control::Text { .. }
                | Control::OptionalText { .. }
                | Control::Icon
                | Control::Time
                | Control::Font { .. }
                | Control::Device { .. }
                | Control::Display => {}
                Control::Command { .. } | Control::List { .. } | Control::RecorderBackends | Control::StashEdges => return None,
            }
            Some(meta)
        })
        .collect()
}

/// The JSON the committed table holds, in this derivation's order.
#[cfg(test)]
pub fn derived_json() -> String {
    format!(
        "{}\n",
        serde_json::to_string_pretty(&derived_metas()).expect("the derived catalog serializes")
    )
}

#[cfg(test)]
mod agent_catalog_tests {
    use super::*;
    use mandara_services::command_agent::catalog::{Action, validate};
    use mandara_services::command_agent::catalog_file::settings;

    #[test]
    fn the_committed_catalog_is_the_registry() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mandara-services/data/agent-settings.json");
        if std::env::var_os("MANDARA_AGENT_CATALOG_DUMP").is_some() {
            std::fs::write(&path, derived_json()).unwrap();
        }
        let committed = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            committed,
            derived_json(),
            "regenerate with MANDARA_AGENT_CATALOG_DUMP=1 cargo test -p mandara-studio agent_catalog"
        );
        // The committed text is the derivation (above). The parsed table is
        // compared field by field, with bounds at the f32 precision they come
        // from: JSON keeps a float's shortest round-trip spelling, so the last
        // bits can move while the setting is the same one.
        let (parsed, derived) = (settings(), derived_metas());
        assert_eq!(parsed.len(), derived.len(), "same number of settings");
        for (i, (a, b)) in parsed.iter().zip(&derived).enumerate() {
            assert_eq!((&a.path, &a.kind, &a.label, &a.values), (&b.path, &b.kind, &b.label, &b.values), "row {i} ({})", a.path);
            let near = |x: Option<f64>, y: Option<f64>| x.map(|v| v as f32).zip(y.map(|v| v as f32));
            assert_eq!(near(a.minimum, b.minimum), near(a.minimum, b.minimum).and(near(b.minimum, b.minimum)), "row {i} ({}) minimum", a.path);
            assert_eq!(near(a.maximum, b.maximum), near(b.maximum, b.maximum).and(near(b.maximum, b.maximum)), "row {i} ({}) maximum", a.path);
        }
    }

    #[test]
    /// Check config pointers, numeric bounds and JSON quoting against Studio’s actual registry.
    fn settings_tools_use_real_paths_ranges_and_json_choice_types() {
        let commands = settings_catalog();
        let gaps = commands.iter().find(|c| c.path.ends_with("/compositor/look/gaps_inner")).unwrap();
        // Keep the display summary as a translation key, not an English sentence
        // assembled from several keys. The argument retains the retrieval help.
        assert_eq!(gaps.summary, "Gaps between windows");
        assert!(gaps.args[0].description.contains("Compositor"));
        assert!(gaps.args[0].description.contains(&gaps.summary));
        assert_eq!(gaps.args[0].kind, "integer");
        assert!(gaps.args[0].maximum.is_some());
        let action = |command: &str, value: serde_json::Value| Action {
            command: command.into(),
            args: serde_json::from_value(serde_json::json!({"value":value})).unwrap(),
        };
        let words = validate(&[action(&gaps.path, serde_json::json!(8))], &commands, false).unwrap();
        assert_eq!(words[0], ["config", "set", "/compositor/look/gaps_inner", "8"]);
        let words = validate(&[action("config set /theme/mode", serde_json::json!("dark"))], &commands, false).unwrap();
        assert_eq!(words[0].last().unwrap(), "\"dark\"");
        assert!(validate(&[action(&gaps.path, serde_json::json!(u32::MAX))], &commands, false).is_err());
    }

    #[test]
    fn the_catalog_is_not_empty() {
        assert!(settings_catalog().len() > 100, "the worker gets every writable setting");
    }
}
