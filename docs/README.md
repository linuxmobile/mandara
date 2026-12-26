# Mandara documentation

Everything about Mandara, one topic per page. If you are new, install first, then read Usage. The FAQ answers the questions people ask most.

For a visual tour, try the [Look previews on the website](https://thehamdiz.github.io/mandara/).

## Getting started

| Page                        | What is in it                                                                                                |
| --------------------------- | ------------------------------------------------------------------------------------------------------------ |
| [Install](install.md)       | The download command, installer options, distro packages, all twelve compositors, and moving from another setup |
| [Usage](usage.md)           | Starting Mandara, the commands you will use most, default shortcuts, and where settings live                 |
| [Mandara Studio](studio.md) | The settings app: a tour, every page, keyboard shortcuts, and deep links                                     |
| [FAQ](faq.md)               | Short answers on compositors, install, updates, memory, plugins, scripting, and languages                    |

## Features

| Page                                                             | What is in it                                                                                                     |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| [Your desktop](desktop.md)                                       | Bar styles, Looks, desktop widgets and their shapes, sound, and keyboard shortcut cards                             |
| [Dock and launcher](dock-and-launcher.md)                        | The dock, stacks, and the fuzzy launcher                                                                          |
| [Sidebar, notes and notifications](sidebar-and-notifications.md) | Sidebar tabs, to-do lists, Markdown notes, and the notification center                                            |
| [Motion](motion.md)                                              | Spring presets, live preview, accessibility, and per-surface playback                                             |
| [Panel images](panel-images.md)                                  | Copy a visible plugin panel to the clipboard                                                                      |
| [Backups and storage](backups.md)                                | Encrypted backup copies, Btrfs snapshots, reviewed cache and Trash cleanup, and filesystem maintenance            |
| [App permissions](app-permissions.md)                            | Flatpak sandbox grants, personal overrides, and Undo                                                              |
| [App themes](app-themes.md)                                      | Palette exports for your other apps, activation steps, and restoring app files                                    |
| [Boot look](boot-look.md)                                        | The boot menu (GRUB, Limine, rEFInd) and splash (Plymouth): themes, your own image, the safety model, and restore |
| [Wallpapers](wallpapers.md)                                      | The wallpaper picker and engine, and the wallpaper generator                                                      |
| [Apps and updates](apps-and-updates.md)                          | The drag-and-drop app installer, the uninstaller, and binary-patch updates                                        |
| [Lock screen and Mandara Login](lock-and-login.md)               | The lock screen and the login screen, with the [full login guide](login-manager.md) alongside                     |
| [Everything else](more-features.md)                              | Screenshots and recording, OCR, night light, displays, networks, and the rest of the built-in tools               |
| [Color science](color-science.md)                                | Material You palettes, OKLCH tweening, and app theming                                                            |
| [The Material color system](color-system.md)                     | Source colors, HCT, every color role, schemes, contrast levels, and how Mandara maps them                         |
| [Languages](languages.md)                                        | The 18 interface languages                                     |

## Going further

| Page                                               | What is in it                                                                                                                                                           |
| -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Plugins](plugins.md)                              | The built-in plugins (95 built-in plugins in the current catalog), the plugin system, and the marketplace. The [authoring guide](../PLUGINS.md) covers writing your own |
| [Scripting, automation and agents](agent-ready.md) | Driving Mandara from scripts and AI agents, with hooks and skills                                                                                                       |
| [Commands](commands.md)                            | The command tour, grouped by area                                                                                                                                       |
| [Configuration](configuration.md)                  | Every setting, organised by Studio page                                                                                                                                 |
| [Performance](performance.md)                      | Memory, video memory, and CPU use, with the measurements and current limits                                                                                             |
| [Why Mandara](why-mandara.md)                      | How Mandara compares with Caelestia, Noctalia, and Dux                                                                                                                  |

## For contributors

Start with [Building from source](building.md) and [Development tools](development.md) (the demo sandbox, resource checks, and build artefacts). [AGENTS.md](../AGENTS.md) holds the repository map and the rules every change follows.

The architecture and baseline pages below are internal audits. They were written against a specific checkout at a specific date, so treat their numbers as snapshots and re-run the commands they give before quoting them.

| Page                                                                     | What is in it                                                                                   |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------- |
| [Architecture: workspace inventory](architecture/workspace-inventory.md) | Every crate, target, and vendored tree, and what each costs to compile                          |
| [Architecture: process boundaries](architecture/process-boundaries.md)   | Which parts run in which process, how they talk, and how they are supervised                    |
| [Architecture: dependency graph](architecture/dependency-graph.md)       | The expensive dependency clusters and the inverted edges                                        |
| [Architecture: crate boundaries](architecture/crate-boundaries.md)       | What each crate owns, the dependency-direction rules, and the approved exceptions               |
| [Architecture: services audit](architecture/services-audit.md)           | The 126 modules of `mandara-services`, the AI and OCR gating proposal, and what not to split    |
| [Architecture: media boundary](architecture/media-boundary.md)           | The frame-processing contract, and the AV1 sink move that fixes the inverted edges              |
| [Architecture: features and duplicates](architecture/features-audit.md)  | Feature gating, developer feature sets, and which duplicate crates can actually be fixed        |
| [Architecture: compositor drivers](architecture/compositor-drivers.md)   | The backend contract, reconnect semantics, test coverage, and how to work on one driver         |
| [Architecture: plugins](architecture/plugins-audit.md)                   | The built-in plugins by domain, why no plugin crate or feature pays, and how idle work is gated |
| [Architecture: GPUI patches and GPUI Fast](architecture/gpui-patches.md) | The pinned fork, Mandara's patches, and which of them survive                                   |
| [Architecture: executable targets](architecture/binaries.md)             | How `mandara` dispatches to the shell, Studio, and helpers, and what a split would really buy   |
| [Performance baseline](performance/baseline-2026-12-01.md)               | Measured build numbers and runtime workloads, dated 2026-12-01                                  |
| [Build workflow](performance/build-workflow.md)                          | Every profile and alias, the measured fast-profile decision, and the command for each loop      |
| [Zig candidates](performance/zig-candidates.md)                          | The measured decode, conversion, and rasterisation numbers, and why no Zig kernel was written   |
| [Releasing](releasing.md)                                                | Versioning, signed releases, and the changelog                                                  |

- [Connected plugins](integrations.md): translation, paired phones, feeds, and Home Assistant.
- [Local shell commands](command-agent.md): offline natural language control, model downloads, and the Studio test bench.
