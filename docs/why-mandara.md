# Why Mandara

Mandara is the shell for MangoWM, Niri, Hyprland, Umbriel, Sway, River, KWin, Aqueous, labwc, COSMIC, Jay, Pinnacle, scroll and dwl. Around your windows it puts a bar, dock, launcher, dynamic island, sidebar, notifications, a wallpaper engine, a lock screen, a login manager, screenshot and recording tools, and a settings app. It ships as one native Rust binary built on [GPUI](https://github.com/zed-industries/zed), the GPU-accelerated framework behind Zed.

There's no QML, JavaScript runtime, Python, or shell-script glue. It's one GPU-rendered process with spring-physics animation.

## At a glance

Mandara stays light: plugin data loads lazily, workers stay bounded, and caches are released explicitly. See the [measurements and current resource limits](performance.md) and this build's line count/hashes in the [build fingerprint](building.md#build-fingerprint).

- 100 % Rust in one binary, with 95 built-in plugins. Third-party plugins run in sandboxed WebAssembly from a GitHub marketplace or a folder.
- All fourteen compositors above, first-class, non-destructively configured.
- Complete: bar, dock, launcher, notifications, lock screen, login manager, wallpaper engine, sound mixer, and a drag-and-drop app installer/uninstaller.
- Built-in [wallpaper generator](wallpapers.md#wallpaper-generator): twelve styles, up to 8K, smallest lossless files, seamless video loops, pure Rust.
- 18 interface languages.
- Mandara Studio: 33 settings pages, changes applied instantly.
- Agent-ready: nearly every UI action is a documented CLI command with JSON replies for scripts/AI agents to drive/inspect ([how](agent-ready.md)).

## How it compares

Three modern shells also do this work:

- [Caelestia](https://github.com/caelestia-dots/shell): spatial choreography.
- [Noctalia](https://docs.noctalia.dev): depth, polish and ergonomics.
- [Dux Shell](https://github.com/duxlabs-dev/dux-shell) (DankMaterialShell until its 2.0 rename): first-class compositor control.

Caelestia and Dux run on Quickshell (Qt Quick/QML), Dux adding Go for its CLI/helpers. Noctalia v5 is a ground-up native C++ rewrite on OpenGL ES (no Qt/GTK), with scripted Luau widgets/plugins. Mandara does this in Rust: one compiled binary, sandboxed WebAssembly plugins.

|                             | **Mandara**                                                                                               | Noctalia v5                                 | Dux (DMS 2.0)           | Caelestia        |
| --------------------------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------- | ----------------------- | ---------------- |
| Runtime                     | Native Rust binary (GPUI, wgpu/Vulkan)                                                                    | Native C++ binary (OpenGL ES, no Qt/GTK)    | Quickshell + QML (+ Go) | Quickshell + QML |
| Interpreted UI layer        | None                                                                                                      | None in the core; Luau for scripted widgets | QML/JS                  | QML/JS           |
| Animation                   | Analytical springs, interruptible, ready for 1000 Hz                                                      | Native (C++)                                | Qt animations           | Qt animations    |
| Color engine                | Material You (HCT) palettes, OKLCH tweening                                                               | Material You                                | Material You (matugen)  | Material You     |
| Plugins                     | Rust-built sandboxed WebAssembly, hot-reloaded, GitHub marketplace                                        | Luau                                        | QML                     | —                |
| Plugin crash isolation      | Trapping plugin disabled; shell keeps running                                                             | In-process Luau VM                          | Shared process          | Shared process   |
| Compositors                 | MangoWM (tags), Niri, Hyprland, Umbriel, Sway, River (tags), KWin, Aqueous, labwc, COSMIC, Jay, Pinnacle, scroll and dwl (tags); native drivers | Niri, Hyprland, …                           | Niri, Hyprland, …       | Hyprland         |
| Compositor settings GUI     | Gaps/borders/rounding/blur/rules/keybinds; non-destructive drop-ins                                       | Partial                                     | Yes                     | —                |
| Bar layouts                 | Edge frame, glass pills, dynamic island, hairline, micro pill, notch; any edge                            | Several                                     | Several                 | Island           |
| Screen recording            | Built-in (native screencopy, AV1/WebM, pure Rust)                                                         | External tools                              | External tools          | External tools   |
| OCR (copy text from screen) | Built-in, offline: English, Español, Français…                                                   | —                                           | —                       | —                |
| Interface languages         | 18                                                                               | Several                                     | Several                 | English          |
| Settings app                | 33 pages/six groups, live preview, drag-and-drop layout designer, maintenance/repair                      | Settings panel                              | Settings app            | Config files     |

Desktop and system features:

|                            | **Mandara**                                                                           | Noctalia v5                 | Dux (DMS 2.0)       | Caelestia |
| -------------------------- | ------------------------------------------------------------------------------------- | --------------------------- | ------------------- | --------- |
| Idle & screens off         | Lock/screens off/sleep; mains/battery timeouts; lock-before-sleep (`ext-idle-notify`) | Yes                         | Yes                 | n/s       |
| Night light                | Sun/fixed-time schedules, transitions, app exceptions (`wlr-gamma-control`)           | Yes                         | Yes                 | n/s       |
| Display settings           | Arrangement/modes/scale/VRR, revert countdown, auto profiles, DDC/CI brightness       | External-monitor brightness | Yes                 | n/s       |
| App dock                   | Magnification, smart auto-hide, per display (plugin)                                  | Yes                         | Yes                 | n/s       |
| Alt-Tab window switcher    | Live previews, MRU, screen time                                                       | Yes                         | Compositor overview | n/s       |
| Hot corners                | Yes, any action or command                                                            | Yes                         | Yes                 | n/s       |
| Calendar events            | Google (Noctalia broker), CalDAV, ICS/webcal, vdir folders, reminders                 | CalDAV / ICS                | Tasks only          | n/s       |
| VPN & hotspot              | Switch, WireGuard/OpenVPN import, QR hotspot                                          | VPN                         | VPN + hotspot       | n/s       |
| Keyboard, mouse & touchpad | To compositor drop-ins; layout labels                                                 | Layout labels               | Yes                 | n/s       |
| Settings profiles & backup | Undo, export/import, support report                                                   | Export, support report      | Theme registry      | n/s       |
| User accounts              | AccountsService: create/edit/photos/passwords                                         | —                           | Yes                 | n/s       |
| Lock screen                | `ext-session-lock`, PAM, configurable look                                            | Yes                         | Yes                 | Yes       |
| Polkit agent               | Built in                                                                              | Yes                         | n/s                 | n/s       |
| Keyring unlock             | GCR prompter; login unlock (GNOME Keyring/KWallet); KeePassXC dialog                  | n/s                         | n/s                 | n/s       |
| System tray                | StatusNotifierWatcher, menus                                                          | Yes                         | Yes                 | Yes       |

The comparison reflects the projects as we understand them at writing time. Table two surveys Noctalia v5.4.0 and Dux 2.0 settings schemas (October 2026): a dash means no such setting found, **n/s** means not surveyed. Caelestia wasn't surveyed. Corrections welcome.
