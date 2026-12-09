# Frequently asked questions

Short answers, with a link to the page that has the details.

## What is Mandara Shell?

Mandara draws everything around your windows: the status bar, a dynamic island, the dock, the launcher, a sidebar, notifications, on-screen displays, wallpapers, desktop widgets, the lock screen, and the login screen. Mandara Studio changes all of it while you drag, and every change applies live.

It is written in Rust on GPUI, the GPU-accelerated UI framework behind the Zed editor, and it ships as one program called `mandara`.

## What is the best shell for Hyprland, Niri, MangoWM, Umbriel, Sway, River, KWin, Aqueous, labwc and COSMIC?

We built Mandara for all ten, from one native binary. Each compositor keeps its own model. MangoWM and River use tag bitmasks in the bar, Niri shows scrolling columns, and Hyprland, Umbriel, Sway, KWin, Aqueous, labwc, and COSMIC show workspaces. Your config stays yours either way. At most one include line goes in, the rest lives in Mandara's own drop-in files, and every change is checked by the compositor's own validator before it lands.

[Why Mandara](why-mandara.md) compares Mandara with Caelestia, Noctalia, and Dux side by side. [Performance](performance.md) lists measured release numbers, the setup behind them, and the current limits.

## Which shell works on Hyprland, Niri, MangoWM, Umbriel, Sway, River, KWin, Aqueous, labwc and COSMIC at once?

Mandara detects which of the ten you are running and switches to that compositor's native model and configuration support. River, KWin, Aqueous, labwc, and COSMIC use no include line. Your settings, theme, and widgets carry over when you move between them.

[Install → compositors](install.md#compositors)

## Which compositors does Mandara support?

All ten, each with a native driver: **MangoWM**, **Niri**, **Hyprland**, **Umbriel**, **Sway**, **River** (0.3), **KWin / Plasma Wayland**, **Aqueous**, **labwc**, and **COSMIC**.

On MangoWM and River the bar shows tags as a bitmask. You can view a tag, toggle it, and move windows between tags. On the other eight it shows workspaces. Mandara also checks your compositor's version and writes config in the dialect that version expects, including Hyprland 0.57's Lua config.

[Install → compositors](install.md#compositors)

## Does Mandara change my compositor config?

Only by one line, and on KWin, Aqueous, labwc, COSMIC, or River, not at all.

River's `init` is a program, so Mandara never edits it. Your settings go over River's own protocol, and you add the line that starts Mandara. KWin keeps its settings in Plasma System Settings and gets an XDG autostart entry instead. Aqueous and labwc keep their settings in their own files, and COSMIC keeps them in COSMIC Settings. Mandara writes none of those files.

On the other compositors, Mandara adds one include line to your config and writes everything else (keybinds, window rules, layer rules, border colours) to its own files in `~/.config/mandara/generated/`. Each change runs through the compositor's own validator first: `mango -p`, `niri validate`, `Hyprland --verify-config`, `umbriel config validate`, or `sway --validate`. If the validator objects, Mandara rolls the change back. `mandara uninstall` empties those generated files and keeps your settings.

[Install](install.md)

## How do I install Mandara?

Run this one command from any shell:

`sh -c 'f=$(mktemp) && trap "rm -f -- \"\$f\"" 0 && curl --proto =https -fL https://thehamdiz.github.io/mandara/install.sh -o "$f" && sh "$f" "$@"' sh`

It shows download progress and verifies the signed release before the installer opens. The installer then installs what your distribution needs (Arch, Debian, Ubuntu, Fedora, openSUSE, Void, Alpine, Gentoo, and Solus) and hooks Mandara into your compositor. Arch users can also build the supplied package recipes.

[Install](install.md)

## How do I update Mandara?

Open Studio → About and click **Update now**. Updates are small signed binary patches, checked before they are applied. From a terminal, `mandara update apply` does the same thing, and `mandara update rollback` takes you back.

[Apps and updates](apps-and-updates.md)

## How much memory does Mandara use?

It depends on your display size, driver, widgets, and which panels are open. The 100 MiB startup and operation target is still open, so we do not claim it yet. Some older measured figures include cleanup code that has since been removed. Those are historical results, not current ceilings, and the [performance guide](performance.md) says so next to each number. Studio is a separate process and is measured separately.

## Where are the settings?

In `~/.config/mandara/config.toml`. Mandara watches that file live, and Mandara Studio (`mandara studio`) edits the same file. Studio has 33 pages, searchable, with every change applied instantly. You can also change one setting from the command line, for example `mandara msg config set /bar/height 30`.

[Configuration](configuration.md)

## Can scripts and AI agents control Mandara?

Yes. Almost everything the interface does is a documented command with JSON replies. `mandara msg <command>` talks to the running shell, and `mandara commands --json` lists every command with its arguments and examples. Hooks run your own commands when desktop events happen, and the **Task progress** plugin shows progress that scripts and agents push into the bar.

[Scripting, automation and agents](agent-ready.md)

## What plugins come with Mandara?

Mandara ships 84 first-party plugins. Workspaces, media with lyrics, audio, network, Bluetooth, weather, prayer times, a clipboard manager, screenshots, containers, services, a process hunter, a shortcuts cheatsheet, Tailscale, local AI models, and sharing to your phone are among them. Some start switched off. Turn them on in Studio → Plugins when you want them.

[Plugins](plugins.md)

## How do I write a Mandara plugin?

Write it in Rust and compile it to a WebAssembly component (`wasm32-wasip2`) against Mandara's WIT interface. It runs sandboxed, with no file, network, or environment access, and it hot-reloads while you work: rebuild, and the open panel switches to the new build. Plugins can add bar items, panels, sidebar cards, desktop widgets, settings, and commands, and you can publish them to the GitHub marketplace.

[Writing plugins](../PLUGINS.md)

## Does Mandara work on GNOME, KDE Plasma or X11?

Plasma Wayland works through the native KWin driver. Plasma keeps its own compositor settings and its secure lock screen. [Plasma setup](install.md#plasma--kwin) explains the split.

GNOME uses its own shell and is not supported. Mandara does not run on X11.

## Does Mandara support Arabic and other languages?

Yes, in twenty-one languages: English, Arabic, Bengali, French, German, Hindi, Indonesian, Italian, Japanese, Korean, Marathi, Persian, Portuguese, Russian, Spanish, Swahili, Telugu, Turkish, Urdu, Vietnamese, and Chinese. Arabic, Persian, and Urdu are laid out right to left. Widgets can show Eastern Arabic digits and the Hijri calendar.

[Languages](languages.md)

## How do I make Mandara look different?

Studio → Looks applies a complete style in one click. The bar, widgets, colours, and fonts change together. After that, pick one of six bar styles, generate colours from your wallpaper, choose a theme preset, add desktop widgets, and tune corners, glass, and motion to taste.

[Your desktop](desktop.md)

## How does Mandara compare with other shells?

Mandara puts a bar, dock, launcher, notifications, a wallpaper engine, a lock screen, a login manager, and a settings app into one native binary. Most Wayland shells are built on QML, GTK, or JavaScript runtimes instead. [Why Mandara](why-mandara.md) lists both kinds of features side by side, with the survey caveats stated.

## Where do I report a bug or ask for a feature?

Open an issue at [github.com/theHamdiz/mandara/issues](https://github.com/theHamdiz/mandara/issues). Run `mandara --version` first and paste the output in. It prints the exact build, version, git revision, and content hash, which usually saves a round of questions.

## What license is Mandara under?

Mandara Shell is free software under the GNU General Public License, version 3 or later.

[LICENSE.md](../LICENSE.md)
