# Agent guide: Mandara fork

This is a personal fork of [Mandara Shell](https://github.com/theHamdiz/mandara)
by Ahmad Hamdi (theHamdiz). Upstream docs and layout still apply. Writing a
third-party plugin? Read [PLUGINS.md](PLUGINS.md).

## Hard rules

These apply to every change. Several are enforced by tests. Read them before
editing.

1. **100% Rust.** No shell, Python or other scripts in the repository. Tooling
   goes in `cargo xtask`, the installer is `mandara install`, and plugins are
   Rust compiled to WebAssembly. CI workflow steps are the only shell, and they
   only call cargo and packaging tools.
2. **Translate every user-visible string.** Wrap text in `mandara_i18n::t`
   (static), `tf` (with `{placeholders}`), `tr` (runtime keys), or mark it with
   `tk` for a later `tr`. English is the key. Add each string to all 17
   catalogs in `crates/mandara-i18n/locales/`: `bn`, `de`, `es`, `fr`, `hi`,
   `id`, `it`, `ja`, `ko`, `mr`, `pt`, `ru`, `sw`, `te`, `tr`, `vi` and `zh`.
   Keep placeholders intact, one placeholder per value.
3. **No magic numbers.** Anything a user can notice (sizes, spacing, radii,
   opacity, colours, delays, refresh intervals, thresholds) is a setting with
   a default and a bounded range. Fixed values are named `const`s whose names
   say why they are fixed. Use design tokens (`mandara_ui::kit::tokens`,
   `text`, `crates/mandara-studio/src/tokens.rs`) and palette roles, never raw
   hex colours.
4. **Non-destructive dotfiles.** Never rewrite a user's compositor config.
   Generated settings go in drop-ins under `~/.config/mandara/generated/`;
   the user's main file gains one include line. Any user-file edit takes a
   timestamped backup, validates with the compositor's checker (`mango -p`,
   `niri validate`, `Hyprland --verify-config`, `umbriel config validate`,
   `sway --validate`) and rolls back on failure. Every config write goes
   through Config doctor (`crates/mandara-config/src/doctor/`): read-only
   check, compare before and after, roll back if worse. River is never edited;
   its settings go through `river-control` (`river_commands`) and every one
   runs in headless River tests. Colliding binds are skipped and reported
   using the compositor's own key semantics
   (`crates/mandara-config/src/mango_keys.rs`); never override them. Every
   emitted option comes from compositor docs and passes a checker test.
   Checker output format changes need fixtures in
   `crates/mandara-config/tests/fixtures/doctor/` and golden tests.
5. **Never change a user's config unless they asked.** Defaults apply to new
   installs. Existing settings, files and enabled plugins stay as the user
   left them.
6. **Resource discipline, but speed wins.** Nothing resident while idle: no
   timers or polling on hidden surfaces, load data when a plugin is first
   shown (not when it registers), decode images at drawn size, and release
   paint-only data. Never slow frames, view builds, startup or user-triggered
   actions to save memory. Measure release builds before and after
   (`cargo xtask resource-check`, `mandara msg diagnostics frames`) before
   claiming a win.
7. **Honest numbers.** Performance and memory figures come from measured
   release builds and are written as rounded ceilings ("under 100 MiB"), never
   guessed, inflated or trimmed.
8. **Screenshots from the demo sandbox only.** Docs images come from
   `cargo xtask sandbox` with demo data: no other apps behind Mandara, no real
   notifications, and no personal data (names, networks, IP addresses,
   locations, project names).
9. **Develop and test in isolation.** Debug builds, synthetic input and
   experiments run only in a sandbox with its own Wayland display, runtime
   dir, session bus and a dead system bus. Never run a debug build or send
   synthetic input to a real session, and never send commands to the user's
   real media player, network or power controls. Sandbox tools check the
   runtime dir and marker first.
10. **Finish editing, then verify once.** Complete every edit (code, tests,
    docs, translations) before running anything. Then run one verification
    pass scoped to the crates touched. Never run `cargo check`, `cargo clippy`
    or `cargo test` between edits. Subagents never run cargo; they return
    edits to the coordinating agent, which integrates and verifies once.
    Docs-only changes run no cargo. Exception: a task that is itself a build
    or test failure may run one targeted command for that failure.
11. **No narrative comments.** A comment carries why, an invariant, a unit,
    limit or safety contract. It never retells the code: no step narration,
    no section banners, no labels repeating the next line, and no doc comment
    that only expands a name. Keep units, ranges, side effects and sources.
12. **One finished change per commit.** A complete feature, fix or refactor is
    one commit, however large or however many files it touches. Include its
    code, tests, docs, translations and changelog together. No per-file or
    sub-step commits, and no WIP commits unless asked. A large refactor is one
    commit. Fold follow-up fixes into the commit while local; leave pushed
    history alone.

## What Mandara is

A Wayland desktop shell for MangoWM, Niri, Hyprland, Umbriel, Sway, River
Classic, KWin, Aqueous, labwc, COSMIC, Jay and Pinnacle. One Rust binary
`mandara` built on GPUI provides the bar, panels, sidebar, dock, launcher,
notifications, OSDs, wallpaper engine, lock screen, login manager and more.

- **One shell process, many surfaces.** Layer-shell surfaces are allocated
  large and transparent so islands morph without resizing. The input region
  follows what is drawn.
- **Mandara Studio** (`mandara studio`, `org.mandara.studio`) is a separate
  process. Edits mirror to the shell over IPC for live preview.
- **Plugins.** Bar items, panels and sidebar cards are plugins. Built-ins are
  compiled into the shell; third-party plugins are Rust compiled to
  WebAssembly and run sandboxed.
- **Fork extras.** Material 3 Expressive colour and motion, Dux Icons, bubble
  chat and keystroke visualizer plugins. Arabic locales were removed; the UI
  is left to right, but RTL content still shapes and wraps.

## Repository map

- `crates/mandara-app`: `mandara` binary, CLI (`msg`, `commands`, `studio`,
  `setup`, `update`, `install`), restart supervisor, IPC, bootstrap.
- `crates/mandara-core`: layer-shell specs, springs, OKLCH, input masking,
  glass material, output geometry, `wl_shm` canvas.
- `crates/mandara-config`: TOML schema, defaults, reactive `ConfigStore`, XDG
  paths, compositor emitters, conflict scanner, Config doctor.
- `crates/mandara-theme`: colour engine (OKLCH, gamut mapping, contrast),
  Material palette roles, HCT wallpaper quantisation, themes, app templates.
- `crates/mandara-compositor`: `CompositorBackend` and all twelve drivers.
- `crates/mandara-services`: D-Bus/system actors, marketplace client,
  self-updater, Dux icon generation.
- `crates/mandara-plugins`: manifests, registry, command catalog, wasmtime
  host, WIT contract (`wit/plugin.wit`).
- `crates/mandara-ui`: shell views, UI kit, and built-in plugins
  (`src/plugins/`).
- `crates/mandara-studio`: Studio pages, declarative settings registry,
  tokens, plugin store.
- `crates/mandara-greeter`: Mandara Login, the greetd greeter.
- `crates/mandara-media`: pure-Rust WebM/AV1 pipeline, no GUI types.
- `crates/mandara-wallgen`, `crates/mandara-webp`: procedural wallpapers and
  the lossless WebP encoder.
- `crates/mandara-i18n`: keyed catalogs for 18 languages, language packs and
  coverage tests.
- `crates/mandara-install`, `crates/mandara-version`: installer package
  tables and build identity.
- `vendor/*`: patched GPUI crates. Read each `MANDARA-PATCHES.md` before
  changing one.
- `xtask`: `cargo xtask` tooling. `tools/mandara-delta`: delta updates.
  `plugins/examples`: example WebAssembly plugin.
- `docs`: user guides, `screenshots/`, architecture and performance notes.
- `assets`: brand marks, plugin artwork, `catalog.json`, `README.md`.
- `packaging`: desktop entry, PAM file, Arch and AUR recipes.

## Build and verify

```bash
cargo check --workspace --all-targets   # everything, including tests
cargo check -p <crate>                  # fastest check for one crate
cargo test --workspace                  # unit, integration, doc tests
cargo clippy --workspace --all-targets  # lints
cargo build --release -p mandara-app    # target/release/mandara
```

After finishing all edits, run one scoped pass: `cargo check -p <crate>`,
then clippy and tests for each crate touched. Use workspace-wide commands only
when a change crosses crates, changes a public API or shared infrastructure,
or before a pull request. If a pass fails, fix everything it printed and
rerun only the failed command at the same scope. Never run a release build to
inspect a change.

Release builds use fat LTO and one codegen unit. `.cargo/config.toml` aliases:
`cargo dist`, `cargo native`, `cargo profiling`, and `cargo linkfast` (thin
LTO, for verification only, never shipping). Release builds unwind on panic:
the plugin guard and PAM conversation use `catch_unwind`, so never switch to
`panic = "abort"`. See [docs/performance/build-workflow.md](docs/performance/build-workflow.md).

`cargo xtask` holds all project tooling:

- `cargo xtask sandbox up|shot|msg|studio|down`: private headless demo desktop.
- `cargo xtask art [--check]`: regenerate or validate embedded plugin artwork.
- `cargo xtask resource-check target/release/mandara`: idle resource budget.
- `cargo xtask timings [--top N] [--json]`: rank the newest build timings.
- `cargo xtask bump --dry-run`: show what a release would bump. Do not edit
  `versions.toml` by hand; CI bumps on push to `main`.

Tests that guard the rules:

- Translations: `cargo test -p mandara-i18n`. After new strings, refresh
  `crates/mandara-i18n/locales/keys.txt` with
  `MANDARA_I18N_DUMP=1 cargo test -p mandara-i18n`, then translate them.
- No hard-coded values: `crates/mandara-ui/tests/no_hardcoded.rs` with
  `crates/mandara-ui/tests/literal_allowlist.tsv`. Counts are exact; refresh
  with `MANDARA_LITERALS_DUMP=1`.
- Startup budget: `crates/mandara-ui/tests/startup_budget.rs`.
- Plugin guide: `mandara-plugins` authoring tests check PLUGINS.md budgets and
  exports.
- Artwork and counts: `cargo test -p xtask`.
- Compositor configs: emitter tests run each installed compositor's checker
  (River runs headless). Checker output formats use fixtures in
  `crates/mandara-config/tests/fixtures/doctor/`.

## Drive and inspect the shell

```bash
mandara commands                     # every command, args and examples
mandara commands --json              # machine-readable catalog
mandara msg <command> [args]         # run against the running shell
mandara msg --json <command> [args]  # {"ok": true, "data": ...} or {"ok": false, "error": ...}
```

Useful commands:

```bash
mandara msg ping
mandara msg --json shell state
mandara msg config get /bar/height
mandara msg config set /bar/height 30
mandara msg --json plugins list
mandara msg panel open media
mandara msg diagnostics frames
mandara studio plugins --plugin weather --settings
```

The catalog is generated from `CommandSpec`s in the plugin registry.
[docs/commands.md](docs/commands.md) is the guided tour. Never test against a
real session: use the sandbox (`cargo xtask sandbox ...`), dry runs
(`mandara install --dry-run`, `mandara setup --check`,
`mandara update apply --dry-run`), and a scratch `XDG_CONFIG_HOME` with
`MANDARA_NO_IPC=1` for config tests.

## Design rules

Mandara is design-first; never ship an unstyled toolkit look.

- **Chromatic glass.** Glass surfaces have a 1 px directional specular rim and
  generous radii. Draw visible edges with SDF quads (GPUI rounded rects and
  shadows), not tessellated paths. The material lives in
  `crates/mandara-core/src/material.rs`.
- **Perceptual colour.** Palettes come from HCT wallpaper extraction or theme
  seeds with guaranteed contrast. Blend, gradient and transitions in OKLCH.
  Use `MandaraPalette` semantic tokens (`surface_*`, `primary`, `on_surface`,
  `urgent_coral`, `success_emerald`, `warning_amber`, ...). Check light and
  dark.
- **Themes and Looks.** Themes are token files in
  `crates/mandara-theme/themes/`. A Look sets bar style, desktop cards,
  palette, typography and shape scale together; restoring brings back the
  user's setup.
- **Spring motion.** Use `SpringValue` (analytical damped oscillator, exact at
  any frame rate, velocity preserved when interrupted), driven by
  `request_animation_frame` only while moving. Respect reduce motion, global
  spring/speed settings and the M3E motion scheme. Spatial springs may
  overshoot; effects springs for colour and opacity never do.
- **Typography.** Use tabular numerals (`fonts::tabular_nums`) on clocks,
  percentages and counters. Google Sans Flex is the interface face, Unbounded
  the display face; code and other scripts use system fonts. Variable-font
  axes are style settings.
- **Bidi.** Use `crates/mandara-ui/src/bidi.rs`: `row` for reading order,
  `ltr_row` for times, key chords, transport and charts, and `*_start` /
  `*_end` instead of left/right.
- **Accessible.** Keep WCAG contrast, keyboard access, focus trapped in open
  modals and Esc closing modals.
- **Locked settings show why.** Use `registry::locked` for settings that do
  not apply now; never hide or silently ignore them.
- **Settings live in Studio.** Bar dropdowns and panels show real values.
- **Real data only.** Never show fake visualizer bars or placeholder stats.

## Architecture gotchas

- **Input masking.** Interactive containers register animated bounds every
  frame with `InputMaskRegistry`; it diffs the union and updates
  `wl_surface.set_input_region` only on change. Forgetting it swallows clicks
  or lets them through.
- **Size surfaces from compositor outputs.** GPUI display bounds are wrong
  under fractional scaling. Use `mandara_core::query_outputs`
  (`zxdg_output_manager_v1`). Never request width or height 0. Set
  `inactive_frame_interval: None` on layer surfaces or GPUI throttles to 30 fps.
- **The background is not a GPUI window.** `crates/mandara-ui/src/backdrop`
  paints into `wl_shm` subsurface planes on its own Wayland connection and
  thread. Snap plane rectangles to `shm_canvas::grid_step`.
- **Look up plugin instances per render.** Hot reload replaces the instance;
  fetch it on each render (`plugins/external.rs`, `instance()`).
- **Never block the UI thread.** Service actors run on `mandara-services`'
  runtime and talk to the UI through channels. File I/O and decoding run in
  background tasks.
- **Rounded clipping.** Give rounded cards that hold covers, art or hover
  fills `.clip_rounded()` (`mandara_ui::style::ClipRounded`), not
  `overflow_hidden` (which lets flex items shrink).
- **Focus and dismissal.** Layer surface clicks can send keyboard leave and
  enter before the press; never dismiss a panel synchronously on
  deactivation. Elements over a click-outside catcher need `.occlude()`.
- **Sliders.** Build on `kit::slider` or `panel_fx::big_slider`. `on_change`
  returns the write completion; the model keeps one write in flight, draws
  the dragged value and follows the pointer outside the track. Read readouts
  through `slider_model::held`.
- **Blur halos.** MangoWM blurs layer surfaces wherever alpha is above 0; keep
  translucent shadows tight.
- **Killing processes.** Match the binary path or a recorded PID, never a
  broad `pkill -f` pattern. Detach GUI processes started from a tool shell
  (`setsid -f`).
- **Sandbox paths.** Keep `XDG_RUNTIME_DIR` short; Wayland sockets must stay
  under 108 bytes.

## How to add things

- **Built-in plugin.** Module in `crates/mandara-ui/src/plugins/` with
  `pub const ID` and `register`; call it from `register_builtin` in
  `plugins/mod.rs`; register must stay cheap (startup budget). Add a store
  category (`PLUGIN_CATEGORIES` in
  `crates/mandara-studio/src/app/store_page.rs`), artwork in
  `assets/plugins/<id>/` plus `assets/catalog.json` and `assets/README.md`,
  then run `cargo xtask art` and `cargo test -p xtask`. Add settings,
  commands, translations, and update `docs/plugins.md`.
- **Studio setting.** Add an entry to the declarative registry
  (`crates/mandara-studio/src/registry.rs`, `registry/*.rs`) with section,
  group, JSON pointer, label, help and control. One engine reads and writes
  config. Follow
  [Adding a setting](docs/configuration.md#adding-a-setting). Every control
  must be read by the shell (settings audit).
- **Config key.** Add to the schema in `crates/mandara-config/src/` with a
  default in `defaults` and a named range. Read it from the config snapshot,
  clamped, so it applies live. Document in [docs/configuration.md](docs/configuration.md)
  and add a Studio control.
- **Compositor feature.** Implement for every backend in
  `crates/mandara-compositor/src/`, or lock it in Studio with a reason.
  Generated config goes through emitters in
  `crates/mandara-config/src/compositor.rs` with tests and installed
  checkers (`validator_tests.rs`). Gate options with
  `rule_option_supported`; follow installed versions (`installed_version`).
- **Command.** Register a `CommandSpec` with the owning plugin (`"core"` for
  shell verbs), with args (`ArgSpec::required` / `optional`) and examples.
  Add it to [docs/commands.md](docs/commands.md).
- **Translated string.** Write English in `t`, `tf`, `tr` or `tk`; run
  `MANDARA_I18N_DUMP=1 cargo test -p mandara-i18n` once per batch; translate
  all 17 catalogs; verify with `cargo test -p mandara-i18n`.

## Third-party WebAssembly plugins

[PLUGINS.md](PLUGINS.md) is the whole guide: WIT contract, views, settings,
permissions, translations, releases, updates and the capability table. Start
from `plugins/examples/moon-phase`. The host enforces policy in
`crates/mandara-plugins/src/extension.rs`; service permissions live in
`crates/mandara-ui/src/plugins/external/brokers.rs`. Every plugin follows
[Design and quality standard](PLUGINS.md#design-and-quality-standard). Run
`mandara msg plugins vet <dir>` before publishing.

## Docs and changelog

Update docs in the same change as the code:

- `CHANGELOG.md` under `## Unreleased`, in plain words, one to three sentences
  naming what people notice. Format: [docs/releasing.md](docs/releasing.md#changelog).
- `docs/`: feature guides by area, install, usage, plugins table and counts,
  Studio, commands, configuration. Screenshots from the sandbox.
- `PLUGINS.md` when the plugin interface or tooling changes.
- `crates/mandara-install/src/packages.rs` when a runtime dependency changes.

Writing docs: address the reader as "you"; first sentence makes the point or
gives the command; one idea per sentence; bold only UI labels and identifiers;
lists for parallel items, tables for data; rare em dashes; state counts once
and let `xtask/src/count_drift_tests.rs` check them.

## Commits

- Use [Conventional Commits](https://www.conventionalcommits.org):
  `fix:`, `feat:`, `perf:`, `refactor:`, `docs:` and so on, with `!` or a
  `BREAKING CHANGE:` footer for breaking changes.
- Body: bullets, at most five lines, what changed and why where the diff
  cannot show it, plus breaking changes or config compatibility. No diff
  narration, no test log.
- **One complete feature, fix or refactor is one commit.** A large refactor is
  also one commit. Include code, tests, docs, translations and changelog.
  Never commit every small edit, file or sub-step. No WIP or checkpoint
  commits unless asked.
- Fold follow-up fixes into the commit while the branch is local. Once pushed
  or shared, leave history alone.
- Stage only files belonging to that change; keep unrelated working-tree
  changes out.
- Before opening a pull request, run the workspace-wide pass once:
  `cargo check --workspace --all-targets`, `cargo test --workspace`, and
  `cargo clippy --workspace --all-targets`. Keep a PR to one topic and say how
  you tested it (sandbox commands, screenshots, measurements).
