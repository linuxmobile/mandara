# Dependency graph and expensive clusters (P0-003)

> **Status:** Phase 0 baseline. Snapshot of the resolved graph, not a
> prediction. Re-run the commands below rather than trusting the numbers.

## How to reproduce

```bash
cargo metadata --format-version 1 > /tmp/meta.json   # needs network once

# Distinct packages a crate compiles for its library build.
cargo tree -p <crate> -e normal,build --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | wc -l

# What one heavyweight dependency drags in.
cargo tree -p <package> -e normal,build --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | wc -l

# Duplicate versions in the shell's build.
cargo tree -d -p mandara-app -e normal,build
```

`cargo tree -p X` includes `X`'s **dev-dependencies** unless `-e` narrows the
edges. Everything here uses `-e normal,build`, which is the library build.

## Shape of the graph

| Measure                                      |                  Value |
| -------------------------------------------- | ---------------------: |
| Packages in the resolve (all kinds)          |                    926 |
| From crates.io                               |                    868 |
| From git (Zed's forks, GPUI, oo7)            |                     35 |
| Workspace members and vendored trees         |                     23 |
| Registry packages with a `build.rs`          |                    117 |
| Packages that are proc-macro crates          |                     75 |
| Duplicated package names (multiple versions) | 62 names / 143 entries |

### Compile reach of each crate

Distinct packages that crate's library build pulls in. This is the number that
predicts what a change to that crate can invalidate.

| Crate                              | Packages | Crate                | Packages |
| ---------------------------------- | -------: | -------------------- | -------: |
| `mandara-app` (the shipped binary) |  **700** | `mandara-compositor` |      146 |
| `mandara-studio`                   |      693 | `mandara-config`     |      135 |
| `mandara-greeter`                  |      692 | `mandara-install`    |       82 |
| `mandara-ui`                       |      661 | `mandara-media`      |       55 |
| `mandara-plugins`                  |      617 | `mandara-i18n`       |       17 |
| `mandara-wallgen`                  |      506 | `mandara-version`    |       16 |
| `mandara-services`                 |      504 | `mandara-webp`       |        1 |
| `mandara-core`                     |      276 | `xtask`              |      173 |
| `mandara-theme`                    |       87 |                      |          |

Read the table as: the shell is **700 packages**, and any crate that reaches
`mandara-services` inherits most of them.

## Ranked expensive clusters

Closure size is how many packages that dependency alone drags in. "Reached
from" is the workspace path that brings it into the shell build.

|   # | Cluster                                      | Closure | Reached from                           | Why it is here                                            |
| --: | -------------------------------------------- | ------: | -------------------------------------- | --------------------------------------------------------- |
|   1 | `gpui` (+ `gpui_linux`, `gpui_wgpu`, `wgpu`) | **232** | everything with UI                     | The UI framework itself                                   |
|   2 | `pure-onnx-ocr`                              | **144** | `mandara-services`                     | OCR engine: `tract-onnx` + image preprocessing + `image`  |
|   3 | `candle-transformers`                        | **136** | `mandara-services`                     | Local inference: candle + `tokenizers` + `llguidance`     |
|   4 | `candle-core`                                |     129 | `mandara-services`                     | Tensor core of the above                                  |
|   5 | `tract-onnx`                                 |     108 | `mandara-services`                     | ONNX runtime behind OCR and the depth model               |
|   6 | `wasmtime`                                   |      99 | `mandara-plugins`                      | Cranelift JIT for third-party plugins                     |
|   7 | `zbus`                                       |      72 | `mandara-services`                     | D-Bus                                                     |
|   8 | `resvg`/`usvg`                               |      68 | `mandara-services`, `mandara-ui`, GPUI | SVG rasterizing (boot splash, icons)                      |
|   9 | `rav1e`                                      |      51 | `mandara-services`                     | AV1 **encoder** (screen recording, wallpaper video loops) |
|  10 | `rav1d`                                      |      35 | `mandara-media` ← `mandara-theme`      | AV1 **decoder** (video wallpapers, greeter)               |
|  11 | `pulseaudio`                                 |      29 | `mandara-services`                     | Native audio bindings (C library + `pkg-config`)          |
|  12 | `symphonia`                                  |      26 | `mandara-services`                     | Pure-Rust audio decoding                                  |
|  13 | `llguidance`                                 |      25 | `mandara-services`                     | Grammar-constrained token sampling                        |
|  14 | `tiny-skia`                                  |      24 | `mandara-core`                         | CPU rasterizing (shm canvas, wallpapers)                  |

Superposition worth stating plainly: **`mandara-services` is the only route by
which clusters 2, 3, 4, 5, 11, 12 and 13 reach anything.** Nothing else in the
workspace needs them directly, and no feature gate separates them today.

## Inverted edges found in the current graph

| Edge                                 | What it carries                                                  | Effect                                                                                                                                    |
| ------------------------------------ | ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `mandara-wallgen → mandara-services` | `recording.rs`'s AV1 frame sink for video wallpaper loops        | A wallpaper engine compiles 506 packages; 497 of them come from services                                                                  |
| `mandara-theme → mandara-media`      | representative frames of video wallpapers, for colour extraction | A colour engine pulls the AV1 decoder (35 packages) into `mandara-config`, `mandara-compositor`, `mandara-core` and everything above them |

Both are real functional needs, not accidents. The question Phase 2 asks is
whether the _interface_ belongs in a low-level crate (a frame sink, a decoded
frame type), not whether the capability should be dropped.

## Proc-macro and build-script cost

From the `mandara-compositor` timing run (Phase 0 baseline, 240 units,
589 s of CPU): proc-macro and build-script crates dominate the _unit count_,
not the workspace crates.

- `syn` is compiled **three times** (1.0.109, 2.0.119, 3.0.9), at ~16–25 s
  each; three `syn` builds are one third of the run's CPU.
- `serde_derive` 20.0 s, `strum_macros` 17.2 s, `zerocopy` 14.1 s,
  `derive_more-impl` 13.5 s, `palette_derive` 13.1 s, `thiserror-impl`
  13.1 s + 12.5 s (two majors), `miette-derive` 13.0 s, `full_moon_derive`
  8.4 s.
- `cc` (native C compilation) 22.1 s: `wayland-sys`/`xkbcommon` bindings.
- `wayland-protocols` 15.6 s and `wayland-scanner` 12.7 s: protocol code
  generation, which is `#[path]`-included source, not a build script.

### Duplicate majors that cost real time

| Package                                                                                                            | Versions in the shell build | Notes                                         |
| ------------------------------------------------------------------------------------------------------------------ | --------------------------- | --------------------------------------------- |
| `syn`                                                                                                              | 1.0.109, 2.0.119, 3.0.9     | The single biggest avoidable cost             |
| `thiserror`                                                                                                        | 1.0.69, 2.0.21              | `thiserror 1` only through transitive deps    |
| `strum`                                                                                                            | 0.26, 0.28                  | Pulls two `strum_macros`                      |
| `bitflags`, `hashbrown`, `getrandom`, `rand`, `rand_core`                                                          | 2–4 majors each             | Mostly transitively unavoidable               |
| `fancy-regex`                                                                                                      | 0.14, 0.17, 0.19            | `tokenizers` config + others                  |
| `miette`, `kdl`, `nom`, `png`, `quick-xml`, `roxmltree`, `rustc-hash`, `derive_more`, `downcast-rs`, `parking_lot` | 2 majors each               | Aligning some is possible; each needs a check |

The `syn` triplication is the clearest target in Phase 2 (P2-012): the newest
proc-macro crates in the tree still depend on `syn 1` and `syn 3` alongside
GPUI's `syn 2`.

## What this tells Phase 1 and Phase 2

1. Proc macros and `syn` dominate a **from-scratch** compile; workspace crates
   dominate an **incremental** one. They need different fixes.
2. The heavy optional cargo (inference, OCR, encoders) is reachable from the
   normal shell build, so no amount of profiling makes it "optional" today.
   Feature gating it is Phase 2's job (P2-004, P2-005, P2-010).
3. `mandara-wallgen` and `mandara-theme` are the two places where a small
   functional need imports a large graph. Both are cheap to fix because the
   interface is one narrow module.
4. Compositor drivers are already cheap; they do not need a crate split, only
   features (Phase 4, P4-003/P4-004).
