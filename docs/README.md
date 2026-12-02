# Mandara documentation

Mandara Shell is a native Linux Wayland desktop shell for MangoWM, Niri,
Hyprland, Umbriel, Sway, River, KWin, Aqueous, labwc and COSMIC, written in Rust on GPUI. These pages cover
everything about it, one topic per page. New here? Start with
[Install](install.md), then [Usage](usage.md). Quick answers are in the
[FAQ](faq.md).

For a visual tour, try the [Look previews on the website](https://thehamdiz.github.io/mandara/).

## Getting started

| Page                        | What's in it                                                                                                                                                |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Install](install.md)       | The short download command with progress and signature checks, installer options, Arch packages, all ten compositors, coming from another setup, versioning |
| [Usage](usage.md)           | Starting Mandara, everyday commands, default shortcuts, where settings live                                                                                 |
| [Mandara Studio](studio.md) | The settings app: a tour, every page, keyboard shortcuts and deep links                                                                                     |
| [FAQ](faq.md)               | Short answers: compositors, install, updates, memory, plugins, scripting, languages                                                                         |

## Features

| Page                                                             | What's in it                                                                                                  |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| [Your desktop](desktop.md)                                       | Bar styles, the main menu, Looks, desktop widgets and their shapes, sound, keyboard shortcut cards            |
| [Dock and launcher](dock-and-launcher.md)                        | The macOS-style dock, stacks, and the fuzzy launcher                                                          |
| [Sidebar, notes and notifications](sidebar-and-notifications.md) | Sidebar tabs, to-do lists, Markdown notes, the notification center                                            |
| [Motion](motion.md)                                              | Spring presets, live preview, accessibility and per-surface playback                                          |
| [Panel images](panel-images.md)                                  | Copy a visible plugin panel to the clipboard                                                                  |
| [Backups and storage](backups.md)                                | Encrypted backup copies, native Btrfs snapshots, reviewed cache/Trash cleanup and filesystem maintenance      |
| [App permissions](app-permissions.md)                            | Flatpak sandbox grants, personal overrides and Undo                                                           |
| [App themes](app-themes.md)                                      | Opt-in palette exports, activation steps and restoring app files                                              |
| [Boot look](boot-look.md)                                        | The boot menu (GRUB, Limine, rEFInd) and splash (Plymouth): themes, your own image, the safety model, restore |
| [Wallpapers](wallpapers.md)                                      | The wallpaper picker and engine, and the wallpaper generator                                                  |
| [Apps and updates](apps-and-updates.md)                          | Drag-and-drop app installer, the uninstaller, binary-patch updates                                            |
| [Lock screen and Mandara Login](lock-and-login.md)               | The lock screen and the login screen ([full login guide](login-manager.md))                                   |
| [Everything else](more-features.md)                              | Screenshots and recording, OCR, night light, displays, networks and much more                                 |
| [Color science](color-science.md)                                | Material You palettes, OKLCH tweening and app theming                                                         |
| [Languages](languages.md)                                        | Twenty-one interface languages, right-to-left Arabic, Persian and Urdu                                        |

## Going further

| Page                                               | What's in it                                                                                   |
| -------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| [Plugins](plugins.md)                              | The built-in plugins, the plugin system and the marketplace ([authoring guide](../PLUGINS.md)) |
| [Scripting, automation and agents](agent-ready.md) | Driving Mandara from scripts and AI agents, hooks and skills                                   |
| [Commands](commands.md)                            | The command tour, grouped by area                                                              |
| [Configuration](configuration.md)                  | Every setting, by Studio page                                                                  |
| [Performance](performance.md)                      | Memory, video memory and CPU, and how they're kept low                                         |
| [Why Mandara](why-mandara.md)                      | How Mandara compares with Caelestia, Noctalia and Dux                                          |

## For contributors

| Page                                                                     | What's in it                                                                                       |
| ------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| [Building from source](building.md)                                      | Build commands, allocator options, the crates, the build fingerprint                               |
| [Development tools](development.md)                                      | The demo sandbox, resource checks, build artefacts, `cargo gc`                                     |
| [Architecture: workspace inventory](architecture/workspace-inventory.md) | Every crate, target and vendored tree, and what each one costs to compile                          |
| [Architecture: process boundaries](architecture/process-boundaries.md)   | Which parts run in which process, how they talk and how they are supervised                        |
| [Architecture: dependency graph](architecture/dependency-graph.md)       | The ranked expensive dependency clusters and the inverted edges                                    |
| [Architecture: crate boundaries](architecture/crate-boundaries.md)       | What each crate owns, the dependency-direction rules and the approved exceptions                   |
| [Architecture: services audit](architecture/services-audit.md)           | The 126 modules of `mandara-services`, the AI/OCR gating proposal and what not to split            |
| [Architecture: media boundary](architecture/media-boundary.md)           | The frame-processing contract, and the AV1 sink move that fixes the inverted edges                 |
| [Architecture: features and duplicates](architecture/features-audit.md)  | Feature gating, developer feature sets, and which duplicate crates can actually be fixed           |
| [Architecture: compositor drivers](architecture/compositor-drivers.md)   | The backend contract, reconnect semantics, what the tests cover, and how to work on one driver     |
| [Architecture: plugins](architecture/plugins-audit.md)                   | The 88 built-in plugins by domain, why no plugin crate or feature pays, and how idle work is gated |
| [Architecture: GPUI patches and GPUI Fast](architecture/gpui-patches.md) | The pinned fork, Mandara's 44 patches and which of them survive                                    |
| [Architecture: executable targets](architecture/binaries.md)             | How `mandara` dispatches to the shell, Studio and helpers, and what a split would really buy       |
| [Performance baseline](performance/baseline-2026-12-01.md)               | Measured build numbers, the runtime workloads, and what is still unmeasured                        |
| [Build workflow](performance/build-workflow.md)                          | Every profile and alias, the measured fast-profile decision, the command for each loop, caching    |
| [Zig candidates](performance/zig-candidates.md)                          | The measured decode, conversion and rasterization numbers, and why no Zig kernel was written       |
| [Releasing](releasing.md)                                                | Versioning, signed releases, the changelog                                                         |
| [AGENTS.md](../AGENTS.md)                                                | The repository map and the rules, for people and coding agents                                     |

- [Connected plugins](integrations.md): translation, paired phones, feeds and Home Assistant.

- [Local shell commands](command-agent.md): offline natural language control, model downloads and the Studio test bench.
