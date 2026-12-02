//! The `mandara-studio` binary: Studio as its own executable, so editing Studio
//! does not relink the shell (docs/architecture/binaries.md).
//!
//! `mandara studio [section]` starts this binary; started by hand it does the
//! same thing, including the single-instance hand-off to a running Studio.

use anyhow::Result;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let section = match args.next() {
        Some(arg) if arg == "--help" || arg == "-h" => {
            println!("usage: mandara-studio [SECTION]");
            println!();
            println!("Opens Mandara Studio, optionally at a settings section (the same names");
            println!("`mandara studio <section>` takes). A running Studio takes the section instead.");
            return Ok(());
        }
        Some(arg) if arg == "--version" || arg == "-V" => {
            println!("mandara-studio {}", mandara_version::long_version());
            return Ok(());
        }
        other => other.filter(|arg| !arg.starts_with('-')),
    };
    mandara_shell::studio_entry(section)
}
