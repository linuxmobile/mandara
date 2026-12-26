<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/mandara-banner-dark.webp"/>
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/mandara-banner-light.webp"/>
    <img src="assets/brand/mandara-banner-light.webp" alt="Mandara: the phoenix rising from a Mediterranean wave beside the wordmark." width="100%"/>
  </picture>
</p>

# Mandara (personal fork)

My personal fork of [Mandara Shell](https://github.com/theHamdiz/mandara), a
Wayland desktop shell written in Rust on [GPUI](https://github.com/zed-industries/zed).
The shell, docs, artwork and most of the code come from the original project.
See [Credits](#credits).

Everything upstream ships is here: one native binary with the bar, dock,
launcher, panels, sidebar, notifications, lock screen, login manager and
Studio; 95 built-in plugins and sandboxed WebAssembly plugins; native drivers
for 12 compositors; and 18 interface languages.

## What this fork changes

- **Material 3 Expressive.** The palette generator produces the full Material
  role set, all Material scheme styles plus CMF two-source color, and three
  contrast levels. Motion follows the M3E tokens and schemes, and the Material
  widgets in `gpui-m3` follow the same motion setting. Menus, panels and
  dialogs use the grouped M3E layouts.
- **Dux Icons.** Icons are generated from the desktop palette inside Mandara
  and update live in the launcher and dock. The Icons page in Studio sets
  shape, app and file styles, finishes, light and dark looks, and app theme
  application.
- **New plugins.** Bubble chat and a keystroke visualizer, both opt-in.
- **Smaller changes.** The recorder pill snaps to a chosen corner, per-wallpaper
  color choices are remembered, display brightness is restored after sleep,
  screenshots can blur or pixelate, the screenshot toolbar hides during a
  selection, the color picker works with panels open, and variable-font axes
  (including rounded Google Sans Flex) are settings.
- Removed the main menu panel, website assets and Quick Settings; Arabic
  locales are not shipped.

For features, compositor setup, usage and configuration, read the
[documentation](docs/README.md).

## Build from source

Build prerequisites are listed in [docs/building.md](docs/building.md). On
Linux:

```bash
cargo build --release -p mandara-app
```

The binary is `target/release/mandara`. Run `mandara studio` for settings.

## Credits

- **Mandara Shell**: [Ahmad Hamdi (theHamdiz)](https://github.com/theHamdiz)
  and contributors, [theHamdiz/mandara](https://github.com/theHamdiz/mandara).
  All original code, documentation, artwork and design belong to them.
- **Dux Icons**: [DuxLabs](https://github.com/duxlabs-dev/dux-icons) for the
  icon system and its implementation, ported to Rust and wired to Mandara's
  palette in this fork.
- Vendored code and bundled fonts and icons keep their own licenses; see
  [COPYRIGHT.md](COPYRIGHT.md) and [LICENSE.md](LICENSE.md).

## License

GPL-3.0-or-later. See [LICENSE.md](LICENSE.md) and [COPYRIGHT.md](COPYRIGHT.md).
