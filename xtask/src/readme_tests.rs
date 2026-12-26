//! README checks for this personal fork.

fn readme() -> String {
    std::fs::read_to_string(crate::root().join("README.md")).unwrap()
}

#[test]
fn the_readme_is_a_fork_and_credits_upstream_and_dux() {
    let source = readme();
    for needle in [
        "personal fork",
        "theHamdiz/mandara",
        "Ahmad Hamdi",
        "duxlabs-dev/dux-icons",
        "DuxLabs",
        "GPL-3.0-or-later",
        "docs/README.md",
    ] {
        assert!(source.contains(needle), "README.md is missing: {needle}");
    }
}

/// Public descriptions keep local control discoverable without a false RAM ceiling.
#[test]
fn public_agent_descriptions_explain_local_control_and_qualify_performance() {
    for path in ["llms.txt", "CITATION.cff"] {
        let text = std::fs::read_to_string(crate::root().join(path)).unwrap();
        let lower = text.to_lowercase();
        assert!(lower.contains("natural language"), "{path}: missing natural language control");
        assert!(lower.contains("offline") || lower.contains("your words stay on your computer"), "{path}: missing local inference");
        assert!(lower.contains("historical") && lower.contains("frame"), "{path}: qualify frame measurements");
        assert!(!text.contains("uses under 100 MiB") && !text.contains("Performance: under 100 MiB"), "{path}: unsupported memory ceiling");
        if path != "CITATION.cff" {
            assert!(text.contains("docs/command-agent."), "{path}: missing agent guide");
        }
    }
    let citation = std::fs::read_to_string(crate::root().join("CITATION.cff")).unwrap();
    let metadata: serde_yaml_ng::Value = serde_yaml_ng::from_str(&citation).unwrap();
    assert_eq!(metadata["cff-version"].as_str(), Some("1.2.0"));
    assert_eq!(metadata["type"].as_str(), Some("software"));
}
