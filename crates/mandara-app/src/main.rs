//! The `mandara` binary: argument dispatch, the shell, and the Studio launcher.
//!
//! Everything else lives in the library beside this file, so a second binary
//! (`mandara-studio`, docs/architecture/binaries.md) can share the bootstrap
//! without linking Studio into the shell.

fn main() -> anyhow::Result<()> {
    mandara_shell::main_entry()
}
