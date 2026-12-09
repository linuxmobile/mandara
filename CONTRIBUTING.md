# Contributing to Mandara

You can help with Mandara, a Wayland desktop shell written in 100% Rust.
People and AI coding agents follow the same guide. Read it before you open
a pull request, and you'll know what to run and where to ask.

## Start here

Read [AGENTS.md](AGENTS.md) first. It covers the repository map, the
build and check commands, the hard rules, and the design principles. It
also explains how to add plugins, settings, commands, and translations.
If you are writing a third-party WebAssembly plugin, [PLUGINS.md](PLUGINS.md)
is the whole guide for that work. Community standards live in
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Report security issues only
through [SECURITY.md](SECURITY.md).

## Before you open a pull request

1. Keep one topic per pull request.
2. Use [Conventional Commits](https://www.conventionalcommits.org), for
   example `fix:`, `feat:`, and `docs:`.
3. Translate every user-visible string you add or change, and keep the
   placeholders intact. Avoid magic numbers, and never rewrite a user's
   compositor config.
4. Run these checks:

   ```bash
   cargo check --workspace --all-targets
   cargo test --workspace
   cargo clippy --workspace --all-targets
   ```

5. Update [CHANGELOG.md](CHANGELOG.md) under `## Unreleased` when people
   will notice the change, and keep the related docs in sync.

Say how you tested your change in the pull request, with sandbox
commands, screenshots, or measurements where they fit.

## Questions

Ask questions and ideas in
[GitHub Issues](https://github.com/theHamdiz/mandara/issues/new/choose).
Pick the matching form, such as a bug, a feature, or a translation or
plugin request. You can also open a draft pull request to talk through a
change. Day-to-day help is on [Discord](https://discord.gg/kPBaS2reQ3).
Security reports go through [SECURITY.md](SECURITY.md) only, never in a
public issue or pull request.

Thanks for helping Mandara stay design-first and agent-ready.
