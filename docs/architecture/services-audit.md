# `mandara-services` audit (P2-003 … P2-006)

> **Status:** Phase 2 design. Read-only audit; nothing has moved. Numbers are
> from the checkout: module line counts, `cargo tree`, and a grep for each heavy
> dependency's import sites.

## P2-003 — What is actually in this crate

**126 `pub mod` modules, 125,506 lines, 504 packages.** No internal visibility:
every module is `pub mod` in `lib.rs`, so any consumer may reach anything and
there is no boundary to leak through _inside_ the crate either.

The UI reaches **116 of the 126 modules** directly (880 references from
`mandara-ui`, 211 from `mandara-studio`, 32 from `mandara-app`, 12 from
`mandara-greeter`, 3 from `mandara-plugins`). That single fact decides the whole
phase: **a crate split of `mandara-services` today would touch ~880 call sites**
and buy nothing the compiler can verify.

### Modules by domain

| Domain                                            | Modules (lines)                                                                                                                                                                                                                                                                                                                 | Total |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----: |
| **System integration** (D-Bus, hardware, session) | polkit 1081, notifications 1036, drives 1036, accounts 1027, power 942, mpris 815, session 613, systemd 602, privacy 598, idle 339, backlight 304, ddc 298, toplevels 251, network 243, bluetooth 201, outputs 181, logind 135, presentation 175, appearance 143, plasma_lock 135, gamma 413, vt 116, memory 157, processes 202 |  ~10k |
| **Network & connectivity**                        | nm_admin 1454, tailscale 603, ports 390, phone_connect 320, web_api 257, net_speed 634, plugin_net 170, location 204                                                                                                                                                                                                            |   ~4k |
| **Audio**                                         | sounds 1283, soundscapes 1153, audio 1028, spectrum 340, lyrics 453, sound_themes 1782                                                                                                                                                                                                                                          |   ~6k |
| **Apps, install & updates**                       | app_themes 6752, app_install 3041, boot 5844, self_update 2042, backups 1722, app_uninstall 1643, app_permissions 1535, marketplace 1479, containers 1423, cursors 1438, updates 1128, font_sync 911, theme_pkg 650, sysupdate 9715, icons 2729, git_repos 369, steam_libraries 133, app_scope 52                               |  ~44k |
| **Capture, recording & screenshots**              | recording 1735, screencopy 513, window_capture 325, screenshot 68, renderer_worker 217                                                                                                                                                                                                                                          | ~2.9k |
| **Content & feeds**                               | radio 3979, quran 3422, jannah 3016, feeds 2211, hadith 1998, reddit 1819, electronic calendars/world_clock 740+536, adhan 142, prayer 315, breaks 487, weather 368, home_assistant 196, wallhaven 198, stash_fetch 51, desktop_feeds 396, offline 105                                                                          |  ~20k |
| **AI & vision**                                   | command_agent 3577, local_ai 891, ocr 268, depth_model 691, night_light 326, models 261, translator 137, authenticator 1020 (QR)                                                                                                                                                                                                |   ~7k |
| **Desktop helpers**                               | clipboard 1888, tray 1205, shortcuts 2192, share 745, keybinds 646, editor 108, file_chooser 180, color_picker 279, progress 456, hooks 528, reaper 108, plugin_files 194, ci 420, freebsd 1996                                                                                                                                 |  ~10k |

### Which modules import the heavy dependencies

This is the whole argument for gating, so it is stated as evidence:

| Dependency                            | Import sites (module)                                                                                                                   | Cluster size |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | -----------: |
| `candle-*`                            | `command_agent/{gemma,qwen,compiler,embeddings}`, `local_ai`, `night_light`                                                             |          136 |
| `llguidance`, `tokenizers`            | `command_agent/compiler`, `command_agent/embeddings`                                                                                    |      25 + 99 |
| `pure-onnx-ocr`, `tract-onnx`         | `ocr`, `depth_model`                                                                                                                    |    144 / 108 |
| `rqrr` (QR)                           | `authenticator`                                                                                                                         |        small |
| `resvg`                               | `boot/image`                                                                                                                            |           68 |
| `pulseaudio` (native C, `pkg-config`) | `audio`, `sounds`, `soundscapes`, `spectrum`, `privacy`, `quran/player`, `radio/output`, `app_install/flatpak`, `app_permissions/model` |           29 |
| `symphonia`                           | `quran/player`, `radio/decode`                                                                                                          |           26 |
| `rav1e`                               | `recording`                                                                                                                             |           51 |

**Seven modules out of 126 carry inference and ONNX; two carry AV1 encoding.**
Everything else would compile without those clusters.

## P2-004 — AI and inference

**Recommendation: feature-gate, then module boundary; no crate split yet.**

- The inference code is already _behaviourally_ isolated: `command_agent`
  (3,577 lines) is a worker process (`mandara agent-worker`), and `local_ai`
  and `night_light` are small entry points. What is missing is a **compile**
  boundary, not a runtime one.
- Proposed gate: `[features] ai = ["dep:candle-core", "dep:candle-nn",
  "dep:candle-transformers", "dep:tokenizers", "dep:llguidance",
  "dep:toktrie_hf_tokenizers", "dep:half", "dep:memmap2"]`, **on by default in
  the distribution build**, off for subsystem development.
- With `ai` off, the shell must fail honestly: the affected commands
  (`agent …`, local-AI settings, night-light-by-photo) return a "built without
  local AI" error through the existing command reply, and Studio locks those
  rows with a reason (`registry::locked`), which is the project's established
  pattern for "not available in this build".
- **Not** a `mandara-ai` crate yet: it would move 5 modules and 5.5k lines while
  the trail heads (`mandara-ui` plugins, Studio pages) still call into them by
  path. Do it after the gate exists and its feature matrix is in CI.

## P2-005 — OCR and vision

**Recommendation: one module boundary (`vision`) + the same feature gate.**

- `ocr` (268 lines) + `depth_model` (691) + `night_light`'s inference step are
  today three call sites into `tract-onnx`/`pure-onnx-ocr`, and `night_light`
  also uses candle — so the two clusters overlap in one module.
- Proposed: `mod vision { ocr, depth_model, night_light }` behind `vision =
  ["dep:pure-onnx-ocr", "dep:tract-onnx", "ai"]`, with a narrow API
  (`recognize(image) -> Text`, `depth(image) -> Mask`) so callers never see a
  concrete engine. `authenticator`'s `rqrr` QR decode stays outside the gate: it
  is 1 MB of pure Rust and unrelated to inference.
- Preserve today's failure behaviour: OCR is already optional at runtime
  (models are downloaded on demand), so the code paths that report "model not
  downloaded" are the paths a `--no-default-features` build reuses.

## P2-006 — System integration stays where it is

**Recommendation: do not split system integration out, and do not create
`mandara-system`.**

- It is the largest coherent group (~10k lines for D-Bus/hardware/session) but it
  has no heavy dependency of its own: removing AI and vision from the crate
  costs those modules nothing (they already compile without candle).
- The real coupling to break is the _reverse_ one: `mandara-plugins` depends on
  `mandara-services` for **two types and one function**
  (`marketplace::{Class, Finding}`, `app_install::archive::safe_relative`) and
  pays 504 packages for it. `mandara-plugins` is a dependency of `mandara-ui`,
  `mandara-studio` and `mandara-app`, so that single exception is on the critical
  path of everything.
- **Done (Phase 2):** the verdict types (`Class`, `Finding`) and the archive
  predicates (`safe_relative`, `link_stays_inside`) moved to
  `crates/mandara-vet`, with `mandara-services` re-exporting them so its own
  call sites and the boot look's duplicate copy collapsed into one. Measured:
  `mandara-plugins` **617 → 352 packages** and no longer reaches this crate;
  `mandara-services` went 504 → 505 (it gained the small crate). The approved
  exception in [crate-boundaries.md](crate-boundaries.md) is retired.

## What not to do

| Tempting                                                   | Why not                                                                                                                                                                   |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Split by domain into 7 crates now                          | 880 UI call sites, 116/126 modules reachable; the compiler cannot check the split, and the churn (312 commits) would move between crates for years                        |
| Make `sysupdate`/`boot` their own crates                   | 15.5k lines with one consumer each (`mandara-install` + Studio). They are already behind `mandara install` and pkexec helpers; a crate adds packaging work, not isolation |
| Move content modules (quran, hadith, jannah, radio) out    | They are data and decoding, not compute-heavy, and the UI reads them per render                                                                                           |
| Gate encoding away from services by keeping the sink there | That is the opposite of the fix: the sink belongs in `mandara-media`, see [media-boundary.md](media-boundary.md)                                                          |

## Verification for every step here

1. `cargo tree -p <crate> -e normal,build | … | wc -l` before and after, in the
   same commit message, so the win is checked rather than claimed.
2. `cargo check -p mandara-services --no-default-features` must pass, and
   `cargo check -p mandara-app` with only the default features must still build
   the shipment.
3. A full-feature CI job stays: the exit criterion for Phase 2 is that optional
   combinations do not silently break.
