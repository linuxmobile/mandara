//! An end-to-end build from the embedded assets into a throw-away home.

use mandara_dux::build::{Options, run};

#[test]
fn builds_a_theme_from_the_embedded_assets() {
    let base = std::env::temp_dir().join(format!("dux-build-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("home")).unwrap();
    let out = base.join("data").join("icons").join("dux-icons");
    let env = vec![
        format!("HOME={}", base.join("home").display()),
        format!("XDG_DATA_HOME={}", base.join("data").display()),
        format!("XDG_CACHE_HOME={}", base.join("cache").display()),
        format!("XDG_CONFIG_HOME={}", base.join("config").display()),
    ];
    let opts = Options { out: out.display().to_string(), tile: "#9ecaff".into(), glyph: "#003258".into(), env, ..Default::default() };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    run(opts, &mut stdout, &mut stderr).expect("build");

    let index = std::fs::read_to_string(out.join("index.theme")).unwrap();
    assert!(index.contains("[scalable/places]"), "{index}");
    assert!(out.join("scalable/places/user-home.svg").exists());
    assert!(out.join("scalable/mimetypes/text-x-generic.svg").exists());
    assert!(out.join("scalable/apps").exists(), "own app icons");
    let stdout = String::from_utf8(stdout).unwrap();
    assert!(stdout.contains("published 'Dux Icons'"), "{stdout}");
    assert!(stdout.contains("palette: tile=#9ecaff glyph=#003258"), "{stdout}");
    assert!(stderr.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
