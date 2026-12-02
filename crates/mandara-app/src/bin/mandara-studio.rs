//! The `mandara-studio` binary: Studio as its own executable, so editing Studio
//! does not relink the shell (docs/architecture/binaries.md).
//!
//! `mandara studio [section]` execs this binary; started by hand it does the
//! same thing, including the single-instance hand-off to a running Studio.

use anyhow::Result;

fn main() -> Result<()> {
    let mut demo = false;
    let mut section: Option<String> = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("usage: mandara-studio [--demo] [SECTION]");
                println!();
                println!("Opens Mandara Studio, optionally at a settings section (the same names");
                println!("`mandara studio <section>` takes). A running Studio takes the section");
                println!("instead of a second window opening.");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("mandara-studio {}", mandara_version::long_version());
                return Ok(());
            }
            "--demo" => demo = true,
            arg if arg.starts_with('-') => {}
            arg => section = Some(arg.to_string()),
        }
    }
    if demo {
        // `mandara studio --demo`: seed the demo screens before the window opens.
        mandara_studio::app::set_users_demo();
        mandara_studio::app::set_time_demo();
    }
    mandara_shell::studio_entry(section)
}
