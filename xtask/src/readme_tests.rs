//! Keep the README's visual layout and feature coverage when editing its copy.

use sha2::{Digest as _, Sha256};

fn readme() -> String {
    std::fs::read_to_string(crate::root().join("README.md")).unwrap()
}

#[test]
fn the_readme_keeps_its_images_badges_and_gallery_layout() {
    let source = readme();
    let mut tags = Vec::new();
    for (start, _) in source.match_indices('<') {
        let Some(end) = source[start..].find('>') else { continue };
        let tag = &source[start..=start + end];
        let name = tag.trim_start_matches('<').trim_start_matches('/').split([' ', '\t', '\n', '/', '>']).next().unwrap();
        if ["p", "picture", "source", "img", "br", "sub", "b", "i", "table", "tr", "td", "a", "code"].contains(&name) {
            tags.push(tag);
        }
    }
    // Includes source URLs, alt text, scheme variants, cell widths and tag order.
    // Update only when a deliberate visual change has been reviewed.
    assert_eq!(format!("{:x}", Sha256::digest(tags.join("\n"))), "f7aa47650b43274fc2d9868e10d08bc41417ecb317e7a570393870dfb0662dee");
}

fn section<'a>(source: &'a str, heading: &str) -> &'a str {
    source.split_once(&format!("## {heading}\n")).unwrap().1.split("\n## ").next().unwrap()
}

#[test]
fn the_readme_keeps_its_feature_lists_and_key_capabilities() {
    let source = readme();
    let detailed = section(&source, "What sets Mandara apart");
    let numbered: Vec<_> = detailed.lines().filter_map(|line| line.split_once(". **")).filter_map(|(number, _)| number.parse::<usize>().ok()).collect();
    assert_eq!(numbered, (1..=4).collect::<Vec<_>>()); // deliberate 2026 docs compression: four points, detail on linked pages
    assert_eq!(section(&source, "Why you'll like it").lines().filter(|line| line.starts_with("- **")).count(), 7);
    assert_eq!(section(&source, "At a glance").lines().filter(|line| line.starts_with("| **")).count(), 10);
    let lower = source.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    for feature in [
        "dynamic island", "on-screen displays", "offline ocr", "polkit", "clipboard", "all displays", "panel images",
        "profiles", "19 bar presets", "33 pages", "95 built-in plugins", "webassembly", "natural language",
        "backups", "app permissions", "btrfs", "helium", "celluloid", "rufin", "ghostty", "gtk 3/4", "qt 5/6", "kvantum", "zed", "kitty", "foot", "alacritty", "btop", "cava", "tmux", "zellij", "spicetify",
        "grub", "limine", "refind", "plymouth", "nixos", "freebsd", "steamos",
    ] {
        assert!(lower.contains(feature), "missing feature: {feature}");
    }
}

/// Public descriptions keep local control discoverable without a false RAM ceiling.
#[test]
fn public_agent_descriptions_explain_local_control_and_qualify_performance() {
    for path in ["README.md", "llms.txt", "CITATION.cff"] {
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
