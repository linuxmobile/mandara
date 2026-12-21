# Workspace inventory (P0-001)

> **Status:** Phase 0 baseline, verified against the checkout at the time of
> writing. Re-verify the counts before quoting them: they are snapshots, and
> this project moves.
>
> **Scope:** What exists in the repository, what is built from it, and which
> parts of the build are expensive. This page is the map the later phases
> (crate boundaries, target splits, feature gating) argue from. It records
> facts only; the proposals belong to Phase 2 (P2-001, `crate-boundaries.md`).

## How this was produced

No build is required to reproduce the inventory; everything below comes from
manifests, Cargo's resolved metadata and the source tree.

```bash
# Every package, target and dependency edge, as Cargo resolves it.
cargo metadata --format-version 1 > /tmp/meta.json

# Packages a crate pulls in (normal + build edges, deduplicated by name).
cargo tree -p mandara-ui -e normal,build --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | wc -l

# Source size per crate.
find crates/mandara-ui -name '*.rs' | xargs wc -l | tail -1
```

`cargo tree -p X` includes **dev-dependencies** of `X` unless `-e` is given;
the numbers here always use `-e normal,build`, which is what a build of the
library itself compiles.

## The workspace

`Cargo.toml` declares seventeen member crates plus `xtask`, with `resolver = "2"`
and edition 2024. Four trees are deliberately **not** members, each with its
own root:

| Excluded tree         | Why                                                             | Own `Cargo.lock` |
| --------------------- | --------------------------------------------------------------- | ---------------- |
| `plugins/`            | Example third-party plugins build for `wasm32-wasip2` alone     | yes              |
| `tools/mandara-delta` | Plugin authors install it with `cargo install` without GPUI     | yes              |
| `vendor/xkbcommon`    | Patched `xkbcommon` bindings, built only where Cargo needs them | no               |
| `vendor/gpui-m3`      | Material 3 components ported to the pinned GPUI revision        | no               |

`vendor/gpui`, `vendor/gpui_linux`, `vendor/gpui_wgpu`, `vendor/gpui-m3` and
`vendor/pure-onnx-ocr` are workspace members or patches, not separate
projects: they are compiled as part of the shell.

### Crates, by weight

Snapshot of the checkout. "Pkgs" is the number of distinct packages that
crate's own build pulls in (`-e normal,build`), which is the number that
predicts incremental rebuild cost.

| Crate                | Rust lines | Files |    Pkgs | Target kinds                            | Runtime role                                                                                                    |
| -------------------- | ---------: | ----: | ------: | --------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `mandara-app`        |      5,735 |    22 |     700 | bin `mandara` + 7 integration tests     | Entry point: CLI dispatch, supervisor, IPC server, bootstrap                                                    |
| `mandara-ui`         |    223,431 |   484 |     661 | lib + 3 examples + 27 integration tests | Bar, panels, sidebar, launcher, OSDs, lock screen, desktop, all 88 built-in plugins                             |
| `mandara-services`   |    125,506 |   382 |     505 | lib + 9 examples + 20 integration tests | D-Bus/system service actors, audio, AI inference, OCR, media capture, updater                                   |
| `mandara-studio`     |     64,465 |   137 |     693 | lib + 2 integration tests               | Studio pages, settings registry, design tokens, plugin store                                                    |
| `mandara-config`     |     54,841 |   131 |     135 | lib + 1 integration test                | TOML schema, reactive `ConfigStore`, compositor config emitters, config doctor                                  |
| `mandara-greeter`    |     16,593 |    28 |     692 | lib                                     | Mandara Login (greetd greeter) UI                                                                               |
| `mandara-compositor` |     11,778 |    36 |     146 | lib + 1 integration test                | Ten compositor drivers and the `CompositorBackend` contract                                                     |
| `mandara-media`      |      2,633 |    10 |      55 | lib + 2 examples + 1 test               | WebM/IVF demux, AV1 decode (rav1d), YUV conversion, players                                                     |
| `mandara-core`       |      8,880 |    24 |     276 | lib + 2 examples                        | Layer-shell surfaces, springs, OKLCH tweening, input masking, shm canvas                                        |
| `mandara-theme`      |      9,305 |    35 |      87 | lib                                     | HCT/OKLCH colour engine, palettes, wallpaper quantization, theme catalog                                        |
| `mandara-install`    |      7,645 |    19 |      82 | lib                                     | Installer/uninstaller, per-distribution package tables                                                          |
| `mandara-wallgen`    |      7,062 |    32 |     506 | lib + 3 examples + 1 test               | Procedural wallpaper engine (twelve styles) and video loops                                                     |
| `mandara-plugins`    |      6,319 |    18 | **352** | lib + 3 integration tests               | Plugin manifests, registry, `CommandSpec`, wasmtime host, WIT contract                                          |
| `mandara-vet`        |        160 |     1 |      19 | lib                                     | Compliance verdicts (`Class`, `Finding`) and the untrusted-archive predicates the host and the installers share |
| `mandara-webp`       |        782 |     1 |       1 | lib                                     | Lossless VP8L encoder, no dependencies                                                                          |
| `mandara-i18n`       |      1,945 |     6 |      17 | lib + 1 test                            | Twenty-one language catalogs and language packs                                                                 |
| `mandara-version`    |      1,223 |     4 |      16 | lib                                     | Version identity, git revision, content hashes                                                                  |
| `xtask`              |     10,060 |    32 |     173 | bin `xtask`                             | Versioning, fingerprinted builds, packaging, artwork, sandbox, resource checks                                  |

Two numbers stand out and drive later phases:

- **`mandara-wallgen` compiles 506 packages** while its own manifest lists nine
  direct dependencies. It depends on `mandara-services` for one thing, the AV1
  frame sink used by video wallpapers, and inherits candle, tract-onnx,
  pure-onnx-ocr, zbus, rav1e, symphonia and the rest with it.
- **`mandara-theme` depends on `mandara-media`** for representative video
  frames, so a colour engine pulls the AV1 decoder (35 packages) into every
  crate that touches a palette.

### Vendored crates and patches

| Vendored tree          | Patch target                | Mandara's delta                                                            |
| ---------------------- | --------------------------- | -------------------------------------------------------------------------- |
| `vendor/gpui`          | `gpui`                      | Rounded content masks, `.hover()` without `.id()`, narrowed image decoders |
| `vendor/gpui_linux`    | `gpui_linux`                | `wl_touch` into GPUI's touch recognizer                                    |
| `vendor/gpui_wgpu`     | `gpui_wgpu`                 | Per-window GPU memory, MSAA/present mode, atlas sizes, Vulkan-first        |
| `vendor/gpui-m3`      | `gpui-m3` (path)            | Ported to the pinned GPUI revision, Material Symbols icons, Google Sans Flex |
| `vendor/xkbcommon`     | `xkbcommon` (crates.io)     | Patched bindings                                                           |
| `vendor/pure-onnx-ocr` | `pure-onnx-ocr` (crates.io) | Manifest only: no `image` default features                                 |

Every delta is listed in that tree's `MANDARA-PATCHES.md`. Phase 6 (GPUI Fast)
must classify each of them; the file lists are the input to that matrix.

`[patch.crates-io]` also pins `async-task`, `calloop` and `khronos-egl` to Zed's
forks, because GPUI's workspace needs them.

### Binary targets and how they are reached

There is exactly **one shipped executable**: `mandara`
(`crates/mandara-app/src/main.rs`). `xtask` is development tooling and
`mandara-delta` is a standalone tool for plugin authors.

`mandara` is one binary that dispatches into every role. The subcommand enum
(`Cmd`) is the complete list:

| Subcommand                                             | Role                                                                  | Runs in                       |
| ------------------------------------------------------ | --------------------------------------------------------------------- | ----------------------------- |
| _(none)_                                               | Restart supervisor: runs `mandara run`, restarts on crash, probes IPC | own process (parent)          |
| `run`                                                  | The shell: bar, panels, sidebar, wallpaper, lock screen, IPC server   | child of the supervisor       |
| `studio [section]`                                     | Mandara Studio, single-instance, `app_id = org.mandara.studio`        | its own top-level process     |
| `msg`, `commands`, `themes`                            | CLI clients of the running shell                                      | short-lived process           |
| `greeter`                                              | Mandara Login, started by greetd                                      | greetd's session process      |
| `lock [--demo]`                                        | Lock screen (in the shell's process)                                  | shell process                 |
| `setup`, `install`, `uninstall`, `update`, `changelog` | Installer, compositor hookup, self-update                             | short-lived process           |
| `storage-admin`, `system-update`, `boot-admin`         | Root-side helpers, started through pkexec                             | separate, privileged process  |
| `agent-worker`                                         | Local inference worker (command agent)                                | separate, short-lived process |
| `panel-capture-worker`                                 | Screencopy of a panel                                                 | separate, short-lived process |
| `renderer-worker`                                      | Owns a live renderer for a controlled child                           | separate process              |
| `depth-worker`                                         | Isolated depth-model inference                                        | separate process              |

The process view of the same list, with lifetimes and supervision, is
[process-boundaries.md](process-boundaries.md).

### Build tooling, profiles and aliases

- **Profiles** (`Cargo.toml`): `dev` (opt-level 1, line-tables, split DWARF;
  dependencies at opt-level 2), `test` (opt-level 0, no incremental),
  `release` (fat LTO, one codegen unit), `release-native` and `profiling`
  (thin LTO, symbols), and **`fast`** (inherits `release`, thin LTO, eight
  codegen units), which exists for local iteration and is **not** a
  distribution build.
- **Aliases** (`.cargo/config.toml`): `cargo dist`, `cargo native`,
  `cargo profiling`, `cargo fast`, `cargo xtask`.
- **xtask**: `status`, `bump`, `verify`, `build`, `plugins`, `langpacks`,
  `art`, `resource-check`, `mosaic`, `prune`, `sandbox {up,shot,msg,studio,down}`.
- **Guard tests** that fail the suite: `no_hardcoded.rs` +
  `literal_allowlist.tsv` (ratchet on magic numbers), `startup_budget.rs`,
  `mandara-i18n` coverage, `xtask` artwork, compositor emitter checkers.

### Packaging and CI surfaces a change can break

- `.github/workflows/`: `ci.yml`, `release.yml`, `nix-cache.yml`,
  `mandara-os.yml`.
- `flake.nix`, `nix/{package,nixos-module,home-manager-module}.nix`, `nix/tests`.
- `packaging/`: Arch `PKGBUILD`, AUR recipes, `org.mandara.studio.desktop`,
  icon, PAM file.
- `install.sh` (the download-and-verify entry point), `versions.toml`
  (per-component versions the release tooling bumps).

Any crate split, target split or feature-gate change must update the Nix
derivations, the package tables in `crates/mandara-install/src/packages.rs`
and the release workflow in the same change.

## Findings to carry into later phases

1. **One binary compiles three products.** `mandara-app` links the shell, Studio
   and the greeter, so a Studio-only edit rebuilds and relinks the shell
   executable. (Phase 3.)
2. **`mandara-services` is the gravity well.** At 125k lines and 504 packages it
   is the largest and heaviest crate, and it is the sole route by which candle,
   `tract-onnx` and `pure-onnx-ocr` reach every other crate. (Phase 2.2.)
3. **Two inverted dependency edges exist today**: `mandara-theme → mandara-media`
   (video frames) and `mandara-wallgen → mandara-services` (frame sink).
   (Phase 2.3, P2-008.)
4. **Compositor drivers are already cheap** (146 packages, 36 files) and share
   one contract; the win there is feature gating, not a new crate per driver.
   (Phase 4.)
5. **Built-in plugins are 84 modules inside `mandara-ui`,** so they share one
   compile unit with the shell's UI. (Phase 5.)
6. **The plugin host no longer depends on `mandara-services`** (Phase 2, P2-006):
   it needs two verdict types and one path predicate, which now live in
   `mandara-vet`, so `mandara-plugins` compiles 352 packages instead of 617.
