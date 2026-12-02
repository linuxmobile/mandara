# Crate boundaries and dependency direction (P2-001, P2-002)

> **Status:** Phase 2 design. Proposals only — no code has moved yet. Every
> claim here is checked against the checkout: package counts from
> `cargo tree -e normal,build`, ownership from the source, churn from
> `git log --since="9 months ago"`.
>
> Finish reading this before moving anything: the point of writing it first is
> that a split that contradicts it is either wrong or needs this page changed.

## The rule this page is judged against

> A crate boundary is justified when it gives **independent compile isolation**,
> **clear ownership**, or **dependency isolation** — and it must have at least
> one real consumer that wants only that part.

Maximising crate count is not a goal. The plan is explicit about this, and the
existing layout is already close to right in several places.

## P2-001 — What each crate is, and what changing it costs

"Packages" is what that crate's library build compiles (`-e normal,build`).
"Churn" is commits in the last nine months, as a proxy for change frequency.

| Crate | Responsibility | Public API | Internal deps | Consumers | Pkgs | Churn |
|---|---|---|---|---:|---|---:|---:|
| `mandara-version` | Build identity | Small free functions | — | 4 crates | 16 | 38 |
| `mandara-i18n` | Catalogs, language packs | `t`/`tf`/`tr`/`tk` + pack loading | version | everything | 17 | 339 |
| `mandara-webp` | Lossless VP8L encoder | `encode(…)` | — | theme, wallgen, xtask | 1 | 21 |
| `mandara-media` | Demux, AV1 decode, YUV→RGB, players, **and (feature `encode`) the AV1 sink + WebM muxer** | `Player`, `FrameStream`, `YuvFrame`, `Target`, `sink::VideoSink` | rav1d, rav1e (optional), image | theme, greeter, ui, wallgen, app | 94 (55 decode-only) | 28 |
| `mandara-theme` | Colour engine, palettes, theme catalog | `Color`, `MandaraPalette`, catalog lookups | media (**inverted**), image, palette | config, core, ui, studio | 87 | 60 |
| `mandara-config` | TOML schema, `ConfigStore`, emitters, doctor | Schema types + `ConfigStore` | theme, i18n | compositor, services, app, ui, studio | 135 | 277 |
| `mandara-compositor` | Ten drivers + `CompositorBackend` | `CompositorBackend`, navigation model, events | config, i18n | app, services, studio | 146 | 105 |
| `mandara-core` | Layer-shell surfaces, springs, OKLCH tween, input masks, shm canvas, outputs | `SurfaceSpec`, `SpringValue`, `InputMaskRegistry`, `shm_canvas` | gpui, theme | ui, studio, greeter, app | 276 | 89 |
| `mandara-plugins` | Manifests, registry, `CommandSpec`, wasmtime host, WIT | `PluginRegistry`, `PluginManifest`, `CommandSpec`, `guard` | gpui, **vet**, config, i18n, wasmtime | app, ui, studio | **352** | 105 |
| `mandara-vet` | Compliance verdicts (`Class`, `Finding`) and untrusted-archive predicates | `Class`, `Finding`, `safe_relative`, `link_stays_inside` | i18n, serde | plugins, services (re-export) | 19 | — |
| `mandara-services` | Service actors (system, audio, network, power, notifications, media capture, updates) **plus** AI inference, OCR, recording, feeds, Qur'an/Hadith content | 126 flat `pub mod` modules | config, compositor, theme, i18n, zbus, candle, tract, onnx, rav1e, symphonia, pulseaudio | ui (116 of 126 modules), studio (45), app (14), greeter (5), plugins (2) | 504 | 312 |
| `mandara-wallgen` | Procedural wallpaper engine | `Style`, `Recipe`, render entry points | media, webp, image, palette | ui, studio | **119** | 79 |
| `mandara-install` | Installer, per-distro package tables | `install`, `uninstall` | delta, i18n, ureq | app, greeter, services | 82 | 165 |
| `mandara-ui` | Every shell surface and all 88 built-in plugins | Views, `MandaraAssets`, kit, tokens | core, config, theme, plugins, services, media, wallgen, gpui | app, studio, greeter | 661 | 566 |
| `mandara-studio` | Studio pages, settings registry, design tokens | `app::run`, registry | ui, core, config, services, plugins, wallgen, compositor, greeter | app | 693 | 408 |
| `mandara-greeter` | Mandara Login | `cli::main`, `install_probe` | ui, core, media, services, install | app, studio | 692 | 156 |
| `mandara-app` | Binary: CLI, supervisor, IPC, bootstrap | — (bin) | all of the above | — | 700 | 201 |

### What the table says

1. **Two edges point the wrong way** (both measured, both narrow):
   `mandara-theme → mandara-media` and `mandara-wallgen → mandara-services`.
   Details and the fix in [media-boundary.md](media-boundary.md).
2. **`mandara-services` is not one thing.** 125k lines, 504 packages and 126
   flat modules spanning system integration, audio, AI, OCR, recording, feeds
   and religious content. Its audit is [services-audit.md](services-audit.md).
3. **The bottom of the graph is healthy**: version, i18n, webp and media have
   no weird dependencies and no loops. Only `mandara-theme` breaks the rule that
   a low-level crate stays low-level.
4. **`mandara-ui` is not a candidate for splitting yet.** It is 223k lines but
   has one consumer set (the three app-facing crates) and is where 566 of the
   1,216 recent commits land: it is a _surface_ area, not a subsystem. Splitting
   it would trade one large compile unit for many with no isolation win.

## P2-002 — Dependency direction rules

The rules, in the order they bind. "Approved exception" means the edge is
allowed _and_ documented below with its reason.

1. **Contracts never point at implementations.** `mandara-version`,
   `mandara-i18n`, `mandara-webp`, `mandara-media` and `mandara-theme` must not
   depend on UI, services, application or SDK crates. `mandara-media` may depend
   on codecs and `image`; it must not depend on GPUI or D-Bus.
2. **No low-level crate depends on GPUI.** Only `mandara-core` (surfaces), the
   UI crates and `mandara-plugins` (its view tree) may link GPUI. `mandara-core`
   is the _only_ place where GPUI meets Wayland layer-shell.
3. **Domain crates do not depend on UI.** `mandara-config`,
   `mandara-compositor` and `mandara-services` must never import
   `mandara-ui`/`mandara-studio` types. They expose data and actors; the UI
   consumes.
4. **Services depend on media, never the reverse.** Encoding, muxing and frame
   conversion belong to `mandara-media`; orchestration (which backend, where the
   file goes, history) belongs to `mandara-services`.
5. **Applications compose.** `mandara-app` is the only crate allowed to depend
   on everything. Nothing may depend on `mandara-app` (there is no lib target,
   which enforces it).
6. **Optional and heavy capabilities are features, not defaults.**
   Inference, OCR and encoding are gated (`docs/architecture/features-audit.md`),
   so a developer can build the shell without them.
7. **Stable contracts get their own crate only when they have a second
   consumer.** No `mandara-ipc` crate for one socket protocol; no
   `mandara-compositor-api` while `mandara-compositor` is 146 packages and no UI.

### Approved exceptions (each with its reason)

| Exception                                     | Reason                                                                                                                                        | Risk                                                                |
| --------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| `mandara-core → gpui`                         | The layer-shell surface, spring solver and input masking _are_ GPUI types; extracting them would mean a re-export shim with no isolation gain | Low: core is already the narrowest GPUI consumer                    |
| `mandara-plugins → gpui`                      | A plugin's declarative view tree is rendered into GPUI elements by the host                                                                   | Low                                                                 |
| `mandara-studio → mandara-greeter`            | Studio edits the login screen's settings with the greeter's own config types                                                                  | Low                                                                 |
| `mandara-theme → mandara-media` (decode only) | Representative frames of video wallpapers drive colour extraction                                                                             | Low: it takes `default-features = false`, so no encoder is compiled |

This phase removed the inverted media edges and the `mandara-plugins →
mandara-services` exception. Everything else in the graph now obeys the rules.

## Sequencing (what to do first, and why)

| Order | Move                                                    | Why first                                                                                                  | Verified by                                                                         |
| ----: | ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| ~~1~~ | ~~Move the AV1 sink into `mandara-media`~~              | **Done** — `mandara-wallgen` 506 → 119 packages, `mandara-theme` stayed at 87 (`default-features = false`) | `cargo tree`, `cargo test -p mandara-media`, [media-boundary.md](media-boundary.md) |
| ~~2~~ | ~~Feature-gate inference and OCR~~                      | **Done** — `mandara-services` 504 → 410 packages with `--no-default-features`                              | [features-audit.md](features-audit.md)                                              |
| ~~3~~ | ~~Extract the compliance types and archive predicates~~ | **Done** — `mandara-plugins` 617 → **352** packages and no longer reaches `mandara-services` at all        | `cargo tree -p mandara-plugins`, `cargo test -p mandara-plugins`                    |
|     4 | Re-assess a `mandara-services` crate split              | Only now, with numbers in hand: 505 packages, 410 with the gates off                                       | package counts per new crate                                                        |

Steps 2–4 are [services-audit.md](services-audit.md)'s subject. Step 1 is
[media-boundary.md](media-boundary.md)'s.

## Not proposed, deliberately

- **Splitting `mandara-ui` by surface** (bar / panels / sidebar / launcher). One
  consumer set, and 566 commits: the churn would fragment into a dozen crates
  that all change together.
- **A `mandara-ipc` crate.** One protocol, one producer, one consumer family
  (`ipc.rs` is 400 lines including its bounds). The contract is already tested
  by the CLI's integration tests.
- **A `mandara-compositor-api` crate.** `mandara-compositor` is 146 packages and
  its `CompositorBackend` trait is already the contract. Phase 4 gets the win
  from features, not from a new crate.
- **Per-plugin crates.** See Phase 5: the plugin _host_ contract is already the
  boundary that matters.
